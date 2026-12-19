use super::*;
use egui::{Align2, FontId, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType};

struct Layout {
    panel: Rect,
    sidebar: Rect,
    body: Rect,
    scale: f32,
    compact: bool,
}

impl Layout {
    fn new(screen: Rect) -> Self {
        let w = (screen.width() - 20.).max(1.);
        let h = (screen.height() - 28.).max(1.);
        // Keep the type legible on short windows. Switch to a slim icon rail
        // on narrow ones, stacking the wider controls under their labels.
        let compact = w < 790.;
        let width = if compact { w.clamp(530., 730.) } else { 958. };
        let height = if compact { 730. } else { 663. };
        let s = (w / width).min((h / height).clamp(0.84, 1.)).min(h / 300.);
        let panel = Rect::from_center_size(screen.center(), vec2(width * s, h.min(height * s)));
        let mut sidebar = panel.shrink(2. * s);
        sidebar.min.y += 96. * s;
        sidebar.max.y -= 76. * s;
        let mut body = sidebar;
        sidebar.max.x = sidebar.left() + if compact { 68. } else { 220. } * s;
        body.min.x = sidebar.right();
        Self {
            panel,
            sidebar,
            body,
            scale: s,
            compact,
        }
    }

    fn paint(&self, ui: &Ui, art: Art) {
        let s = self.scale;
        let p = ui.painter();
        let r = self.panel;
        if let Some(texture) = art.frame {
            // Stretch only the plain bands of pause.png. Keep both corners,
            // the central crest, and the diamonds at their original aspect.
            let xs = [
                r.left() - 28. * s,
                r.left() + 32. * s,
                r.center().x - 112. * s,
                r.center().x + 112. * s,
                r.right() - 32. * s,
                r.right() + 28. * s,
            ];
            let ys = [
                r.top() - 21. * s,
                r.top() + 71. * s,
                r.bottom() - 48. * s,
                r.bottom() + 40. * s,
            ];
            let u = [0., 60., 95., 347., 382., 442.];
            let v = [0., 104., 256., 344.];
            for j in 0..3 {
                for i in 0..5 {
                    let dst = Rect::from_min_max(pos2(xs[i], ys[j]), pos2(xs[i + 1], ys[j + 1]));
                    let src = Rect::from_min_max(pos2(u[i], v[j]), pos2(u[i + 1], v[j + 1]));
                    theme::crown_sprite(p, texture, dst, src, Color32::WHITE);
                }
            }
        } else {
            p.rect(
                r,
                4.,
                theme::palette::INK,
                Stroke::new(1., GOLD),
                StrokeKind::Inside,
            );
        }
        let title = theme::display_galley(ui, "Settings", 34. * s, 1.6 * s, PALE);
        let y = if art.frame.is_some() { 73. } else { 49. };
        let at = r.center_top() + vec2(0., y * s) - title.size() * 0.5;
        p.galley_with_override_text_color(
            at + vec2(0., 1.5 * s),
            title.clone(),
            Color32::from_black_alpha(140),
        );
        p.galley(at, title, PALE);
        p.rect_filled(
            self.sidebar,
            0.,
            Color32::from_rgba_unmultiplied(4, 14, 25, 117),
        );
        let rule = Stroke::new(1., GOLD.gamma_multiply(0.35));
        p.vline(self.sidebar.right(), self.sidebar.y_range(), rule);
        for y in [self.sidebar.top(), self.sidebar.bottom()] {
            p.hline(r.shrink(2. * s).x_range(), y, rule);
        }
    }

    fn navigation(&self, ui: &Ui, art: Art, page: &mut Page) {
        let s = self.scale;
        let rail = self.sidebar;
        // Only the rail owns Up and Down. Leave the keys alone when a
        // control has focus or the player is dragging a slider.
        let focused = ui.memory(|m| m.focused());
        let rail_focus = Page::ALL
            .iter()
            .position(|item| Some(ui.id().with(item)) == focused);
        if rail_focus.is_some() || focused.is_none() {
            let direction = ui.input_mut(|input| {
                let next = input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown);
                let prev = input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp);
                next as isize - prev as isize
            });
            if direction != 0 {
                let start = rail_focus
                    .unwrap_or_else(|| Page::ALL.iter().position(|item| item == page).unwrap());
                let next = (start as isize + direction).rem_euclid(Page::ALL.len() as isize);
                *page = Page::ALL[next as usize];
                ui.memory_mut(|m| {
                    // Cancel egui's pending directional move, or focus will
                    // advance a second time at the end of this pass.
                    m.move_focus(egui::FocusDirection::None);
                    m.request_focus(ui.id().with(*page));
                });
            }
        }
        let count = Page::ALL.len() as f32;
        let h = (rail.height() / count).min(if self.compact { 76. } else { 59. } * s);
        let top = rail.top() + ((rail.height() - count * h) / 2.).min(25. * s);
        let p = ui.painter();
        if !self.compact && rail.bottom() - top - count * h > 142. * s {
            let mut rose = p.with_clip_rect(rail);
            rose.multiply_opacity(0.14);
            theme::paint_compass_rose(&rose, rail.center_bottom() - vec2(0., 38. * s), 91. * s, 0.);
        }
        for (i, item) in Page::ALL.into_iter().enumerate() {
            let r =
                Rect::from_min_size(pos2(rail.left(), top + i as f32 * h), vec2(rail.width(), h));
            let response = ui
                .interact(r, ui.id().with(item), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.clicked() {
                *page = item;
            }
            let selected = *page == item;
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, item.label())
            });
            let hot = response.hovered() || response.has_focus();
            if selected || hot {
                p.rect_filled(
                    r,
                    0.,
                    GOLD.gamma_multiply(if selected { 0.17 } else { 0.08 }),
                );
            }
            if selected {
                p.rect_filled(Rect::from_min_size(r.min, vec2(4. * s, h)), 0., GOLD);
                if !self.compact {
                    theme::paint_diamond(p, r.right_center() - vec2(23. * s, 0.), 5. * s, GOLD);
                }
            }
            if response.has_focus() {
                p.rect_stroke(r, 1., Stroke::new(1., GOLD), StrokeKind::Inside);
            }
            let ink = if selected || hot { PALE } else { TEXT };
            let at = if self.compact {
                r.center()
            } else {
                r.left_center() + vec2(38. * s, 0.)
            };
            art.icon(
                p,
                i,
                Rect::from_center_size(
                    at,
                    egui::Vec2::splat(if self.compact { 30. } else { 24. } * s),
                ),
                if selected {
                    GOLD
                } else {
                    Color32::from_rgb(193, 161, 107)
                },
            );
            if self.compact {
                if art.sheet.is_none() {
                    p.text(
                        at,
                        Align2::CENTER_CENTER,
                        &item.label()[..3],
                        FontId::proportional(16. * s),
                        ink,
                    );
                }
                response.on_hover_text(item.label());
            } else {
                let g = theme::display_galley(ui, item.label(), 19. * s, 0.35 * s, ink);
                p.galley(r.left_center() + vec2(65. * s, -g.size().y * 0.5), g, ink);
            }
        }
    }

    fn footer(
        &self,
        ui: &Ui,
        art: Art,
        settings: &mut Settings,
        preview: &mut AudioPreview,
    ) -> bool {
        let p = ui.painter();
        let s = self.scale;
        let y = self.panel.bottom() - 39. * s;
        let (w, inset) = if self.compact {
            (132., 14.)
        } else {
            (175., 30.)
        };
        let size = vec2(w, 45.) * s;
        let offset = (w * 0.5 + inset) * s;

        let enabled = settings.defaults() != *settings;
        for primary in [false, true] {
            let x = if primary {
                self.panel.right() - offset
            } else {
                self.panel.left() + offset
            };
            let r = Rect::from_center_size(pos2(x, y), size);
            let label = if primary { "Done" } else { "Defaults" };
            let active = primary || enabled;
            let response = ui.interact(
                r,
                ui.id().with(label),
                if active {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, active, label));
            let hot = active && (response.hovered() || response.has_focus());
            let ink = if primary {
                if let Some(texture) = art.frame {
                    theme::crown_sprite(
                        p,
                        texture,
                        r,
                        Rect::from_min_size(pos2(8., 352.), vec2(326., 52.)),
                        Color32::WHITE,
                    );
                } else {
                    p.rect_filled(r, 3., GOLD);
                }
                if hot {
                    p.rect_filled(r, 3., Color32::from_white_alpha(30));
                }
                Color32::from_rgb(40, 29, 18)
            } else {
                let accent = if enabled {
                    PALE
                } else {
                    PALE.gamma_multiply(0.5)
                };
                p.rect(
                    r,
                    3.,
                    if hot {
                        GOLD.gamma_multiply(0.15)
                    } else {
                        theme::palette::BUTTON
                    },
                    Stroke::new(1., accent.gamma_multiply(0.6)),
                    StrokeKind::Inside,
                );
                if !self.compact {
                    art.icon(
                        p,
                        5,
                        Rect::from_center_size(
                            r.left_center() + vec2(38. * s, 0.),
                            egui::Vec2::splat(19. * s),
                        ),
                        accent,
                    );
                }
                accent
            };
            let g = theme::display_galley(
                ui,
                label,
                if primary { 20. } else { 18. } * s,
                0.55 * s,
                ink,
            );
            let pad = if primary || self.compact { 0. } else { 13. * s };
            p.galley(r.center() + vec2(pad, 0.) - g.size() * 0.5, g, ink);
            if response.has_focus() {
                p.rect_stroke(r.shrink(3.), 1., Stroke::new(1., ink), StrokeKind::Inside);
            }
            if active && response.clicked() {
                if primary {
                    return true;
                }
                *settings = settings.defaults();
                preview.stop();
                ui.ctx().request_repaint();
            }
            if active {
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                if !primary {
                    response.on_hover_text(
                        "Restore all sections. Keep usage reports and match history as set.",
                    );
                }
            }
        }
        let hint = if self.compact {
            "Changes save\nautomatically"
        } else {
            "Changes save automatically"
        };
        p.text(
            pos2(self.panel.center().x, y),
            Align2::CENTER_CENTER,
            hint,
            FontId::proportional(15. * s),
            CAPTION,
        );
        false
    }
}

impl Panel {
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        art: Art,
        settings: &mut Settings,
        preview: &mut AudioPreview,
        paused: bool,
        desktop: bool,
    ) -> bool {
        let screen = ctx.content_rect();
        let layout = Layout::new(screen);
        let id = egui::Id::new("crown_settings");
        egui::Modal::new(id)
            .area(
                egui::Modal::default_area(id)
                    .anchor(Align2::LEFT_TOP, egui::Vec2::ZERO)
                    .constrain(false)
                    .fade_in(false),
            )
            .frame(egui::Frame::NONE)
            .backdrop_color(Color32::from_rgba_unmultiplied(
                4,
                12,
                22,
                if paused { 155 } else { 90 },
            ))
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                layout.paint(ui, art);
                layout.navigation(ui, art, &mut self.page);
                if self.page != Page::Audio {
                    preview.stop();
                }
                let mut body = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt(("body", self.page))
                        .max_rect(layout.body),
                );
                body.set_clip_rect(layout.body);
                body.spacing_mut().item_spacing = egui::Vec2::ZERO;
                body.spacing_mut().scroll.dormant_handle_opacity = 0.72;
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(&mut body, |ui| {
                        let mut rows = Rows::new(ui, art, layout.scale, layout.compact, self.page);
                        self.page.controls(&mut rows, settings, preview, desktop);
                    });
                layout.footer(ui, art, settings, preview)
            })
            .inner
    }
}
