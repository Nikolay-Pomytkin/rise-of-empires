//! Navigation and preferences for the match tips.
use super::{catalog::Tip, Settings, TIPS};
use crate::ui::{
    guide_card::{Card, Layout, Style, MUTED, PALE, TEXT},
    theme,
};
use bevy_egui::egui::{
    self, pos2, vec2, Align2, FontId, Rect, Sense, Stroke, StrokeKind, TextureId, Ui, WidgetInfo,
    WidgetType,
};
use theme::palette::{GOLD, INK_DEEP};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    Step(bool),
    Toggle,
    Close,
}

#[derive(Default)]
pub(super) struct Panel {
    pub frame: Option<TextureId>,
    pub picture: Option<TextureId>,
    pub compact: bool,
}

impl Panel {
    fn card<'a>(&self, index: usize, tip: &'a Tip, settings: &'a Settings) -> Card<'a> {
        Card {
            style: if self.compact {
                Style::Compact(settings)
            } else {
                Style::Painted(tip.scene)
            },
            frame: self.frame,
            picture: self.picture,
            kicker: format!("TIP {} OF {}", index + 1, TIPS.len()),
            title: tip.title,
            lead: tip.lead.map(|part| settings.keys.fill(part)),
            detail: settings.keys.fill(tip.detail),
            note: None,
            body: 0.,
        }
    }

    pub fn show(&self, ctx: &egui::Context, index: usize, settings: &Settings) -> Option<Action> {
        let id = if self.compact {
            "compact_tip"
        } else {
            "painted_tip"
        };
        self.card(index, &TIPS[index], settings)
            .show(ctx, id, 90., |ui, layout| {
                let step = self.arrows(ui, layout);
                let chosen = self.footer(ui, layout, settings.show_tips).or(step);
                if self.compact {
                    return chosen;
                }
                let step = ui.input_mut(|i| {
                    let right = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight);
                    let left = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft);
                    (left != right).then_some(Action::Step(right))
                });
                if step.is_some() {
                    ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                }
                chosen.or(step)
            })
    }

    fn arrows(&self, ui: &Ui, layout: &Layout) -> Option<Action> {
        let r = layout.panel;
        let p = ui.painter();
        let s = layout.scale;
        let inner = r.shrink2(vec2(layout.inset, 0.));
        let y = r.top() + layout.header;
        let middle = r.top() + layout.header * 0.5;
        let mut chosen = None;
        for forward in [false, true] {
            let label = if forward { "Next tip" } else { "Previous tip" };
            let center = pos2(
                inner.right() - if forward { 18. } else { 61. } * s,
                if self.compact { middle } else { y - 36. * s },
            );
            let rect = Rect::from_center_size(center, vec2(36., 36.) * s);
            let response = button(ui, rect, label);
            response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
            let hot = response.hovered() || response.has_focus();
            p.rect(
                rect,
                3.,
                if hot {
                    theme::palette::BUTTON_HOVER
                } else {
                    INK_DEEP.gamma_multiply(0.82)
                },
                Stroke::new(1., if hot { PALE } else { GOLD.gamma_multiply(0.75) }),
                StrokeKind::Inside,
            );
            let dx = if forward { 3. } else { -3. };
            p.add(egui::Shape::line(
                vec![
                    center + vec2(-dx, -6.) * s,
                    center + vec2(dx, 0.) * s,
                    center + vec2(-dx, 6.) * s,
                ],
                Stroke::new(1.7 * s, PALE),
            ));
            if response.clicked() {
                chosen = Some(Action::Step(forward));
            }
        }

        chosen
    }

    fn footer(&self, ui: &Ui, layout: &Layout, show: bool) -> Option<Action> {
        let p = ui.painter();
        let s = layout.scale;
        let r = layout.panel;
        let inner = r.shrink2(vec2(layout.inset, 0.));
        let mut chosen = None;
        let y = r.bottom() - layout.footer;
        let mid = y + layout.footer * 0.5;
        let size = if self.compact {
            vec2(99., 36.)
        } else {
            vec2(146., 44.)
        } * s;
        let close = Rect::from_min_size(pos2(inner.right() - size.x, mid - size.y * 0.5), size);
        let label = "Tips at match start";
        let area = Rect::from_min_max(
            pos2(inner.left(), close.top()),
            pos2(close.left() - 12. * s, close.bottom()),
        );
        let toggle = button(ui, area, label);
        toggle.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, show, label));
        if toggle.clicked() {
            chosen = Some(Action::Toggle);
        }
        let track =
            Rect::from_center_size(area.left_center() + vec2(21. * s, 0.), vec2(42., 21.) * s);
        theme::crown_switch(p, track, show, toggle.hovered() || toggle.has_focus());
        p.text(
            track.right_center() + vec2(9. * s, 0.),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(if self.compact { 13. } else { 14. } * s),
            if show { TEXT } else { MUTED },
        );
        let label = if self.compact { "Dismiss" } else { "Continue" };
        let done = button(ui, close, label);
        done.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
        if !self.compact && ui.memory(|m| m.focused().is_none()) {
            done.request_focus();
        }
        let ink = theme::crown_primary(p, close, self.frame, done.hovered() || done.has_focus());
        let text = theme::display_galley(
            ui,
            label,
            if self.compact { 14. } else { 17. } * s,
            0.55 * s,
            ink,
        );
        p.galley(close.center() - text.size() * 0.5, text, ink);
        if done.clicked() {
            chosen = Some(Action::Close);
        }
        chosen
    }
}

fn button(ui: &Ui, rect: Rect, label: &str) -> egui::Response {
    ui.interact(rect, ui.id().with(label), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests;
