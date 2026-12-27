use super::frame::Canvas;
use super::*;
use crate::ui::leader_medallion::{bonus_lines, empire_bonus_lines};

/// How much of an empire's banner is dark enough for words, from the left.
pub(super) const WORDS: f32 = 0.7;

pub(super) fn choose(draft: &mut GameSetupData, empire: &EmpireDef) {
    if draft.selected_empire.as_ref() != Some(&empire.id) {
        draft.select_empire(empire.id.clone());
        if let Some(first) = empire.leaders.first() {
            draft.select_leader(first.id.clone());
        }
    }
}

impl Art {
    pub(crate) fn portrait(&self, id: &LeaderId) -> Option<TextureId> {
        self.portraits
            .iter()
            .find(|(leader, _)| leader == id)
            .map(|(_, t)| *t)
    }

    fn medallion(&self, ui: &Ui, id: &LeaderId, at: egui::Pos2, radius: f32) {
        theme::paint_medallion(ui.painter(), at, radius, self.portrait(id), false);
    }

    pub(crate) fn paint_banner(&self, ui: &Ui, r: Rect) {
        let p = ui.painter();
        p.rect_filled(r, 2., theme::palette::INK_DEEP);
        if let Some(id) = self.banner {
            let half = r.height() / r.width() * 8. / 9.;
            let uv = Rect::from_min_max(pos2(0., 0.5 - half), pos2(1., 0.5 + half));
            p.image(id, r, uv, Color32::WHITE);
            let mut shade = egui::Mesh::default();
            for (x, a) in [(0., 246), (0.44, 202), (1., 39)] {
                let color = Color32::from_rgba_unmultiplied(5, 17, 29, a);
                for y in [r.top(), r.bottom()] {
                    shade.colored_vertex(pos2(r.left() + r.width() * x, y), color);
                }
            }
            shade.indices.extend([0, 1, 2, 1, 2, 3, 2, 3, 4, 3, 4, 5]);
            p.add(shade);
        }
        p.rect_stroke(
            r,
            1.,
            Stroke::new(1., GOLD.gamma_multiply(0.58)),
            StrokeKind::Inside,
        );
    }

    pub(in crate::ui) fn summary(
        &self,
        ui: &Ui,
        c: Canvas,
        empire: &EmpireDef,
        leader: &shared::LeaderDef,
    ) -> bool {
        let s = c.scale;
        let r = c.at(0., 0., 524., 90.);
        self.paint_banner(ui, r);
        let response = button(ui, r, "Change empire and leader");
        self.medallion(ui, &leader.id, r.left_center() + vec2(46. * s, 0.), 31. * s);
        title(
            ui,
            c.at(96., 14., 295., 32.),
            &empire.name,
            23. * s,
            PALE,
            false,
        );
        ui.painter().text(
            c.at(96., 47., 291., 26.).left_center(),
            Align2::LEFT_CENTER,
            &leader.name,
            FontId::proportional(19. * s),
            TEXT,
        );
        let change = c.at(399., 25., 111., 40.);
        let hot = response.hovered() || response.has_focus();
        ui.painter().rect(
            change,
            3.,
            if hot {
                theme::palette::BUTTON_HOVER
            } else {
                theme::palette::HUD
            },
            Stroke::new(1., if hot { PALE } else { GOLD }),
            StrokeKind::Inside,
        );
        title(ui, change, "Change", 16. * s, PALE, true);
        response.clicked()
    }
}

impl Art {
    pub(in crate::ui) fn rulers(
        &self,
        ui: &Ui,
        c: Canvas,
        slim: bool,
        empires: &EmpireData,
        draft: &mut GameSetupData,
        show_colors: bool,
    ) -> f32 {
        let s = c.scale;
        let p = ui.painter();
        let list = empires.all_empires();
        let cols = if slim { 3 } else { 1 };
        let rows = list.len().div_ceil(cols);
        let nav_h = if slim {
            rows as f32 * 56.
        } else {
            (rows as f32 * 55. + 10.).max(514.)
        };
        let nav_w = if slim { 546. } else { 259. };
        let rail = c.at(0., 0., nav_w, nav_h);
        p.rect_filled(rail, 0., Color32::from_black_alpha(55));
        p.vline(rail.right(), rail.y_range(), Stroke::new(1., LINE));
        let mut pick = None;
        for (index, e) in list.into_iter().enumerate() {
            let w = nav_w / cols as f32;
            let h = if slim { 56. } else { 55. };
            let row = c.at(
                (index % cols) as f32 * w,
                if slim { 0. } else { 9. } + (index / cols) as f32 * h,
                w,
                h,
            );
            let response = button(ui, row, &e.name).on_hover_text(&e.description);
            if response.clicked() {
                pick = Some(e);
            }
            let selected = Some(&e.id) == draft.selected_empire.as_ref();
            if selected || response.hovered() {
                p.rect_filled(
                    row,
                    0.,
                    GOLD.gamma_multiply(if selected { 0.18 } else { 0.08 }),
                );
            }
            p.hline(row.x_range(), row.bottom(), Stroke::new(1., LINE));
            if selected {
                p.rect_filled(
                    Rect::from_min_size(row.min, vec2(4. * s, row.height())),
                    0.,
                    GOLD,
                );
                if !slim {
                    theme::paint_diamond(p, row.right_center() - vec2(19. * s, 0.), 5. * s, GOLD);
                }
            }
            let ink = if selected { PALE } else { TEXT };
            if slim {
                let g = theme::display_galley_wrap(
                    ui,
                    &e.name,
                    15. * s,
                    0.,
                    ink,
                    row.width() - 12. * s,
                );
                p.galley(row.center() - vec2(0., g.size().y / 2.), g, ink);
            } else {
                let label = Rect::from_min_size(row.min + vec2(19., 5.) * s, vec2(207., 24.) * s);
                title(ui, label, &e.name, 17.5 * s, ink, false);
                p.text(
                    label.left_bottom() + vec2(0., 9. * s),
                    Align2::LEFT_CENTER,
                    &e.theme,
                    FontId::proportional(15. * s),
                    MUTED,
                );
            }
        }
        let (x, y, w) = if slim {
            (13., nav_h + 14., 520.)
        } else {
            (282., 19., 685.)
        };
        let body = c.offset(x, y);
        let mut height = if slim { nav_h + 14. } else { 19. };
        if let Some(e) = draft
            .selected_empire
            .as_ref()
            .and_then(|id| empires.get_empire(id))
        {
            // The painting shows on the right: the words keep to the dark
            // left, on as many rows as that takes. The banner grows only
            // where they need more than its usual height, in a narrow window.
            let bonuses: Vec<_> = empire_bonus_lines(e)
                .iter()
                .map(|bonus| {
                    let font = FontId::proportional(17. * s);
                    let width = (w * WORDS - 38.) * s;
                    theme::wrapped_galley(ui, bonus, font, TEXT, width, usize::MAX)
                })
                .collect();
            let rows = bonuses.iter().map(|g| g.rows.len()).sum::<usize>() as f32;
            let pitch = (84. / rows.max(1.)).clamp(21., 24.);
            // A signature name can wrap. Reserve its measured height even
            // when the font is taller than the usual distance between rows.
            let height_of = |g: &std::sync::Arc<egui::Galley>| {
                (g.rows.len() as f32 * pitch).max(g.size().y / s)
            };
            let banner = (64. + bonuses.iter().map(height_of).sum::<f32>()).max(148.);
            self.paint_banner(ui, body.at(0., 0., w, banner));
            title(
                ui,
                body.at(23., 13., w - 40., 40.),
                &e.name,
                26. * s,
                PALE,
                false,
            );
            let mut top = 58.;
            for bonus in bonuses {
                let r = body.at(38., top, w - 45., height_of(&bonus));
                let first = r.left_top() + vec2(-13., pitch / 2.) * s;
                theme::paint_diamond(p, first, 4. * s, GOLD);
                p.galley(
                    pos2(r.left(), r.center().y - bonus.size().y / 2.),
                    bonus,
                    TEXT,
                );
                top += r.height() / s;
            }
            heading(
                ui,
                body.at(0., banner, w, 48.),
                "Choose your leader",
                s,
                true,
            );
            height += banner + 48.;
            for row in e.leaders.chunks(2) {
                let width = (w - 16.) / 2.;
                let mut row_h = 260_f32;
                for (index, l) in row.iter().enumerate() {
                    let x = if row.len() == 1 {
                        (w - width) / 2.
                    } else {
                        index as f32 * (width + 16.)
                    };
                    let text = bonus_lines(l).join("\n");
                    let mut job = egui::text::LayoutJob::simple(
                        text,
                        FontId::proportional(16. * s),
                        TEXT,
                        (width - 26.) * s,
                    );
                    job.halign = egui::Align::Center;
                    let bonus = p.layout_job(job);
                    let h = (168. + bonus.size().y / s).max(260.);
                    row_h = row_h.max(h);
                    let card = body.at(x, height - y, width, h);
                    let response = button(ui, card, &l.name).on_hover_text(&l.description);
                    if response.clicked() {
                        draft.select_leader(l.id.clone());
                    }
                    let selected = draft.selected_leader.as_ref() == Some(&l.id);
                    card_surface(ui, card, s, selected, response.hovered());
                    let top = card.center_top();
                    self.medallion(ui, &l.id, top + vec2(0., 55. * s), 36. * s);
                    title(
                        ui,
                        Rect::from_center_size(
                            top + vec2(0., 117. * s),
                            vec2((width - 14.) * s, 29. * s),
                        ),
                        &l.name,
                        21. * s,
                        PALE,
                        true,
                    );
                    p.text(
                        top + vec2(0., 143. * s),
                        Align2::CENTER_CENTER,
                        &l.title,
                        FontId::proportional(16. * s),
                        GOLD,
                    );
                    p.galley(top + vec2(0., 160. * s), bonus, TEXT);
                }
                height += row_h + 15.;
            }
        }
        if slim && show_colors {
            let cell = c.at(23., height, 500., 46.);
            p.text(
                cell.left_center(),
                Align2::LEFT_CENTER,
                "Your colour",
                FontId::proportional(17. * s),
                MUTED,
            );
            colors(ui, c.at(177., height, 334., 46.), &mut draft.color);
            height += 60.;
        }
        if let Some(e) = pick {
            choose(draft, e);
        }
        if slim {
            height
        } else {
            height.max(nav_h)
        }
    }
}

pub(crate) fn card_surface(ui: &Ui, r: Rect, s: f32, selected: bool, hot: bool) {
    let p = ui.painter();
    let fill = if selected {
        Color32::from_rgb(47, 52, 51)
    } else if hot {
        theme::palette::BUTTON_HOVER
    } else {
        theme::palette::BUTTON
    };
    let line = if selected || hot {
        GOLD
    } else {
        GOLD.gamma_multiply(0.34)
    };
    p.rect(r, 3., fill, Stroke::new(1., line), StrokeKind::Inside);
    if selected {
        p.rect_stroke(
            r.shrink(3. * s),
            1.,
            Stroke::new(1., LINE),
            StrokeKind::Inside,
        );
        theme::paint_diamond(p, r.right_top() + vec2(-18., 18.) * s, 6. * s, GOLD);
    }
}
