//! Crown dialog with a scrollable body and fixed actions, including on
//! short windows. A capture has its own review step before it can be sent.

use super::{can_capture, Action, Feedback, MenuMode, Stage};
use crate::ui::{
    crown::action_button,
    play_menu::frame::flow_button,
    theme::{self, palette::*},
};
use bevy_egui::egui::{self, vec2, Align2, Color32, Rect, TextureId, Ui};
use protocol::feedback::{validate_message, MAX_MESSAGE_BYTES};

struct Layout {
    panel: Rect,
    body: Rect,
    left: Rect,
    right: Rect,
    scale: f32,
}

impl Layout {
    fn new(screen: Rect, review: bool, compact: bool) -> Self {
        let size = if review {
            vec2(860., 660.)
        } else if compact {
            vec2(468., 346.)
        } else {
            vec2(592., 508.)
        };
        let panel = Rect::from_center_size(screen.center(), size.min(screen.shrink(14.).size()));
        let scale = (panel.height() / 428.)
            .min(panel.width() / 380.)
            .clamp(0.65, 1.);
        let mut body = panel.shrink2(vec2(26., 0.) * scale);
        body.min.y += 106. * scale;
        body.max.y -= 80. * scale;
        let button = vec2((body.width() - 14.) / 2., 44. * scale);
        let corner = body.left_bottom() + vec2(0., 14. * scale);
        Self {
            panel,
            body,
            scale,
            left: Rect::from_min_size(corner, button),
            right: Rect::from_min_size(corner + vec2(button.x + 14., 0.), button),
        }
    }
}

fn note(ui: &mut Ui, text: impl Into<String>, color: Color32) {
    ui.label(egui::RichText::new(text).size(15.).color(color));
}

impl Feedback {
    pub(super) fn draw(
        &mut self,
        ctx: &egui::Context,
        sheet: Option<TextureId>,
        mode: Option<MenuMode>,
    ) -> Option<Action> {
        let screen = ctx.content_rect();
        let id = egui::Id::new("feedback");
        let hiding = matches!(self.stage, Stage::Reading(..) | Stage::Requested);
        let review = matches!(self.stage, Stage::Review(_));
        let compact = matches!(&self.stage, Stage::Saved(_))
            || matches!(&self.stage, Stage::Delivery(report) if report.sending());
        let layout = Layout::new(screen, review, compact);
        egui::Modal::new(id)
            .area(
                egui::Modal::default_area(id)
                    .anchor(Align2::LEFT_TOP, egui::Vec2::ZERO)
                    .constrain(false)
                    .fade_in(false),
            )
            .frame(egui::Frame::NONE)
            .backdrop_color(if hiding {
                Color32::TRANSPARENT
            } else {
                Color32::from_black_alpha(135)
            })
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                // Swallow clicks without painting the form into the screenshot.
                if hiding {
                    return None;
                }
                let title = if review {
                    "Review screenshot"
                } else {
                    "Feedback"
                };
                theme::crown_window(ui, layout.panel, layout.scale, sheet, title);
                let mut body = ui.new_child(egui::UiBuilder::new().max_rect(layout.body));
                body.set_clip_rect(layout.body);
                body.spacing_mut().item_spacing.y = 9.;
                let result = egui::ScrollArea::vertical()
                    .id_salt(std::mem::discriminant(&self.stage))
                    .auto_shrink(false)
                    .show(&mut body, |ui| {
                        let action = self.contents(ui, mode, layout.body.height());
                        if let Some(problem) = &self.problem {
                            note(ui, problem, DANGER);
                        }
                        action
                    })
                    .inner;
                self.actions(ui, &layout, sheet).or(result)
            })
            .inner
    }

    fn contents(&mut self, ui: &mut Ui, mode: Option<MenuMode>, height: f32) -> Option<Action> {
        match &self.stage {
            Stage::Writing => return self.editor(ui, mode),
            Stage::Review(image) => {
                note(
                    ui,
                    "Check for personal information. Nothing has been sent yet.",
                    PARCHMENT,
                );
                let size = image.preview.size_vec2();
                let limit = vec2(ui.available_width(), (height - 52.).max(70.));
                let fit = (limit.x / size.x).min(limit.y / size.y);
                ui.vertical_centered(|ui| ui.image((image.preview.id(), size * fit)));
            }
            Stage::Delivery(report) if report.sending() => {
                note(ui, "Sending feedback… You can close this window and reopen Feedback to check the result.", PARCHMENT);
            }
            Stage::Delivery(_) => {
                note(ui, "The server did not confirm your report. Retry sends the same report with the same ID.", PARCHMENT);
                if let Some(image) = &self.image {
                    thumbnail(ui, image);
                }
                if self.editable
                    && flow_button(ui, "Edit as new report", vec2(218., 38.), false, true).clicked()
                {
                    return Some(Action::Edit);
                }
                note(ui, &self.message, GOLD_BRIGHT);
            }
            Stage::Saved(id) => {
                note(ui, "Thank you! Your report was saved.", GOLD_BRIGHT);
                note(ui, "Keep this report ID for reference.", PARCHMENT);
                ui.label(
                    egui::RichText::new(id)
                        .monospace()
                        .size(15.)
                        .color(PARCHMENT),
                );
                if flow_button(ui, "Copy ID", vec2(132., 38.), false, true).clicked() {
                    ui.ctx().copy_text(id.clone());
                }
            }
            _ => {}
        }
        None
    }

    fn actions(&self, ui: &Ui, layout: &Layout, sheet: Option<TextureId>) -> Option<Action> {
        let (back, next) = match &self.stage {
            Stage::Writing => {
                let label = if self.image.is_some() {
                    "Send with image"
                } else {
                    "Send feedback"
                };
                (
                    ("Cancel", Action::Close),
                    Some((label, Action::Send, validate_message(&self.message).is_ok())),
                )
            }
            Stage::Review(_) => (
                ("Remove", Action::Remove),
                Some(("Attach", Action::Attach, true)),
            ),
            Stage::Delivery(report) if !report.sending() => {
                let label = if self.image.is_some() {
                    "Retry with image"
                } else {
                    "Retry"
                };
                (
                    ("Discard", Action::Close),
                    Some((label, Action::Retry, true)),
                )
            }
            _ => (("Close", Action::Close), None),
        };
        if let Some((label, action, enabled)) = next {
            if action_button(ui, layout.left, back.0, sheet, false, true) {
                return Some(back.1);
            }
            if action_button(ui, layout.right, label, sheet, true, enabled) {
                return Some(action);
            }
        } else if action_button(
            ui,
            layout.left.union(layout.right),
            back.0,
            sheet,
            true,
            true,
        ) {
            return Some(back.1);
        }
        None
    }

    fn editor(&mut self, ui: &mut Ui, mode: Option<MenuMode>) -> Option<Action> {
        note(
            ui,
            "Send a private note to the game team. Leave out personal information.",
            PARCHMENT,
        );
        let input = egui::Id::new("feedback message");
        if self.focus {
            // Don't let Undo recall a previous report.
            egui::TextEdit::store_state(ui.ctx(), input, Default::default());
        }
        let field = ui.add(
            egui::TextEdit::multiline(&mut self.message)
                .id(input)
                .desired_width(f32::INFINITY)
                .desired_rows(4)
                .font(egui::FontId::proportional(17.))
                .margin(egui::Margin::same(9))
                .text_color(PARCHMENT)
                .char_limit(MAX_MESSAGE_BYTES)
                .hint_text("What happened? What would you change?"),
        );
        if std::mem::take(&mut self.focus) {
            field.request_focus();
        }
        // Preserve the console's single-line wire format on older servers.
        if field.changed() {
            self.message = self.message.replace(['\r', '\n'], " ");
            self.problem = None;
        }
        let length = self.message.len();
        note(
            ui,
            format!("{length} / {MAX_MESSAGE_BYTES} UTF-8 bytes"),
            if length > MAX_MESSAGE_BYTES {
                DANGER
            } else {
                GOLD
            },
        );
        note(
            ui,
            if mode.is_none() {
                "Includes version, platform, match setup and seed, tick, era, resources, population, camera and selected objects."
            } else {
                "Includes version, platform and current screen. No match details."
            },
            PARCHMENT,
        );
        note(
            ui,
            "Manual feedback works even when Usage reports are off.",
            PARCHMENT,
        );
        if !can_capture(mode) {
            note(
                ui,
                "Screenshots are disabled in multiplayer and replays.",
                GOLD,
            );
        } else if let Some(image) = &self.image {
            let mut remove = false;
            ui.horizontal_wrapped(|ui| {
                thumbnail(ui, image);
                remove = flow_button(ui, "Remove image", vec2(172., 38.), false, true).clicked();
            });
            if remove {
                return Some(Action::Remove);
            }
        } else {
            note(
                ui,
                "Optional screenshot of the game window only. Review it before attaching.",
                GOLD_BRIGHT,
            );
            if flow_button(ui, "Take screenshot", vec2(204., 38.), false, true).clicked() {
                return Some(Action::Capture);
            }
        }
        None
    }
}

fn thumbnail(ui: &mut Ui, image: &super::Attachment) {
    let size = image.preview.size_vec2();
    ui.image((image.preview.id(), size * (112. / size.x).min(60. / size.y)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton, Pos2};

    #[test]
    fn review_and_send_actions_stay_on_screen_at_high_ui_scale() {
        for size in [vec2(1280., 720.), vec2(390., 720.), vec2(640., 360.) / 1.5] {
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            for review in [false, true] {
                let layout = Layout::new(screen, review, false);
                assert!(screen.contains_rect(layout.panel));
                assert!(layout.body.height() > 70.);
                assert!(layout.panel.contains_rect(layout.right));
                assert!(layout.panel.contains_rect(layout.left));
                assert!(!layout.left.intersects(layout.right));
                assert!(!layout.body.intersects(layout.left));
                assert!(layout.left.height() >= 26.);
            }
        }
    }

    #[test]
    fn only_a_valid_message_can_be_sent_and_preview_requires_an_explicit_choice() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1024., 600.));
        let mut form = Feedback::default();
        form.show();
        let click = |form: &mut Feedback, pos| {
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            let mut action = None;
            for event in [
                Event::PointerMoved(pos),
                Event::PointerMoved(pos),
                button(true),
                button(false),
            ] {
                ctx.begin_pass(egui::RawInput {
                    screen_rect: Some(screen),
                    events: vec![event],
                    ..Default::default()
                });
                action = form.draw(&ctx, None, Some(MenuMode::MainMenu));
                ctx.end_pass().drop_without_applying_deltas();
            }
            action
        };
        let send = Layout::new(screen, false, false).right.center();
        assert_eq!(click(&mut form, send), None);
        form.message = "é".repeat(MAX_MESSAGE_BYTES / 2 + 1);
        assert_eq!(click(&mut form, send), None);
        form.message = "A suggestion".to_owned();
        assert_eq!(click(&mut form, send), Some(Action::Send));
        let review = Layout::new(screen, true, false);
        form.stage = Stage::Review(super::super::Attachment {
            encoded: "example".to_owned(),
            preview: ctx.load_texture(
                "sample",
                egui::ColorImage::from_rgb([1, 1], &[0, 0, 0]),
                Default::default(),
            ),
        });
        assert!(form.image.is_none());
        assert_eq!(click(&mut form, review.left.center()), Some(Action::Remove));
        assert_eq!(
            click(&mut form, review.right.center()),
            Some(Action::Attach)
        );
        let mut world = bevy::prelude::World::new();
        form.act(Action::Attach, &mut world.commands(), || unreachable!());
        assert!(matches!(form.stage, Stage::Writing));
        assert!(form.image.is_some());
        form.act(Action::Remove, &mut world.commands(), || unreachable!());
        assert!(form.image.is_none());
        assert_eq!(form.message, "A suggestion");
    }
}
