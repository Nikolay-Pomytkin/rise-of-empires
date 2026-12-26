use super::*;
use crate::ui::play_menu::rules as custom;
use crate::ui::{chat, match_settings, minimap};

pub(super) fn header(ui: &Ui, c: Canvas, lobby: &LobbyInfo, slim: bool) {
    let s = c.scale;
    let (name, status, code, copy) = if slim {
        (
            c.at(18., 51., 532., 43.),
            c.at(22., 13., 151., 36.),
            c.at(380., 13., 89., 36.),
            c.at(470., 13., 77., 34.),
        )
    } else {
        (
            c.at(22., 20., 375., 27.),
            c.at(22., 45., 375., 20.),
            c.at(906., 20., 110., 44.),
            c.at(1022., 24., 91., 36.),
        )
    };
    title(
        ui,
        name,
        &lobby.name,
        if slim { 25. } else { 20. } * s,
        PALE,
        slim,
    );
    ui.interact(name, ui.id().with("lobby_name"), egui::Sense::hover())
        .on_hover_text(&lobby.name);
    line(
        ui,
        status,
        if lobby.public {
            "Public lobby"
        } else {
            "Private lobby"
        },
        16. * s,
        MUTED,
    );
    ui.painter().text(
        code.center(),
        Align2::CENTER_CENTER,
        &lobby.code.0,
        FontId::monospace(if slim { 21. } else { 24. } * s),
        PALE,
    );
    if action_button(ui, copy, "Copy", None, false, true) {
        ui.ctx().copy_text(lobby.code.0.clone());
    }
}

impl MultiplayerScreen {
    pub(super) fn lobby(
        &mut self,
        ui: &mut Ui,
        c: Canvas,
        net: &NetClient,
        lobby: &LobbyInfo,
        empires: &EmpireData,
        art: &Art,
        slim: bool,
        height: f32,
    ) -> Option<Action> {
        let mut action = None;
        let s = c.scale;
        let left = c.offset(22., 0.);
        if !slim || self.tab == LobbyTab::Players {
            let column = c.at(0., 0., COLUMN, BODY);
            ui.painter()
                .rect_filled(column, 0., Color32::from_black_alpha(53));
            ui.painter()
                .vline(column.right(), column.y_range(), Stroke::new(1., LINE));

            roster(ui, left, net, lobby, empires);
            if let Some(seat) = net.seat() {
                let mine = &seat.choice;
                let ruler = mine
                    .leader
                    .as_ref()
                    .and_then(|id| empires.get_leader(id))
                    .filter(|(empire, _)| Some(&empire.id) == mine.empire.as_ref());
                let summary = left.offset(0., 184.);
                let pick = if let Some((empire, leader)) = ruler {
                    art.summary(ui, summary, empire, leader)
                } else {
                    action_button(
                        ui,
                        summary.at(0., 14., CONTENT, 58.),
                        "Choose Empire & Leader",
                        art.frame,
                        false,
                        true,
                    )
                };
                if pick && !lobby.in_match {
                    let mut draft = GameSetupData::default();
                    if let Some((empire, leader)) = ruler {
                        draft.select_empire(empire.id.clone());
                        draft.select_leader(leader.id.clone());
                    } else if let Some(empire) = empires
                        .all_empires()
                        .into_iter()
                        .find(|e| !e.leaders.is_empty())
                    {
                        draft.select_empire(empire.id.clone());
                        draft.select_leader(empire.leaders[0].id.clone());
                    }
                    self.picker = Some(draft);
                }
                line(
                    ui,
                    left.at(0., 283., 169., 42.),
                    "Your colour",
                    18. * s,
                    TEXT,
                );
                let mut choice = mine.clone();
                available_colors(
                    ui,
                    left.at(175., 283., 349., 42.),
                    &mut choice.colour,
                    |colour| {
                        !lobby.in_match
                            && !lobby
                                .seats
                                .iter()
                                .any(|seat| seat.player != net.you && seat.choice.colour == colour)
                    },
                );
                if choice != *mine {
                    action = Some(Action::Seat(choice));
                }
            }
        }
        if !slim || self.tab == LobbyTab::Chat {
            let top = if slim { 10. } else { 332. };
            heading(ui, left.at(0., top, CONTENT, 30.), "Chat", s, false);
            scroll(
                ui,
                left.at(0., top + 35., CONTENT, height - top - 99.),
                "history",
                true,
                |ui| {
                    if net.chat.is_empty() {
                        ui.label(
                            egui::RichText::new("No messages yet")
                                .size(15. * s)
                                .color(MUTED),
                        );
                    }
                    ui.spacing_mut().item_spacing.y = 2.;
                    for message in &net.chat {
                        let colour = lobby
                            .seats
                            .iter()
                            .find(|seat| seat.player == message.from)
                            .map_or(MUTED, |seat| rgb(seat.choice.colour));
                        chat::paint_line(ui, message, colour, 1., 16. * s);
                    }
                },
            );
            let id = egui::Id::new("lobby_chat_input");
            let r = left.at(0., height - 56., CONTENT, 38.);
            let mut entry = ui.new_child(egui::UiBuilder::new().max_rect(r));

            entry.style_mut().override_font_id = Some(FontId::proportional(16. * s));
            if let Some(text) = chat::chat_field(
                &mut entry,
                &mut self.chat,
                id,
                "Message everyone, then press Enter",
            ) {
                ui.memory_mut(|memory| memory.request_focus(id));
                action = Some(Action::Say(text));
            }
        }
        if !slim || self.tab == LobbyTab::Settings {
            let right = c.offset(if slim { 22. } else { COLUMN + 22. }, 0.);
            let host = net.is_host() && !lobby.in_match;
            let settings = if self.show_rules {
                let mut settings = lobby.settings;
                custom::panel(
                    ui,
                    right.offset(0., 14.),
                    &mut settings.rules,
                    settings.victory,
                    host,
                    &mut self.show_rules,
                );
                settings
            } else {
                let settings = rules(ui, right, lobby, host, &mut self.previews);
                custom::open(
                    ui,
                    right.offset(0., 460.),
                    settings.rules,
                    &mut self.show_rules,
                );
                settings
            };
            if host && settings != lobby.settings {
                action = Some(Action::Settings(settings));
            }
        }
        action
    }
}

fn roster(ui: &mut Ui, c: Canvas, net: &NetClient, lobby: &LobbyInfo, empires: &EmpireData) {
    let s = c.scale;
    let count = lobby.seats.len() as u8;
    heading(ui, c.at(0., 9., CONTENT, 30.), "Players", s, false);
    let n = lobby.settings.ai_opponents;
    let summary = if n > 0 {
        format!(
            "{}  ·  {}",
            seats_caption(count, n),
            lobby.settings.difficulty.label()
        )
    } else {
        seats_caption(count, n)
    };
    line(ui, c.at(0., 148., CONTENT, 30.), &summary, 16. * s, MUTED);
    scroll(ui, c.at(0., 40., CONTENT, 108.), "roster", false, |ui| {
        for seat in &lobby.seats {
            let (r, response) =
                ui.allocate_exact_size(vec2(CONTENT, 36.) * s, egui::Sense::hover());
            let row = Canvas {
                origin: r.min,
                scale: s,
            };
            let p = ui.painter();
            let me = net.you == seat.player;
            if me {
                p.rect_filled(r, 2., GOLD.gamma_multiply(0.09));
            }
            theme::paint_diamond(
                p,
                r.left_center() + vec2(13. * s, 0.),
                7. * s,
                rgb(seat.choice.colour),
            );
            let empire = seat
                .choice
                .empire
                .as_ref()
                .and_then(|id| empires.get_empire(id));
            let empire_name = empire.map_or("No empire yet", |e| &e.name);
            let leader = empire.and_then(|e| {
                e.leaders
                    .iter()
                    .find(|l| seat.choice.leader.as_ref() == Some(&l.id))
            });
            let role = match (seat.player == lobby.host, me) {
                (true, true) => "Host · You",
                (true, false) => "Host",
                (false, true) => "You",
                _ => "",
            };
            line(ui, row.at(29., 0., 178., 36.), &seat.name, 17. * s, TEXT);
            line(ui, row.at(213., 0., 94., 36.), role, 15. * s, GOLD);
            let (status, ink) = if seat.connected {
                (empire_name, MUTED)
            } else {
                ("Reconnecting…", palette::DANGER)
            };
            line(ui, row.at(310., 0., 202., 36.), status, 16. * s, ink);
            p.hline(r.x_range(), r.bottom(), Stroke::new(1., LINE));
            response.on_hover_text(format!(
                "{} · {}{}",
                seat.name,
                empire_name,
                leader.map_or_else(String::new, |l| format!(" · {}", l.name))
            ));
        }
    });
}

fn rules(
    ui: &Ui,
    c: Canvas,
    lobby: &LobbyInfo,
    host: bool,
    previews: &mut Previews,
) -> LobbySettings {
    let s = c.scale;
    let mut settings = lobby.settings;
    let p = ui.painter();
    let map = c.at(0., 8., 178., 178.);
    if ui.is_rect_visible(map) {
        // The server rolls a seed only at StartMatch. Show an example from
        // the real generator with the current opening, player count and colours.
        const SAMPLE_SEED: u64 = 43;
        let players = lobby.seats.len() as u8 + settings.ai_opponents;
        let (texture, starts) = match_settings::preview_for_players(
            ui.ctx(),
            previews,
            settings.map,
            SAMPLE_SEED,
            players,
            settings.opening,
        );
        let mut rose = p.clone();
        rose.multiply_opacity(0.35);
        theme::paint_compass_rose(&rose, map.center(), 89. * s, 0.);
        minimap::paint_preview(
            p,
            map,
            texture.id(),
            starts,
            &protocol::match_colours(&lobby.seats),
        );
    }
    if host {
        for (x, by, name) in [(188., -1, "Previous map"), (482., 1, "Next map")] {
            let r = c.at(x, 24., 42., 44.);
            let response = button(ui, r, name).on_hover_text(name);
            if response.clicked() {
                let maps = MapKind::CHOICES;
                let i = maps
                    .iter()
                    .position(|m| *m == settings.map)
                    .unwrap_or_default();
                settings.map = maps[(i as i32 + by).rem_euclid(maps.len() as i32) as usize];
            }
            let mid = r.center() + vec2(4. * by as f32 * s, 0.);
            for dy in [-9., 9.] {
                p.line_segment(
                    [mid, mid + vec2(-8. * by as f32, dy) * s],
                    Stroke::new(2. * s, if response.hovered() { PALE } else { GOLD }),
                );
            }
        }
    }
    title(
        ui,
        c.at(231., 24., 250., 44.),
        settings.map.label(),
        23. * s,
        PALE,
        true,
    );
    notice(
        ui,
        c.at(190., 69., 334., 62.),
        settings.map.describe(),
        16. * s,
    );
    notice(
        ui,
        c.at(186., 136., 338., 40.),
        "Sample map · Terrain changes each match",
        14. * s,
    );
    let free = MAX_PLAYERS.saturating_sub(lobby.seats.len() as u8);
    let options = Opening::ALL.map(|o| (o, o.label(), o.describe()));
    let counts: Vec<_> = (0..=free)
        .map(|n| (n, n.to_string(), format!("{n} computer opponents")))
        .collect();
    let levels = AiDifficulty::ALL.map(|d| (d, d.label(), d.describe()));
    let victories = VictoryCondition::ALL.map(custom::victory_option);
    for (y, name) in [(193., "Opening"), (239., "Computers"), (285., "Difficulty")] {
        line(ui, c.at(0., y, 154., 37.), name, 18. * s, TEXT);
    }
    let solo = lobby.seats.len() == 1 && settings.ai_opponents == 0;
    let heading_text = if solo && settings.victory == VictoryCondition::Classic {
        "Victory · Classic needs a rival"
    } else {
        "Victory"
    };
    heading(ui, c.at(0., 332., CONTENT, 27.), heading_text, s, false);
    let opening = c.at(159., 193., 365., 37.);
    let computers = c.at(159., 239., 365., 37.);
    let difficulty = c.at(159., 285., 365., 37.);
    let victory = c.at(0., 366., CONTENT, 37.);
    if host {
        segments(ui, opening, &options, &mut settings.opening, true);
        segments(ui, computers, &counts, &mut settings.ai_opponents, true);
        segments(ui, difficulty, &levels, &mut settings.difficulty, true);
        segments(ui, victory, &victories, &mut settings.victory, true);
        custom::allow_victory(&mut settings.rules, settings.victory);
    } else {
        for (r, word, hint) in [
            (
                opening,
                settings.opening.label(),
                settings.opening.describe(),
            ),
            (
                computers,
                &settings.ai_opponents.to_string(),
                "Computer opponents",
            ),
            (
                difficulty,
                settings.difficulty.label(),
                settings.difficulty.describe(),
            ),
        ] {
            line(ui, r, word, 18. * s, PALE);
            ui.interact(r, ui.id().with(hint), egui::Sense::hover())
                .on_hover_text(hint);
        }
        line(ui, victory, settings.victory.label(), 18. * s, PALE);
        ui.interact(victory, ui.id().with("victory"), egui::Sense::hover())
            .on_hover_text(custom::victory_option(settings.victory).2);
        line(
            ui,
            c.at(121., 366., 403., 37.),
            settings.victory.describe(),
            16. * s,
            MUTED,
        );
    }
    for (i, (name, value, hint)) in [
        (
            "Building requirements",
            &mut settings.requirements,
            "Some buildings and wonders require other buildings or an army.",
        ),
        (
            "Goals",
            &mut settings.goals,
            "Reaching goals such as founding three cities pays rewards.",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let r = custom::toggle_rect(c, 410., i);
        p.hline(r.x_range(), r.top(), Stroke::new(1., LINE));
        if host {
            toggle(ui, r, name, value, s).on_hover_text(hint);
        } else {
            line(ui, r, name, 18. * s, TEXT);
            line(
                ui,
                Rect::from_min_size(r.right_center() - vec2(46., 22.) * s, vec2(46., 44.) * s),
                if *value { "On" } else { "Off" },
                18. * s,
                PALE,
            );
            ui.interact(r, ui.id().with(name), egui::Sense::hover())
                .on_hover_text(hint);
        }
    }
    settings
}
