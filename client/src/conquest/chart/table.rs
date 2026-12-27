//! Active campaign. The chart, order preview and confirmation all point at
//! the same selected province. Only a button can spend a strategic order.
use super::*;
use crate::conquest::routes::Forecast;
use sim::conquest::{IMPROVE_COST, MAX_STRENGTH};

fn panel(p: &egui::Painter, r: Rect) {
    p.rect_filled(r.translate(vec2(0., 3.)), 6, Color32::from_black_alpha(100));
    p.rect_filled(r, 6, PLAQUE);
    p.rect_stroke(r, 6, (1.25, GOLD), StrokeKind::Inside);
    p.rect_stroke(r.shrink(4.), 4, (0.75, GOLD_DIM), StrokeKind::Inside);
    let inside = r.shrink(5.);
    p.rect_filled(
        Rect::from_min_max(inside.min, inside.right_center()),
        4,
        theme::with_alpha(INK, 143),
    );
}

fn title(ui: &Ui, center: egui::Pos2, text: &str, size: f32, width: f32) {
    let g = theme::display_galley_within(ui, text, size, 0.6, GOLD_BRIGHT, width);
    ui.painter().galley(center - g.size() * 0.5, g, GOLD_BRIGHT);
}

fn header(
    ui: &mut Ui,
    bar: Rect,
    world: &World,
    data: &EmpireData,
    portrait: Option<TextureId>,
    order: &mut Option<Order>,
) {
    let run = world.run.as_ref().unwrap();
    let c = &run.campaign;
    let empire = &data.empires[&c.human];
    let ruler = empire
        .leaders
        .iter()
        .find(|l| l.id == run.ruler.leader)
        .unwrap();
    let (age, next) = battle_ages(&world.tree, c.completed_turns);
    let compact = bar.width() < 1390.;
    let p = ui.painter();
    let y = bar.top() + 33.;
    let center = pos2(bar.center().x, y);
    let banner = (bar.width() * 0.22).clamp(278., 320.);
    p.rect_filled(bar, 0, INK);
    p.rect_filled(
        Rect::from_min_max(bar.left_center(), bar.max),
        0,
        theme::with_alpha(INK_DEEP, 96),
    );
    p.hline(bar.x_range(), bar.bottom() - 3., (1., GOLD_DIM));
    p.hline(bar.x_range(), bar.bottom(), (2., GOLD));
    let banner_end = pos2(bar.left() + banner, bar.top());
    p.add(egui::Shape::convex_polygon(
        vec![
            bar.min,
            banner_end,
            banner_end + vec2(-33., 63.),
            bar.min + vec2(0., 63.),
        ],
        atlas::color(&c.human).lerp_to_gamma(INK_DEEP, 0.56),
        (1., GOLD),
    ));
    theme::paint_medallion(p, bar.min + vec2(39., 33.), 24., portrait, true);
    let title_x = bar.left() + 78.;
    let name = theme::display_galley_within(
        ui,
        &empire.name,
        if compact { 14. } else { 17. },
        0.2,
        GOLD_BRIGHT,
        banner - 105.,
    );
    p.galley(pos2(title_x, y - 22.), name, GOLD_BRIGHT);
    p.text(
        pos2(title_x, y + 10.),
        Align2::LEFT_CENTER,
        &ruler.name,
        FontId::proportional(14.),
        PARCHMENT,
    );
    let caps = world
        .board
        .provinces()
        .keys()
        .filter(|id| c.position.capital_of(id).is_some() && c.position.owner(id) == Some(&c.human))
        .count();
    let stats = if compact {
        bar.min + vec2(22., 85.)
    } else {
        bar.min + vec2(banner + 12., 33.)
    };
    theme::paint_resource_glyph_scaled(p, stats, shared::ResourceType::Gold, 1.2);
    let text = |at, txt: String, color| {
        p.text(
            at,
            Align2::LEFT_CENTER,
            txt,
            FontId::proportional(15.),
            color,
        )
    };
    text(
        stats + vec2(16., 0.),
        format!("{}   +{} / turn", c.treasury(&c.human), c.income(&c.human)),
        PARCHMENT,
    );
    let army = if compact {
        stats + vec2(158., 0.)
    } else {
        center + vec2(158., 0.)
    };
    text(
        army,
        format!(
            "Armies  {} / {}",
            c.army_count(&c.human),
            c.army_limit(&c.human)
        ),
        PARCHMENT,
    );
    let crown = army + vec2(124., 0.);
    atlas::crown(p, crown, 9., GOLD_BRIGHT);
    text(
        crown + vec2(17., 0.),
        format!("{caps} / {}", data.empires.len()),
        PARCHMENT,
    );
    let badge_center = if compact {
        pos2(bar.right() - 137., y)
    } else {
        center
    };
    let badge = Rect::from_center_size(badge_center, vec2(268., 74.));
    panel(p, badge);
    title(ui, badge_center - vec2(0., 13.), &age.name, 20., 248.);
    let step = c.completed_turns % TURNS_PER_AGE;
    let left = TURNS_PER_AGE - step;
    let when = if next.order == age.order {
        "Final age".into()
    } else if left == 1 {
        format!("{} next turn", next.name)
    } else {
        format!("{} in {left} turns", next.name)
    };
    p.text(
        badge_center + vec2(0., 9.),
        Align2::CENTER_CENTER,
        format!("Turn {}  ·  {when}", c.completed_turns + 1),
        FontId::proportional(13.),
        PARCHMENT,
    );
    for i in 0..TURNS_PER_AGE {
        theme::paint_diamond(
            p,
            badge_center + vec2((i as f32 - 1.) * 16., 26.),
            3.4,
            if i <= step || age.order == next.order {
                GOLD_BRIGHT
            } else {
                GOLD_DIM
            },
        );
    }
    let total = Card::ALL.iter().map(|&card| c.cards(card)).sum::<usize>();
    let nav = Rect::from_center_size(
        pos2(bar.right() - 178., if compact { stats.y } else { y }),
        vec2(334., 32.),
    );
    row(
        &mut child(ui, "actions", nav),
        &[
            (&format!("Cards {total}"), Order::Cards),
            (if world.journal { "Back" } else { "Log" }, Order::Journal),
            ("Save", Order::Save),
            ("Load", Order::Load),
            if world.recap.is_some() {
                ("Recap", Order::Review)
            } else {
                ("Menu", Order::Menu)
            },
        ],
        order,
    );
}

pub(super) fn show(
    ui: &mut Ui,
    screen: Rect,
    world: &mut World,
    data: &EmpireData,
    portrait: Option<TextureId>,
    error: Option<&str>,
) -> Option<Order> {
    let mut order = None;
    if world.playback.is_some() {
        let order = playback(ui, screen, world, data);
        if world.playback.is_some() {
            return order;
        }
    }
    let run = world.run.as_ref().unwrap();
    let c = &run.campaign;
    let active = !world.journal && c.winner().is_none() && !c.defeated() && c.pending().is_none();
    let mut bar = screen;
    bar.max.y = bar.top() + if screen.width() < 1390. { 106. } else { 66. };
    let mut tray = screen.shrink(12.);
    tray.min.y = tray.bottom()
        - if screen.width() < 1120. {
            168.
        } else if c.pending().is_some() || world.routes.moves.contains_key(&world.selected) {
            140.
        } else {
            137.
        };
    let mut map = Rect::from_min_max(
        bar.left_bottom(),
        screen.right_top() + vec2(0., tray.top() - screen.top() - 10.),
    );
    let drawer = if world.journal || world.destinations {
        let mut side = map.shrink(10.);
        side.min.x = side.right() - (map.width() * 0.44).min(354.);
        map.max.x = side.left() - 10.;
        Some(side)
    } else {
        None
    };
    let alert = error
        .or(world.warning.as_deref())
        .or(world.notice.as_deref());
    if let Some(message) = alert {
        let mut line = child(ui, "report", map.shrink(8.));
        note(
            &mut line,
            message,
            if error.is_some() || world.warning.is_some() {
                DANGER
            } else {
                GOLD_BRIGHT
            },
        );
        map.min.y = line.min_rect().bottom() + 7.;
    }
    let mut area = child(ui, "atlas", map);
    if let Some(id) = world.atlas.show(
        &mut area,
        map,
        &world.board,
        &c.position,
        &c.human,
        world.source.as_deref(),
        Some(&world.selected),
        &world.routes,
        |id| c.fortified(id),
        None,
    ) {
        order = Some(Order::Select(id, false));
    }
    header(ui, bar, world, data, portrait, &mut order);
    if let Some(rect) = drawer {
        panel(ui.painter(), rect);
        let mut body = child(ui, "drawer", rect.shrink(14.));
        let mut instant_turns = world.instant_turns;
        egui::ScrollArea::vertical()
            .id_salt(("orders", world.journal))
            .show(&mut body, |ui| {
                ui.set_width(ui.available_width());
                if world.journal {
                    heading(ui, "Campaign log", 20.);
                    ui.checkbox(&mut instant_turns, "Skip turn animations");
                    rule(ui);
                    if c.history().is_empty() {
                        let intro = "Select an army, then a province. Each turn allows one attack \
                        and one move through friendly territory. Nearby armies lend support.";
                        note(ui, intro, MUTED);
                    }
                    for event in c.history().iter().rev() {
                        note(ui, event, PARCHMENT);
                        ui.separator();
                    }
                } else {
                    destinations(ui, world, &mut order);
                }
            });
        world.instant_turns = instant_turns;
    }
    if active {
        let mut turn = tray;
        turn.min.x = turn.right() - if screen.width() < 900. { 142. } else { 185. };
        tray.max.x = turn.left() - 12.;
        panel(ui.painter(), turn);
        let mut actions = child(
            ui,
            "turn",
            turn.shrink2(vec2(10., (turn.height() - 91.) * 0.5)),
        );
        let remaining = |spent| if spent { "–" } else { "1" };
        actions.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "Move {}   ·   Attack {}",
                    remaining(c.move_used()),
                    remaining(c.attack_used())
                ))
                .size(13.)
                .color(GOLD_BRIGHT),
            );
        });
        if button(
            &mut actions,
            if world.destinations {
                "Hide routes"
            } else {
                "Routes"
            },
            false,
            true,
        )
        .clicked()
        {
            order = Some(Order::Routes);
        }
        if button(&mut actions, "End turn", false, true).clicked() {
            order = Some(Order::End);
        }
    }
    panel(ui.painter(), tray);
    let inside = tray.shrink2(vec2(17., 12.));
    if world.journal {
        let mut ui = child(ui, "summary", inside);
        heading(&mut ui, "Unite the world", 20.);
        note(
            &mut ui,
            "Capture all nine capitals. Independent provinces are optional.",
            PARCHMENT,
        );
        let (start, end) = battle_ages(&world.tree, c.completed_turns);
        note(
            &mut ui,
            format!(
                "Battles start in the {} and can reach the {}.",
                start.name, end.name
            ),
            GOLD_BRIGHT,
        );
    } else if c.winner().is_some() || c.defeated() {
        let won = c.winner() == Some(&c.human);
        let mut ui = child(ui, "ending", inside);
        heading(
            &mut ui,
            if won { "World united" } else { "Empire fallen" },
            24.,
        );
        note(
            &mut ui,
            if won {
                "Every capital now flies your banner."
            } else {
                "Your capital fell. Load a checkpoint to try another strategy."
            },
            PARCHMENT,
        );
    } else {
        orders(ui, inside, world, data, &mut order);
    }
    order
}

fn destinations(ui: &mut Ui, world: &World, order: &mut Option<Order>) {
    let routes = &world.routes;
    let board = world.board.provinces();
    if let Some(from) = &world.source {
        heading(ui, &format!("Routes from {}", board[from].name), 17.);
    }
    rule(ui);
    if routes.moves.is_empty() && routes.attacks.is_empty() {
        note(ui, "No routes available for this army.", MUTED);
    }
    for (to, f) in &routes.attacks {
        let e = &f.battle.expedition;
        let label = match e.target {
            Target::Rival {
                capital_site: true, ..
            } => "Capital",
            Target::Rival { .. } => "Rival",
            Target::Neutral(Neutral::Claim) => "Free claim",
            Target::Neutral(Neutral::Settle) => "Settle",
            Target::Neutral(Neutral::Hold) => "Hold",
            Target::Neutral(Neutral::Stronghold) => "Stronghold",
        };
        if button(ui, &format!("{}  ·  {label}", board[to].name), false, true)
            .on_hover_text(if e.route == Route::Sea {
                "By sea"
            } else {
                "By land"
            })
            .clicked()
        {
            *order = Some(Order::Select(to.clone(), true));
        }
    }
    for to in routes.moves.keys() {
        if button(ui, &format!("Move to {}", board[to].name), false, true).clicked() {
            *order = Some(Order::Select(to.clone(), true));
        }
    }
}

fn orders(ui: &mut Ui, r: Rect, world: &World, data: &EmpireData, order: &mut Option<Order>) {
    let run = world.run.as_ref().unwrap();
    let c = &run.campaign;
    let id = &world.selected;
    let name = &world.board.provinces()[id].name;
    let position = &c.position;
    let owner = position.owner(id);
    let own = owner == Some(&c.human);
    let forecast = world.routes.attacks.get(id);
    let narrow = r.width() < 870.;
    let actions_width = if narrow { 178. } else { 208. };
    let mut action = r;
    action.min.x = action.right() - actions_width;
    let mut info = r;
    info.max.x = action.left() - 20.;
    let mut mission = info;
    let mut place = info;
    if narrow {
        place.max.y = place.top() + 29.;
        mission.min.y = place.bottom() + 3.;
    } else {
        place.max.x = place.left() + (r.width() * 0.205).clamp(176., 292.);
        mission.min.x = place.right() + 24.;
        separator(ui, &mission);
    }
    separator(ui, &action);
    let mut province = child(ui, "province", place);
    let status = if position.capital_of(id).is_some() {
        if position.capital_of(id) == owner {
            "Capital"
        } else {
            "Captured capital"
        }
    } else {
        "Province"
    };
    let subtitle = owner.map_or_else(
        || "Independent".to_owned(),
        |e| format!("{status} · {}", data.empires[e].name),
    );
    let region = &world.board.provinces()[id];
    let good = region.good;
    let level = c.strength(&world.board, id);
    let age = world.routes.age;
    let defense = |ui: &mut Ui| {
        if level == 0 {
            return;
        }
        let strength = format!("Strength  {level} / {MAX_STRENGTH}");
        let tip = format!(
            "Starting buildings at strength {level}\n{}\n\n\
             2   Barracks\n3   Library\n4   Farm\n5   Temple from Classical\n6   Castle from Medieval\n\n\
             If no building site fits, the defender receives its materials.",
            garrison(level, age)
        );
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(strength).color(GOLD_BRIGHT).size(14.));
            let (rect, _) = ui.allocate_exact_size(vec2(60., 14.), Sense::hover());
            for i in 0..MAX_STRENGTH {
                theme::paint_diamond(
                    ui.painter(),
                    rect.left_center() + vec2(5. + i as f32 * 10., 0.),
                    4.,
                    if i < level { GOLD_BRIGHT } else { GOLD_DIM },
                );
            }
        })
        .response
        .on_hover_text(tip);
    };
    let (resource, amount) = good.yield_per_minute();
    let supply = format!("{}  ·  +{} {}/min", good.name(), amount, resource.word());
    if narrow {
        province.horizontal(|ui| {
            let title = theme::display_galley_within(
                ui,
                name,
                18.,
                0.35,
                GOLD_BRIGHT,
                place.width() * 0.53,
            );
            let (slot, _) = ui.allocate_exact_size(title.size(), Sense::hover());
            ui.painter().galley(slot.min, title, GOLD_BRIGHT);
            ui.add(
                egui::Label::new(egui::RichText::new(&subtitle).size(13.).color(MUTED)).truncate(),
            );
        });
    } else {
        province.add_space(5.);
        heading(&mut province, name, 22.);
        note(&mut province, &subtitle, MUTED);
        note(&mut province, &supply, BONUS);
        defense(&mut province);
    }
    let mut controls = child(ui, "options", action);
    if forecast.is_none() && !world.routes.moves.contains_key(id) && position.has_army(id) && own {
        controls.add_space((action.height() - 32.) * 0.5);
    }
    if let Some((f, plan)) = forecast.and_then(|f| Some((f, f.plan.as_ref().ok()?.as_ref()?))) {
        let b = &f.battle;
        let e = &b.expedition;
        let province = |id: &str| world.board.provinces()[id].name.as_str();
        let mut strength = format!(
            "Attack {}  ·  Defense {}",
            b.attack_strength, b.defense_strength
        );
        for (side, ids) in [
            ("Attack", &e.attacking_support),
            ("Defense", &e.defending_support),
        ] {
            if !ids.is_empty() {
                let names = ids
                    .iter()
                    .map(|id| province(id))
                    .collect::<Vec<_>>()
                    .join(", ");
                strength.push_str(&format!("\n{side} support from {names}"));
            }
        }

        if let Some(deployment) = &plan.deployment {
            if deployment.strength > 0 {
                strength.push_str(&format!(
                    "\n\nProvince strength {}\n{}",
                    deployment.strength,
                    garrison(deployment.strength, plan.start_age)
                ));
            }
            for (side, sites) in ["Your wonders", "Rival wonders"]
                .into_iter()
                .zip(&deployment.wonders)
            {
                if !sites.is_empty() {
                    strength.push_str(&format!("\n\n{side}"));
                    for &w in sites {
                        strength.push_str(&format!("\n{}   {}", w.name(), w.bonus()));
                    }
                }
            }
        }

        if let Some([us, them]) = b.supplies {
            let rates = |s: shared::ResourceBundle| {
                let amounts = shared::ResourceType::ALL
                    .into_iter()
                    .filter(|&kind| s.get(kind) > 0)
                    .map(|kind| format!("+{} {}", s.get(kind), kind.word()))
                    .collect::<Vec<_>>();
                if amounts.is_empty() {
                    "None".to_string()
                } else {
                    amounts.join(", ")
                }
            };
            strength.push_str(&format!(
                "\n\nProvince income per minute\nYou   {}\nRival   {}",
                rates(us),
                rates(them)
            ));
        }
        if mission.width() > 504. {
            let mut numbers = mission;
            numbers.min.x = numbers.right() - 146.;
            mission.max.x = numbers.left() - 20.;
            separator(ui, &numbers);
            let center = numbers.center();
            let p = ui.painter();
            p.text(
                center - vec2(0., 27.),
                Align2::CENTER_CENTER,
                "Starting troops",
                FontId::proportional(14.),
                GOLD_BRIGHT,
            );
            for (x, n, label) in [
                (-42., troops(world, plan, 0), "You"),
                (42., troops(world, plan, 1), "Rival"),
            ] {
                title(ui, center + vec2(x, 0.), &n.to_string(), 23., 59.);
                p.text(
                    center + vec2(x, 25.),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(14.),
                    PARCHMENT,
                );
            }
            p.text(
                center,
                Align2::CENTER_CENTER,
                "vs",
                FontId::proportional(14.),
                MUTED,
            );
            ui.interact(numbers, ui.id().with("strength"), Sense::hover())
                .on_hover_text(strength);
            controls.add_space(if b.defending { 12. } else { 16. });
        } else {
            controls.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Troops    You {}   /   Rival {}",
                        troops(world, plan, 0),
                        troops(world, plan, 1)
                    ))
                    .size(14.)
                    .color(PARCHMENT),
                )
                .on_hover_text(strength);
            });
        }
    }
    let mut notes = child(ui, "mission", mission);
    if narrow {
        notes.spacing_mut().item_spacing.y = 1.;
    }
    egui::ScrollArea::vertical()
        .id_salt(("dispatch", id, c.completed_turns, c.pending().is_some()))
        .auto_shrink([false, false])
        .show(&mut notes, |ui| {
            ui.set_width(ui.available_width());
            if let Some(f) = forecast {
                briefing(ui, &mut controls, world, data, f, order);
            } else if own {
                if let Some(path) = world.routes.moves.get(id) {
                    note(
                        ui,
                        format!(
                            "March from {} through friendly territory.",
                            world.board.provinces()[&path[0]].name
                        ),
                        PARCHMENT,
                    );
                    if gold(&mut controls, "Move army").clicked() {
                        *order = Some(Order::Move);
                    }
                } else if position.has_army(id) {
                    note(
                        ui,
                        if c.attack_used() {
                            "Attack spent. Move an army or end your turn."
                        } else {
                            "Army selected. Choose a destination on the map."
                        },
                        PARCHMENT,
                    );
                } else {
                    note(ui, "Raise an army here to open new routes.", PARCHMENT);
                }
                if !position.has_army(id) {
                    option(
                        &mut controls,
                        &format!("Recruit · {RECRUIT_COST} tribute"),
                        c.can_recruit(&world.board, id),
                        Order::Recruit,
                        order,
                    );
                }
                if !c.fortified(id) {
                    option(
                        &mut controls,
                        &format!("Fortify · {FORTIFY_COST} tribute"),
                        c.can_fortify(&world.board, id),
                        Order::Fortify,
                        order,
                    );
                } else if level < MAX_STRENGTH {
                    option(
                        &mut controls,
                        &format!("Upgrade · {IMPROVE_COST} tribute"),
                        c.can_improve(&world.board, id),
                        Order::Improve,
                        order,
                    );
                } else {
                    note(&mut controls, "Full strength", BONUS);
                }
            } else {
                note(
                    ui,
                    if c.attack_used() {
                        "Your army has already attacked this turn."
                    } else {
                        "Select a neighboring army to attack."
                    },
                    PARCHMENT,
                );
            }
            if narrow {
                if ui.available_width() >= 365. && level > 0 {
                    ui.horizontal(|ui| {
                        note(ui, &supply, BONUS);
                        ui.add_space(10.);
                        defense(ui);
                    });
                } else {
                    note(ui, &supply, BONUS);
                    defense(ui);
                }
            }
            if let Some(w) = region.wonder {
                note(
                    ui,
                    format!("{}  ·  {} each battle while held", w.name(), w.bonus()),
                    BONUS,
                );
            }
            if level > 1
                && forecast
                    .is_none_or(|f| f.battle.instant.is_none() && f.battle.deployment.is_some())
            {
                note(
                    ui,
                    format!("Defending town   ·   {}", garrison(level, age)),
                    MUTED,
                );
            }
            let bonus = reward(id);
            let prize = world.routes.prizes.get(id);
            let extra = prize
                .map(|p| format!("   ·   Card  {}", p.label()))
                .unwrap_or_default();
            note(
                ui,
                format!("{}  ·  {}{extra}", bonus.label(), bonus.description()),
                GOLD_BRIGHT,
            );
        });
}

fn separator(ui: &Ui, r: &Rect) {
    ui.painter()
        .vline(r.left() - 11., r.y_range(), (1., GOLD_DIM));
}

fn option(
    ui: &mut Ui,
    label: &str,
    check: Result<(), String>,
    request: Order,
    order: &mut Option<Order>,
) {
    let response = button(ui, label, false, check.is_ok());
    let effect = match request {
        Order::Fortify => "Adds 2 strength to this province and unlocks further upgrades.",
        Order::Improve => "Adds 1 strength to this province, up to 6.",
        _ => "",
    };
    match check {
        Err(why) => {
            response.on_hover_text(if effect.is_empty() {
                why
            } else {
                format!("{why}\n{effect}")
            });
        }
        Ok(()) if response.clicked() => *order = Some(request),
        Ok(()) if !effect.is_empty() => {
            response.on_hover_text(effect);
        }
        _ => {}
    }
}

fn gold(ui: &mut Ui, label: &str) -> Response {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::click());
    let p = ui.painter();
    p.rect_filled(
        r,
        4,
        if response.hovered() || response.has_focus() {
            GOLD_BRIGHT
        } else {
            GOLD
        },
    );
    p.rect_stroke(r.shrink(3.), 2, (1., GOLD_DIM), StrokeKind::Inside);
    let mut text = theme::display_galley(ui, label, 15., 0.22, INK_DEEP);
    if text.size().x > r.width() - 12. {
        let size = (15. * (r.width() - 12.) / text.size().x).max(11.);
        text = theme::display_galley_within(ui, label, size, 0., INK_DEEP, r.width() - 12.);
    }
    p.galley(r.center() - text.size() * 0.5, text, INK_DEEP);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn troops(world: &World, plan: &Encounter, seat: usize) -> u32 {
    let soldiers = [plan.human_troops, plan.rival_troops][seat];
    soldiers
        + plan.deployment.as_ref().map_or(0, |d| {
            d.wonders[seat]
                .iter()
                .filter(|w| w.unit().is_some_and(|kind| kind.is_military()))
                .count() as u32
        })
        + if seat == 0 && world.reserved == Some(Card::Reinforcements) {
            Card::EXTRA_TROOPS
        } else {
            0
        }
}

fn briefing(
    ui: &mut Ui,
    actions: &mut Ui,
    world: &World,
    data: &EmpireData,
    f: &Forecast,
    order: &mut Option<Order>,
) {
    let b = &f.battle;
    let e = &b.expedition;
    let run = world.run.as_ref().unwrap();
    let pending = run.campaign.pending().is_some();
    let province = |id: &str| world.board.provinces()[id].name.as_str();
    let name = province(&e.to);
    let from = province(&e.from);
    let route = if e.route == Route::Sea { "Sea" } else { "Land" };
    let annex = matches!(
        e.target,
        Target::Rival {
            annexes_empire: true,
            ..
        }
    );
    let label = match b.instant {
        Some(Instant::Claim) => "Claim province".into(),
        Some(Instant::Overrun) => "Overrun".into(),
        None if pending && !b.defending => "Fight battle".into(),
        None => format!("Fight for {name}"),
    };
    match &f.plan {
        Err(why) => {
            note(ui, why, DANGER);
            return;
        }
        Ok(None) => {
            note(
                ui,
                format!("{route} from {from}  ·  No battle"),
                GOLD_BRIGHT,
            );
            note(
                ui,
                if b.instant == Some(Instant::Claim) {
                    "Undefended. Your army moves in."
                } else {
                    "Overwhelming force. Your army moves in."
                },
                PARCHMENT,
            );
        }
        Ok(Some(plan)) => {
            let battlefield = plan.setup.map.label();
            let title = if b.defending {
                format!(
                    "{}  ·  Invasion from {from}  ·  {battlefield}",
                    data.empires[&e.attacker].name
                )
            } else {
                format!("{route} from {from}  ·  {battlefield}")
            };
            note(ui, title, GOLD_BRIGHT);
            let objective = if b.defending {
                "Capture the enemy field capital to repel the invasion."
            } else {
                plan.objective_text()
            };
            if annex {
                note(
                    ui,
                    if b.defending {
                        "Losing your capital ends the campaign."
                    } else {
                        "Victory annexes the rival empire."
                    },
                    if b.defending { DANGER } else { PARCHMENT },
                );
            }
            note(ui, objective, PARCHMENT);
            if b.defending
                && b.card.is_none()
                && world.reserved.is_none()
                && Card::ALL
                    .into_iter()
                    .any(|card| run.campaign.cards(card) > 0)
            {
                if ui.link("Choose a card for this defense").clicked() {
                    *order = Some(Order::Cards);
                }
            }
        }
    }
    if let Some(card) = b.card.or(world.reserved) {
        note(
            ui,
            format!(
                "{}  ·  {}",
                card.label(),
                card.effect(e.route == Route::Sea)
            ),
            BONUS,
        );
    }
    if gold(actions, &label).clicked() {
        *order = Some(if pending { Order::Fight } else { Order::Attack });
    }
    if b.defending && b.card.is_none() && world.reserved.is_none() {
        if button(
            actions,
            &format!("Auto defend · {}%", 100 - b.attacker_odds),
            false,
            true,
        )
        .on_hover_text(format!(
            "{}% chance of holding {name} automatically",
            100 - b.attacker_odds
        ))
        .clicked()
        {
            *order = Some(Order::Auto);
        }
    } else if world.reserved.is_some() {
        if button(actions, "Remove card", false, true).clicked() {
            *order = Some(Order::Reserve(None));
        }
    } else if !pending
        && b.instant.is_none()
        && Card::ALL
            .into_iter()
            .any(|card| run.campaign.cards(card) > 0)
    {
        if button(actions, "Choose a card", false, true).clicked() {
            *order = Some(Order::Cards);
        }
    } else if !pending {
        actions.vertical_centered(|ui| {
            ui.label(egui::RichText::new("Uses 1 attack").size(13.).color(MUTED));
        });
    }
}

/// Draw the completed orders on a read-only chart. The live controls
/// (especially Auto defend) return only after the last frame or a skip.
fn playback(ui: &mut Ui, screen: Rect, world: &mut World, data: &EmpireData) -> Option<Order> {
    use sim::conquest::Action;
    let timeline = world.playback.as_mut()?;
    let c = &world.run.as_ref()?.campaign;
    let turn = timeline.turn + 1;
    let era = timeline.era;
    let now = ui.input(|i| i.time);
    let Some(frame) = timeline.frame(now, c) else {
        world.playback = None;
        return None;
    };
    let e = frame.event();
    let who = e.before.owner(&e.from).unwrap();
    let color = atlas::color(who);
    let target = &world.board.provinces()[&e.to].name;
    let origin = &world.board.provinces()[&e.from].name;
    let mut tray = screen.shrink(12.);
    tray.min.y = tray.bottom() - 106.;
    let map = Rect::from_min_max(screen.min, pos2(screen.right(), tray.top() - 10.));
    let mut area = child(ui, "turn map", map);
    let options = routes::Routes { era, ..default() };
    world.atlas.show(
        &mut area,
        map,
        &world.board,
        frame.position(),
        &c.human,
        Some(&e.from),
        Some(&e.to),
        &options,
        |id| frame.fortified(id),
        Some(&frame),
    );
    let p = ui.painter();
    panel(p, tray);
    let inner = tray.shrink2(vec2(20., 13.));
    let nav = Rect::from_center_size(inner.right_center() - vec2(72., 0.), vec2(144., 36.));
    let marker = inner.left_center() + vec2(22., -4.);
    p.circle_filled(marker, 22., color.lerp_to_gamma(INK, 0.35));
    p.circle_stroke(marker, 22., (1., GOLD));
    atlas::crown(p, marker, 12., GOLD_BRIGHT);
    let x = marker.x + 40.;
    let label = match e.action {
        Action::March => format!("March to {target}"),
        Action::Captured if e.before.capital_of(&e.to).is_some() => format!("{target} falls"),
        Action::Captured => format!("{target} captured"),
        Action::Repelled => format!("{target} holds"),
        Action::Draw => format!("Stalemate at {target}"),
        Action::Invasion => format!("Invasion of {target}"),
    };
    let detail = if let Some(card) = e.earned {
        format!(
            "{}  ·  {} card earned",
            data.empires[who].name,
            card.label()
        )
    } else {
        format!("{}  ·  From {origin}", data.empires[who].name)
    };
    let g = theme::display_galley_within(
        ui,
        &label,
        21.,
        0.55,
        GOLD_BRIGHT,
        (nav.left() - x - 10.).max(20.),
    );
    let y = inner.top();
    p.text(
        pos2(x, y),
        Align2::LEFT_TOP,
        format!("Turn {turn}    ·    {} of {}", frame.index + 1, frame.count),
        FontId::proportional(13.),
        MUTED,
    );
    p.galley(pos2(x, y + 17.), g, GOLD_BRIGHT);
    p.text(
        pos2(x, y + 47.),
        Align2::LEFT_TOP,
        detail,
        FontId::proportional(15.),
        PARCHMENT,
    );
    let step = (inner.width() + 5.) / frame.count as f32;
    for i in 0..frame.count {
        let start = inner.left() + i as f32 * step;
        let len = step - 5.;
        let fill = if i == frame.index {
            frame.phase.min(1.)
        } else if i < frame.index {
            1.
        } else {
            0.
        };
        p.hline(start..=start + len, inner.bottom() - 1., (2., GOLD_DIM));
        p.hline(
            start..=start + len * fill,
            inner.bottom() - 1.,
            (2., GOLD_BRIGHT),
        );
    }
    let skip = button(&mut child(ui, "skip", nav), "Skip", true, true)
        .on_hover_text("Space or Esc. Turn animations can be switched off in the campaign log.")
        .clicked();
    ui.ctx().request_repaint();
    (skip || ui.input(|i| i.key_pressed(egui::Key::Space))).then_some(Order::Skip)
}
