//! The end of a campaign. Review the political map without changing the
//! player's actual position, selected army or Continue checkpoint.
use super::*;
use crate::conquest::chronicle::{Decision, Method, Reel, Step};

fn clock(s: u64) -> String {
    if s >= 3600 {
        format!("{}h {:02}m", s / 3600, s / 60 % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn display(ui: &Ui, at: egui::Pos2, text: &str, size: f32, width: f32) {
    let g = theme::display_galley_within(ui, text, size, 0.7, GOLD_BRIGHT, width);
    ui.painter().galley(at - g.size() * 0.5, g, GOLD_BRIGHT);
}

fn banner(
    ui: &Ui,
    bar: Rect,
    run: &Run,
    data: &EmpireData,
    portrait: Option<TextureId>,
    age: &str,
) {
    let c = &run.campaign;
    let empire = &data.empires[&c.human];
    let leader = empire
        .leaders
        .iter()
        .find(|l| l.id == run.ruler.leader)
        .unwrap();
    let p = ui.painter();
    let won = c.winner() == Some(&c.human);
    let compact = bar.width() < 1020.;
    let y = bar.center().y;
    let crest = bar.left_center() + vec2(bar.height() * 0.5, 0.);
    let team = atlas::color(&c.human);
    let side = (bar.width() * 0.31).min(342.);
    let end = bar.min + vec2(side, 0.);
    p.rect_filled(bar, 0, PLAQUE);
    p.add(egui::Shape::convex_polygon(
        vec![
            bar.min,
            end,
            end + vec2(-30., bar.height()),
            bar.left_bottom(),
        ],
        team.lerp_to_gamma(INK_DEEP, 0.63),
        (1., GOLD_DIM),
    ));
    theme::paint_medallion(p, crest, bar.height() * 0.35, portrait, true);
    let x = bar.left() + bar.height();
    let w = (side - bar.height() - 24.).max(20.);
    let g = theme::display_galley_within(
        ui,
        &empire.name,
        if compact { 14. } else { 18. },
        0.45,
        GOLD_BRIGHT,
        w,
    );
    p.galley(pos2(x, y - g.size().y - 1.), g, GOLD_BRIGHT);
    let name = theme::display_galley_within(ui, &leader.name, 13., 0.25, PARCHMENT, w);
    p.galley(pos2(x, y + 3.), name, PARCHMENT);
    let size = if compact { 24. } else { 32. };
    let middle = bar.center();
    display(
        ui,
        middle + vec2(0., 9.),
        if won { "World united" } else { "Empire fallen" },
        size,
        (bar.width() - side * 2.).max(80.),
    );
    let at = middle - vec2(0., bar.height() * 0.24);
    atlas::crown(p, at, 10., if won { GOLD_BRIGHT } else { DANGER });
    for sign in [-1., 1.] {
        let tip = at + vec2(sign * 88., 0.);
        p.line_segment([at + vec2(sign * 21., 0.), tip], (1., GOLD_DIM));
        theme::paint_diamond(p, tip, 3., GOLD);
    }
    let right = bar.right() - 20.;
    let g = theme::display_galley_within(
        ui,
        age,
        if compact { 15. } else { 19. },
        0.5,
        GOLD_BRIGHT,
        side - 28.,
    );
    p.galley(pos2(right - g.size().x, y - g.size().y), g, GOLD_BRIGHT);
    let start = match c.starts {
        Starts::Historical => "Historical",
        Starts::Shuffled => "Shuffled",
    };
    p.text(
        pos2(right, y + 12.),
        Align2::RIGHT_CENTER,
        format!("Turn {}   ·   {start}", c.completed_turns + 1),
        FontId::proportional(14.),
        PARCHMENT,
    );
    p.hline(bar.x_range(), bar.bottom(), (1., GOLD));
}

fn totals(ui: &Ui, r: Rect, board: &Board, run: &Run, reel: &Reel) {
    let c = &run.campaign;
    let held = || {
        board
            .provinces()
            .keys()
            .filter(|id| c.position.owner(id) == Some(&c.human))
    };
    let seats = held()
        .filter(|id| c.position.capital_of(id).is_some())
        .count();
    let partial = run.chronicle.as_ref().is_none_or(|h| h.since.is_some());
    let land = if partial {
        ("Provinces", held().count())
    } else {
        ("Peak provinces", reel.peak)
    };
    let mut stats = vec![
        (
            "Capitals",
            format!(
                "{seats} / {}",
                board
                    .provinces()
                    .keys()
                    .filter(|id| c.position.capital_of(id).is_some())
                    .count()
            ),
        ),
        (land.0, land.1.to_string()),
        ("Wonders", c.wonders(board, &c.human).len().to_string()),
    ];
    if run.chronicle.is_some() {
        stats.push(("Battles won", format!("{} / {}", reel.wins, reel.battles)));
        stats.push(("In battle", clock(reel.seconds)));
    }
    let cell = r.width() / stats.len() as f32;
    let compact = r.height() < 70. || cell < 120.;
    let p = ui.painter();
    for (index, (label, value)) in stats.iter().enumerate() {
        let center = r.left_center() + vec2(cell * (index as f32 + 0.5), 0.);
        if index > 0 {
            p.vline(
                center.x - cell * 0.5,
                r.top() + 12. ..=r.bottom() - 12.,
                (1., GOLD_DIM),
            );
        }
        display(
            ui,
            center - vec2(0., 9.),
            value,
            if compact { 19. } else { 25. },
            cell - 6.,
        );
        p.text(
            center + vec2(0., if compact { 12. } else { 15. }),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(if compact { 12. } else { 15. }),
            MUTED,
        );
    }
}

fn headline(s: &Step, board: &Board, run: &Run, data: &EmpireData) -> String {
    let place = &board.provinces()[&s.to].name;
    let who = if s.attacker == run.campaign.human {
        "You"
    } else {
        &data.empires[&s.attacker].name
    };
    match s.result {
        Decision::Captured => {
            let verb = match s.method {
                Method::Claim => "claimed",
                Method::Overrun => "overran",
                _ => "took",
            };
            let message = format!("{who} {verb} {place}");
            match s.inherited.len() {
                0 => message,
                1 => format!("{message} and one more province"),
                n => format!("{message} and {n} more provinces"),
            }
        }
        Decision::Held if s.attacker == run.campaign.human => {
            format!("Your attack on {place} failed")
        }
        Decision::Held => format!("You held {place} against {who}"),
        Decision::Draw => format!("The battle for {place} ended in a draw"),
    }
}

fn highlights(ui: &mut Ui, r: Rect, run: &Run, reel: &mut Reel, board: &Board, data: &EmpireData) {
    let head = 45.;
    display(
        ui,
        r.center_top() + vec2(0., head / 2.),
        if r.width() < 260. {
            "Highlights"
        } else {
            "Campaign highlights"
        },
        18.,
        r.width() - 24.,
    );
    ui.painter().hline(
        r.left() + 14. ..=r.right() - 14.,
        r.top() + head,
        (1., GOLD_DIM),
    );
    let mut area = child(
        ui,
        "highlights",
        Rect::from_min_max(r.min + vec2(9., head + 7.), r.max - vec2(9., 9.)),
    );
    let steps = run.steps();
    let mut jump = None;
    egui::ScrollArea::vertical()
        .id_salt(("chronicle", run.campaign.seed))
        .auto_shrink([false, false])
        .show(&mut area, |ui| {
            let Some(history) = &run.chronicle else {
                note(
                    ui,
                    "This save has no map replay. The last log entries appear below.",
                    MUTED,
                );
                rule(ui);
                for line in run.campaign.history().iter().rev() {
                    note(ui, line, PARCHMENT);
                    ui.separator();
                }
                return;
            };
            if let Some(turn) = history.since {
                let text = format!("Replay and battle totals begin on turn {turn}.");
                note(ui, text, MUTED);
                rule(ui);
            }
            for &i in &reel.highlights {
                let s = &steps[i - 1];
                let response = highlight(ui, s, board, run, reel.cursor == i);
                if response.clicked() {
                    jump = Some(i);
                }
                response.on_hover_ui(|ui| {
                    note(ui, headline(s, board, run, data), GOLD_BRIGHT);
                    if !s.inherited.is_empty() {
                        let names = s
                            .inherited
                            .iter()
                            .map(|id| board.provinces()[id].name.as_str())
                            .collect::<Vec<_>>();
                        note(ui, names.join("  ·  "), PARCHMENT);
                    }
                });
            }
        });
    if let Some(i) = jump {
        reel.seek(steps, i);
    }
}

fn highlight(ui: &mut Ui, s: &Step, board: &Board, run: &Run, selected: bool) -> Response {
    let province = &board.provinces()[&s.to];
    let me = &run.campaign.human;
    let won = s.won(me);
    let home = run.campaign.position.capital_of(&s.to).is_some();
    let (tag, ink) = match (s.method, s.result, won) {
        (_, Decision::Draw, _) => ("Draw", MUTED),
        (Method::Claim, _, _) => ("Claimed", GOLD_BRIGHT),
        (Method::Overrun, _, true) => ("Overrun", GOLD_BRIGHT),
        (Method::Overrun, _, false) => ("Overrun", DANGER),
        (_, Decision::Held, true) => ("Held", BONUS),
        (_, _, true) => ("Captured", GOLD_BRIGHT),
        (_, _, false) => ("Lost", DANGER),
    };
    let (row, response) = ui.allocate_exact_size(vec2(ui.available_width(), 56.), Sense::click());
    let p = ui.painter();
    p.rect_filled(
        row,
        3,
        if selected {
            CARD_SELECTED
        } else if response.hovered() {
            BUTTON_HOVER
        } else {
            INK_DEEP
        },
    );
    if selected {
        p.rect_stroke(row, 3, (1., GOLD), StrokeKind::Inside);
    }
    let icon = row.left_center() + vec2(17., 0.);
    if home {
        atlas::crown(p, icon, 8., ink);
    } else {
        theme::paint_diamond(p, icon, 4., ink);
    }
    let x = row.left() + 32.;
    let g =
        theme::display_galley_within(ui, &province.name, 15., 0.3, PARCHMENT, row.width() - 42.);
    p.galley(pos2(x, row.top() + 7.), g, PARCHMENT);
    let detail = match s.method {
        Method::Fought(seconds) => format!("  ·  {}", clock(seconds)),
        Method::Automatic => "  ·  Auto".into(),
        _ => String::new(),
    };
    p.text(
        pos2(x, row.bottom() - 15.),
        Align2::LEFT_CENTER,
        format!("Turn {}  ·  {tag}{detail}", s.turn),
        FontId::proportional(13.),
        ink,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn timeline(ui: &mut Ui, r: Rect, run: &Run, reel: &mut Reel, board: &Board, data: &EmpireData) {
    let steps = run.steps();
    let step = reel.cursor.checked_sub(1).map(|i| &steps[i]);
    let title = if let Some(s) = step {
        format!("Turn {}   ·   {}", s.turn, headline(s, board, run, data))
    } else if steps.is_empty() {
        "Final territories".into()
    } else if let Some(start) = run.chronicle.as_ref().and_then(|h| h.since) {
        format!("Turn {start}   ·   Recording begins")
    } else {
        "Turn 1   ·   The founding empires".into()
    };
    display(
        ui,
        if steps.is_empty() {
            r.center()
        } else {
            r.center_top() + vec2(0., 20.)
        },
        &title,
        16.,
        r.width() - 18.,
    );
    if steps.is_empty() {
        return;
    }
    let playing = reel.playing;
    let end = reel.cursor == steps.len();
    let label = if playing {
        "Pause"
    } else if end {
        "Replay"
    } else {
        "Play"
    };
    let play = Rect::from_min_size(r.left_bottom() + vec2(12., -42.), vec2(87., 32.));
    let finish = play.translate(vec2(r.width() - play.width() - 24., 0.));
    if button(&mut child(ui, "play", play), label, false, true).clicked() {
        if end {
            reel.seek(steps, 0);
        }
        reel.playing = !playing;
    }
    if button(&mut child(ui, "last", finish), "End", false, !end).clicked() {
        reel.seek(steps, steps.len());
    }
    let track = Rect::from_min_max(
        play.right_top() + vec2(14., 0.),
        finish.left_bottom() - vec2(14., 0.),
    );
    let slider = ui
        .interact(
            track.expand2(vec2(6., 0.)),
            ui.id().with("seek"),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let pos = |x: f32| {
        (((x - track.left()) / track.width()).clamp(0., 1.) * steps.len() as f32).round() as usize
    };
    if slider.clicked() || slider.dragged() {
        if let Some(at) = slider.interact_pointer_pos() {
            reel.seek(steps, pos(at.x));
        }
    }
    if let Some(pt) = slider.hover_pos() {
        let i = pos(pt.x);
        if i > 0 {
            let s = &steps[i - 1];
            slider.on_hover_text(format!(
                "Turn {}   ·   {}",
                s.turn,
                headline(s, board, run, data)
            ));
        }
    }
    let at =
        |i: usize| track.left_center() + vec2(track.width() * i as f32 / steps.len() as f32, 0.);
    let p = ui.painter();
    p.hline(track.x_range(), track.center().y, (2., GOLD_DIM));
    p.line_segment([at(0), at(reel.cursor)], (3., GOLD_BRIGHT));
    for &i in &reel.highlights {
        theme::paint_diamond(p, at(i), 4., GOLD);
    }
    theme::paint_diamond(p, at(reel.cursor), 9., INK_DEEP);
    theme::paint_diamond(p, at(reel.cursor), 7., GOLD_BRIGHT);
}

pub(super) fn show(
    ui: &mut Ui,
    screen: Rect,
    world: &mut World,
    data: &EmpireData,
    portrait: Option<TextureId>,
    error: Option<&str>,
) -> Option<Order> {
    let run = world.run.as_ref().unwrap();
    let reel = world.recap.as_mut().unwrap();
    let small = screen.height() < 680. || screen.width() < 950.;
    let pad = if small { 8. } else { 16. };
    let mut bar = screen;
    bar.max.y = bar.top() + if small { 64. } else { 88. };
    let (age, _) = battle_ages(&world.tree, run.campaign.completed_turns);
    banner(ui, bar, run, data, portrait, &age.name);
    let mut body = screen.shrink(pad);
    body.min.y = bar.bottom() + pad;
    if let Some(reason) = error.or(world.warning.as_deref()) {
        let mut warning = child(ui, "warning", body);
        note(&mut warning, reason, DANGER);
        body.min.y = warning.min_rect().bottom() + pad;
    }
    let mut actions = body;
    actions.min.y = body.bottom() - 36.;
    body.max.y = actions.top() - pad;
    let mut side = body;
    side.min.x = side.right()
        - (body.width() * 0.245)
            .clamp(224., 380.)
            .min(body.width() * 0.38);
    body.max.x = side.left() - pad;
    for rect in [body, side] {
        ui.painter().rect_filled(rect, 3, PLAQUE);
        ui.painter()
            .rect_stroke(rect, 3, (1., GOLD_DIM), StrokeKind::Inside);
    }
    let mut controls = body;
    controls.min.y = controls.bottom() - if run.steps().is_empty() { 44. } else { 86. };
    let mut stats = body;
    stats.max.y = stats.top() + if small { 58. } else { 76. };
    let map = Rect::from_min_max(stats.left_bottom(), controls.right_top()).shrink(1.);
    if ui.is_enabled() {
        reel.advance(run.steps(), ui.input(|i| i.time));
        if reel.playing {
            ui.ctx().request_repaint();
        }
    }
    totals(ui, stats, &world.board, run, reel);
    highlights(ui, side, run, reel, &world.board, data);
    timeline(ui, controls, run, reel, &world.board, data);
    if map.is_positive() {
        world.atlas.review(ui, map, &world.board, run, reel, data);
    }
    let mut order = None;
    let mut footer = child(ui, "review actions", actions);
    let buttons = [
        ("Review map", Order::Review),
        ("Save", Order::Save),
        ("Load", Order::Load),
        ("Main menu", Order::Menu),
        ("New campaign", Order::NewCampaign),
    ];
    footer.columns(buttons.len(), |cols| {
        for (column, (label, request)) in cols.iter_mut().zip(buttons) {
            if button(column, label, request == Order::NewCampaign, true).clicked() {
                order = Some(request);
            }
        }
    });
    order
}
