//! Chat between the players of a multiplayer lobby and its match.
//!
//! The lines come and go through the server (`crate::net`): what the player
//! types is sent as a `ClientMessage::Chat`, and is shown only once the
//! server passes it back, so everyone sees the same lines in the same order.
//!
//! In a match, Enter opens a line to type in over the map, Enter again sends
//! it and Esc puts it away. While it is open it has the keyboard: hotkeys
//! and camera keys wait. Lines that arrive show above the panels for a
//! while, then fade. The lobby shows the chat in its own section
//! (`multiplayer::lobby_view`).

use bevy::ecs::system::{NonSend, NonSendMut};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use protocol::MAX_CHAT_CHARS;

use super::hud_bar::bar_layout;
use super::theme::{self, palette};
use crate::keys::Action;
use crate::net::{ChatLine, NetClient};
use crate::session::SimSession;
use crate::settings::Settings;

/// Seconds a line stays over the map once it arrives, while the chat is
/// shut.
const SHOWN_SECS: f64 = 12.0;
/// Seconds of that over which it fades out.
const FADE_SECS: f64 = 2.0;
/// Lines shown over the map while the chat is shut, and while it is open.
const LINES_SHUT: usize = 5;
const LINES_OPEN: usize = 10;
const WIDTH: f32 = 420.0;

/// The line being typed in a match.
#[derive(Resource, Default)]
pub struct ChatBox {
    /// Whether the line is open. It has the keyboard while it is.
    pub open: bool,
    draft: String,
}

/// How strongly to draw a line that arrived at `at`, at `now`: fully while
/// it is new (or the chat is open), fading to nothing after
/// [`SHOWN_SECS`].
fn line_alpha(at: f64, now: f64, open: bool) -> f32 {
    if open {
        return 1.0;
    }
    ((SHOWN_SECS - (now - at)) / FADE_SECS).clamp(0.0, 1.0) as f32
}

/// The last `count` lines of `chat` worth showing at `now`, each with how
/// strongly to draw it.
fn visible(chat: &[ChatLine], now: f64, open: bool) -> Vec<(&ChatLine, f32)> {
    let count = if open { LINES_OPEN } else { LINES_SHUT };
    let start = chat.len().saturating_sub(count);
    chat[start..]
        .iter()
        .map(|line| (line, line_alpha(line.at, now, open)))
        .filter(|(_, alpha)| *alpha > 0.0)
        .collect()
}

/// One line: the sender's name in their colour, then what they said.
pub fn paint_line(
    ui: &mut egui::Ui,
    line: &ChatLine,
    name_color: egui::Color32,
    alpha: f32,
    size: f32,
) {
    let mut job = egui::text::LayoutJob::default();
    let font = egui::FontId::proportional(size);
    job.append(
        &format!("{}: ", line.name),
        0.0,
        egui::TextFormat::simple(font.clone(), name_color.gamma_multiply(alpha)),
    );
    job.append(
        &line.text,
        0.0,
        egui::TextFormat::simple(font, palette::PARCHMENT.gamma_multiply(alpha)),
    );
    job.wrap.max_width = ui.available_width();
    ui.label(job);
}

/// A field to type a line of chat into. Returns the text to send when
/// Enter was pressed in it with something typed, and clears it.
pub fn chat_field(
    ui: &mut egui::Ui,
    draft: &mut String,
    id: egui::Id,
    hint: &str,
) -> Option<String> {
    let field = ui.add_sized(
        ui.available_size(),
        egui::TextEdit::singleline(draft)
            .margin(egui::Margin::symmetric(9, 3))
            .vertical_align(egui::Align::Center)
            .id(id)
            .char_limit(MAX_CHAT_CHARS)
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    );
    if field.gained_focus() {
        field.scroll_to_me(None);
    }
    let sent = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    if !sent {
        return None;
    }
    let text = std::mem::take(draft);
    (!text.trim().is_empty()).then_some(text)
}

/// The chat over the map in a multiplayer match.
pub fn ui_chat(
    mut contexts: EguiContexts,
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    settings: Res<Settings>,
    session: NonSend<SimSession>,
    mut net: NonSendMut<NetClient>,
    mut chat: ResMut<ChatBox>,
) {
    if !session.remote {
        chat.open = false;
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let input_id = egui::Id::new("chat_input");
    // Enter opens it (unless the player changed that), unless something else
    // is being typed into.
    let asked = settings.keys.just_pressed(Action::Chat, &keyboard);
    let opened = !chat.open && asked && !crate::ui::blocks_shortcuts(ctx);
    if opened {
        chat.open = true;
        // A letter that opens it isn't the first of the message.
        ctx.input_mut(|input| {
            let typed = |event: &egui::Event| matches!(event, egui::Event::Text(_));
            input.events.retain(|event| !typed(event));
        });
    }
    if chat.open && keyboard.just_pressed(KeyCode::Escape) {
        chat.open = false;
        chat.draft.clear();
    }
    if !chat.open {
        ctx.memory_mut(|memory| memory.surrender_focus(input_id));
    }
    // While it is open the field has the keyboard, and egui sees its keys.
    let send = chat.open && !opened && ctx.input(|input| input.key_pressed(egui::Key::Enter));

    let now = time.elapsed_secs_f64();
    let lines = visible(&net.chat, now, chat.open);
    if lines.is_empty() && !chat.open {
        return;
    }
    let layout = bar_layout(ctx.viewport_rect(), &settings);
    let chat = &mut *chat;
    let mut said = None;
    egui::Area::new(egui::Id::new("chat"))
        .fixed_pos(egui::pos2(
            layout.left_panel().left() + 8.0,
            layout.tabs.top() - 8.0,
        ))
        .pivot(egui::Align2::LEFT_BOTTOM)
        .order(egui::Order::Foreground)
        .interactable(chat.open)
        .show(ctx, |ui| {
            let strongest = lines.iter().map(|(_, alpha)| *alpha).fold(0.0, f32::max);
            let fill = if chat.open { 150.0 } else { 95.0 * strongest };
            egui::Frame::new()
                .fill(egui::Color32::from_black_alpha(fill as u8))
                .corner_radius(3.0)
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(WIDTH);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (line, alpha) in &lines {
                        paint_line(ui, line, theme::team_color(Some(line.from)), *alpha, 13.5);
                    }
                    if !chat.open {
                        return;
                    }
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Say:").color(palette::GOLD));
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut chat.draft)
                                .id(input_id)
                                .char_limit(MAX_CHAT_CHARS)
                                .text_color(palette::PARCHMENT)
                                .hint_text("Enter sends, Esc closes")
                                .desired_width(f32::INFINITY)
                                .lock_focus(true),
                        );
                        // The Enter that opened it doesn't also send it.
                        if send {
                            said = Some(std::mem::take(&mut chat.draft));
                            chat.open = false;
                            field.surrender_focus();
                        } else if !field.has_focus() {
                            field.request_focus();
                        }
                    });
                });
        });
    if let Some(text) = said {
        net.say(&text);
    }
}

/// Put the line away when the match is left or paused.
pub fn close_chat(mut chat: ResMut<ChatBox>) {
    chat.open = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::PlayerId;

    fn line(text: &str, at: f64) -> ChatLine {
        ChatLine {
            from: PlayerId(2),
            name: "Ben".to_owned(),
            text: text.to_owned(),
            at,
        }
    }

    #[test]
    fn a_line_shows_for_a_while_then_fades() {
        assert_eq!(line_alpha(10.0, 10.0, false), 1.0);
        assert_eq!(line_alpha(10.0, 10.0 + SHOWN_SECS - FADE_SECS, false), 1.0);
        let halfway = line_alpha(10.0, 10.0 + SHOWN_SECS - FADE_SECS / 2.0, false);
        assert!((halfway - 0.5).abs() < 1e-4, "{halfway}");
        assert_eq!(line_alpha(10.0, 10.0 + SHOWN_SECS, false), 0.0);
        // While the chat is open, old lines are shown in full.
        assert_eq!(line_alpha(10.0, 1000.0, true), 1.0);
    }

    #[test]
    fn only_the_latest_lines_are_shown() {
        let chat: Vec<ChatLine> = (0..20).map(|n| line(&n.to_string(), 100.0)).collect();
        let shut = visible(&chat, 101.0, false);
        let texts: Vec<&str> = shut.iter().map(|(l, _)| l.text.as_str()).collect();
        assert_eq!(texts, ["15", "16", "17", "18", "19"]);
        assert_eq!(visible(&chat, 101.0, true).len(), LINES_OPEN);
        // Long after, nothing over the map until the chat is opened.
        assert!(visible(&chat, 1000.0, false).is_empty());
        assert_eq!(visible(&chat, 1000.0, true).len(), LINES_OPEN);
    }
}
