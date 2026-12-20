use super::*;

impl MultiplayerScreen {
    pub(super) fn browser(
        &mut self,
        ui: &mut Ui,
        c: Canvas,
        net: &NetClient,
        slim: bool,
        art: &Art,
        height: f32,
    ) -> Option<Action> {
        let mut action = None;
        if !slim || !self.join_or_host {
            action = public_list(ui, c, net, art, height);
        }
        if !slim || self.join_or_host {
            let c = c.offset(if slim { 22. } else { COLUMN + 22. }, 0.);
            let s = c.scale;
            heading(
                ui,
                c.at(0., if slim { 8. } else { 25. }, CONTENT, 34.),
                "Join with a code",
                s,
                false,
            );
            if !slim {
                line(
                    ui,
                    c.at(0., 63., CONTENT, 32.),
                    "Enter the five characters shared by the host.",
                    17. * s,
                    MUTED,
                );
            }
            let join = if slim { 48. } else { 109. };
            field(
                ui,
                c.at(0., join, 322., 44.),
                "code",
                &mut self.code,
                LOBBY_CODE_CHARS,
                "ABC23",
            );
            self.code.make_ascii_uppercase();
            let code = LobbyCode::parse(&self.code);
            if action_button(
                ui,
                c.at(340., join, 184., 44.),
                "Join by code",
                art.frame,
                false,
                code.is_some(),
            ) {
                action = code.map(|code| Action::Join(code, "code"));
            }
            heading(
                ui,
                c.at(0., if slim { 110. } else { 198. }, CONTENT, 34.),
                "Host a lobby",
                s,
                false,
            );
            if !slim {
                line(
                    ui,
                    c.at(0., 239., CONTENT, 31.),
                    "Lobby name",
                    17. * s,
                    TEXT,
                );
            }
            let host = c.offset(0., if slim { 148. } else { 277. });
            field(
                ui,
                host.at(0., 0., CONTENT, 44.),
                "lobby_name",
                &mut self.lobby_name,
                MAX_NAME_CHARS,
                "Lobby name",
            );
            toggle(
                ui,
                host.at(0., if slim { 48. } else { 56. }, CONTENT, 42.),
                "Public lobby",
                &mut self.public,
                s,
            );
            let help = if self.public {
                "Anyone can find and join this lobby."
            } else {
                "Only players with the code can join."
            };
            line(
                ui,
                host.at(0., if slim { 86. } else { 99. }, CONTENT, 31.),
                help,
                16. * s,
                MUTED,
            );
            if action_button(
                ui,
                host.at(0., if slim { 120. } else { 157. }, CONTENT, 46.),
                "Create Lobby",
                art.frame,
                true,
                true,
            ) {
                action = Some(Action::Create);
            }
        }
        action
    }
}

fn public_list(ui: &mut Ui, c: Canvas, net: &NetClient, art: &Art, height: f32) -> Option<Action> {
    let s = c.scale;
    let mut action = None;
    let column = c.at(0., 0., COLUMN, BODY);
    ui.painter()
        .rect_filled(column, 0., Color32::from_black_alpha(53));
    ui.painter()
        .vline(column.right(), column.y_range(), Stroke::new(1., LINE));
    heading(ui, c.at(22., 22., 374., 38.), "Public lobbies", s, false);
    if action_button(
        ui,
        c.at(413., 22., 133., 38.),
        "Refresh",
        art.frame,
        false,
        true,
    ) {
        action = Some(Action::Refresh);
    }
    if net.lobbies.is_empty() {
        let radius = ((height - 204.) / 2.).clamp(0., 84.);
        let top = (height + 74.) / 2. - radius - 50.;
        if radius > 15. {
            theme::paint_compass_rose(
                ui.painter(),
                c.at(0., top, COLUMN, radius * 2.).center(),
                radius * s,
                0.,
            );
        }
        title(
            ui,
            c.at(24., top + radius * 2. + 12., 520., 38.),
            "No public lobbies",
            23. * s,
            PALE,
            true,
        );
        notice(
            ui,
            c.at(40., top + radius * 2. + 52., 488., 52.),
            "Host a lobby or join a friend with a code.",
            17. * s,
        );
    } else {
        scroll(
            ui,
            c.at(10., 74., 548., height - 88.),
            "public_list",
            false,
            |ui| {
                for lobby in &net.lobbies {
                    let (r, _) = ui.allocate_exact_size(vec2(548., 106.) * s, egui::Sense::hover());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let row = Canvas {
                        origin: r.min,
                        scale: s,
                    };
                    ui.painter()
                        .hline(r.x_range(), r.bottom(), Stroke::new(1., LINE));
                    title(
                        ui,
                        row.at(12., 7., 390., 30.),
                        &lobby.name,
                        20. * s,
                        PALE,
                        false,
                    );
                    line(
                        ui,
                        row.at(12., 37., 390., 26.),
                        &format!("Hosted by {}", lobby.host_name),
                        16. * s,
                        TEXT,
                    );
                    line(
                        ui,
                        row.at(12., 65., 524., 27.),
                        &format!(
                            "{}  ·  {}  ·  {}",
                            lobby.map.label(),
                            lobby.opening.label(),
                            seats_caption(lobby.humans, lobby.ai_opponents)
                        ),
                        16. * s,
                        MUTED,
                    );
                    // Bind the press to a lobby code even if the list is refreshed
                    // with a different order before the button is released.
                    let child =
                        ui.new_child(egui::UiBuilder::new().id_salt(&lobby.code).max_rect(r));
                    if action_button(
                        &child,
                        row.at(414., 19., 116., 38.),
                        "Join",
                        art.frame,
                        false,
                        true,
                    ) {
                        action = Some(Action::Join(lobby.code.clone(), "list"));
                    }
                }
            },
        );
    }
    action
}
