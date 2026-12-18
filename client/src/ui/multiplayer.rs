//! Multiplayer screen
//!
//! Three steps on one screen, following the connection (`crate::net`):
//! connect to a server, find or host a lobby, then wait in it until the host
//! starts the match.
//!
//! The server is the game's own (`net::DEFAULT_SERVER_URL`), whose address
//! the player never needs to see; "Play on another server" shows the field
//! for one of their own.

use bevy::ecs::system::{NonSend, NonSendMut};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use protocol::{
    ClientMessage, LobbyCode, LobbyInfo, LobbySettings, LOBBY_CODE_CHARS, MAX_NAME_CHARS,
};
use shared::{AiDifficulty, VictoryCondition, MAX_PLAYERS};
use sim::EmpireData;

use super::account_panel::{invite_to_sign_in, AccountPanel};
use super::theme::{self, palette};
use crate::account::Account;
use crate::game_state::GameState;
use crate::net::{is_official, NetClient, Status, DEFAULT_SERVER_URL};
use crate::render::{TEAM_NAMES, TEAM_RGB};
use crate::settings::Settings;
use crate::telemetry::Telemetry;

const WIDTH: f32 = 560.0;
const FIELD_HEIGHT: f32 = 30.0;
const SMALL_BUTTON: egui::Vec2 = egui::vec2(110.0, 32.0);
const WIDE_BUTTON: egui::Vec2 = egui::vec2(260.0, 46.0);
const CHIP: egui::Vec2 = egui::vec2(40.0, 40.0);
const GAP: f32 = 8.0;

/// What the player has typed on this screen.
#[derive(Resource, Default)]
pub struct MultiplayerScreen {
    name: String,
    /// The address of a server of the player's own.
    server: String,
    /// Whether they play on one ("Play on another server"), and so are
    /// shown its address. The game's own needs none.
    other_server: bool,
    code: String,
    lobby_name: String,
    public: bool,
    /// The line of chat being typed in the lobby.
    chat: String,
}

/// Fill the form from what the player used last time.
pub fn open_multiplayer_screen(
    mut screen: ResMut<MultiplayerScreen>,
    settings: Res<Settings>,
    net: NonSend<NetClient>,
    mut telemetry: ResMut<Telemetry>,
) {
    fill_from(&mut screen, &settings);
    telemetry.push_lobby("open_screen", net.lobbies.len(), "");
}

fn fill_from(screen: &mut MultiplayerScreen, settings: &Settings) {
    if screen.name.is_empty() {
        screen.name = settings.player_name.clone();
    }
    // Only another server is remembered, and then shown again.
    if screen.server.is_empty() {
        screen.server = settings.server_url.clone();
        screen.other_server = !screen.server.is_empty();
    }
}

/// The address to connect to: the game's own server, unless the player
/// has chosen another.
fn server_address(screen: &MultiplayerScreen) -> &str {
    if screen.other_server {
        screen.server.trim()
    } else {
        DEFAULT_SERVER_URL
    }
}

/// What is kept of the address for next time: nothing for the game's own,
/// so a later build can move it.
fn remembered(address: &str) -> String {
    if is_official(address) {
        String::new()
    } else {
        address.trim().to_owned()
    }
}

pub fn ui_multiplayer(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<GameState>>,
    mut net: NonSendMut<NetClient>,
    mut screen: ResMut<MultiplayerScreen>,
    mut settings: ResMut<Settings>,
    empires: Option<Res<EmpireData>>,
    (mut account, mut panel): (ResMut<Account>, ResMut<AccountPanel>),
    mut telemetry: ResMut<Telemetry>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    theme::paint_atlas_backdrop(ctx);
    let no_empires = EmpireData::default();
    let empires = empires.as_deref().unwrap_or(&no_empires);

    egui::Area::new(egui::Id::new("multiplayer"))
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                let lobby = net.lobby.clone();
                let (title, subtitle) = match (&lobby, net.status) {
                    (Some(lobby), _) if net.is_host() => {
                        (lobby.name.as_str(), "Begin when everyone is here")
                    }
                    (Some(lobby), _) => (lobby.name.as_str(), "Waiting for the host to begin"),
                    (None, Status::Online) => ("Multiplayer", "Join a lobby or host your own"),
                    (None, _) => ("Multiplayer", "Play with others online"),
                };
                theme::paint_heading(ui, title, subtitle);
                ui.add_space(20.0);

                let plaque = theme::plaque_frame().show(ui, |ui| {
                    ui.set_width(WIDTH);
                    ui.spacing_mut().item_spacing.y = GAP;
                    // Rows read from the left, inside a centred plaque.
                    ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                        match (&lobby, net.status) {
                            (Some(lobby), _) => {
                                lobby_view(ui, &mut net, lobby, empires, &mut screen.chat)
                            }
                            (None, Status::Online) => {
                                browser(ui, &mut net, &mut screen, &mut telemetry)
                            }
                            (None, _) => {
                                connect_form(ui, &mut net, &mut screen, &mut settings);
                                // A guest on the game's own server, whose
                                // matches go to their history, is asked to
                                // sign in.
                                if !screen.other_server
                                    && settings.match_history
                                    && account.suggest_sign_in()
                                {
                                    ui.add_space(10.0);
                                    if invite_to_sign_in(ui, !panel.is_open()) {
                                        panel.open_to_sign_in(&mut account);
                                    }
                                }
                            }
                        }
                    });
                    if let Some(notice) = net.notice.as_deref() {
                        ui.add_space(4.0);
                        ui.vertical_centered(|ui| {
                            ui.colored_label(palette::DANGER, notice);
                            // The browser game is updated by loading it
                            // again; a desktop one has to be fetched.
                            if cfg!(not(target_arch = "wasm32")) && notice == crate::net::OUTDATED {
                                ui.add_space(6.0);
                                let size = egui::vec2(260.0, 34.0);
                                if theme::atlas_button(ui, "Get the latest version", size, true)
                                    .on_hover_text("Opens its page in your browser.")
                                    .clicked()
                                {
                                    ui.ctx().open_url(egui::OpenUrl::new_tab(
                                        crate::update::DOWNLOAD_URL,
                                    ));
                                }
                            }
                        });
                    }
                });
                theme::paint_plaque_ornaments(ui.painter(), plaque.response.rect);

                ui.add_space(18.0);
                if lobby.is_some() {
                    if theme::atlas_button(ui, "Leave Lobby", egui::vec2(160.0, 38.0), true)
                        .clicked()
                    {
                        net.notice = None;
                        telemetry.push_lobby("leave_before_start", net.lobbies.len(), "");
                        net.send(ClientMessage::LeaveLobby);
                    }
                } else if theme::atlas_button(ui, "Back", egui::vec2(160.0, 38.0), true).clicked() {
                    // Entering the main menu closes the connection.
                    next_state.set(GameState::MainMenu);
                }
            });
        });
}

/// Step one: who you are, and, for a server of the player's own, its
/// address.
fn connect_form(
    ui: &mut egui::Ui,
    net: &mut NetClient,
    screen: &mut MultiplayerScreen,
    settings: &mut Settings,
) {
    let connecting = net.status == Status::Connecting;
    field(ui, "Your name", &mut screen.name, MAX_NAME_CHARS, "Ada");
    if screen.other_server {
        field(
            ui,
            "Server",
            &mut screen.server,
            200,
            "wss://example.org/ws",
        );
    }
    ui.add_space(6.0);
    ui.vertical_centered(|ui| {
        let address = server_address(screen).to_owned();
        let ready = !connecting
            && !screen.name.trim().is_empty()
            && (address.starts_with("ws://") || address.starts_with("wss://"));
        let label = if connecting {
            "Connecting..."
        } else {
            "Connect"
        };
        let about = if screen.other_server {
            format!("Connects to {address}")
        } else {
            format!("Connects to the game's own server ({address})")
        };
        if theme::atlas_button_primary(ui, label, WIDE_BUTTON, ready)
            .on_hover_text(about)
            .clicked()
        {
            settings.player_name = screen.name.trim().to_owned();
            settings.server_url = remembered(&address);
            net.connect(&address, &screen.name);
        }
        if screen.other_server
            && !connecting
            && !screen.server.trim().is_empty()
            && !ready
            && !screen.name.trim().is_empty()
        {
            caption(ui, "A server address starts with ws:// or wss://");
        }
        ui.add_space(2.0);
        let switch = if screen.other_server {
            "Play on the game's own server"
        } else {
            "Play on another server"
        };
        if quiet_link(ui, switch, !connecting).clicked() {
            screen.other_server = !screen.other_server;
        }
    });
}

/// A small line of text to click, for a choice few need.
fn quiet_link(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    let words = egui::RichText::new(text)
        .size(13.0)
        .underline()
        .color(palette::PARCHMENT_DIM);
    let response = ui.add_enabled(enabled, egui::Button::new(words).frame(false));
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Step two: join by code, host, or pick from the public lobbies.
fn browser(
    ui: &mut egui::Ui,
    net: &mut NetClient,
    screen: &mut MultiplayerScreen,
    telemetry: &mut Telemetry,
) {
    section(ui, "Join with a code");
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut screen.code)
                .char_limit(LOBBY_CODE_CHARS)
                .hint_text("ABC23")
                .vertical_align(egui::Align::Center)
                .desired_width(120.0)
                .min_size(egui::vec2(120.0, FIELD_HEIGHT)),
        );
        screen.code = screen.code.to_ascii_uppercase();
        let code = LobbyCode::parse(&screen.code);
        if theme::atlas_button(ui, "Join", SMALL_BUTTON, code.is_some()).clicked() {
            if let Some(code) = code {
                net.notice = None;
                telemetry.push_lobby("join", net.lobbies.len(), "code");
                net.send(ClientMessage::JoinLobby { code });
            }
        }
    });

    ui.add_space(10.0);
    section(ui, "Host a lobby");
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut screen.lobby_name)
                .char_limit(MAX_NAME_CHARS)
                .hint_text("Lobby name")
                .vertical_align(egui::Align::Center)
                .desired_width(220.0)
                .min_size(egui::vec2(220.0, FIELD_HEIGHT)),
        );
        ui.checkbox(&mut screen.public, "Public")
            .on_hover_text("Show this lobby in the list below, for anyone to join");
        if theme::atlas_button(ui, "Create", SMALL_BUTTON, true).clicked() {
            net.notice = None;
            telemetry.push_lobby(
                "create",
                net.lobbies.len(),
                if screen.public { "public" } else { "private" },
            );
            net.send(ClientMessage::CreateLobby {
                name: screen.lobby_name.trim().to_owned(),
                public: screen.public,
                settings: LobbySettings {
                    ai_opponents: 1,
                    ..LobbySettings::default()
                },
            });
        }
    });

    ui.add_space(10.0);
    section(ui, "Public lobbies");
    if net.lobbies.is_empty() {
        caption(
            ui,
            "None open right now. Host one, or join a friend's by code.",
        );
    }
    let mut join = None;
    egui::ScrollArea::vertical()
        .max_height(200.0)
        .show(ui, |ui| {
            for lobby in &net.lobbies {
                ui.horizontal(|ui| {
                    ui.set_width(WIDTH);
                    ui.vertical(|ui| {
                        ui.set_width(WIDTH - SMALL_BUTTON.x - 2.0 * GAP);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(egui::RichText::new(&lobby.name).strong());
                        caption(ui, &format!("Hosted by {}", lobby.host_name));
                        caption(
                            ui,
                            &format!(
                                "{} · {} · {}",
                                lobby.map.label(),
                                lobby.opening.label(),
                                seats_caption(lobby.humans, lobby.ai_opponents)
                            ),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::atlas_button(ui, "Join", SMALL_BUTTON, true).clicked() {
                            join = Some(lobby.code.clone());
                        }
                    });
                });
            }
        });
    if let Some(code) = join {
        net.notice = None;
        telemetry.push_lobby("join", net.lobbies.len(), "list");
        net.send(ClientMessage::JoinLobby { code });
    }
}

/// Maximum visible height of the lobby’s scrollable chat history.
const LOBBY_CHAT_HEIGHT: f32 = 96.0;

/// Everyone chooses their own empire and colour. The host sets the match rules.
fn lobby_view(
    ui: &mut egui::Ui,
    net: &mut NetClient,
    lobby: &LobbyInfo,
    empires: &EmpireData,
    draft: &mut String,
) {
    // Keep Start and Leave within reach even in a full eight-player lobby.
    egui::ScrollArea::vertical()
        .id_salt("lobby_options")
        .max_height((ui.ctx().viewport_rect().height() - 320.0).max(160.0))
        .show(ui, |ui| {
            ui.set_width(WIDTH);
            lobby_options(ui, net, lobby, empires, draft);
        });
    ui.add_space(8.0);
    ui.vertical_centered(|ui| {
        if lobby.in_match {
            caption(ui, "The match is under way");
        } else if net.is_host() {
            if theme::atlas_button_primary(ui, "Start Match", WIDE_BUTTON, true).clicked() {
                net.notice = None;
                net.send(ClientMessage::StartMatch);
            }
        } else {
            caption(ui, "Only the host can change the match and start it");
        }
    });
}

fn lobby_options(
    ui: &mut egui::Ui,
    net: &mut NetClient,
    lobby: &LobbyInfo,
    empires: &EmpireData,
    draft: &mut String,
) {
    let host = net.is_host();
    let mine = net
        .seat()
        .map(|seat| seat.choice.clone())
        .unwrap_or_default();

    ui.horizontal(|ui| {
        section(ui, "Code");
        ui.label(
            egui::RichText::new(&lobby.code.0)
                .monospace()
                .size(22.0)
                .color(palette::GOLD_BRIGHT),
        );
        if ui.small_button("Copy").clicked() {
            ui.ctx().copy_text(lobby.code.0.clone());
        }
        caption(
            ui,
            if lobby.public {
                "Listed publicly"
            } else {
                "Share it to invite players"
            },
        );
    });

    ui.add_space(6.0);
    section(ui, "Players");
    for seat in &lobby.seats {
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(egui::vec2(16.0, 18.0), egui::Sense::hover());
            theme::paint_diamond(ui.painter(), dot.center(), 6.0, palette::INK_DEEP);
            theme::paint_diamond(ui.painter(), dot.center(), 4.5, rgb(seat.choice.colour));
            let mut name = seat.name.clone();
            if seat.player == net.you {
                name.push_str(" (you)");
            }
            ui.label(egui::RichText::new(name).strong());
            let empire = seat
                .choice
                .empire
                .as_ref()
                .and_then(|id| empires.get_empire(id))
                .map_or("No empire yet", |empire| empire.name.as_str());
            caption(ui, empire);
            if seat.player == lobby.host {
                ui.colored_label(palette::GOLD, "Host");
            }
            if !seat.connected {
                ui.colored_label(palette::DANGER, "Reconnecting");
            }
        });
    }
    let computers = lobby.settings.ai_opponents;
    if computers > 0 {
        caption(
            ui,
            &format!(
                "and {computers} computer opponent{} ({})",
                if computers == 1 { "" } else { "s" },
                lobby.settings.difficulty.label()
            ),
        );
    }

    // What the players say to each other, in the lobby and in its match.
    ui.add_space(6.0);
    section(ui, "Chat");
    if net.chat.is_empty() {
        caption(ui, "Nothing said yet");
    } else {
        egui::ScrollArea::vertical()
            .id_salt("lobby_chat")
            .max_height(LOBBY_CHAT_HEIGHT)
            .stick_to_bottom(true)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for line in &net.chat {
                    let colour = lobby
                        .seats
                        .iter()
                        .find(|seat| seat.player == line.from)
                        .map_or(palette::PARCHMENT_DIM, |seat| rgb(seat.choice.colour));
                    super::chat::paint_line(ui, line, colour, 1.0);
                }
            });
    }
    let id = egui::Id::new("lobby_chat_input");
    if let Some(text) = super::chat::chat_field(ui, draft, id, "Say something, then Enter") {
        net.say(&text);
        // Ready for the next line.
        ui.memory_mut(|memory| memory.request_focus(id));
    }

    // Your own seat.
    ui.add_space(6.0);
    section(ui, "Your colour");
    let mut choice = mine.clone();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for colour in 0..TEAM_RGB.len() as u8 {
            let taken = lobby
                .seats
                .iter()
                .any(|seat| seat.player != net.you && seat.choice.colour == colour);
            let response = chip(ui, mine.colour == colour, !taken, |painter, rect| {
                let fill = rgb(colour).gamma_multiply(if taken { 0.25 } else { 1.0 });
                painter.rect_filled(rect.shrink(9.0), 3.0, fill);
            })
            .on_hover_text(TEAM_NAMES[usize::from(colour)]);
            if response.clicked() {
                choice.colour = colour;
            }
        }
    });
    ui.horizontal(|ui| {
        section(ui, "Your empire");
        let current = mine.empire.as_ref().and_then(|id| empires.get_empire(id));
        egui::ComboBox::from_id_salt("lobby_empire")
            .width(170.0)
            .selected_text(current.map_or("Choose...", |empire| empire.name.as_str()))
            .show_ui(ui, |ui| {
                for empire in empires.all_empires() {
                    let selected = mine.empire.as_ref() == Some(&empire.id);
                    if ui.selectable_label(selected, &empire.name).clicked() && !selected {
                        choice.empire = Some(empire.id.clone());
                        choice.leader = empire.leaders.first().map(|leader| leader.id.clone());
                    }
                }
            });
        if let Some(empire) = current {
            let leader = empire
                .leaders
                .iter()
                .find(|leader| Some(&leader.id) == mine.leader.as_ref());
            egui::ComboBox::from_id_salt("lobby_leader")
                .width(170.0)
                .selected_text(leader.map_or("Leader...", |leader| leader.name.as_str()))
                .show_ui(ui, |ui| {
                    for leader in &empire.leaders {
                        let selected = mine.leader.as_ref() == Some(&leader.id);
                        if ui.selectable_label(selected, &leader.name).clicked() {
                            choice.leader = Some(leader.id.clone());
                        }
                    }
                });
        }
    });
    if choice != mine {
        net.send(ClientMessage::SetSeat(choice));
    }

    // The match, which only the host changes.
    ui.add_space(6.0);
    let mut settings = lobby.settings;
    map_settings(ui, &mut settings, host);
    setting_row(ui, "Computers", |ui| {
        let free = MAX_PLAYERS.saturating_sub(lobby.seats.len() as u8);
        for count in 0..=free {
            let label = count.to_string();
            if text_chip(ui, &label, settings.ai_opponents == count, host).clicked() {
                settings.ai_opponents = count;
            }
        }
    });
    setting_row(ui, "Difficulty", |ui| {
        for difficulty in AiDifficulty::ALL {
            let selected = settings.difficulty == difficulty;
            if text_chip(ui, difficulty.label(), selected, host)
                .on_hover_text(difficulty.describe())
                .clicked()
            {
                settings.difficulty = difficulty;
            }
        }
    });
    setting_row(ui, "Victory", |ui| {
        for victory in VictoryCondition::ALL {
            let selected = settings.victory == victory;
            if text_chip(ui, victory.label(), selected, host)
                .on_hover_text(victory.describe())
                .clicked()
            {
                settings.victory = victory;
            }
        }
    });
    setting_row(ui, "Buildings", |ui| {
        for (on, label, describe) in [
            (
                true,
                "Requirements",
                "Some wonders and buildings ask for others first, or an army",
            ),
            (
                false,
                "No requirements",
                "Nothing asks for more than its age, research and price",
            ),
        ] {
            if text_chip(ui, label, settings.requirements == on, host)
                .on_hover_text(describe)
                .clicked()
            {
                settings.requirements = on;
            }
        }
    });
    setting_row(ui, "Goals", |ui| {
        for (on, label, describe) in [
            (
                true,
                "Goals",
                "Reaching goals (three cities, a trade road) pays rewards",
            ),
            (false, "No goals", "No goals and no rewards"),
        ] {
            if text_chip(ui, label, settings.goals == on, host)
                .on_hover_text(describe)
                .clicked()
            {
                settings.goals = on;
            }
        }
    });
    if host && settings != lobby.settings {
        net.send(ClientMessage::UpdateSettings(settings));
    }
}

/// A small banner over the game while the connection is down.
pub fn ui_connection_banner(mut contexts: EguiContexts, net: NonSend<NetClient>) {
    if !net.reconnecting() {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    egui::Area::new(egui::Id::new("connection_banner"))
        .anchor(
            egui::Align2::CENTER_TOP,
            egui::vec2(0.0, super::top_bar::below_center(ctx)),
        )
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            theme::hud_frame().show(ui, |ui| {
                ui.colored_label(
                    palette::DANGER,
                    "Connection lost. Reconnecting; the match goes on without you...",
                );
            });
        });
}

fn rgb(colour: u8) -> egui::Color32 {
    let [r, g, b] = TEAM_RGB[usize::from(colour).min(TEAM_RGB.len() - 1)];
    egui::Color32::from_rgb(r, g, b)
}

fn seats_caption(humans: u8, computers: u8) -> String {
    let players = format!("{humans} player{}", if humans == 1 { "" } else { "s" });
    if computers == 0 {
        players
    } else {
        format!(
            "{players}, {computers} computer{}",
            if computers == 1 { "" } else { "s" }
        )
    }
}

fn section(ui: &mut egui::Ui, text: &str) {
    let galley = theme::display_galley(ui, text, 15.0, 1.5, palette::GOLD);
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley(rect.min, galley, palette::GOLD);
}

fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(13.0)
            .color(palette::PARCHMENT_DIM),
    );
}

/// A labelled one-line text field, the label in a fixed column.
fn field(ui: &mut egui::Ui, label: &str, text: &mut String, limit: usize, hint: &str) {
    ui.horizontal(|ui| {
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(110.0, FIELD_HEIGHT), egui::Sense::hover());
        let galley = theme::display_galley(ui, label, 15.0, 1.5, palette::GOLD);
        ui.painter().galley(
            egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
            galley,
            palette::GOLD,
        );
        let width = ui.available_width();
        ui.add(
            egui::TextEdit::singleline(text)
                .char_limit(limit)
                .hint_text(hint)
                .vertical_align(egui::Align::Center)
                .desired_width(width)
                .min_size(egui::vec2(0.0, FIELD_HEIGHT)),
        );
    });
}

fn map_settings(ui: &mut egui::Ui, settings: &mut LobbySettings, host: bool) {
    setting_row(ui, "Map", |ui| {
        super::match_settings::map_choices(ui, &mut settings.map, host);
    });
    setting_row(ui, "Opening", |ui| {
        super::match_settings::opening_choices(ui, &mut settings.opening, host);
    });
}

/// A row of choices under a label in a fixed column.
fn setting_row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(110.0, CHIP.y), egui::Sense::hover());
        let galley = theme::display_galley(ui, label, 15.0, 1.5, palette::GOLD);
        ui.painter().galley(
            egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
            galley,
            palette::GOLD,
        );
        add(ui);
    });
}

/// A square card to click; `paint` draws what it shows.
fn chip(
    ui: &mut egui::Ui,
    selected: bool,
    enabled: bool,
    paint: impl FnOnce(&egui::Painter, egui::Rect),
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(CHIP, sense);
    if ui.is_rect_visible(rect) {
        theme::paint_card(ui.painter(), rect, enabled && response.hovered(), selected);
        paint(ui.painter(), rect);
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

fn text_chip(ui: &mut egui::Ui, text: &str, selected: bool, enabled: bool) -> egui::Response {
    theme::text_chip(ui, text, selected, enabled, CHIP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_host_can_change_the_opening_and_the_map_stays_selected() {
        let ctx = egui::Context::default();
        let mut settings = LobbySettings {
            map: shared::MapKind::TwinBays,
            ..Default::default()
        };
        // Leftmost opening chip, under the two rows of maps.
        let pos = egui::pos2(175.0, 107.0);
        for host in [false, true] {
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            for event in [
                egui::Event::PointerMoved(pos),
                egui::Event::PointerMoved(pos),
                button(true),
                button(false),
            ] {
                ctx.begin_pass(egui::RawInput {
                    events: vec![event],
                    ..Default::default()
                });
                egui::Area::new(egui::Id::new("lobby_test"))
                    .fixed_pos(egui::Pos2::ZERO)
                    .show(&ctx, |ui| {
                        ui.set_width(WIDTH);
                        ui.spacing_mut().item_spacing.y = GAP;
                        map_settings(ui, &mut settings, host);
                        assert!(ui.min_rect().width() <= WIDTH + 1.0);
                    });
                ctx.end_pass().drop_without_applying_deltas();
            }
            assert_eq!(settings.map, shared::MapKind::TwinBays);
            assert_eq!(
                settings.opening,
                if host {
                    shared::Opening::Inland
                } else {
                    shared::Opening::Random
                }
            );
        }
    }

    #[test]
    fn the_game_plays_on_its_own_server_unless_told_another() {
        let mut screen = MultiplayerScreen::default();
        fill_from(&mut screen, &Settings::default());
        assert!(!screen.other_server, "no address to show");
        assert_eq!(server_address(&screen), DEFAULT_SERVER_URL);

        // One of the player's own is remembered, and shown again.
        let settings = Settings {
            server_url: "wss://play.example/ws".to_owned(),
            ..Settings::default()
        };
        let mut screen = MultiplayerScreen::default();
        fill_from(&mut screen, &settings);
        assert!(screen.other_server);
        assert_eq!(server_address(&screen), "wss://play.example/ws");

        // Switched back, the address typed is not what is used.
        screen.other_server = false;
        assert_eq!(server_address(&screen), DEFAULT_SERVER_URL);
    }

    #[test]
    fn only_another_server_is_remembered() {
        assert_eq!(remembered(DEFAULT_SERVER_URL), "");
        assert_eq!(remembered(&format!(" {DEFAULT_SERVER_URL}/ ")), "");
        assert_eq!(
            remembered(" wss://play.example/ws "),
            "wss://play.example/ws"
        );
    }

    #[test]
    fn a_lobby_is_summed_up_in_a_few_words() {
        assert_eq!(seats_caption(1, 0), "1 player");
        assert_eq!(seats_caption(2, 1), "2 players, 1 computer");
        assert_eq!(seats_caption(3, 4), "3 players, 4 computers");
    }
}
