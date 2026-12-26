use super::frame::Canvas;
use super::*;
use crate::{render::match_colors, ui::minimap::paint_preview};

/// All maps share the seed, player count, colour order and resolved opening.
fn chart(
    ui: &Ui,
    previews: &mut match_settings::Previews,
    draft: &GameSetupData,
    kind: MapKind,
    r: Rect,
) {
    let (texture, starts) = match_settings::preview_texture(ui.ctx(), previews, draft, kind);
    paint_preview(
        ui.painter(),
        r,
        texture.id(),
        starts,
        &match_colors(draft.color),
    );
}

impl Setup {
    pub(super) fn maps(&mut self, ui: &Ui, c: Canvas, slim: bool) -> f32 {
        let s = c.scale;
        let (cols, width, h) = if slim {
            (2, 250., 245.)
        } else {
            (3, 305., 231.)
        };
        // Generating all six full game maps in a single frame can stall the
        // browser. Warm at most one missing layout each frame.
        let mut generated = false;
        for (i, kind) in MapKind::CHOICES.into_iter().enumerate() {
            let tile = c.offset(
                19. + (i % cols) as f32 * (width + 14.),
                17. + (i / cols) as f32 * (h + 15.),
            );
            let r = tile.at(0., 0., width, h);
            if !ui.is_rect_visible(r) {
                continue;
            }
            let response = button(ui, r, kind.label());
            if response.clicked() {
                self.draft.map = kind;
            }
            rulers::card_surface(ui, r, s, self.draft.map == kind, response.hovered());
            let cached = self.previews.keys().any(|(_, k, _, _)| *k == kind);
            if cached || !generated {
                generated |= !cached;
                chart(
                    ui,
                    &mut self.previews,
                    &self.draft,
                    kind,
                    tile.at(width / 2. - 72., 6., 144., 144.),
                );
            } else {
                ui.ctx().request_repaint();
            }
            title(
                ui,
                tile.at(8., 149., width - 16., 30.),
                kind.label(),
                21. * s,
                PALE,
                true,
            );
            notice(
                ui,
                tile.at(14., 177., width - 28., h - 186.),
                kind.describe(),
                15. * s,
            );
        }
        20. + MapKind::CHOICES.len().div_ceil(cols) as f32 * (h + 15.)
    }

    fn rivals(
        &mut self,
        ui: &Ui,
        rules: Canvas,
        empires: &EmpireData,
        art: &Art,
    ) -> Option<Action> {
        let mut action = None;
        let s = rules.scale;
        let draft = &mut self.draft;
        let p = ui.painter();
        if let Some((empire, leader)) = draft
            .selected_leader
            .as_ref()
            .and_then(|id| empires.get_leader(id))
        {
            if art.summary(ui, rules, empire, leader) {
                action = Some(Action::Change);
            }
        }
        let label = |y: f32, text: &str| {
            p.text(
                rules.at(0., y, 188., 40.).left_center(),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(18. * s),
                TEXT,
            );
        };
        label(98., "Your colour");
        colors(ui, rules.at(205., 98., 319., 40.), &mut draft.color);
        heading(ui, rules.at(0., 147., 524., 27.), "Rivals", s, false);
        label(183., "Opponents");
        let counts: Vec<_> = (0..=MAX_AI_OPPONENTS)
            .map(|n| (n, n.to_string(), match_settings::opponents_caption(n)))
            .collect();
        segments(
            ui,
            rules.at(210., 184., 314., 37.),
            &counts,
            &mut draft.ai_opponents,
            true,
        );
        label(233., "Difficulty");
        let levels = AiDifficulty::ALL.map(|d| (d, d.label(), d.describe()));
        segments(
            ui,
            rules.at(210., 234., 314., 37.),
            &levels,
            &mut draft.difficulty,
            draft.ai_opponents > 0,
        );
        heading(ui, rules.at(0., 284., 524., 26.), "Victory", s, false);
        let victories = VictoryCondition::ALL.map(rules::victory_option);
        segments(
            ui,
            rules.at(0., 317., 524., 37.),
            &victories,
            &mut draft.victory,
            true,
        );
        rules::allow_victory(&mut draft.rules, draft.victory);
        p.text(
            rules.at(0., 360., 524., 24.).left_center(),
            Align2::LEFT_CENTER,
            if draft.victory == VictoryCondition::Classic && draft.ai_opponents == 0 {
                "Solo practice · Add an opponent to play for a Classic victory."
            } else {
                draft.victory.describe()
            },
            FontId::proportional(16. * s),
            MUTED,
        );
        for (i, (name, value, hint)) in [
            (
                "Building requirements",
                &mut draft.requirements,
                "Some buildings and wonders require other buildings or an army.",
            ),
            (
                "Goals",
                &mut draft.goals,
                "Reaching goals such as founding three cities pays rewards.",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let r = rules::toggle_rect(rules, 389., i);
            p.hline(r.x_range(), r.top(), Stroke::new(1., LINE));
            toggle(ui, r, name, value, s).on_hover_text(hint);
        }

        rules::open(
            ui,
            rules.offset(0., 437.),
            draft.rules,
            &mut self.show_rules,
        );
        action
    }

    pub(super) fn overview(
        &mut self,
        ui: &Ui,
        c: Canvas,
        slim: bool,
        empires: &EmpireData,
        art: &Art,
    ) -> Option<Action> {
        let s = c.scale;
        let p = ui.painter();
        let rules = if slim {
            c.offset(11., 534.)
        } else {
            c.offset(437., 20.)
        };
        let mut action = if self.show_rules {
            rules::panel(
                ui,
                rules,
                &mut self.draft.rules,
                self.draft.victory,
                true,
                &mut self.show_rules,
            );
            None
        } else {
            self.rivals(ui, rules, empires, art)
        };
        let draft = &mut self.draft;

        let left = c.offset(if slim { 68.5 } else { 0. }, 0.);
        let column = c.at(0., 0., if slim { 546. } else { 409. }, 514.);
        p.rect_filled(column, 0., Color32::from_black_alpha(57));
        p.vline(column.right(), column.y_range(), Stroke::new(1., LINE));
        let mut direction = 0;
        for (x, by, name) in [(19., -1, "Previous map"), (344., 1, "Next map")] {
            let r = left.at(x, 13., 46., 44.);
            let response = button(ui, r, name).on_hover_text(name);
            if response.clicked() {
                direction = by;
            }
            let point = r.center() + vec2(by as f32 * 4. * s, 0.);
            for dy in [-9., 9.] {
                p.line_segment(
                    [point, point + vec2(-8. * by as f32, dy) * s],
                    Stroke::new(2. * s, if response.hovered() { PALE } else { GOLD }),
                );
            }
        }
        if ui.memory(|m| m.focused().is_none()) {
            direction += ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) as i32
                    - i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) as i32
            });
        }
        if direction != 0 {
            let list = MapKind::CHOICES;
            let idx = list
                .iter()
                .position(|k| *k == draft.map)
                .unwrap_or_default();
            draft.map = list[(idx as i32 + direction).rem_euclid(list.len() as i32) as usize];
        }
        let map = button(ui, left.at(69., 10., 271., 325.), "Compare maps")
            .on_hover_text("Compare all six maps");
        if map.clicked() {
            action = Some(Action::Maps);
        }
        let color = if map.hovered() { PALE } else { GOLD };
        title(
            ui,
            left.at(76., 14., 231., 41.),
            draft.map.label(),
            25. * s,
            PALE,
            true,
        );
        for (x, y) in [(0., 0.), (9., 0.), (0., 9.), (9., 9.)] {
            p.rect_stroke(
                left.at(303. + x, 27. + y, 6., 6.),
                0.,
                Stroke::new(1., color),
                StrokeKind::Inside,
            );
        }
        notice(
            ui,
            left.at(23., 337., 363., 49.),
            draft.map.describe(),
            17. * s,
        );
        heading(ui, left.at(24., 392., 361., 27.), "Opening", s, true);
        let openings = Opening::ALL.map(|o| (o, o.label(), o.describe()));
        segments(
            ui,
            left.at(24., 428., 361., 37.),
            &openings,
            &mut draft.opening,
            true,
        );
        notice(
            ui,
            left.at(13., 469., 383., 38.),
            draft.opening.describe(),
            15. * s,
        );
        let r = left.at(65., 57., 279., 279.);
        let mut rose = p.clone();
        rose.multiply_opacity(if map.hovered() { 0.52 } else { 0.30 });
        theme::paint_compass_rose(&rose, r.center(), 141. * s, 0.);
        if ui.is_rect_visible(r) {
            chart(ui, &mut self.previews, draft, draft.map, r);
        }
        action
    }
}

pub(in crate::ui) fn segments<T: Copy + Eq, S: AsRef<str>>(
    ui: &Ui,
    r: Rect,
    options: &[(T, S, S)],
    value: &mut T,
    enabled: bool,
) {
    let mut p = ui.painter().clone();
    if !enabled {
        p.multiply_opacity(0.48);
    }
    p.rect(
        r,
        3.,
        theme::palette::BUTTON,
        Stroke::new(1., LINE),
        StrokeKind::Inside,
    );
    let w = r.width() / options.len() as f32;
    for (i, (item, name, hint)) in options.iter().enumerate() {
        let cell = Rect::from_min_size(r.min + vec2(i as f32 * w, 0.), vec2(w, r.height()));
        let hot = if enabled {
            let response = button(ui, cell, name.as_ref()).on_hover_text(hint.as_ref());
            if response.clicked() {
                *value = *item;
            }
            response.hovered() || response.has_focus()
        } else {
            ui.interact(cell, ui.id().with(name.as_ref()), Sense::hover())
                .on_hover_text("Choose at least one opponent to set difficulty.");
            false
        };
        let on = *value == *item;
        if on || hot {
            p.rect(
                cell,
                2.,
                if on {
                    Color32::from_rgb(77, 63, 43)
                } else {
                    theme::palette::BUTTON_HOVER
                },
                Stroke::new(1., if on { GOLD } else { LINE }),
                StrokeKind::Inside,
            );
        } else if i > 0 && *value != options[i - 1].0 {
            p.vline(cell.left(), cell.y_range(), Stroke::new(1., LINE));
        }
        p.text(
            cell.center(),
            Align2::CENTER_CENTER,
            name.as_ref(),
            FontId::proportional(r.height() * 0.46),
            if on || hot { PALE } else { TEXT },
        );
    }
}

pub(in crate::ui) fn toggle(ui: &Ui, r: Rect, name: &str, value: &mut bool, s: f32) -> Response {
    let p = ui.painter();
    let response = button(ui, r, name);
    if response.clicked() {
        *value = !*value;
    }

    p.text(
        r.left_center(),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(18. * s),
        TEXT,
    );
    let track = Rect::from_center_size(r.right_center() - vec2(27. * s, 0.), vec2(54., 26.) * s);
    let color = theme::crown_switch(p, track, *value, response.hovered() || response.has_focus());
    p.text(
        track.left_center() - vec2(13. * s, 0.),
        Align2::RIGHT_CENTER,
        if *value { "On" } else { "Off" },
        FontId::proportional(16. * s),
        color,
    );
    response
}
