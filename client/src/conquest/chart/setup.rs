//! Campaign setup shares the Play Game artwork, selectors and footer.
//! The atlas and the empire selector both edit the same draft.
use super::*;

pub(super) fn show(
    ui: &mut Ui,
    screen: Rect,
    world: &mut World,
    data: &EmpireData,
    art: &crown::Art,
    error: Option<&str>,
) -> Option<Order> {
    let mut order = None;
    let window = Window::paint(
        ui,
        screen.shrink(17.),
        vec2(1340., 786.),
        art.frame,
        "Campaign",
    );
    let s = window.scale;
    let room = window.body;
    let mut side = room;
    side.min.x = room.right()
        - (room.width() * 0.32)
            .clamp(326. * s, 418. * s)
            .min(room.width() * 0.56);
    let mut left = room;
    left.max.x = side.left();
    ui.painter().vline(
        side.left(),
        side.y_range(),
        (1., GOLD_DIM.gamma_multiply(0.65)),
    );
    ui.painter()
        .rect_filled(side, 0, Color32::from_black_alpha(36));
    let mut map = left.shrink(20. * s);
    let gap = ((map.height() - map.width() * 0.425) / 2.).clamp(0., 54. * s);
    if gap >= 31. * s {
        let top = Rect::from_min_size(map.min, vec2(map.width(), gap));
        crown::heading(ui, top, "World atlas", s, true);
        crown::notice(
            ui,
            top.translate(vec2(0., map.height() - gap)),
            "Choose a capital on the map. Drag to pan and scroll to zoom.",
            16. * s,
        );
        map = map.shrink2(vec2(0., gap));
    }
    let active = world.ruler().empire.clone();
    if let Some(target) = world.atlas.show(
        &mut child(ui, "globe", map),
        map,
        &world.board,
        &world.new_game.preview,
        &active,
        None,
        Some(&world.selected),
        &world.routes,
        |_| false,
        world.instant_turns,
        None,
    ) {
        order = Some(Order::Select(target, false));
    }
    let mut body = child(ui, "inspector", side.shrink(18. * s));
    body.spacing_mut().item_spacing = vec2(7. * s, 0.);
    egui::ScrollArea::vertical()
        .id_salt(&world.selected)
        .auto_shrink([false, false])
        .show(&mut body, |ui| {
            ui.set_width(ui.available_width());
            if let Some(reason) = error.or(world.warning.as_deref()) {
                note(ui, reason, DANGER);
            }
            choices(ui, world, data, art, s, &mut order);
        });

    let link = |left: bool, name: &str| {
        let w = (window.head.width() * 0.30).min(229. * s);
        let x = if left {
            window.head.left() + w / 2.
        } else {
            window.head.right() - w / 2.
        };
        let r = Rect::from_center_size(pos2(x, window.head.center().y), vec2(w, 40. * s));
        let response = crown::control(ui, r, name);
        let ink = if response.hovered() || response.has_focus() {
            PARCHMENT
        } else {
            GOLD_BRIGHT
        };
        crown::title(ui, r, name, 17. * s, ink, true);
        response
    };
    if let Some(last) = world.entries.iter().find(|e| e.key == "continue") {
        if link(true, &format!("Continue  ·  Turn {}", last.turn))
            .on_hover_text(&last.empire)
            .clicked()
        {
            order = Some(Order::Restore(last.key.clone()));
        }
    }
    if link(false, "Load").clicked() {
        order = Some(Order::Load);
    }
    let [back, center, begin] = window.actions(222.);
    if crown::action_button(ui, back, "Main Menu", art.frame, false, true) {
        order = Some(Order::Menu);
    }
    if center.width() > 158. {
        crown::notice(
            ui,
            center,
            "Capture every rival capital to unite the world.",
            17. * s,
        );
    }
    if crown::action_button(ui, begin, "Begin campaign", art.frame, true, true) {
        order = Some(Order::Start);
    }
    order
}

fn choices(
    ui: &mut Ui,
    world: &mut World,
    data: &EmpireData,
    art: &crown::Art,
    s: f32,
    order: &mut Option<Order>,
) {
    let draft = &mut world.new_game;
    let ruler = &draft.rulers[draft.ruler];
    let empire = &data.empires[&ruler.empire];
    let first = draft
        .rulers
        .iter()
        .position(|r| r.empire == ruler.empire)
        .unwrap();
    let n = draft.rulers.len();
    let prev = &draft.rulers[(first + n - 1) % n].empire;
    let prev = draft.rulers.iter().position(|r| &r.empire == prev).unwrap();
    let next = (first + empire.leaders.len()) % n;
    let row = |ui: &mut Ui, h: f32| ui.allocate_space(vec2(ui.available_width(), h * s)).1;
    // Keep both sets of options visible at minimum height. The portraits
    // also carry the biographies as tooltips.
    let compact = ui.available_height() < 540. * s;
    let banner = row(ui, if compact { 80. } else { 95. });
    art.paint_banner(ui, banner);
    let cap = &world.board.provinces()[&world.selected].name;
    let p = ui.painter();
    p.rect_filled(banner.shrink(1.), 1., Color32::from_black_alpha(106));
    let inset = banner.shrink2(vec2(38. * s, 0.));
    crown::title(
        ui,
        inset.translate(vec2(0., -13. * s)),
        &empire.name,
        20. * s,
        GOLD_BRIGHT,
        true,
    );
    crown::notice(
        ui,
        inset.translate(vec2(0., 15. * s)),
        &format!("{cap}  ·  {}", empire.theme),
        14. * s,
    );
    ui.interact(inset, ui.id().with("empire"), Sense::hover())
        .on_hover_text(crown::empire_bonus_lines(empire).join("\n"));
    for (label, x, step, index) in [
        ("Previous empire", banner.left(), 1., prev),
        ("Next empire", banner.right(), -1., next),
    ] {
        let area = Rect::from_center_size(
            pos2(x + step * 19. * s, banner.center().y),
            vec2(38., 78.) * s,
        );
        let response = crown::control(ui, area, label).on_hover_text(label);
        let at = area.center();
        let hot = response.hovered() || response.has_focus();
        p.circle_filled(
            at,
            14. * s,
            Color32::from_black_alpha(if hot { 210 } else { 150 }),
        );
        for y in [-6., 6.] {
            p.line_segment(
                [at - vec2(step * 3., 0.) * s, at + vec2(step * 3., y) * s],
                (2., if hot { PARCHMENT } else { GOLD_BRIGHT }),
            );
        }
        if response.clicked() {
            *order = Some(Order::Choose(index));
        }
    }
    let r = row(ui, if compact { 36. } else { 45. });
    crown::heading(ui, r, "Choose your leader", s, true);
    let width = ui.available_width() / empire.leaders.len() as f32;
    let bonuses: Vec<_> = empire
        .leaders
        .iter()
        .map(|leader| {
            let mut job = egui::text::LayoutJob::simple(
                crown::bonus_lines(leader).join("\n"),
                FontId::proportional(14. * s),
                PARCHMENT,
                width - 21. * s,
            );
            job.halign = egui::Align::Center;
            ui.painter().layout_job(job)
        })
        .collect();
    let rows = bonuses.iter().map(|g| g.size().y / s).fold(0., f32::max);
    let r = row(ui, if compact { 132. } else { 150. + rows });
    for (i, (leader, bonus)) in empire.leaders.iter().zip(bonuses).enumerate() {
        let cell = Rect::from_min_size(r.min + vec2(i as f32 * width, 0.), vec2(width, r.height()))
            .shrink2(vec2(3. * s, 0.));
        let response = crown::control(ui, cell, &leader.name);
        let active = first + i == draft.ruler;
        let hot = response.hovered() || response.has_focus();
        crown::card_surface(ui, cell, s, active, hot);
        let p = ui.painter();
        theme::paint_medallion(
            p,
            cell.center_top() + vec2(0., 46. * s),
            31. * s,
            art.portrait(&leader.id),
            hot || active,
        );
        let label = Rect::from_center_size(
            cell.center_top() + vec2(0., 94. * s),
            vec2(cell.width() - 8., 21. * s),
        );
        crown::title(ui, label, &leader.name, 16. * s, PARCHMENT, true);
        p.text(
            label.center() + vec2(0., 20. * s),
            Align2::CENTER_CENTER,
            &leader.title,
            FontId::proportional(13. * s),
            GOLD,
        );
        if response.clicked() {
            *order = Some(Order::Choose(first + i));
        }
        if compact {
            response.on_hover_text(format!("{}\n\n{}", bonus.text(), leader.description));
        } else {
            p.galley(cell.center_top() + vec2(0., 133. * s), bonus, PARCHMENT);
            response.on_hover_text(&leader.description);
        }
    }
    let r = row(ui, if compact { 34. } else { 39. });
    crown::heading(ui, r, "Starting positions", s, false);
    let old = draft.starts;
    let r = row(ui, 36.);
    crown::segments(
        ui,
        r,
        &[
            (
                Starts::Historical,
                "Historical",
                "Start each empire in its homeland.",
            ),
            (Starts::Shuffled, "Shuffled", "Randomize the nine capitals."),
        ],
        &mut draft.starts,
        true,
    );
    if old != draft.starts {
        *order = Some(Order::Shuffle);
    }
    if draft.starts == Starts::Shuffled {
        ui.add_space(6. * s);
        let r = row(ui, 34.);
        if crown::action_button(ui, r, "Shuffle again", art.frame, false, true) {
            *order = Some(Order::Shuffle);
        }
    }
    let r = row(ui, if compact { 34. } else { 44. });
    crown::heading(ui, r, "Battle difficulty", s, false);
    let r = row(ui, 36.);
    crown::segments(
        ui,
        r,
        &AiDifficulty::ALL.map(|d| (d, d.label(), d.describe())),
        &mut draft.difficulty,
        true,
    );
}
