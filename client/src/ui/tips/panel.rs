//! Both cards measure just the current tip. Anchor the header, so browsing
//! can move the footer without moving the arrows out from under the mouse.
use super::{catalog::Tip, Scene, Settings, TIPS};
use crate::ui::{self, theme};
use bevy_egui::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Galley, Painter, Rect, Sense, Stroke, StrokeKind,
    TextureId, Ui, WidgetInfo, WidgetType,
};
use std::sync::Arc;
use theme::palette::{GOLD, GOLD_BRIGHT, INK, INK_DEEP};

const PALE: Color32 = Color32::from_rgb(255, 234, 194);
const TEXT: Color32 = Color32::from_rgb(246, 239, 223);
const MUTED: Color32 = Color32::from_rgb(196, 208, 215);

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

struct Layout {
    panel: Rect,
    scale: f32,
    inset: f32,
    header: f32,
    footer: f32,
    lead: Arc<Galley>,
    detail: Arc<Galley>,
}

impl Panel {
    fn layout(&self, ctx: &egui::Context, tip: &Tip, settings: &Settings) -> Option<Layout> {
        let screen = ctx.content_rect();
        let (top, available) = if self.compact {
            // The goals panel and pinned research have priority in this column.
            let strip = ui::top_bar::height(ctx) + 12.;
            let top = ui::limits::below_column(ctx, strip);
            let hud = ui::bar_layout(screen, settings);
            let height = hud.minimap.top().min(hud.panel_top()) - screen.top() - top - 10.;
            if top > strip && height < 240. {
                return None;
            }
            (top, height.max(160.).min(screen.height() - top - 8.))
        } else {
            (0., screen.height() - 28.)
        };
        // On short windows tighten the frame before shrinking the text.
        // Budget six lines for both paragraphs so the arrows stay in place.
        let (width, inset, header, footer, size, line, gap) = if !self.compact {
            (510., 26., 178.0_f32, 78., 16.5, 23., 48.)
        } else if available < 290. {
            (368., 16., 58., 48., 14., 18., 22.)
        } else {
            (368., 18., 76., 60., 14.5, 20., 34.)
        };
        let mut s = ((screen.width() - 24.) / width).clamp(0.05, 1.);
        let paragraph = |parts: &[&str], color, scale| {
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = (width - 2. * inset) * scale;
            for (i, text) in parts.iter().enumerate() {
                job.append(
                    text,
                    0.,
                    egui::TextFormat {
                        font_id: FontId::proportional(size * scale),
                        line_height: Some(line * scale),
                        color: if i == 1 { GOLD_BRIGHT } else { color },
                        ..Default::default()
                    },
                );
            }
            ctx.fonts_mut(|fonts| fonts.layout_job(job))
        };
        // First save vertical space in the illustration, then scale down only
        // if the player has a particularly small window or large interface.
        let header = if self.compact {
            header
        } else {
            header.min((available / s - 270.).max(105.))
        };
        s = s.min((available / (header + footer + gap + 6. * line)).max(0.05));
        let measure = |s| {
            let lead = paragraph(&tip.lead, TEXT, s);
            let detail = paragraph(&[tip.detail], MUTED, s);
            let height = (header + footer + gap) * s + lead.size().y + detail.size().y;
            (lead, detail, height)
        };
        let (mut lead, mut detail, mut height) = measure(s);
        if height > available {
            s *= ((available - line * s) / height).clamp(0.05, 1.);
            (lead, detail, height) = measure(s);
        }
        let size = vec2(width * s, height);
        let pos = if self.compact {
            screen.right_top() + vec2(-12. - size.x, top)
        } else {
            let margin =
                ((screen.height() - (header + 226.) * s) * 0.5).min(screen.height() - height - 12.);
            screen.center_top() + vec2(-size.x * 0.5, margin.max(0.))
        };
        Some(Layout {
            panel: Rect::from_min_size(pos, size),
            scale: s,
            inset: inset * s,
            header: header * s,
            footer: footer * s,
            lead,
            detail,
        })
    }

    pub fn show(&self, ctx: &egui::Context, index: usize, settings: &Settings) -> Option<Action> {
        let tip = &TIPS[index];
        let layout = self.layout(ctx, tip, settings)?;
        let draw = |ui: &mut Ui| self.draw(ui, &layout, index, settings.show_tips);
        if self.compact {
            ui::limits::column_reaches(ctx, layout.panel.bottom());
            // No screen-sized area, scrim, keyboard grab or modal layer online.
            return egui::Area::new(egui::Id::new("compact_tip"))
                .fixed_pos(layout.panel.min)
                .default_size(layout.panel.size())
                .constrain(false)
                .order(egui::Order::Foreground)
                .sense(Sense::click_and_drag())
                .fade_in(false)
                .show(ctx, |ui| {
                    ui.set_min_size(layout.panel.size());
                    draw(ui)
                })
                .inner;
        }
        let id = egui::Id::new("painted_tip");
        egui::Modal::new(id)
            .area(
                egui::Modal::default_area(id)
                    .anchor(Align2::LEFT_TOP, egui::Vec2::ZERO)
                    .constrain(false)
                    .fade_in(false),
            )
            .frame(egui::Frame::NONE)
            .backdrop_color(Color32::from_rgba_unmultiplied(4, 12, 22, 132))
            .show(ctx, |ui| {
                ui.set_min_size(ctx.content_rect().size());
                let chosen = draw(ui);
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
            .inner
    }

    fn draw(&self, ui: &Ui, layout: &Layout, index: usize, show: bool) -> Option<Action> {
        let step = self.header(ui, layout, index);
        let p = ui.painter();
        let s = layout.scale;
        let r = layout.panel;
        let padding = (r.height()
            - layout.header
            - layout.footer
            - layout.lead.size().y
            - layout.detail.size().y
            - 9. * s)
            * 0.5;
        let lead = r.min + vec2(layout.inset, layout.header + padding);
        p.galley(lead, layout.lead.clone(), TEXT);
        p.galley(
            lead + vec2(0., layout.lead.size().y + 9. * s),
            layout.detail.clone(),
            MUTED,
        );
        self.footer(ui, layout, show).or(step)
    }

    fn header(&self, ui: &Ui, layout: &Layout, index: usize) -> Option<Action> {
        let tip = &TIPS[index];
        let r = layout.panel;
        let p = ui.painter();
        let s = layout.scale;
        let inner = r.shrink2(vec2(layout.inset, 0.));
        let y = r.top() + layout.header;
        let line = Stroke::new(1., GOLD.gamma_multiply(0.34));
        self.frame(p, r, s);
        let mut x = inner.left();
        if self.compact {
            theme::paint_medallion(
                p,
                pos2(x + 23. * s, r.top() + layout.header * 0.5),
                (23. * s - 6.).max(2.),
                self.picture,
                false,
            );
            x += 59. * s;
        } else if let Some(texture) = self.picture {
            let mut banner = r.shrink(2. * s);
            banner.max.y = y;
            panorama(p, texture, banner, tip.scene, s);
            theme::paint_diamond(p, r.center_top() + vec2(0., s), 6. * s, GOLD_BRIGHT);
        }
        p.hline(inner.x_range(), y, line);
        let middle = if self.compact {
            r.top() + layout.header * 0.5
        } else {
            y - 45. * s
        };
        let width = inner.right() - x - 90. * s;
        let title_size = if self.compact { 19. } else { 29. } * s;
        let title = theme::display_galley(ui, tip.title, title_size, 0.35 * s, PALE);
        let title = if title.size().x > width {
            theme::display_galley(ui, tip.title, title_size * width / title.size().x, 0., PALE)
        } else {
            title
        };
        let count = theme::display_galley(
            ui,
            &format!("TIP {} OF {}", index + 1, TIPS.len()),
            if self.compact { 11. } else { 13. } * s,
            1.35 * s,
            GOLD_BRIGHT,
        );
        let start = pos2(x, middle - (count.size().y + title.size().y + 4. * s) * 0.5);
        p.hline(
            start.x + count.size().x + 9. * s..=start.x + count.size().x + 42. * s,
            start.y + count.size().y / 2.,
            line,
        );
        let title_pos = start + vec2(0., count.size().y + 4. * s);
        p.galley(start, count, GOLD_BRIGHT);
        p.galley_with_override_text_color(
            title_pos + vec2(0., 1.5 * s),
            title.clone(),
            Color32::from_black_alpha(140),
        );
        p.galley(title_pos, title, PALE);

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
        let line = Stroke::new(1., GOLD.gamma_multiply(0.34));
        let mut chosen = None;
        let y = r.bottom() - layout.footer;
        p.hline(inner.x_range(), y, line);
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

    fn frame(&self, p: &Painter, r: Rect, s: f32) {
        let Some(texture) = self.frame else {
            p.rect(r, 4., INK, Stroke::new(1., GOLD), StrokeKind::Inside);
            return;
        };
        // The same sheet as Pause. Skip the crest between rows 42 and 90.
        let xs = [
            r.left() - 28. * s,
            r.left() + 32. * s,
            r.right() - 32. * s,
            r.right() + 28. * s,
        ];
        let us = [0., 60., 382., 442.];
        for (a, b, y, z) in [
            (0., 42., r.top() - 24. * s, r.top() + 18. * s),
            (90., 256., r.top() + 18. * s, r.bottom() - 48. * s),
            (256., 344., r.bottom() - 48. * s, r.bottom() + 40. * s),
        ] {
            for i in 0..3 {
                let dst = Rect::from_min_max(pos2(xs[i], y), pos2(xs[i + 1], z));
                let src = Rect::from_min_max(pos2(us[i], a), pos2(us[i + 1], b));
                theme::crown_sprite(p, texture, dst, src, Color32::WHITE);
            }
        }
    }
}

fn button(ui: &Ui, rect: Rect, label: &str) -> egui::Response {
    ui.interact(rect, ui.id().with(label), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Match the 16:9 paintings to a wide banner. The top two rows cut the corners
/// inside the brass frame. The lower rows fade to ink behind the live title.
fn panorama(p: &Painter, texture: TextureId, r: Rect, scene: Scene, s: f32) {
    let focus = match scene {
        Scene::Harbor => 0.53,
        Scene::Rome | Scene::Lantern | Scene::Thebes | Scene::Terrace => 0.58,
        Scene::Express => 0.63,
    };
    let height = r.height() / (r.width() * 9. / 16.);
    let mut mesh = egui::Mesh::with_texture(texture);
    let cut = 12. * s;
    for (y, pad, alpha) in [
        (0., cut, 255),
        (cut / r.height(), 0., 255),
        (0.43, 0., 255),
        (0.78, 0., 72),
        (1., 0., 0),
    ] {
        for x in [pad, r.width() - pad] {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: r.min + vec2(x, r.height() * y),
                uv: pos2(x / r.width(), focus * (1. - height) + y * height),
                color: Color32::from_white_alpha(alpha),
            });
        }
    }
    for i in [0, 2, 4, 6] {
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 2, i + 1, i + 3);
    }
    p.add(egui::Shape::mesh(mesh));
}

#[cfg(test)]
mod tests;
