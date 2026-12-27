//! The Crown chart table. Keep the map interactive while inspecting an
//! army, reading a dispatch or deciding how to meet an invasion.

use super::*;
use crate::ui::theme::{self, palette::*};
use egui::{
    pos2, vec2, Align2, Color32, FontId, Rect, Response, Sense, Stroke, StrokeKind, TextureId, Ui,
};
use sim::conquest::{
    battle_ages, reward, Instant, Neutral, Route, Target, FORTIFY_COST, RECRUIT_COST, TURNS_PER_AGE,
};

const MUTED: Color32 = Color32::from_rgb(177, 188, 192);

pub(super) fn button(ui: &mut Ui, text: &str, primary: bool, enabled: bool) -> Response {
    let size = vec2(ui.available_width(), if primary { 36. } else { 31. });
    let (r, response) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let lit = enabled && (response.hovered() || response.has_focus());
    let p = ui.painter();
    let fill = if lit {
        BUTTON_HOVER
    } else if primary && enabled {
        INK
    } else {
        INK_DEEP
    };
    let color = if !enabled {
        PARCHMENT_DIM
    } else if primary || lit {
        GOLD_BRIGHT
    } else {
        PARCHMENT
    };
    p.rect_filled(r, 3., fill);
    p.rect_stroke(
        r,
        3.,
        Stroke::new(
            1.,
            if lit || primary && enabled {
                GOLD
            } else {
                GOLD_DIM
            },
        ),
        StrokeKind::Inside,
    );
    // The selected segment must still fit when it's highlighted.
    let (font, spacing, inset) = if r.width() < 125. {
        (13., 0.15, 6.)
    } else if primary {
        (16., 0.6, 14.)
    } else {
        (14., 0.6, 14.)
    };
    let galley = theme::display_galley_within(ui, text, font, spacing, color, r.width() - inset);
    let truncated = galley.elided;
    p.galley(r.center() - galley.size() / 2., galley, color);
    let response = if truncated {
        response.on_hover_text(text)
    } else {
        response
    };
    if lit {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

pub(super) fn heading(ui: &mut Ui, text: &str, size: f32) {
    let g = theme::display_galley_within(ui, text, size, 0.7, GOLD_BRIGHT, ui.available_width());
    let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(r.min, g, GOLD_BRIGHT);
}

pub(super) fn note(ui: &mut Ui, text: impl Into<String>, color: Color32) {
    ui.add(egui::Label::new(egui::RichText::new(text.into()).size(14.).color(color)).wrap());
}

fn rule(ui: &mut Ui) {
    ui.add_space(5.);
    theme::paint_divider(ui, ui.available_width());
    ui.add_space(5.);
}

fn child(ui: &mut Ui, id: &str, rect: Rect) -> Ui {
    let mut c = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
    c.shrink_clip_rect(rect);
    c.spacing_mut().item_spacing = vec2(6., 5.);
    c
}

fn row(ui: &mut Ui, labels: &[(&str, Order)], order: &mut Option<Order>) {
    ui.columns(labels.len(), |cols| {
        for (column, (label, request)) in cols.iter_mut().zip(labels) {
            if button(column, label, false, true).clicked() {
                *order = Some(request.clone());
            }
        }
    });
}

pub(super) fn show(
    ctx: &egui::Context,
    world: Option<&mut World>,
    data: &EmpireData,
    portrait: Option<TextureId>,
    error: Option<&str>,
    modal: bool,
) -> Option<Order> {
    let journal = world.as_ref().is_some_and(|w| w.journal);
    let screen = ctx.viewport_rect();
    let mut order = None;
    theme::paint_atlas_backdrop(ctx);
    egui::Area::new("Conquest".into())
        .fixed_pos(screen.min)
        .default_size(screen.size())
        .movable(false)
        .fade_in(false)
        .constrain(false)
        .show(ctx, |ui| {
            ui.set_min_size(screen.size());
            if modal {
                ui.disable();
            }
            let Some(world) = world else {
                note(ui, error.unwrap_or("Preparing the map…"), PARCHMENT);
                if button(ui, "Main Menu", false, true).clicked() {
                    order = Some(Order::Menu);
                }
                return;
            };
            let frame = screen.shrink((screen.height() * 0.022).clamp(5., 24.));
            let thin = frame.width() < 860.;
            let header = if thin { 50. } else { 65. };
            let panel = (frame.width() * 0.275)
                .clamp(if thin { 264. } else { 286. }, 390.)
                .min(frame.width() * 0.68);
            let side =
                Rect::from_min_max(pos2(frame.right() - panel, frame.top() + header), frame.max);
            let map = Rect::from_min_max(
                frame.left_top() + vec2(0., header),
                side.left_bottom() - vec2(9., 0.),
            );
            let p = ui.painter().clone();
            let bar = Rect::from_min_size(frame.min, vec2(frame.width(), header - 7.));
            for rect in [bar, side] {
                p.rect_filled(rect, 2., PLAQUE);
                p.rect_stroke(rect, 2., (1., GOLD_DIM), StrokeKind::Inside);
            }
            let c = world.run.as_ref().map(|run| &run.campaign);
            let (title, detail) = match c {
                Some(c) => {
                    let (age, _) = battle_ages(&world.tree, c.completed_turns);
                    let caps = world
                        .board
                        .provinces()
                        .keys()
                        .filter(|id| {
                            c.position.capital_of(id).is_some()
                                && c.position.owner(id) == Some(&c.human)
                        })
                        .count();
                    (
                        format!("Turn {}  ·  {}", c.completed_turns + 1, age.name),
                        format!(
                            "{caps} / {} capitals     {} / {} armies     {} tribute  (+{})",
                            data.empires.len(),
                            c.army_count(&c.human),
                            c.army_limit(&c.human),
                            c.treasury(&c.human),
                            c.income(&c.human)
                        ),
                    )
                }
                None => (
                    "Conquest".to_owned(),
                    "Take every rival capital to unite the world.".to_owned(),
                ),
            };
            let left = bar.left_center() + vec2(16., 0.);
            let nav = Rect::from_center_size(
                pos2(side.center().x, bar.center().y),
                vec2(panel - 14., 31.),
            );
            let max = (nav.left() - left.x - 10.).max(10.);
            let g = theme::display_galley_within(
                ui,
                &title,
                if thin { 16. } else { 20. },
                0.9,
                GOLD_BRIGHT,
                max,
            );
            p.galley(left - vec2(0., g.size().y / 2. + 8.), g, GOLD_BRIGHT);
            let mut text_size = if thin { 12. } else { 14. };
            let line = p.layout_no_wrap(detail.clone(), FontId::proportional(text_size), MUTED);
            if line.size().x > max {
                text_size *= max / line.size().x;
            }
            p.text(
                left + vec2(0., 9.),
                Align2::LEFT_CENTER,
                detail,
                FontId::proportional(text_size),
                MUTED,
            );
            let mut controls = child(ui, "actions", nav);
            if let Some(c) = c {
                if max > 510. {
                    let (age, cap) = battle_ages(&world.tree, c.completed_turns);
                    if cap.order > age.order {
                        let left = TURNS_PER_AGE - c.completed_turns % TURNS_PER_AGE;
                        let at = pos2(nav.left() - 24., bar.center().y);
                        let when = if left == 1 {
                            "Next turn".to_owned()
                        } else {
                            format!("In {left} turns")
                        };
                        let g = theme::display_galley(ui, &cap.name, 14., 0.5, GOLD_BRIGHT);
                        p.galley(at - vec2(g.size().x, g.size().y / 2. + 8.), g, GOLD_BRIGHT);
                        p.text(
                            at + vec2(0., 9.),
                            Align2::RIGHT_CENTER,
                            when,
                            FontId::proportional(13.),
                            MUTED,
                        );
                    }
                }
                row(
                    &mut controls,
                    &[
                        (if journal { "Back" } else { "Log" }, Order::Journal),
                        ("Save", Order::Save),
                        ("Load", Order::Load),
                        ("Menu", Order::Menu),
                    ],
                    &mut order,
                );
            } else {
                row(
                    &mut controls,
                    &[("Load", Order::Load), ("Main Menu", Order::Menu)],
                    &mut order,
                );
            }
            let position = c.map_or(&world.new_game.preview, |c| &c.position);
            let active = world.ruler().empire.clone();
            let mut chart = child(ui, "globe", map);
            if let Some(target) = world.atlas.show(
                &mut chart,
                map,
                &world.board,
                position,
                &active,
                world.source.as_deref(),
                Some(&world.selected),
                |at| c.is_some_and(|c| c.fortified(at)),
            ) {
                order = Some(Order::Select(target, false));
            }
            p.rect_stroke(map, 2., (1., GOLD_DIM), StrokeKind::Inside);
            let mut inner = side.shrink(if thin { 10. } else { 15. });
            // Long route lists, warnings or a saved campaign may need to
            // scroll. Keep the turn control in the same place throughout.
            let turn = c.filter(|c| {
                !journal && c.pending().is_none() && c.winner().is_none() && !c.defeated()
            });
            if c.is_none() || turn.is_some() {
                let mut footer = inner;
                footer.min.y = footer.bottom() - if turn.is_some() { 59. } else { 36. };
                inner.max.y = footer.top() - 9.;
                let mut actions = child(ui, "turn", footer);
                if let Some(c) = turn {
                    let march = if c.move_used() {
                        "Move spent"
                    } else {
                        "1 move left"
                    };
                    let attack = if c.attack_used() {
                        "Attack spent"
                    } else {
                        "1 attack left"
                    };
                    note(&mut actions, format!("{march}    ·    {attack}"), PARCHMENT);
                    if button(&mut actions, "End turn", true, true).clicked() {
                        order = Some(Order::End);
                    }
                } else if button(&mut actions, "Begin campaign", true, true).clicked() {
                    order = Some(Order::Start);
                }
            }
            let mut body = child(ui, "inspector", inner);
            let key = (
                &world.selected,
                world.journal,
                c.map(|c| (c.completed_turns, c.pending().is_some())),
            );
            egui::ScrollArea::vertical()
                .id_salt(key)
                .auto_shrink([false, false])
                .show(&mut body, |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(reason) = error.or(world.warning.as_deref()) {
                        note(ui, reason, DANGER);
                    }
                    if let Some(message) = &world.notice {
                        note(ui, message, GOLD_BRIGHT);
                        rule(ui);
                    }
                    if let Some(run) = &world.run {
                        inspect(ui, world, run, data, &mut order);
                    } else {
                        setup(
                            ui,
                            &mut world.new_game,
                            &world.entries,
                            &world.board,
                            &world.selected,
                            data,
                            portrait,
                            &mut order,
                        );
                    }
                });
        });
    if !modal && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return Some(if journal { Order::Journal } else { Order::Menu });
    }
    order
}

#[allow(clippy::too_many_arguments)]
fn setup(
    ui: &mut Ui,
    draft: &mut Draft,
    entries: &[archive::Entry],
    board: &Board,
    selected: &str,
    data: &EmpireData,
    portrait: Option<TextureId>,
    order: &mut Option<Order>,
) {
    if let Some(last) = entries.iter().find(|e| e.key == "continue") {
        let label = format!("Continue  ·  Turn {}", last.turn);
        if button(ui, &label, true, true)
            .on_hover_text(&last.empire)
            .clicked()
        {
            *order = Some(Order::Restore(last.key.clone()));
        }
        rule(ui);
    }
    let ruler = &draft.rulers[draft.ruler];
    let empire = &data.empires[&ruler.empire];
    let current = empire
        .leaders
        .iter()
        .find(|l| l.id == ruler.leader)
        .expect("draft ruler");
    ui.vertical_centered(|ui| {
        heading(ui, "New campaign", 20.);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 91.), Sense::hover());
        theme::paint_medallion(ui.painter(), r.center(), 35., portrait, true);
    });
    let first = draft
        .rulers
        .iter()
        .position(|r| r.empire == ruler.empire)
        .unwrap_or(0);
    let n = draft.rulers.len();
    let prev = &draft.rulers[(first + n - 1) % n].empire;
    let prev = draft
        .rulers
        .iter()
        .position(|r| &r.empire == prev)
        .unwrap_or(0);
    let next = (first + empire.leaders.len()) % n;
    let mut switch = |ui: &mut Ui, text: &str, prev: usize, next: usize| {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 31.), Sense::hover());
        let mid = theme::display_galley_within(ui, text, 16., 0.2, GOLD_BRIGHT, r.width() - 74.);
        ui.painter()
            .galley(r.center() - mid.size() / 2., mid, GOLD_BRIGHT);
        for (label, x, value) in [("<", r.left(), prev), (">", r.right() - 31., next)] {
            let mut u = child(
                ui,
                &format!("{text}{label}"),
                Rect::from_min_size(pos2(x, r.top()), vec2(31., 31.)),
            );
            if button(&mut u, label, false, true).clicked() {
                *order = Some(Order::Choose(value));
            }
        }
    };
    switch(ui, &empire.name, prev, next);
    if empire.leaders.len() > 1 {
        let count = empire.leaders.len();
        switch(
            ui,
            &current.name,
            first + (draft.ruler - first + count - 1) % count,
            first + (draft.ruler - first + 1) % count,
        );
    } else {
        heading(ui, &current.name, 16.);
    }
    note(
        ui,
        format!(
            "{}   ·   {}",
            board.provinces()[selected].name,
            empire.theme
        ),
        PARCHMENT,
    );
    note(ui, &current.description, MUTED);
    rule(ui);
    heading(ui, "Starting positions", 14.);
    ui.columns(2, |cols| {
        for (ui, (label, start)) in cols.iter_mut().zip([
            ("Historical", Starts::Historical),
            ("Shuffled", Starts::Shuffled),
        ]) {
            if button(ui, label, draft.starts == start, true).clicked() {
                draft.starts = start;
                *order = Some(Order::Shuffle);
            }
        }
    });
    if draft.starts == Starts::Shuffled && button(ui, "Shuffle again", false, true).clicked() {
        *order = Some(Order::Shuffle);
    }
    heading(ui, "Battle difficulty", 14.);
    ui.columns(3, |cols| {
        for (ui, d) in cols.iter_mut().zip(AiDifficulty::ALL) {
            if button(ui, d.label(), draft.difficulty == d, true)
                .on_hover_text(d.describe())
                .clicked()
            {
                draft.difficulty = d;
            }
        }
    });
    ui.add_space(6.);
    note(
        ui,
        "Click a capital to choose its empire. Drag to pan and scroll to zoom.",
        MUTED,
    );
}

fn inspect(ui: &mut Ui, world: &World, run: &Run, data: &EmpireData, order: &mut Option<Order>) {
    let c = &run.campaign;
    let board = &world.board;
    let at = &world.selected;
    let province = &board.provinces()[at];
    let pos = &c.position;
    let own = pos.owner(at) == Some(&c.human);
    let empire = |id: &EmpireId| data.empires[id].name.as_str();
    let (age, last) = battle_ages(&world.tree, c.completed_turns);
    if world.journal {
        heading(ui, "Campaign log", 21.);
        note(ui, empire(&c.human), GOLD);
        if last.order > age.order {
            let left = TURNS_PER_AGE - c.completed_turns % TURNS_PER_AGE;
            note(
                ui,
                format!(
                    "{} in {left} {}. You can reach it in battle now.",
                    last.name,
                    if left == 1 { "turn" } else { "turns" }
                ),
                MUTED,
            );
        }
        rule(ui);
        if c.history().is_empty() {
            note(
                ui,
                "Hold all nine crowns to win. Independent provinces are optional.",
                PARCHMENT,
            );
            note(ui, "Flags mark armies. Select yours to see its routes. Nearby armies reinforce attacks and defenses.", PARCHMENT);
            note(
                ui,
                "You can attack once per turn and move one army through friendly territory.",
                PARCHMENT,
            );
        } else {
            for event in c.history().iter().rev() {
                note(ui, event, PARCHMENT);
                ui.separator();
            }
        }
        return;
    }
    if c.winner().is_some() || c.defeated() {
        let won = c.winner() == Some(&c.human);
        heading(ui, if won { "World united" } else { "Empire fallen" }, 23.);
        note(
            ui,
            if won {
                "Every capital now flies your banner."
            } else {
                "You have lost your capital. Load a checkpoint to try another strategy."
            },
            PARCHMENT,
        );
        rule(ui);
    } else if let Some(battle) = c.pending() {
        heading(
            ui,
            if battle.defending {
                "Invasion"
            } else {
                "Expedition"
            },
            17.,
        );
        heading(ui, &province.name, 22.);
        note(
            ui,
            format!(
                "{} from {}",
                empire(&battle.expedition.attacker),
                board.provinces()[&battle.expedition.from].name
            ),
            PARCHMENT,
        );
        briefing(ui, world, battle, true, order);
    } else {
        heading(ui, &province.name, 22.);
        let owner = pos.owner(at).map_or("Independent", empire);
        let prefix = if pos.capital_of(at).is_some() {
            "Capital  ·  "
        } else {
            ""
        };
        let status = if c.fortified(at) {
            "  ·  Fortified"
        } else {
            ""
        };
        note(ui, format!("{prefix}{owner}{status}"), PARCHMENT);
        let bonus = reward(at);
        note(
            ui,
            format!("{}   {}", bonus.label(), bonus.description()),
            BONUS,
        );
        rule(ui);
        if own {
            if let Some(from) = world
                .source
                .as_deref()
                .filter(|from| *from != at && !pos.has_army(at))
            {
                let why = c.can_move(board, from, at);
                note(ui, format!("From {}", board.provinces()[from].name), MUTED);
                if button(ui, "Move army here", true, why.is_ok())
                    .on_hover_text(why.err().unwrap_or_default())
                    .clicked()
                {
                    *order = Some(Order::Move);
                }
            }
            if pos.has_army(at) {
                note(
                    ui,
                    if c.attack_used() {
                        "Attack spent. Move an army or end your turn."
                    } else {
                        "Army selected. Choose a destination."
                    },
                    GOLD_BRIGHT,
                );
            } else {
                let can = c.can_recruit(board, at);
                if button(
                    ui,
                    &format!("Recruit  ·  {RECRUIT_COST} tribute"),
                    false,
                    can.is_ok(),
                )
                .on_hover_text(can.err().unwrap_or_else(|| "Raise an army here.".into()))
                .clicked()
                {
                    *order = Some(Order::Recruit);
                }
            }
            if !c.fortified(at) {
                let can = c.can_fortify(board, at);
                if button(
                    ui,
                    &format!("Fortify  ·  {FORTIFY_COST} tribute"),
                    false,
                    can.is_ok(),
                )
                .on_hover_text(
                    can.err()
                        .unwrap_or_else(|| "Add two to local defense.".into()),
                )
                .clicked()
                {
                    *order = Some(Order::Fortify);
                }
            }
        } else if let Some(battle) = world
            .source
            .as_deref()
            .and_then(|from| c.preview(board, from, at).ok())
        {
            briefing(ui, world, &battle, false, order);
        } else {
            note(
                ui,
                if c.attack_used() {
                    "Your army has already attacked this turn."
                } else {
                    "Select one of your neighboring armies to attack."
                },
                PARCHMENT,
            );
        }
        if let Some(from) = &world.source {
            rule(ui);
            heading(
                ui,
                &format!("Routes from {}", board.provinces()[from].name),
                15.,
            );
            for (to, route) in &board.provinces()[from].routes {
                let label = match pos.owner(to) {
                    Some(e) if *e == c.human => "Ours",
                    Some(_) => {
                        if pos.capital_of(to).is_some() {
                            "Capital"
                        } else {
                            "Rival"
                        }
                    }
                    None => match board.provinces()[to].neutral {
                        Neutral::Settle => "Settle",
                        Neutral::Claim => "Free claim",
                        Neutral::Hold => "Hold",
                        Neutral::Stronghold => "Stronghold",
                    },
                };
                let sea = if *route == Route::Sea {
                    "Sea route"
                } else {
                    "Land route"
                };
                if button(
                    ui,
                    &format!("{}  ·  {label}", board.provinces()[to].name),
                    false,
                    true,
                )
                .on_hover_text(sea)
                .clicked()
                {
                    *order = Some(Order::Select(to.clone(), true));
                }
            }
        }
    }
    if let Some(event) = c.history().last() {
        rule(ui);
        note(ui, event, MUTED);
    }
}

fn briefing(ui: &mut Ui, world: &World, battle: &Battle, pending: bool, order: &mut Option<Order>) {
    let expedition = &battle.expedition;
    let route = if expedition.route == Route::Sea {
        "By sea"
    } else {
        "By land"
    };
    let mut label = if pending {
        "Fight battle"
    } else {
        "Commit attack"
    };
    match battle.instant {
        Some(Instant::Claim) => {
            label = "Claim province";
            note(
                ui,
                "Undefended. Your army moves in without a battle.",
                BONUS,
            );
        }
        Some(Instant::Overrun) => {
            label = "Overrun";
            note(
                ui,
                "Overwhelming force. Your army takes the province without a battle.",
                BONUS,
            );
        }
        None => {
            let Some(run) = world.run.as_ref() else {
                return;
            };
            match run.plan(battle) {
                Ok(plan) => {
                    note(
                        ui,
                        format!("{route}   ·   {}", plan.setup.map.label()),
                        GOLD_BRIGHT,
                    );
                    note(ui, plan.objective_text(), PARCHMENT);
                    note(
                        ui,
                        format!(
                            "Starting troops     You {}    Rival {}",
                            plan.human_troops, plan.rival_troops
                        ),
                        MUTED,
                    );
                }
                Err(why) => {
                    note(ui, why, DANGER);
                    return;
                }
            }
        }
    }
    note(
        ui,
        format!(
            "Attack {}    ·    Defense {}",
            battle.attack_strength, battle.defense_strength
        ),
        PARCHMENT,
    );
    for (label, ids) in [
        ("Attack support", &expedition.attacking_support),
        ("Defense support", &expedition.defending_support),
    ] {
        if !ids.is_empty() {
            let names = ids
                .iter()
                .map(|id| world.board.provinces()[id].name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            note(ui, format!("{label} from {names}"), MUTED);
        }
    }
    if matches!(
        expedition.target,
        Target::Rival {
            annexes_empire: true,
            ..
        }
    ) {
        note(
            ui,
            if battle.defending {
                "If this capital falls, your campaign ends."
            } else {
                "Taking this capital annexes the rival’s entire empire."
            },
            GOLD_BRIGHT,
        );
    }
    ui.add_space(4.);
    if button(ui, label, true, true).clicked() {
        *order = Some(if pending { Order::Fight } else { Order::Attack });
    }
    if battle.defending && pending {
        let odds = 100 - battle.attacker_odds;
        if button(ui, &format!("Auto defend  ·  {odds}% to hold"), false, true).clicked() {
            *order = Some(Order::Auto);
        }
    }
}

pub(crate) fn mission(
    ctx: &egui::Context,
    battle: &Encounter,
    tick: u64,
    rate: u32,
    top: f32,
) -> f32 {
    let message = match battle.hold_ticks_left(tick, rate) {
        Some(0) => "Retake and secure your capital.".to_owned(),
        Some(ticks) => {
            let seconds = ticks.div_ceil(u64::from(rate.max(1)));
            format!(
                "Hold your capital against two raids    {}:{:02}",
                seconds / 60,
                seconds % 60
            )
        }
        None => battle.objective_text().to_owned(),
    };
    let width = ctx.viewport_rect().width();
    theme::map_label("conquest objective")
        .anchor(Align2::CENTER_TOP, vec2(0., top))
        .show(ctx, |ui| {
            theme::hud_frame().show(ui, |ui| {
                ui.set_max_width((width * 0.48).clamp(190., 430.));
                note(ui, message, GOLD_BRIGHT);
            });
        })
        .response
        .rect
        .height()
}

pub(super) fn result(
    ctx: &egui::Context,
    result: Option<&(Outcome, String)>,
    error: Option<&str>,
) -> bool {
    let mut go = false;
    egui::Modal::new("conquest result".into())
        .frame(
            egui::Frame::new()
                .fill(PLAQUE)
                .stroke((1., GOLD))
                .inner_margin(24),
        )
        .show(ctx, |ui| {
            ui.set_width((ctx.viewport_rect().width() - 75.).clamp(220., 390.));
            ui.vertical_centered(|ui| {
                if let Some((outcome, text)) = result {
                    let title = match outcome {
                        Outcome::Victory => "Victory",
                        Outcome::Defeat => "Defeat",
                        Outcome::Draw => "Draw",
                    };
                    heading(ui, title, 29.);
                    rule(ui);
                    note(ui, text, PARCHMENT);
                } else {
                    heading(ui, "Battle unresolved", 24.);
                }
                if let Some(reason) = error {
                    note(ui, reason, DANGER);
                }
                ui.add_space(14.);
                go = button(ui, "Return to campaign", true, true).clicked();
            });
        });
    go
}
