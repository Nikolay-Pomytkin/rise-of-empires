//! The painted guide over a paused match and the compact card over a live map.
//! Match tips and the tutorial supply their own copy and controls.
use std::borrow::Cow;
use std::sync::Arc;

use bevy_egui::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Galley, Painter, Rect, Sense, Stroke, StrokeKind,
    TextureId, Ui,
};

use super::{main_menu::Scene, theme};
use crate::{settings::Settings, ui};
use theme::palette::{GOLD, GOLD_BRIGHT, INK};

pub(super) const PALE: Color32 = Color32::from_rgb(255, 234, 194);
pub(super) const TEXT: Color32 = Color32::from_rgb(246, 239, 223);
pub(super) const MUTED: Color32 = Color32::from_rgb(196, 208, 215);

/// Between the second paragraph and the line under it.
const NOTE_GAP: f32 = 6.;

pub(super) enum Style<'a> {
    Painted(Scene),
    Compact(&'a Settings),
    Objective(&'a Settings),
}

pub(super) struct Card<'a> {
    pub style: Style<'a>,
    pub frame: Option<TextureId>,
    pub picture: Option<TextureId>,
    pub kicker: String,
    pub title: &'a str,
    /// The middle span receives the gold emphasis.
    pub lead: [Cow<'a, str>; 3],
    pub detail: Cow<'a, str>,
    /// A last line in gold: what the tutorial has just handed over.
    pub note: Option<&'a str>,
    /// Height kept free under the text for the card's own controls, at full
    /// scale.
    pub body: f32,
}

pub(super) struct Layout {
    pub panel: Rect,
    pub scale: f32,
    pub inset: f32,
    pub header: f32,
    pub footer: f32,
    /// The room [`Card::body`] asked for.
    pub body: Rect,
    pub lead: Arc<Galley>,
    pub detail: Arc<Galley>,
    pub note: Option<Arc<Galley>>,
}

impl Card<'_> {
    pub fn layout(&self, ctx: &egui::Context) -> Option<Layout> {
        let compact = !matches!(self.style, Style::Painted(_));
        let screen = ctx.content_rect();
        let objective = matches!(self.style, Style::Objective(_));
        let mut right = screen.right() - 12.;
        let (top, available) = match self.style {
            Style::Painted(_) => (0., screen.height() - 28.),
            Style::Compact(settings) | Style::Objective(settings) => {
                let strip = screen.top() + ui::top_bar::height(ctx) + 12.;
                let mut top = ui::limits::below_column(ctx, strip);
                let hud = ui::bar_layout(screen, settings);
                let bottom = hud.minimap.top().min(hud.panel_top()) - 10.;
                // The objective has shorter instructions and can fit under
                // a pin on a 600-point display using the short layout.
                let minimum = if objective { 180. } else { 240. };
                if top > strip && bottom - top < minimum {
                    // A tip can wait for the column to clear. Never hide the
                    // current objective or its Skip button behind a pin.
                    if !objective {
                        return None;
                    }
                    // Allow for the pin frame, its margin and a gap.
                    right -= ui::tracker::WIDTH + 38.;
                    top = screen.top() + ui::top_bar::below_center(ctx);
                }
                (
                    top,
                    (bottom - top).max(160.).min(screen.bottom() - top - 8.),
                )
            }
        };
        // On short windows tighten the frame before shrinking the text.
        // Budget both paragraphs so browsing never moves the tip arrows.
        let (width, inset, header, footer, size, line, gap) = if !compact {
            (510., 26., 178.0_f32, 78., 16.5, 23., 48.)
        } else if available < 290. {
            (368., 16., 58., 48., 14., 18., 22.)
        } else {
            (368., 18., 76., 60., 14.5, 20., 34.)
        };
        let mut s = ((right - screen.left() - 12.) / width).clamp(0.05, 1.);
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
        let header = if compact {
            header
        } else {
            header.min((available / s - 270. - self.body).max(105.))
        };
        let lines = if self.body > 0. {
            2.
        } else if objective {
            5.
        } else {
            6.
        };
        let fixed = header + footer + gap + self.body;
        s = s.min((available / (fixed + lines * line)).max(0.05));
        let measure = |s| {
            let lead = paragraph(&self.lead.each_ref().map(|part| &**part), TEXT, s);
            let detail = paragraph(&[&*self.detail], MUTED, s);
            let note = self.note.map(|note| paragraph(&[note], GOLD_BRIGHT, s));
            let mut height = fixed * s + lead.size().y + detail.size().y;
            if let Some(note) = &note {
                height += NOTE_GAP * s + note.size().y;
            }
            (lead, detail, note, height)
        };
        let (mut lead, mut detail, mut note, mut height) = measure(s);
        if height > available {
            s *= ((available - line * s) / height).clamp(0.05, 1.);
            (lead, detail, note, height) = measure(s);
        }
        let size = vec2(width * s, height);
        let pos = if compact {
            pos2(right - size.x, top)
        } else {
            let margin = ((screen.height() - (header + 226. + self.body) * s) * 0.5)
                .min(screen.height() - height - 12.);
            screen.center_top() + vec2(-size.x * 0.5, margin.max(0.))
        };
        let panel = Rect::from_min_size(pos, size);
        let bottom = panel.bottom() - footer * s;
        Some(Layout {
            panel,
            scale: s,
            inset: inset * s,
            header: header * s,
            footer: footer * s,
            body: Rect::from_min_max(
                pos2(panel.left() + inset * s, bottom - self.body * s),
                pos2(panel.right() - inset * s, bottom),
            ),
            lead,
            detail,
            note,
        })
    }

    /// Reserve space on the right for any header controls. Only a painted
    /// card blocks the map and takes keyboard focus.
    pub fn show<T>(
        &self,
        ctx: &egui::Context,
        id: &'static str,
        reserve: f32,
        controls: impl FnOnce(&Ui, &Layout) -> Option<T>,
    ) -> Option<T> {
        self.show_faded(ctx, id, reserve, 1., controls)
    }

    /// Fade the compact card and its controls together. As with `show`,
    /// the controls do not run if the column has no room for this card.
    pub fn show_faded<T>(
        &self,
        ctx: &egui::Context,
        id: &'static str,
        reserve: f32,
        opacity: f32,
        controls: impl FnOnce(&Ui, &Layout) -> Option<T>,
    ) -> Option<T> {
        let layout = self.layout(ctx)?;
        let draw = |ui: &Ui| {
            self.paint(ui, &layout, reserve);
            controls(ui, &layout)
        };
        let id = egui::Id::new(id);
        if !matches!(self.style, Style::Painted(_)) {
            ui::limits::column_reaches(ctx, layout.panel.bottom());
            // Only the card itself takes pointer input over a live map.
            return egui::Area::new(id)
                .fixed_pos(layout.panel.min)
                .default_size(layout.panel.size())
                .constrain(false)
                .order(egui::Order::Foreground)
                .sense(Sense::click_and_drag())
                .fade_in(false)
                .show(ctx, |ui| {
                    ui.set_min_size(layout.panel.size());
                    ui.multiply_opacity(opacity);
                    draw(ui)
                })
                .inner;
        }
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
                draw(ui)
            })
            .inner
    }

    fn paint(&self, ui: &Ui, layout: &Layout, reserve: f32) {
        let compact = !matches!(self.style, Style::Painted(_));
        let r = layout.panel;
        let p = ui.painter();
        let s = layout.scale;
        let inner = r.shrink2(vec2(layout.inset, 0.));
        let y = r.top() + layout.header;
        let line = Stroke::new(1., GOLD.gamma_multiply(0.34));
        frame(p, r, s, self.frame);
        let mut x = inner.left();
        if compact {
            theme::paint_medallion(
                p,
                pos2(x + 23. * s, r.top() + layout.header * 0.5),
                (23. * s - 6.).max(2.),
                self.picture,
                false,
            );
            x += 59. * s;
        } else if let (Style::Painted(scene), Some(texture)) = (&self.style, self.picture) {
            let mut banner = r.shrink(2. * s);
            banner.max.y = y;
            panorama(p, texture, banner, *scene, s);
            theme::paint_diamond(p, r.center_top() + vec2(0., s), 6. * s, GOLD_BRIGHT);
        }
        p.hline(inner.x_range(), y, line);
        let middle = if compact {
            r.top() + layout.header * 0.5
        } else {
            y - 45. * s
        };
        let width = inner.right() - x - reserve * s;
        let title_size = if compact { 19. } else { 29. } * s;
        let title = theme::display_galley(ui, self.title, title_size, 0.35 * s, PALE);
        let title = if title.size().x > width {
            theme::display_galley(
                ui,
                self.title,
                title_size * width / title.size().x,
                0.,
                PALE,
            )
        } else {
            title
        };
        let count = theme::display_galley(
            ui,
            &self.kicker,
            if compact { 11. } else { 13. } * s,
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
        p.galley_with_override_text_color(
            start + vec2(0., s),
            count.clone(),
            Color32::from_black_alpha(180),
        );
        p.galley(start, count, GOLD_BRIGHT);
        p.galley_with_override_text_color(
            title_pos + vec2(0., 1.5 * s),
            title.clone(),
            Color32::from_black_alpha(140),
        );
        p.galley(title_pos, title, PALE);

        let note = layout
            .note
            .as_ref()
            .map_or(0., |note| note.size().y + NOTE_GAP * s);
        let padding = (r.height()
            - layout.header
            - layout.footer
            - layout.body.height()
            - layout.lead.size().y
            - layout.detail.size().y
            - note
            - 9. * s)
            * 0.5;
        let lead = r.min + vec2(layout.inset, layout.header + padding);
        p.galley(lead, layout.lead.clone(), TEXT);
        let detail = lead + vec2(0., layout.lead.size().y + 9. * s);
        p.galley(detail, layout.detail.clone(), MUTED);
        if let Some(note) = &layout.note {
            let under = vec2(0., layout.detail.size().y + NOTE_GAP * s);
            p.galley(detail + under, note.clone(), GOLD_BRIGHT);
        }
        p.hline(inner.x_range(), r.bottom() - layout.footer, line);
    }
}

pub(super) fn frame(p: &Painter, r: Rect, s: f32, sheet: Option<TextureId>) {
    let Some(texture) = sheet else {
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

/// Match the 16:9 paintings to a wide banner. The top two rows cut the corners
/// inside the brass frame. The lower rows fade to ink behind the live title.
pub(super) fn panorama(p: &Painter, texture: TextureId, r: Rect, scene: Scene, s: f32) {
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
        (0.36, 0., 255),
        (0.72, 0., 52),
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
