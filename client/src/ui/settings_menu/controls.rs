//! Measure the label and hint before placing each control, allowing
//! room for wrapped text and the same hit area at narrower widths.

use super::*;
use egui::{Align2, FontId, Pos2, Response, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType};

pub(super) struct Rows<'a> {
    pub(super) ui: &'a mut Ui,
    art: Art,
    pub(super) scale: f32,
    pub(super) compact: bool,
    short: bool,
    page: Page,
    divider: bool,
}

impl<'a> Rows<'a> {
    pub fn new(ui: &'a mut Ui, art: Art, scale: f32, compact: bool, page: Page) -> Self {
        Self {
            short: ui.clip_rect().height() < 470. * scale,
            ui,
            art,
            scale,
            compact,
            page,
            divider: false,
        }
    }

    pub(super) fn space(&mut self, height: f32) -> Rect {
        let gap = if self.compact { 18. } else { 32. };
        let (_, rect) = self
            .ui
            .allocate_space(vec2(self.ui.available_width(), height));
        rect.shrink2(vec2(gap * self.scale, 0.))
    }

    pub fn section(&mut self, label: &str) {
        let s = self.scale;
        let gap = if self.short {
            6.
        } else if self.divider {
            13.
        } else {
            16.
        };
        self.ui.add_space(gap * s);
        self.divider = false;
        let r = self.space(26. * s);
        self.heading(r, label);
    }

    fn heading(&self, r: Rect, label: &str) {
        let s = self.scale;
        let p = self.ui.painter();
        let g = theme::display_galley(self.ui, label, 17. * s, 1.75 * s, GOLD);
        let x = r.left() + g.size().x + 12. * s;
        p.galley(r.left_center() - vec2(0., g.size().y * 0.5), g, GOLD);
        p.hline(
            x..=r.right(),
            r.center().y,
            Stroke::new(1., GOLD.gamma_multiply(0.3)),
        );
    }

    /// Report a click, but always paint the actual state. The browser may
    /// decline a request or take a few frames to finish it.
    pub fn browser_display(&mut self, active: bool, enabled: bool) -> bool {
        let label = "Fullscreen";
        let r = if self.short {
            // Share the heading so the fog choices stay above the footer.
            let s = self.scale;
            let mut row = self.space(44. * s);
            let r = Rect::from_center_size(
                row.right_center() - vec2(54.5 * s, 0.),
                vec2(109., 36.) * s,
            );
            let p = self.ui.painter();
            let hint = p.text(
                r.left_center(),
                Align2::RIGHT_CENTER,
                if enabled { "F11" } else { "Unavailable" },
                FontId::proportional(14. * s),
                CAPTION,
            );
            let name = p.text(
                hint.left_center() - vec2(10. * s, 0.),
                Align2::RIGHT_CENTER,
                label,
                FontId::proportional(18. * s),
                TEXT,
            );
            row.max.x = name.left() - 12. * s;
            self.heading(row, "DISPLAY");
            r
        } else {
            self.section("DISPLAY");
            let hint = if enabled {
                "Press F11 to toggle."
            } else {
                "Unavailable in this browser."
            };
            self.row(label, hint, 109., 36.)
        };
        let response = if enabled {
            self.button(r, label, 0)
        } else {
            self.ui
                .interact(r, self.ui.id().with((label, 0usize)), Sense::hover())
        };
        self.paint_toggle(r, label, active, &response, enabled);
        enabled && response.clicked()
    }

    /// Return the control's rectangle in the right column or under the caption.
    fn row(&mut self, label: &str, hint: &str, width: f32, height: f32) -> Rect {
        self.row_in(CAPTION, label, hint, width, height)
    }

    /// The same, with the hint in `ink`.
    pub(super) fn row_in(
        &mut self,
        ink: Color32,
        label: &str,
        hint: &str,
        width: f32,
        height: f32,
    ) -> Rect {
        let s = self.scale;
        let padding = if self.compact { 18. } else { 32. };
        let available = self.ui.available_width() - 2. * padding * s;
        let stacked = width * s > available - 185. * s;
        let line = if stacked {
            available
        } else {
            available - (width + 12.) * s
        };
        let p = self.ui.painter();
        let name = p.layout(label.into(), FontId::proportional(18. * s), TEXT, line);
        let note = (!hint.is_empty())
            .then(|| p.layout(hint.into(), FontId::proportional(14. * s), ink, line));
        let copy = name.size().y + note.as_ref().map_or(0., |n| n.size().y + 3. * s);
        let min_height = match self.page {
            Page::Audio | Page::Gameplay if self.short => 61.,
            Page::Privacy => 94.,
            Page::Keys => 44.,
            Page::Audio | Page::Gameplay => 80.,
            _ if self.short => 44.,
            Page::Interface => 48.,
            _ => 51.,
        } * s;
        let content = if stacked {
            copy + (height + 7.) * s
        } else {
            copy.max(height * s)
        };
        let padding = if self.short { 6. } else { 10. };
        let r = self.space(min_height.max(content + padding * s));
        let p = self.ui.painter();
        if self.divider {
            p.hline(r.x_range(), r.top(), Stroke::new(1., LINE));
        }
        self.divider = true;
        let y = r.center().y - if stacked { content } else { copy } * 0.5;
        if let Some(note) = note {
            p.galley(pos2(r.left(), y + name.size().y + 3. * s), note, ink);
        }
        p.galley(pos2(r.left(), y), name, TEXT);
        if stacked {
            Rect::from_min_size(
                pos2(r.left(), y + copy + 7. * s),
                vec2(r.width(), height * s),
            )
        } else {
            Rect::from_center_size(
                r.right_center() - vec2(width * s / 2., 0.),
                vec2(width, height) * s,
            )
        }
    }

    pub(super) fn button(&self, r: Rect, label: &str, index: usize) -> Response {
        let response = self
            .ui
            .interact(r, self.ui.id().with((label, index)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.has_focus() && self.ui.input(|input| input.key_pressed(egui::Key::Tab)) {
            response.scroll_to_me(None);
        }
        response
    }

    /// Share the first World row so the fog choices still fit. Keep two
    /// full-size switches, stacking the rows if the labels would crowd them.
    pub fn paired_toggles(&mut self, left: (&str, &mut bool), right: (&str, &mut bool)) {
        let s = self.scale;
        let padding = if self.compact { 18. } else { 32. };
        // Keep the existing switch on the right or in the first row.
        if self.ui.available_width() < (560. + 2. * padding) * s {
            self.toggle(right.0, "", right.1);
            self.toggle(left.0, "", left.1);
            return;
        }
        let row = self.space(if self.short { 44. } else { 51. } * s);
        self.divider = true;
        let width = (row.width() - 24. * s) * 0.5;
        for (x, (label, value)) in [(row.left(), left), (row.right() - width, right)] {
            let name = self.ui.painter().layout(
                label.into(),
                FontId::proportional(18. * s),
                TEXT,
                width - 115. * s,
            );
            let at = pos2(x, row.center().y - name.size().y * 0.5);
            self.ui.painter().galley(at, name, TEXT);
            let center = pos2(x + width - 54.5 * s, row.center().y);
            self.toggle_at(
                Rect::from_center_size(center, vec2(109., 36.) * s),
                label,
                value,
            );
        }
    }

    pub fn toggle(&mut self, label: &str, hint: &str, value: &mut bool) {
        let r = self.row(label, hint, 109., 36.);
        self.toggle_at(r, label, value);
    }

    fn toggle_at(&self, r: Rect, label: &str, value: &mut bool) {
        let response = self.button(r, label, 0);
        if response.clicked() {
            *value = !*value;
        }
        self.paint_toggle(r, label, *value, &response, true);
    }

    fn paint_toggle(&self, r: Rect, label: &str, value: bool, response: &Response, enabled: bool) {
        let s = self.scale;
        response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, value, label));
        let mut p = self.ui.painter().clone();
        if !enabled {
            p.multiply_opacity(0.45);
        }
        let track =
            Rect::from_center_size(r.right_center() - vec2(27. * s, 0.), vec2(54., 26.) * s);
        let hot = enabled && (response.hovered() || response.has_focus());
        let word = if value { "On" } else { "Off" };
        let fg = theme::crown_switch(&p, track, value, hot);
        p.text(
            track.left_center() - vec2(13. * s, 0.),
            Align2::RIGHT_CENTER,
            word,
            FontId::proportional(16. * s),
            fg,
        );
    }

    pub fn choices<T: PartialEq + Copy>(
        &mut self,
        label: &str,
        hint: &str,
        value: &mut T,
        options: &[(&str, T)],
    ) {
        self.segments(label, hint, value, options, false);
    }

    pub fn marker(&mut self, value: &mut MarkerStyle) {
        let hint = match value {
            MarkerStyle::Compass => "Four points close in on the destination.",
            MarkerStyle::Ripple => "A gold ring expands from the destination.",
        };
        self.segments(
            "Move marker",
            hint,
            value,
            &[
                ("Compass", MarkerStyle::Compass),
                ("Ripple", MarkerStyle::Ripple),
            ],
            true,
        );
    }

    fn segments<T: PartialEq + Copy>(
        &mut self,
        label: &str,
        hint: &str,
        value: &mut T,
        options: &[(&str, T)],
        icons: bool,
    ) {
        let s = self.scale;
        let r = self.row(label, hint, 362., 36.);
        let p = self.ui.painter();
        p.rect(
            r,
            3.,
            theme::palette::BUTTON,
            Stroke::new(1., GOLD.gamma_multiply(0.38)),
            StrokeKind::Inside,
        );
        // Allocate the remaining space equally after measuring each label.
        let font = FontId::proportional(16. * s);
        let labels: Vec<_> = options
            .iter()
            .map(|(name, _)| p.layout_no_wrap((*name).into(), font.clone(), TEXT))
            .collect();
        let extra = (r.width() - labels.iter().map(|text| text.size().x).sum::<f32>())
            / options.len() as f32;
        let mut left = r.left();
        for (i, (text, &(name, candidate))) in labels.into_iter().zip(options).enumerate() {
            let w = text.size().x + extra;
            let cell = Rect::from_min_size(pos2(left, r.top()), vec2(w, r.height()));
            left += w;
            let response = self.button(cell, label, i);
            if response.clicked() {
                *value = candidate;
            }
            let on = *value == candidate;
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::RadioButton, true, on, format!("{label} {name}"))
            });
            let hot = response.hovered() || response.has_focus();
            if on || hot {
                let fill = if on {
                    Color32::from_rgb(77, 63, 43)
                } else {
                    Color32::from_rgb(42, 53, 60)
                };
                let border = if response.has_focus() {
                    PALE
                } else if on {
                    GOLD
                } else {
                    LINE
                };
                p.rect(cell, 2., fill, Stroke::new(1., border), StrokeKind::Inside);
            } else if i > 0 && *value != options[i - 1].1 {
                p.vline(
                    cell.left(),
                    cell.y_range(),
                    Stroke::new(1., GOLD.gamma_multiply(0.25)),
                );
            }
            let mut at = cell.center() - text.size() * 0.5;
            if icons && self.art.sheet.is_some() {
                at.x += 16. * s;
                self.art.icon(
                    p,
                    6 + i,
                    Rect::from_center_size(
                        pos2(at.x - 21. * s, cell.center().y),
                        egui::Vec2::splat(24. * s),
                    ),
                    GOLD,
                );
            }
            p.galley_with_override_text_color(
                at,
                text,
                if on || hot {
                    PALE
                } else {
                    Color32::from_rgb(204, 211, 215)
                },
            );
        }
    }

    pub fn fog(&mut self, style: &mut FogStyle) {
        let s = self.scale;
        let row = self.space(126. * s);
        let p = self.ui.painter();
        p.hline(row.x_range(), row.top(), Stroke::new(1., LINE));
        p.text(
            row.left_top() + vec2(0., 7. * s),
            Align2::LEFT_TOP,
            "Fog of war",
            FontId::proportional(18. * s),
            TEXT,
        );
        let gap = 12. * s;
        let w = (row.width() - 2. * gap) / 3.;
        for (i, (label, candidate)) in [
            ("Clouds", FogStyle::Clouds),
            ("Atlas", FogStyle::Atlas),
            ("Shroud", FogStyle::Shroud),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(
                row.left_top() + vec2((w + gap) * i as f32, 36. * s),
                vec2(w, 87. * s),
            );
            let response = self.button(r, "Fog of war", i);
            if response.clicked() {
                *style = candidate;
            }
            let on = *style == candidate;
            response.widget_info(|| {
                WidgetInfo::selected(
                    WidgetType::RadioButton,
                    true,
                    on,
                    format!("Fog of war {label}"),
                )
            });
            let src = Rect::from_min_size(pos2(4. + 224. * i as f32, 4.), vec2(216., 88.));
            self.art.sprite(p, r, src, Color32::WHITE);
            let bright = on || response.hovered() || response.has_focus();
            p.rect_stroke(
                r,
                3.,
                Stroke::new(
                    if on { 2. } else { 1. },
                    if bright {
                        PALE
                    } else {
                        GOLD.gamma_multiply(0.5)
                    },
                ),
                StrokeKind::Inside,
            );
            let color = if on { PALE } else { TEXT };
            let text = theme::display_galley(self.ui, label, 16. * s, 0.7 * s, color);
            p.galley(
                r.center_bottom() - vec2(text.size().x * 0.5, text.size().y + 6. * s),
                text,
                color,
            );
            if on {
                let c = r.right_top() + vec2(-20., 20.) * s;
                p.circle(c, 12. * s, theme::palette::INK, Stroke::new(1., GOLD));
                p.add(egui::Shape::line(
                    vec![
                        c + vec2(-5., 0.) * s,
                        c + vec2(-1., 4.) * s,
                        c + vec2(6., -4.) * s,
                    ],
                    Stroke::new(2. * s, PALE),
                ));
            }
        }
    }

    pub fn speed(&mut self, value: &mut f32) {
        let rect = self.row("Scroll speed", "Camera pan speed.", 362., 36.);
        self.slider(rect, "Scroll speed", value, Settings::PAN_SPEED_RANGE, 5);
    }

    pub fn volume(
        &mut self,
        label: &str,
        hint: &str,
        value: &mut f32,
        channel: Sample,
        enabled: bool,
        preview: &mut AudioPreview,
    ) {
        let s = self.scale;
        let mut r = self.row(label, hint, 362., 36.);
        let play = Rect::from_center_size(
            r.right_center() - vec2(17. * s, 0.),
            egui::Vec2::splat(34. * s),
        );
        r.max.x -= 47. * s;
        self.slider(r, label, value, Settings::VOLUME_RANGE, 1);
        let enabled = enabled && *value > 0.;
        let response = if enabled {
            let response = self.button(play, label, 1);
            if response.clicked() {
                preview.toggle(channel);
            }
            response
        } else {
            self.ui
                .interact(play, self.ui.id().with((label, 1usize)), Sense::hover())
        };
        let active = preview.active() == Some(channel);
        let help = format!(
            "{} {} sample",
            if active { "Stop" } else { "Play" },
            label.to_lowercase()
        );
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, &help));
        let p = self.ui.painter();
        let center = play.center();
        let bright = active || enabled && (response.hovered() || response.has_focus());
        let accent = if enabled {
            PALE
        } else {
            PALE.gamma_multiply(0.32)
        };
        let ink = if bright { theme::palette::INK } else { accent };
        p.circle(
            center,
            16. * s,
            if bright { GOLD } else { Color32::TRANSPARENT },
            Stroke::new(1., accent.gamma_multiply(0.65)),
        );
        if active {
            p.rect_filled(
                Rect::from_center_size(center, egui::Vec2::splat(13. * s)),
                1.,
                ink,
            );
        } else {
            p.add(egui::Shape::convex_polygon(
                vec![
                    center + vec2(-4., -7.) * s,
                    center + vec2(8., 0.) * s,
                    center + vec2(-4., 7.) * s,
                ],
                ink,
                Stroke::NONE,
            ));
        }
        response.on_hover_text(if enabled {
            &help
        } else {
            "Raise the volume and unmute to listen"
        });
    }

    fn slider(
        &mut self,
        rect: Rect,
        label: &str,
        value: &mut f32,
        range: std::ops::RangeInclusive<f32>,
        step: i32,
    ) {
        let s = self.scale;
        let mut track = rect;
        track.max.x -= 63. * s;
        let mut ui = self
            .ui
            .new_child(egui::UiBuilder::new().id_salt(label).max_rect(track));
        // Keep egui's keyboard and dragging behavior, drawing the Crown knob
        // and readout over the same travel. Never round stored levels on open.
        ui.set_opacity(0.);
        ui.spacing_mut().slider_width = track.width();
        ui.spacing_mut().interact_size.y = track.height();
        let percent = |v: f32| (v * 100. / step as f32).round() as i32 * step;
        let mut next = percent(*value);
        let response = ui.add(
            egui::Slider::new(&mut next, percent(*range.start())..=percent(*range.end()))
                .show_value(false)
                .smart_aim(false)
                .step_by(step as f64),
        );
        if response.changed() {
            *value = next as f32 / 100.;
        }
        response.widget_info(|| WidgetInfo::slider(true, *value as f64, label));
        let p = self.ui.painter();
        let travel = track.shrink2(vec2(track.height() / 2.5, 0.));
        let x = egui::remap_clamp(*value, range, travel.left()..=travel.right());
        let center = Pos2::new(x, track.center().y);
        let width = 5. * s;
        p.hline(
            travel.x_range(),
            center.y,
            Stroke::new(width, Color32::from_rgb(53, 71, 85)),
        );
        p.hline(travel.left()..=x, center.y, Stroke::new(width, GOLD));
        theme::paint_diamond(p, center, 13. * s, theme::palette::INK_DEEP);
        theme::paint_diamond(
            p,
            center,
            10. * s,
            if response.hovered() || response.has_focus() {
                Color32::WHITE
            } else {
                PALE
            },
        );
        p.text(
            rect.right_center(),
            Align2::RIGHT_CENTER,
            format!("{:.0}%", *value * 100.),
            FontId::proportional(17. * s),
            PALE,
        );
    }
}
