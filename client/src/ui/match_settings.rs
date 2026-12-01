//! Match settings UI
//!
//! The last setup step: how many computer opponents to face, and how hard
//! they play.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, FontId};
use shared::{AiDifficulty, MAX_AI_OPPONENTS};

use super::theme::{self, palette};
use crate::game_state::{GameSetupData, GameState, SetupState};
use sim::EmpireData;

const CHIP_SIZE: egui::Vec2 = egui::vec2(54.0, 54.0);
const CHIP_GAP: f32 = 10.0;
const CARD_SIZE: egui::Vec2 = egui::vec2(210.0, 118.0);
const CARD_GAP: f32 = 20.0;
/// Width of the widest row (the difficulty cards), which sets the window's.
const CONTENT_WIDTH: f32 = 3.0 * CARD_SIZE.x + 2.0 * CARD_GAP;

pub fn ui_match_settings(
    mut contexts: EguiContexts,
    mut next_game_state: ResMut<NextState<GameState>>,
    mut next_setup_state: ResMut<NextState<SetupState>>,
    mut setup_data: ResMut<GameSetupData>,
    empire_data: Res<EmpireData>,
    current_setup_state: Option<Res<State<SetupState>>>,
) {
    // Only show in the MatchSettings sub-state.
    match &current_setup_state {
        Some(state) if *state.get() == SetupState::MatchSettings => {}
        _ => return,
    }

    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    theme::paint_atlas_backdrop(ctx);

    let empire = setup_data
        .selected_empire
        .as_ref()
        .and_then(|id| empire_data.get_empire(id))
        .map_or_else(
            || "your empire".to_owned(),
            |empire| format!("the {}", empire.name),
        );

    let window = egui::Window::new("Choose Your Rivals")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .title_bar(false)
        .frame(theme::window_frame())
        .show(ctx, |ui| {
            ui.set_width(CONTENT_WIDTH);
            ui.vertical_centered(|ui| {
                theme::paint_heading(
                    ui,
                    "Choose Your Rivals",
                    &format!("Who stands against {empire}?"),
                );
                ui.add_space(30.0);

                section_label(ui, "Computer Opponents");
                ui.add_space(12.0);
                let chips = f32::from(MAX_AI_OPPONENTS + 1);
                centred_row(
                    ui,
                    chips * CHIP_SIZE.x + (chips - 1.0) * CHIP_GAP,
                    CHIP_GAP,
                    |ui| {
                        for count in 0..=MAX_AI_OPPONENTS {
                            let selected = setup_data.ai_opponents == count;
                            if count_chip(ui, count, selected).clicked() {
                                setup_data.ai_opponents = count;
                            }
                        }
                    },
                );
                ui.add_space(10.0);
                caption(ui, &opponents_caption(setup_data.ai_opponents));
                ui.add_space(28.0);

                section_label(ui, "Difficulty");
                ui.add_space(12.0);
                let has_opponents = setup_data.ai_opponents > 0;
                centred_row(ui, CONTENT_WIDTH, CARD_GAP, |ui| {
                    for difficulty in AiDifficulty::ALL {
                        let selected = setup_data.difficulty == difficulty;
                        if difficulty_card(ui, difficulty, selected, has_opponents).clicked() {
                            setup_data.difficulty = difficulty;
                        }
                    }
                });
                ui.add_space(10.0);
                caption(
                    ui,
                    if has_opponents {
                        "Every opponent plays at this level, by the same rules as you"
                    } else {
                        "Difficulty applies once there is an opponent to face"
                    },
                );

                ui.add_space(30.0);
                ui.horizontal(|ui| {
                    if theme::atlas_button(ui, "Back", vec2(140.0, 42.0), true).clicked() {
                        next_setup_state.set(SetupState::LeaderSelect);
                    }
                    ui.add_space((ui.available_width() - 200.0).max(0.0));
                    let ready = setup_data.is_ready();
                    let start =
                        theme::atlas_button_primary(ui, "Start Game", vec2(200.0, 46.0), ready);
                    if start.clicked() {
                        next_game_state.set(GameState::InGame);
                    } else if !ready {
                        start.on_hover_text("Select an empire and a leader first");
                    }
                });
            });
        });

    if let Some(window) = window {
        theme::paint_plaque_ornaments(
            &ctx.layer_painter(window.response.layer_id),
            window.response.rect,
        );
    }
}

/// What the chosen number of opponents means, in a sentence.
fn opponents_caption(count: u8) -> String {
    match count {
        0 => "No rivals: the map is yours alone".to_owned(),
        1 => "You will face 1 rival empire".to_owned(),
        n => format!("You will face {n} rival empires"),
    }
}

/// Lay out a row of fixed-size widgets centred in the available width.
fn centred_row(ui: &mut egui::Ui, row_width: f32, gap: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        // The leading space is an item too, so take its gap back off.
        let lead = (ui.available_width() - row_width) / 2.0 - gap;
        if lead > 0.0 {
            ui.add_space(lead);
        }
        add(ui);
    });
}

fn section_label(ui: &mut egui::Ui, text: &str) {
    let galley = theme::display_galley(ui, text, 17.0, 2.0, palette::GOLD);
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley(rect.min, galley, palette::GOLD);
}

fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(13.0)
            .color(palette::PARCHMENT_DIM),
    );
}

/// A square button showing a number of opponents.
fn count_chip(ui: &mut egui::Ui, count: u8, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(CHIP_SIZE, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        theme::paint_card(ui.painter(), rect, response.hovered(), selected);
        let color = if selected {
            palette::GOLD_BRIGHT
        } else {
            palette::PARCHMENT
        };
        let galley = theme::display_galley(ui, &count.to_string(), 24.0, 0.0, color);
        ui.painter()
            .galley(rect.center() - galley.size() * 0.5, galley, color);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(opponents_caption(count))
}

/// A card for one difficulty level. Dimmed while there is nobody to face.
fn difficulty_card(
    ui: &mut egui::Ui,
    difficulty: AiDifficulty,
    selected: bool,
    lit: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(CARD_SIZE, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        theme::paint_card(painter, rect, response.hovered(), selected && lit);
        let fade = if lit { 1.0 } else { 0.45 };
        let inner = rect.shrink(14.0);

        let name_color = if selected {
            palette::GOLD_BRIGHT
        } else {
            palette::PARCHMENT
        }
        .gamma_multiply(fade);
        let name = theme::display_galley(ui, difficulty.label(), 22.0, 1.5, name_color);
        let name_height = name.size().y;
        painter.galley(
            pos2(inner.center().x - name.size().x / 2.0, inner.top()),
            name,
            name_color,
        );

        // Pips: one for easy, three for hard.
        let pips = difficulty as usize + 1;
        let y = inner.top() + name_height + 10.0;
        for pip in 0..AiDifficulty::ALL.len() {
            let x = inner.center().x + (pip as f32 - 1.0) * 14.0;
            let color = if pip < pips {
                palette::GOLD
            } else {
                palette::GOLD_DIM.gamma_multiply(0.5)
            };
            theme::paint_diamond(painter, pos2(x, y), 4.0, color.gamma_multiply(fade));
        }

        // Two centred lines along the bottom edge.
        let text_color = palette::PARCHMENT_DIM.gamma_multiply(fade);
        let mut job = egui::text::LayoutJob::single_section(
            difficulty.describe().to_owned(),
            egui::TextFormat {
                font_id: FontId::proportional(12.5),
                color: text_color,
                ..Default::default()
            },
        );
        job.wrap.max_width = inner.width();
        job.wrap.max_rows = 2;
        job.halign = egui::Align::Center;
        let description = painter.layout_job(job);
        painter.galley(
            pos2(inner.center().x, inner.bottom() - description.size().y),
            description,
            text_color,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_counts_rivals() {
        assert!(opponents_caption(0).starts_with("No rivals"));
        assert_eq!(opponents_caption(1), "You will face 1 rival empire");
        assert_eq!(opponents_caption(7), "You will face 7 rival empires");
    }
}
