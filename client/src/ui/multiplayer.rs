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
use egui::{vec2, Align2, Color32, FontId, Rect, Stroke, Ui};
use protocol::{
    ClientMessage, LobbyCode, LobbyInfo, LobbySettings, LOBBY_CODE_CHARS, MAX_NAME_CHARS,
};
use shared::{AiDifficulty, MapKind, Opening, VictoryCondition, MAX_PLAYERS};
use sim::EmpireData;

mod browser;
mod lobby;

use super::{
    account_panel::{AccountPanel, SIGN_IN_WHY},
    main_menu::{Gallery, Scene},
    match_settings::Previews,
    play_menu::{
        frame::{action_button, available_colors, button, heading, notice, title, Canvas},
        segments, toggle, Art, GOLD, LINE, MUTED, PALE, TEXT,
    },
    theme::{self, palette},
    PauseMenuState,
};
use crate::account::Account;
#[cfg(not(target_arch = "wasm32"))]
use crate::compatibility::Gate;
use crate::game_state::{GameSetupData, GameState};
use crate::net::{is_official, NetClient, Status, DEFAULT_SERVER_URL};
use crate::render::{ArtAssets, TEAM_RGB};
use crate::settings::Settings;
use crate::telemetry::Telemetry;

const COLUMN: f32 = 568.;
const CONTENT: f32 = 524.;
const BODY: f32 = 514.;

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
    join_or_host: bool,
    tab: LobbyTab,
    show_rules: bool,
    picker: Option<GameSetupData>,
    banner: Option<(Scene, Handle<Image>)>,
    previews: Previews,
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

pub(super) fn release(mut screen: ResMut<MultiplayerScreen>) {
    screen.picker = None;
    screen.show_rules = false;
    screen.banner = None;
    screen.previews.clear();
    screen.tab = LobbyTab::Players;
    screen.join_or_host = false;
}

/// Drawing only proposes an action. The server remains the source of the
/// roster, lobby settings and chat, including our own changes.
#[derive(Debug)]
enum Action {
    Back,
    SignIn,
    Connect,
    #[cfg(not(target_arch = "wasm32"))]
    Retry,
    #[cfg(not(target_arch = "wasm32"))]
    Update(u16),
    Join(LobbyCode, &'static str),
    Create,
    Refresh,
    Leave,
    Start,
    Settings(LobbySettings),
    Seat(protocol::SeatChoice),
    Say(String),
}

#[allow(clippy::too_many_arguments)]
pub(super) fn ui_multiplayer(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<GameState>>,
    mut net: NonSendMut<NetClient>,
    mut screen: ResMut<MultiplayerScreen>,
    mut settings: ResMut<Settings>,
    empires: Res<EmpireData>,
    (mut account, mut panel): (ResMut<Account>, ResMut<AccountPanel>),
    mut telemetry: ResMut<Telemetry>,
    mut gallery: ResMut<Gallery>,
    frame: Res<PauseMenuState>,
    server: Res<AssetServer>,
    images: Res<Assets<Image>>,
    sprites: Option<Res<ArtAssets>>,
) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let ctx = ctx.clone();
    gallery.paint(&ctx, &mut contexts, &server, &images, 0.);
    // Only the offline picker. Returning from a match can show a live
    // lobby here, and reconnecting already has its own handshake.
    #[cfg(not(target_arch = "wasm32"))]
    if net.status == Status::Offline {
        net.preflight.poll(server_address(&screen));
    }
    if panel.is_open() {
        return;
    }
    let mut art = Art::default();
    art.frame = frame.texture(&mut contexts, &images);
    let empire = screen
        .picker
        .as_ref()
        .and_then(|d| d.selected_empire.as_ref())
        .or_else(|| net.seat()?.choice.empire.as_ref())
        .and_then(|id| empires.get_empire(id));
    if let Some(empire) = empire {
        art.load_empire(
            empire,
            &mut screen.banner,
            &server,
            &images,
            &mut contexts,
            sprites.as_deref(),
        );
    }
    let suggest = settings.match_history && account.suggest_sign_in();
    let Some(action) = screen.draw(&ctx, &net, &empires, &art, suggest) else {
        return;
    };
    let count = net.lobbies.len();
    match action {
        Action::Back => next_state.set(GameState::MainMenu),
        Action::SignIn => panel.open_to_sign_in(&mut account),
        #[cfg(not(target_arch = "wasm32"))]
        Action::Update(required) => {
            crate::update::request_multiplayer(&ctx, required);
            next_state.set(GameState::MainMenu);
        }
        #[cfg(not(target_arch = "wasm32"))]
        Action::Retry => {
            net.preflight = default();
            net.notice = None;
            let address = server_address(&screen);
            if is_official(address) {
                net.preflight.poll(address);
            } else {
                // The custom server's only version check is its Hello.
                net.connect(address, &screen.name);
            }
        }
        Action::Connect => {
            let address = server_address(&screen);
            settings.player_name = screen.name.trim().to_owned();
            settings.server_url = remembered(address);
            net.connect(address, &screen.name);
        }
        Action::Refresh => net.send(ClientMessage::ListLobbies),
        Action::Join(code, source) => {
            net.notice = None;
            telemetry.push_lobby("join", count, source);
            net.send(ClientMessage::JoinLobby { code });
        }
        Action::Create => {
            net.notice = None;
            telemetry.push_lobby(
                "create",
                count,
                if screen.public { "public" } else { "private" },
            );
            net.send(ClientMessage::CreateLobby {
                name: screen.lobby_name.trim().to_owned(),
                public: screen.public,
                settings: LobbySettings {
                    ai_opponents: 1,
                    ..default()
                },
            });
        }
        Action::Leave => {
            net.notice = None;
            telemetry.push_lobby("leave_before_start", count, "");
            net.send(ClientMessage::LeaveLobby);
        }
        Action::Start => {
            net.notice = None;
            net.send(ClientMessage::StartMatch);
        }
        Action::Seat(choice) => net.send(ClientMessage::SetSeat(choice)),
        Action::Settings(settings) => net.send(ClientMessage::UpdateSettings(settings)),
        Action::Say(text) => {
            net.say(&text);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
enum LobbyTab {
    #[default]
    Players,
    Chat,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Page {
    Connect,
    Browser,
    Lobby,
    Rulers,
}

impl MultiplayerScreen {
    fn draw(
        &mut self,
        ctx: &egui::Context,
        net: &NetClient,
        empires: &EmpireData,
        art: &Art,
        suggest: bool,
    ) -> Option<Action> {
        let screen = ctx.content_rect();
        let page = match &net.lobby {
            None => {
                self.picker = None;
                self.tab = LobbyTab::Players;
                if net.status == Status::Online {
                    Page::Browser
                } else {
                    Page::Connect
                }
            }
            Some(lobby) if !lobby.in_match && self.picker.is_some() => Page::Rulers,
            Some(_) => Page::Lobby,
        };
        let invite = !self.other_server && suggest;
        let slim = screen.width() < 844.;
        let (label, width, height) = match page {
            Page::Connect => (
                "Multiplayer",
                COLUMN,
                if self.other_server || invite {
                    278.
                } else {
                    174.
                },
            ),
            Page::Rulers => ("Empire & Leader", if slim { 546. } else { 990. }, BODY),
            Page::Lobby | Page::Browser => (
                if page == Page::Lobby {
                    if slim {
                        ""
                    } else {
                        "Game Lobby"
                    }
                } else {
                    "Multiplayer"
                },
                if slim { COLUMN } else { COLUMN * 2. },
                BODY,
            ),
        };
        let tabs = slim && matches!(page, Page::Browser | Page::Lobby);
        let top = if tabs { 148. } else { 98. };
        let warning = if net.reconnecting() {
            Some("Connection lost. Reconnecting…")
        } else {
            net.notice.as_deref()
        };
        #[cfg(not(target_arch = "wasm32"))]
        let warning = if page == Page::Connect && net.status == Status::Offline {
            net.preflight
                .gate(server_address(self))
                .notice()
                .or(warning)
        } else {
            warning
        };
        let extra = if warning.is_some() { 66. } else { 0. };
        // Keep the frame still as tabs change. In a short window, fit the
        // roster, ruler and colours together and scroll longer pages.
        let total = top + height + 78. + extra;
        let min_scale = if tabs {
            0.66
        } else if page == Page::Connect {
            0.70
        } else {
            0.78
        };
        let room = (screen.size() - vec2(20., 26.)).max(vec2(1., 1.));
        let s = (room.x / (width + 4.))
            .min((room.y / total).clamp(min_scale, 1.))
            .min(room.y / (total - height + 130.));
        let frame = Rect::from_center_size(
            screen.center(),
            vec2((width + 4.) * s, room.y.min(total * s)),
        );
        let c = Canvas {
            origin: frame.min + vec2(2., 0.) * s,
            scale: s,
        };
        let foot = Canvas {
            origin: frame.left_bottom() + vec2(2., -78.) * s,
            scale: s,
        };
        let body = Rect::from_min_max(
            c.at(0., top, 0., 0.).min,
            foot.at(width, -extra, 0., 0.).min,
        );
        let id = egui::Id::new("multiplayer");
        egui::Modal::new(id)
            .area(
                egui::Modal::default_area(id)
                    .anchor(Align2::LEFT_TOP, egui::Vec2::ZERO)
                    .constrain(false)
                    .fade_in(false),
            )
            .frame(egui::Frame::NONE)
            .backdrop_color(Color32::from_black_alpha(83))
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                theme::crown_window(ui, frame, s, art.frame, label);
                for y in [body.top(), body.bottom()] {
                    ui.painter().hline(
                        body.x_range(),
                        y,
                        Stroke::new(1., GOLD.gamma_multiply(0.35)),
                    );
                }
                if page == Page::Lobby {
                    if let Some(lobby) = &net.lobby {
                        lobby::header(ui, c, lobby, slim);
                    }
                }
                if tabs {
                    let r = c.at(22., top - 47., CONTENT, 38.);
                    if page == Page::Lobby {
                        segments(
                            ui,
                            r,
                            &[
                                (LobbyTab::Players, "Players", "Players, ruler and colour"),
                                (LobbyTab::Chat, "Chat", "Lobby chat"),
                                (LobbyTab::Settings, "Match settings", "Map and rules"),
                            ],
                            &mut self.tab,
                            true,
                        );
                    } else {
                        segments(
                            ui,
                            r,
                            &[
                                (false, "Public lobbies", "Browse public lobbies"),
                                (true, "Join or host", "Join by code or host a lobby"),
                            ],
                            &mut self.join_or_host,
                            true,
                        );
                    }
                }
                if let Some(message) = warning {
                    alert(
                        ui,
                        foot.at(14., -extra, width - 28., extra),
                        message,
                        s,
                        art,
                    );
                }
                let salt = (
                    page,
                    tabs,
                    tabs.then_some(self.tab),
                    tabs && self.join_or_host,
                );
                let mut action = scroll(ui, body, salt, false, |ui| {
                    let c = Canvas {
                        origin: ui.cursor().min,
                        scale: s,
                    };
                    let visible = body.height() / s;
                    let mut h = height;
                    let mut action = None;
                    match page {
                        Page::Connect => action = self.connect_form(ui, c, net, invite, art),
                        Page::Browser => {
                            if slim {
                                h = if self.join_or_host {
                                    322.
                                } else {
                                    visible.max(212.)
                                };
                            }
                            action = self.browser(ui, c, net, slim, art, h);
                        }
                        Page::Lobby => {
                            if let Some(lobby) = &net.lobby {
                                if slim {
                                    h = match self.tab {
                                        LobbyTab::Players => 338.,
                                        LobbyTab::Chat => visible.max(170.),
                                        LobbyTab::Settings => BODY,
                                    };
                                }
                                action = self.lobby(ui, c, net, lobby, empires, art, slim, h);
                            }
                        }
                        Page::Rulers => {
                            if let Some(draft) = self.picker.as_mut() {
                                h = art.rulers(ui, c, slim, empires, draft, false);
                            }
                        }
                    }
                    ui.set_min_height(h * s);
                    action
                });
                let left = foot.at(22., 16., 174., 46.);
                let right = foot.at(width - 206., 16., 184., 46.);
                let back = match page {
                    Page::Lobby => "Leave Lobby",
                    Page::Rulers => "Cancel",
                    _ => "Back",
                };
                if action_button(ui, left, back, art.frame, false, true) {
                    if page == Page::Rulers {
                        self.picker = None;
                    } else {
                        action = Some(if page == Page::Lobby {
                            Action::Leave
                        } else {
                            Action::Back
                        });
                    }
                }
                match page {
                    Page::Connect => {
                        let address = server_address(self);
                        let connecting = net.status == Status::Connecting;
                        let ready =
                            !connecting && !self.name.trim().is_empty() && valid_url(address);
                        let (label, enabled, choice) = if connecting {
                            ("Connecting…", false, Action::Connect)
                        } else {
                            #[cfg(target_arch = "wasm32")]
                            let button = ("Connect", ready, Action::Connect);
                            #[cfg(not(target_arch = "wasm32"))]
                            let button = match net.preflight.gate(address) {
                                Gate::Open => ("Connect", ready, Action::Connect),
                                Gate::Checking => ("Checking…", false, Action::Connect),
                                Gate::Update(required) => {
                                    if action_button(
                                        ui,
                                        foot.at(212., 16., 134., 46.),
                                        "Retry",
                                        art.frame,
                                        false,
                                        is_official(address) || ready,
                                    ) {
                                        action = Some(Action::Retry);
                                    }
                                    ("Update", true, Action::Update(required))
                                }
                                Gate::ServerBehind | Gate::Unreachable | Gate::Incompatible => {
                                    ("Retry", is_official(address) || ready, Action::Retry)
                                }
                            };
                            button
                        };
                        let connect = matches!(choice, Action::Connect);
                        if action_button(ui, right, label, art.frame, true, enabled) {
                            action = Some(choice);
                        }
                        if connect && enabled {
                            ui.interact(right, ui.id().with("destination"), egui::Sense::hover())
                                .on_hover_text(if self.other_server {
                                    format!("Connects to {address}")
                                } else {
                                    format!("Connects to the game's own server ({address})")
                                });
                        }
                    }
                    Page::Browser => {
                        line(
                            ui,
                            foot.at(214., 16., width - 236., 46.),
                            &format!("Playing as {}", self.name.trim()),
                            17. * s,
                            MUTED,
                        );
                    }
                    Page::Lobby => {
                        if let Some(lobby) = &net.lobby {
                            if net.is_host() && !lobby.in_match {
                                if action_button(
                                    ui,
                                    right,
                                    "Start Match",
                                    art.frame,
                                    true,
                                    net.status == Status::Online,
                                ) {
                                    action = Some(Action::Start);
                                }
                                if !slim {
                                    notice(
                                        ui,
                                        foot.at(214., 16., width - 438., 46.),
                                        &seats_caption(
                                            lobby.seats.len() as u8,
                                            lobby.settings.ai_opponents,
                                        ),
                                        17. * s,
                                    );
                                }
                            } else {
                                notice(
                                    ui,
                                    foot.at(212., 16., width - 236., 46.),
                                    if lobby.in_match {
                                        "The match is under way"
                                    } else {
                                        "Waiting for the host to start the match"
                                    },
                                    17. * s,
                                );
                            }
                        }
                    }
                    Page::Rulers => {
                        let ready = self.picker.as_ref().is_some_and(GameSetupData::is_ready);
                        if action_button(ui, right, "Apply", art.frame, true, ready) {
                            if let (Some(draft), Some(seat)) = (self.picker.take(), net.seat()) {
                                action = Some(Action::Seat(protocol::SeatChoice {
                                    empire: draft.selected_empire,
                                    leader: draft.selected_leader,
                                    colour: seat.choice.colour,
                                }));
                            }
                        }
                        if escape(ui) {
                            self.picker = None;
                        }
                    }
                }
                // As on every other screen. A lobby is left by its button
                // alone.
                if matches!(page, Page::Connect | Page::Browser) && escape(ui) {
                    action = Some(Action::Back);
                }
                action
            })
            .inner
    }
}

fn escape(ui: &Ui) -> bool {
    ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
}

fn scroll<R>(
    ui: &mut Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    bottom: bool,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    child.spacing_mut().scroll.dormant_handle_opacity = 0.72;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .min_scrolled_height(0.)
        .stick_to_bottom(bottom)
        .show(&mut child, add)
        .inner
}

fn line(ui: &Ui, r: Rect, text: &str, pt: f32, ink: Color32) {
    let mut job =
        egui::text::LayoutJob::simple(text.into(), FontId::proportional(pt), ink, r.width());
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width());
    let g = ui.painter().layout_job(job);
    ui.painter()
        .galley(r.left_center() - vec2(0., g.size().y / 2.), g, ink);
}

fn field(ui: &mut Ui, r: Rect, id: &str, text: &mut String, limit: usize, hint: &str) {
    let response = ui.put(
        r,
        egui::TextEdit::singleline(text)
            .id(ui.id().with(id))
            .char_limit(limit)
            .hint_text(egui::RichText::new(hint).size(r.height() * 0.41))
            .margin(egui::Margin::symmetric(10, 3))
            .font(FontId::proportional(r.height() * 0.46))
            .vertical_align(egui::Align::Center)
            .desired_width(f32::INFINITY),
    );
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
}

fn alert(ui: &mut Ui, r: Rect, message: &str, s: f32, _art: &Art) {
    let text = r.shrink(6. * s);
    #[cfg(target_arch = "wasm32")]
    let text = if message == crate::net::OUTDATED {
        let link =
            Rect::from_center_size(r.right_center() - vec2(84. * s, 0.), vec2(164., 36.) * s);
        if action_button(ui, link, crate::update::GET, _art.frame, false, true) {
            crate::update::get(ui.ctx());
        }
        let mut text = text;
        text.max.x = link.left() - 10. * s;
        text
    } else {
        text
    };
    scroll(ui, text, "notice", false, |ui| {
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(message)
                    .size(15. * s)
                    .color(palette::DANGER),
            );
        });
    });
}

fn valid_url(address: &str) -> bool {
    address.starts_with("ws://") || address.starts_with("wss://")
}

impl MultiplayerScreen {
    fn connect_form(
        &mut self,
        ui: &mut Ui,
        c: Canvas,
        net: &NetClient,
        invite: bool,
        art: &Art,
    ) -> Option<Action> {
        let s = c.scale;
        let connecting = net.status == Status::Connecting;
        heading(ui, c.at(36., 18., 496., 32.), "Your name", s, false);
        field(
            ui,
            c.at(36., 58., 496., 42.),
            "player",
            &mut self.name,
            MAX_NAME_CHARS,
            "Ada",
        );
        if self.other_server {
            heading(ui, c.at(36., 112., 496., 30.), "Server", s, false);
            field(
                ui,
                c.at(36., 148., 496., 42.),
                "address",
                &mut self.server,
                200,
                "wss://example.org/ws",
            );
            if !self.server.trim().is_empty() && !valid_url(self.server.trim()) {
                notice(
                    ui,
                    c.at(24., 191., 520., 30.),
                    "A server address starts with ws:// or wss://",
                    15. * s,
                );
            }
        }
        let switch = if self.other_server {
            "Play on the game's own server"
        } else {
            "Play on another server"
        };
        let link = c.at(92., if self.other_server { 224. } else { 111. }, 384., 36.);
        let response = (!connecting).then(|| button(ui, link, switch));
        let hot = response
            .as_ref()
            .is_some_and(|r| r.hovered() || r.has_focus());
        title(
            ui,
            link,
            switch,
            16. * s,
            if hot { PALE } else { GOLD },
            true,
        );
        if response.is_some_and(|r| r.clicked()) {
            self.other_server = !self.other_server;
        }
        if invite {
            let r = c.at(36., 159., 496., 1.);
            ui.painter()
                .hline(r.x_range(), r.top(), Stroke::new(1., LINE));
            notice(ui, c.at(36., 166., 496., 51.), SIGN_IN_WHY, 16. * s);
            if action_button(
                ui,
                c.at(209., 224., 150., 36.),
                "Sign in",
                art.frame,
                false,
                true,
            ) {
                return Some(Action::SignIn);
            }
        }
        None
    }
}

/// The two sentences of the in-match reconnect warning, unchanged.
const BANNER_WARNING: &str = "Connection lost.";
const BANNER_STATUS: &str = "Reconnecting; the match goes on without you...";
/// Room left under the strip so the first centre notice keeps its line.
const BANNER_CLEARANCE: f32 = 44.0;

struct BannerPlace {
    center_x: f32,
    y: f32,
    width: f32,
    rows: usize,
}

/// Where the warning sits: under the strip, left of the goals column, and
/// above the command tabs. `None` when that band is too short to read.
fn banner_place(screen: Rect, below_strip: f32, floor: f32) -> Option<BannerPlace> {
    if floor - below_strip < 30.0 {
        return None;
    }
    let mut y = below_strip + BANNER_CLEARANCE;
    if y + 72.0 > floor {
        y = (floor - 72.0).max(below_strip);
    }
    if y + 28.0 > floor {
        return None;
    }
    let room = (floor - y - 20.0).max(16.0);
    let rows = ((room / 18.0).floor() as usize).clamp(1, 3);
    let log = super::event_log::column_width(screen.width());
    let left = screen.left() + log + 10.0;
    let right = screen.right() - super::event_log::RIGHT_RESERVE - 6.0;
    let gap = right - left;
    let (center_x, width) = if gap >= 168.0 {
        let width = gap.min(420.0);
        let half = width * 0.5;
        let center = screen
            .center()
            .x
            .clamp(left + half, (right - half).max(left + half));
        (center, width)
    } else {
        // No open channel. Stay on the map side of the goals column,
        // covering the log if that is the only room left.
        let edge = screen.right() - super::event_log::RIGHT_RESERVE - 6.0;
        let available = (edge - screen.left() - 12.0).max(0.0);
        let width = available.min(220.0);
        (edge - width * 0.5, width)
    };
    if width < 120.0 {
        return None;
    }
    Some(BannerPlace {
        center_x,
        y,
        width,
        rows,
    })
}

fn banner_galley(ui: &egui::Ui, width: f32, rows: usize) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    let lead = format!("{BANNER_WARNING}\n");
    job.append(
        &lead,
        0.0,
        egui::TextFormat {
            font_id: theme::display_font(ui.ctx(), 15.0),
            extra_letter_spacing: 0.5,
            color: palette::DANGER,
            ..Default::default()
        },
    );
    job.append(
        BANNER_STATUS,
        0.0,
        egui::TextFormat {
            font_id: theme::display_font(ui.ctx(), 13.5),
            extra_letter_spacing: 0.3,
            color: palette::PARCHMENT,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: width,
        max_rows: rows,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
}

/// A Crown warning over the match while the connection is down.
/// Clicks pass through. It stays off the goals column and the command tabs,
/// and leaves the first centre notice its line.
pub fn ui_connection_banner(
    mut contexts: EguiContexts,
    settings: Res<Settings>,
    net: NonSend<NetClient>,
) {
    if !net.reconnecting() {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let screen = ctx.viewport_rect();
    let below = super::top_bar::below_center(ctx);
    let floor = super::hud_bar::bar_layout(screen, &settings).tabs.top() - 8.0;
    let Some(place) = banner_place(screen, below, floor) else {
        return;
    };
    egui::Area::new(egui::Id::new("connection_banner"))
        .order(egui::Order::Background)
        .interactable(false)
        .pivot(Align2::CENTER_TOP)
        .fixed_pos(egui::pos2(place.center_x, place.y))
        .constrain(false)
        .show(ctx, |ui| {
            let limit = Rect::from_min_max(
                egui::pos2(place.center_x - place.width * 0.5, place.y),
                egui::pos2(place.center_x + place.width * 0.5, floor),
            );
            ui.set_clip_rect(ui.clip_rect().intersect(limit));
            let text_width = place.width - 42.0;
            let galley = banner_galley(ui, text_width, place.rows);
            let panel = theme::hud_frame().show(ui, |ui| {
                ui.set_width(text_width + 18.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (mark, _) = ui.allocate_exact_size(
                        vec2(12.0, galley.size().y.max(16.0)),
                        egui::Sense::hover(),
                    );
                    theme::paint_diamond(
                        ui.painter(),
                        egui::pos2(mark.center().x, mark.top() + 8.0),
                        3.2,
                        palette::DANGER,
                    );
                    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                    let painter = ui.painter();
                    painter.galley_with_override_text_color(
                        rect.min + vec2(0.0, 1.0),
                        galley.clone(),
                        Color32::from_black_alpha(130),
                    );
                    painter.galley(rect.min, galley, palette::PARCHMENT);
                });
            });
            let rect = panel.response.rect;
            theme::paint_hud_ornaments(ui.painter(), rect);
            ui.painter().vline(
                rect.left() + 2.5,
                rect.shrink(5.0).y_range(),
                Stroke::new(2.0, palette::DANGER),
            );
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

#[cfg(test)]
mod connection_banner_layout {
    use super::{banner_place, BANNER_STATUS, BANNER_WARNING};
    use bevy_egui::egui::{self, Rect};

    fn screen(width: f32, height: f32) -> Rect {
        Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))
    }

    #[test]
    fn wide_and_compact_plaques_miss_the_goals_column() {
        for (width, height) in [
            (1920.0, 1080.0),
            (1280.0, 720.0),
            (1000.0, 640.0),
            (800.0, 600.0),
            (640.0, 480.0),
            (480.0, 360.0),
        ] {
            let place = banner_place(screen(width, height), 80.0, height - 150.0)
                .unwrap_or_else(|| panic!("{width}"));
            let right = place.center_x + place.width * 0.5;
            let goals = width - super::super::event_log::RIGHT_RESERVE;
            assert!(
                right <= goals + 0.5,
                "{width}: plaque ends at {right}, goals at {goals}"
            );
            assert!(place.y + 20.0 < height - 150.0, "{width}");
            assert!(place.center_x - place.width * 0.5 >= -0.5, "{width}");
        }
    }

    #[test]
    fn no_room_above_the_tabs_draws_nothing() {
        assert!(banner_place(screen(1280.0, 200.0), 120.0, 140.0).is_none());
    }

    #[test]
    fn the_warning_keeps_its_words() {
        assert_eq!(
            format!("{BANNER_WARNING} {BANNER_STATUS}"),
            "Connection lost. Reconnecting; the match goes on without you..."
        );
    }
}

#[cfg(test)]
mod tests;
