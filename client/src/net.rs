//! The connection to a multiplayer server.
//!
//! One WebSocket, on desktop and in the browser alike, carrying `protocol`
//! messages. It is open from the multiplayer screen until the player goes
//! back to the main menu. In a match the server runs the sim: what arrives
//! here goes into [`SimSession`] as snapshots, and the orders the session
//! collects go back out.
//!
//! A dropped connection is retried with the session token the server gave,
//! which takes back the player's seat in the lobby or the running match. A
//! connection that only goes quiet counts as dropped after a few seconds
//! ([`NetClient::patience`]): where the network under it is gone (another
//! WLAN, a phone's hotspot, a laptop that slept), nobody says so.

use bevy::ecs::system::{NonSendMut, SystemParam};
use bevy::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use ewebsock::{connect, WsSender};
use ewebsock::{WsEvent, WsMessage, WsReceiver};
use protocol::{
    ClientMessage, ErrorCode, LobbyInfo, LobbySummary, MatchEndReason, SeatInfo, ServerMessage,
    SessionToken, PROTOCOL_VERSION,
};
use shared::{GameCommand, PlayerId, PlayerSetup, SkirmishSetup};

use crate::game_state::{GameSetupData, GameState};
use crate::input::SelectionState;
use crate::session::{MatchRoster, SimSession};
use crate::telemetry::Telemetry;

#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
use web::{connect, WsSender};

/// The server a new player is offered: the hosted one in a release build,
/// one on this machine in a development build. `RISE_SERVER_URL`, set when
/// building, overrides both.
///
/// The hosted one is named on the game's own domain, so it can move to
/// another host without stranding the games already downloaded, which have
/// this address compiled in. Games older than this name have the host's own
/// (`rise-of-empires-server-production.up.railway.app`), which must go on
/// answering for them.
pub const DEFAULT_SERVER_URL: &str = match option_env!("RISE_SERVER_URL") {
    Some(url) => url,
    None => {
        if cfg!(debug_assertions) {
            "ws://127.0.0.1:8080/ws"
        } else {
            "wss://server.rise-of-empires.com/ws"
        }
    }
};

/// Seconds between attempts to reconnect.
const RETRY_SECS: f32 = 2.0;
/// Attempts to reconnect before giving up: about as long as a server holds
/// a dropped player's seat.
const MAX_RETRIES: u32 = 150;
/// Seconds a new connection may take, up to the server's welcome. An attempt
/// made while there is no network can go unanswered for minutes.
const CONNECT_SECS: f32 = 10.0;
/// A running match sends twenty updates a second. After so many seconds
/// without one, orders wait here instead of going into a connection that may
/// be dead ...
const HOLD_ORDERS_SECS: f32 = 0.5;
/// ... after so many the player is told ...
const TELL_SECS: f32 = 2.0;
/// ... and after so many a new connection is made. The old one might still
/// come back, but it takes up to as long again as the line was gone: TCP
/// doubles the time between its tries. A new one gets through at once.
const SILENT_SECS: f32 = 5.0;
/// The same where nothing need come for a while: in a lobby, and until the
/// whole world has arrived, which is one message and takes a slow line
/// several seconds.
const SILENT_LOBBY_SECS: f32 = 30.0;
/// Seconds between the pings that make sure of an answer there.
const PING_SECS: f32 = 10.0;
/// Orders kept while the server can't be reached, the newest: fewer than it
/// takes from one player at once. And how many seconds: what was meant for
/// the match as it was then is worth less every second.
const KEPT_ORDERS: usize = 40;
const KEPT_ORDERS_SECS: f64 = 20.0;
/// Seconds between refreshes of the public lobby list while it is shown.
const LOBBY_LIST_SECS: f32 = 3.0;
/// Lines of chat kept; older ones are dropped.
const CHAT_LINES: usize = 50;

/// A line of chat, as it arrived.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatLine {
    pub from: PlayerId,
    /// The sender's name when it arrived (from the lobby's seats).
    pub name: String,
    pub text: String,
    /// When it arrived, in seconds since the game started (`Time::elapsed`).
    pub at: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Offline,
    /// Waiting for the socket to open and the server to say hello back.
    Connecting,
    Online,
}

/// The multiplayer connection and what the server has told us through it.
///
/// A non-send resource: in the browser the socket belongs to the main
/// thread.
pub struct NetClient {
    socket: Option<(WsSender, WsReceiver)>,
    pub status: Status,
    /// The connection form checks this before opening a fresh socket. A
    /// reconnect already has a seat and goes straight to the handshake.
    #[cfg(not(target_arch = "wasm32"))]
    pub preflight: crate::compatibility::Preflight,
    /// The address being connected to, or last connected to.
    url: String,
    name: String,
    /// From the server's welcome. Presenting it again takes our seat back.
    token: Option<SessionToken>,
    /// Public lobbies, as of the last answer.
    pub lobbies: Vec<LobbySummary>,
    /// The lobby we are in.
    pub lobby: Option<LobbyInfo>,
    /// Our seat in [`Self::lobby`].
    pub you: PlayerId,
    /// The last thing that went wrong, for the player to read.
    pub notice: Option<String>,
    /// Chat in the lobby and its match, oldest first. Kept from the lobby
    /// into the match and back; cleared on leaving the lobby.
    pub chat: Vec<ChatLine>,
    /// Failed attempts to reconnect so far, and seconds until the next.
    retry: Option<(u32, f32)>,
    /// Seconds since anything came from the server, or since this
    /// connection was asked for.
    quiet: f32,
    /// This connection has brought an update of a running match: from then
    /// on they never stop.
    updating: bool,
    ping_timer: f32,
    /// Orders given while the server could not be reached, and when.
    held: Vec<(f64, GameCommand)>,
    /// The server refused us outright and is about to hang up; the notice
    /// already says why.
    refused: bool,
    /// The server said it is stopping. The next one won't know our seat, and
    /// the notice already says why.
    stopped: bool,
    list_timer: f32,
    /// The hello carried this copy's key: the server records our matches
    /// to its account (the game's own server only).
    keyed: bool,
    /// What arrived behind the start of a match while another was still on
    /// screen, from that start on: it is taken in a frame later, once the
    /// other has been put away ([`MatchParams::must_wait`]).
    later: Vec<WsEvent>,
}

impl Default for NetClient {
    fn default() -> Self {
        Self {
            socket: None,
            status: Status::Offline,
            #[cfg(not(target_arch = "wasm32"))]
            preflight: Default::default(),
            url: String::new(),
            name: String::new(),
            token: None,
            lobbies: Vec::new(),
            lobby: None,
            you: PlayerId::PLAYER_1,
            notice: None,
            chat: Vec::new(),
            retry: None,
            quiet: 0.0,
            updating: false,
            ping_timer: 0.0,
            held: Vec::new(),
            refused: false,
            stopped: false,
            list_timer: 0.0,
            keyed: false,
            later: Vec::new(),
        }
    }
}

/// Whether `url` is the game's own server: the only one this copy's key is
/// ever sent to (`account.rs`).
pub fn is_official(url: &str) -> bool {
    url.trim().trim_end_matches('/') == DEFAULT_SERVER_URL.trim_end_matches('/')
}

impl NetClient {
    /// Connect to the server at `url` as a new player called `name`.
    pub fn connect(&mut self, url: &str, name: &str) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.preflight.gate(url.trim()) != crate::compatibility::Gate::Open {
            return;
        }
        self.disconnect();
        self.url = url.trim().to_owned();
        self.name = name.trim().to_owned();
        self.notice = None;
        self.open();
    }

    /// Leave whatever we are in and close the connection.
    pub fn disconnect(&mut self) {
        if self.lobby.is_some() {
            self.send(ClientMessage::LeaveLobby);
        }
        if let Some((mut sender, _)) = self.socket.take() {
            sender.close();
        }
        *self = Self {
            url: std::mem::take(&mut self.url),
            name: std::mem::take(&mut self.name),
            notice: self.notice.take(),
            ..Self::default()
        };
    }

    /// Whether the connection is down and being retried, or a match has
    /// gone quiet for so long that it must be.
    pub fn reconnecting(&self) -> bool {
        self.retry.is_some() || self.updating && self.quiet >= TELL_SECS
    }

    /// Seconds the server may stay quiet before this connection is given up.
    fn patience(&self) -> f32 {
        match self.status {
            Status::Offline => f32::INFINITY,
            Status::Connecting => CONNECT_SECS,
            Status::Online if self.updating => SILENT_SECS,
            Status::Online => SILENT_LOBBY_SECS,
        }
    }

    /// Whether an order sent now would get anywhere.
    fn takes_orders(&self) -> bool {
        self.status == Status::Online && !(self.updating && self.quiet >= HOLD_ORDERS_SECS)
    }

    /// Whether we host the lobby we are in.
    pub fn is_host(&self) -> bool {
        self.lobby
            .as_ref()
            .is_some_and(|lobby| lobby.host == self.you)
    }

    /// Our own seat in the lobby.
    pub fn seat(&self) -> Option<&SeatInfo> {
        self.lobby
            .as_ref()?
            .seats
            .iter()
            .find(|seat| seat.player == self.you)
    }

    /// Keep `orders`, given at `now`, until they get through.
    fn hold(&mut self, orders: Vec<GameCommand>, now: f64) {
        self.held
            .extend(orders.into_iter().map(|order| (now, order)));
        let extra = self.held.len().saturating_sub(KEPT_ORDERS);
        self.held.drain(..extra);
    }

    /// The orders kept that are still worth giving at `now`.
    fn held(&mut self, now: f64) -> Vec<GameCommand> {
        std::mem::take(&mut self.held)
            .into_iter()
            .filter(|(given, _)| now - given <= KEPT_ORDERS_SECS)
            .map(|(_, order)| order)
            .collect()
    }

    /// Say `text` to everyone in the lobby and its match. Returns whether
    /// there was anything to say: a line that is all space is not sent.
    pub fn say(&mut self, text: &str) -> bool {
        let Some(text) = protocol::clean_chat(text) else {
            return false;
        };
        self.send(ClientMessage::Chat { text });
        true
    }

    /// A line of chat has arrived from `from`.
    fn heard(&mut self, from: PlayerId, text: String, at: f64) {
        let seat = self
            .lobby
            .as_ref()
            .and_then(|lobby| lobby.seats.iter().find(|seat| seat.player == from));
        let name = match seat {
            Some(seat) => seat.name.clone(),
            None if from == protocol::SERVER => "Server".to_owned(),
            None => format!("Player {}", from.0),
        };
        self.chat.push(ChatLine {
            from,
            name,
            text,
            at,
        });
        let extra = self.chat.len().saturating_sub(CHAT_LINES);
        self.chat.drain(..extra);
    }

    /// Send `message` if the connection is up; otherwise it is dropped.
    pub fn send(&mut self, message: ClientMessage) {
        if self.status != Status::Online {
            return;
        }
        if let Some((sender, _)) = self.socket.as_mut() {
            sender.send(WsMessage::Binary(protocol::encode(&message)));
        }
    }

    fn open(&mut self) {
        self.status = Status::Connecting;
        self.quiet = 0.0;
        self.updating = false;
        self.ping_timer = PING_SECS;
        // A `wss://` connection needs to be told which cryptography to use,
        // once per process. An error only means it already was.
        #[cfg(not(target_arch = "wasm32"))]
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        match connect(&self.url, ewebsock::Options::default()) {
            Ok(socket) => self.socket = Some(socket),
            Err(err) => self.lost(&format!("Could not connect: {err}")),
        }
    }

    /// The connection is gone. With a seat to take back, try again shortly;
    /// otherwise say why and stay offline.
    fn lost(&mut self, why: &str) {
        if let Some((mut sender, _)) = self.socket.take() {
            sender.close();
        }
        self.updating = false;
        let attempts = self.retry.map_or(0, |(attempts, _)| attempts + 1);
        if self.token.is_some() && self.lobby.is_some() && attempts < MAX_RETRIES {
            self.status = Status::Connecting;
            self.retry = Some((attempts, RETRY_SECS));
        } else {
            self.notice = Some(why.to_owned());
            self.disconnect();
        }
    }

    /// Drop the connection and take the seat back on a new one. The server
    /// answers that with the whole world, which is the point: used when the
    /// world built from its updates is no longer the one it has.
    fn resync(&mut self) {
        self.lost("The match fell out of step with the server.");
        self.retry_now();
    }

    /// Make the next attempt at once instead of after [`RETRY_SECS`].
    fn retry_now(&mut self) {
        if let Some(retry) = self.retry.as_mut() {
            retry.1 = 0.0;
        }
    }
}

/// What a message from the server may need to change to put the player in a
/// match, or take them out of one.
#[derive(SystemParam)]
struct MatchParams<'w> {
    session: NonSendMut<'w, SimSession>,
    state: Res<'w, State<GameState>>,
    next_state: ResMut<'w, NextState<GameState>>,
    roster: ResMut<'w, MatchRoster>,
    setup: ResMut<'w, GameSetupData>,
    selection: ResMut<'w, SelectionState>,
    empires: Option<Res<'w, sim::EmpireData>>,
    record: ResMut<'w, crate::history::MatchRecord>,
}

impl MatchParams<'_> {
    fn in_match(&self) -> bool {
        self.session.remote && self.session.started
    }

    /// Whether this is the match on screen.
    fn shows(&self, seed: u64, you: PlayerId) -> bool {
        self.in_match() && self.session.seed == seed && self.session.player == you
    }

    /// Whether `message` begins a match while another is still on screen: the
    /// lobby went on to the next one while this game slept in a background
    /// tab, or while its connection was down. Entered at once it would stand
    /// on the other's map, which only the multiplayer screen puts away.
    fn must_wait(&self, message: &ServerMessage) -> bool {
        let ServerMessage::MatchStarted { seed, you, .. } = message else {
            return false;
        };
        matches!(self.state.get(), GameState::InGame | GameState::Paused)
            && !self.shows(*seed, *you)
    }

    /// Back to the multiplayer screen, which tears the match down.
    fn leave_match(&mut self) {
        if self.in_match() {
            self.put_away();
        }
    }

    fn put_away(&mut self) {
        self.session.started = false;
        self.session.outgoing.clear();
        self.next_state.set(GameState::Multiplayer);
    }

    fn start(
        &mut self,
        seed: u64,
        tick_rate: u32,
        setup: &SkirmishSetup,
        you: PlayerId,
        humans: &[SeatInfo],
    ) {
        // Back in the match we were already showing: the keyframe that
        // follows is all that is needed.
        if self.shows(seed, you) {
            return;
        }
        self.session.start_remote(tick_rate, seed, setup, you);
        self.selection.active_player = you;
        // Ids start over with every match: whatever was selected in the last
        // one is nothing here (`session::begin_match` does the same).
        self.selection.clear();
        crate::render::set_player_colors(protocol::match_colours(humans));

        let no_empires = sim::EmpireData::default();
        *self.roster = MatchRoster::multiplayer(
            humans,
            you,
            setup,
            seed,
            self.empires.as_deref().unwrap_or(&no_empires),
        );
        // The HUD shows the local player's leader from here.
        let choice = humans
            .iter()
            .find(|seat| seat.player == you)
            .map(|seat| &seat.choice);
        // Not the tutorial or a quick battle, whatever was played last.
        self.setup.tutorial = false;
        self.setup.quick_battle = false;
        self.setup.player_setup = choice.and_then(|choice| {
            Some(PlayerSetup::new(
                choice.empire.clone()?,
                choice.leader.clone()?,
            ))
        });
        self.next_state.set(GameState::InGame);
        info!(
            "Multiplayer match ready at {tick_rate} Hz (seed {seed}): player {} of {}",
            you.0,
            setup.player_count()
        );
    }
}

/// What the player is told when the server speaks a newer version of the
/// protocol. The multiplayer screen offers to update, or in the browser
/// to load the page again.
pub const OUTDATED: &str = if cfg!(target_arch = "wasm32") {
    "The game has been updated since you opened this page. Reload it to play online."
} else {
    "Update the game to play on this server."
};

/// The same when the server speaks an older one: nothing the player could
/// download helps.
pub const SERVER_BEHIND: &str =
    "That server still runs an older version of the game. Try again once it has been updated.";

fn refusal(code: ErrorCode, message: String) -> String {
    match code {
        // Desktop handles a mismatch directly in receive, including one
        // that arrives while resuming a match.
        #[cfg(target_arch = "wasm32")]
        ErrorCode::ProtocolMismatch => match protocol::mismatch_version(&message) {
            Some(theirs) if theirs < PROTOCOL_VERSION => SERVER_BEHIND.to_owned(),
            _ => OUTDATED.to_owned(),
        },
        ErrorCode::LobbyNotFound => "No lobby has that code.".to_owned(),
        ErrorCode::LobbyFull => "That lobby is full.".to_owned(),
        ErrorCode::MatchInProgress => "That lobby's match has already started.".to_owned(),
        ErrorCode::ServerFull => "The server is full. Try again later.".to_owned(),
        _ => message,
    }
}

/// Read what the server sent, send what the session has queued, and keep
/// the connection alive. Runs every frame, whatever the screen.
fn pump(
    time: Res<Time>,
    mut net: NonSendMut<NetClient>,
    mut game: MatchParams,
    account: Res<crate::account::Account>,
    mut telemetry: ResMut<Telemetry>,
) {
    let net = &mut *net;

    let now = time.elapsed_secs_f64();

    if net.socket.is_none() && net.later.is_empty() {
        net.hold(std::mem::take(&mut game.session.outgoing), now);
        if let Some((attempts, wait)) = net.retry {
            let wait = wait - time.delta_secs();
            net.retry = Some((attempts, wait));
            if wait <= 0.0 {
                net.open();
            }
        }
        // The last attempt may fail at once, with no word from a socket.
        if net.status == Status::Offline {
            game.leave_match();
        }
        return;
    }

    // While the connection is new, or the next match has begun, the whole
    // world is on its way anyway.
    if game.session.out_of_step && net.updating && net.later.is_empty() {
        warn!("Out of step with the server; asking for the whole world again");
        net.resync();
        return;
    }

    let mut events = std::mem::take(&mut net.later);
    if let Some((_, receiver)) = net.socket.as_ref() {
        while let Some(event) = receiver.try_recv() {
            events.push(event);
        }
    }
    // Whatever it is, a word from the server. Frames that were not drawn (a
    // tab in the background, a laptop asleep) don't count as silence: the
    // clock moves on by a quarter of a second at most.
    net.quiet = if events.is_empty() {
        net.quiet + time.delta_secs()
    } else {
        0.0
    };
    let mut events = events.into_iter();
    while let Some(event) = events.next() {
        match event {
            WsEvent::Opened => {
                // The key goes to the game's own server only: matches on
                // one a player typed in are not kept to the account.
                net.keyed = is_official(&net.url);
                let device = net.keyed.then(|| *account.key());
                if let Some((sender, _)) = net.socket.as_mut() {
                    sender.send(WsMessage::Binary(protocol::encode(&ClientMessage::Hello {
                        protocol_version: PROTOCOL_VERSION,
                        name: net.name.clone(),
                        resume: net.token,
                        device,
                    })));
                }
            }
            WsEvent::Message(WsMessage::Binary(frame)) => match protocol::decode(&frame) {
                // In particular, a custom server has no earlier check. No
                // lobby or match can arrive before it accepts our Hello.
                #[cfg(not(target_arch = "wasm32"))]
                Ok(message)
                    if net.status == Status::Connecting
                        && !matches!(
                            message,
                            ServerMessage::Welcome { .. } | ServerMessage::Error { .. }
                        ) =>
                {
                    net.notice = Some("The server did not accept the connection.".to_owned());
                    net.disconnect();
                }
                Ok(message) if game.must_wait(&message) => {
                    game.put_away();
                    net.later = std::iter::once(WsEvent::Message(WsMessage::Binary(frame)))
                        .chain(events)
                        .collect();
                    break;
                }
                Ok(message) => receive(net, &mut game, &mut telemetry, message, now),
                Err(err) => warn!("Unreadable message from the server: {err}"),
            },
            WsEvent::Message(_) => {}
            WsEvent::Error(err) => {
                warn!("Connection error: {err}");
                telemetry.push_error("ws_error", &err);
                let why = if net.status == Status::Online {
                    "The connection to the server was lost."
                } else {
                    "Could not reach the server."
                };
                note_lost(&mut telemetry, net, game.in_match(), why);
            }
            WsEvent::Closed if net.refused => net.disconnect(),
            WsEvent::Closed => {
                note_lost(
                    &mut telemetry,
                    net,
                    game.in_match(),
                    "The connection to the server was lost.",
                );
            }
        }
        if net.status != Status::Online && net.socket.is_none() {
            break;
        }
    }
    if net.socket.is_some() && net.quiet >= net.patience() {
        let reached = net.status == Status::Online;
        warn!(
            "No word from the server for {:.0} s: giving this connection up",
            net.quiet
        );
        let why = if reached {
            "The connection to the server was lost."
        } else {
            "Could not reach the server."
        };
        note_lost(&mut telemetry, net, game.in_match(), why);
        if reached {
            net.retry_now();
        }
    }

    net.updating &= game.in_match();
    if !game.in_match() {
        net.held.clear();
    }

    // A connection that could not be brought back takes the match with it.
    if net.status == Status::Offline {
        game.leave_match();
        return;
    }

    let orders = std::mem::take(&mut game.session.outgoing);
    if net.takes_orders() {
        for command in net.held(now).into_iter().chain(orders) {
            net.send(ClientMessage::Command(command));
        }
    } else {
        net.hold(orders, now);
    }

    // Where nothing need come, ask for an answer now and then: silence is
    // how a dead connection is told from a lobby where nothing happens.
    if net.status == Status::Online && !net.updating {
        net.ping_timer -= time.delta_secs();
        if net.ping_timer <= 0.0 {
            net.ping_timer = PING_SECS;
            net.send(ClientMessage::Ping { nonce: 0 });
        }
    }

    // Keep the public list fresh while the player is looking at it.
    if net.status == Status::Online && net.lobby.is_none() {
        net.list_timer -= time.delta_secs();
        if net.list_timer <= 0.0 && *game.state.get() == GameState::Multiplayer {
            net.list_timer = LOBBY_LIST_SECS;
            net.send(ClientMessage::ListLobbies);
        }
    }
}

/// The socket is gone: retry if we can, otherwise tell usage reports.
fn note_lost(telemetry: &mut Telemetry, net: &mut NetClient, in_match: bool, why: &str) {
    let public = net.lobbies.len();
    let in_lobby = net.lobby.is_some();
    net.lost(why);
    if net.status == Status::Offline && (in_lobby || in_match) {
        telemetry.push_lobby(
            "disconnect",
            public,
            if in_match { "match" } else { "lobby" },
        );
    }
}

fn receive(
    net: &mut NetClient,
    game: &mut MatchParams,
    telemetry: &mut Telemetry,
    message: ServerMessage,
    now: f64,
) {
    match message {
        ServerMessage::Welcome { session, resumed } => {
            net.status = Status::Online;
            net.token = Some(session);
            net.retry = None;
            net.list_timer = 0.0;
            if !resumed && net.lobby.take().is_some() {
                // Unless it said itself, before it stopped, that the match is
                // over.
                if !net.stopped {
                    net.notice = Some("The server no longer holds your seat.".to_owned());
                }
                game.leave_match();
            }
            net.stopped = false;
        }
        ServerMessage::LobbyList(lobbies) => net.lobbies = lobbies,
        ServerMessage::LobbyState { lobby, you } => {
            // The match is over for everyone, but the lobby goes on.
            if !lobby.in_match {
                game.leave_match();
            }
            net.lobby = Some(lobby);
            net.you = you;
        }
        ServerMessage::LeftLobby => {
            net.lobby = None;
            net.chat.clear();
            net.list_timer = 0.0;
            game.leave_match();
        }
        ServerMessage::MatchStarted {
            seed,
            tick_rate,
            setup,
            you,
            roster,
            match_id,
        } => {
            net.you = you;
            game.start(seed, tick_rate, &setup, you, &roster);
            // Its entry in the history, for the end-of-match screen.
            game.record.multiplayer(match_id, net.keyed);
        }
        ServerMessage::Keyframe(snapshot) => game.session.keyframe(snapshot),
        ServerMessage::Update(update) => {
            net.updating = game.in_match();
            game.session.receive(update);
        }
        ServerMessage::MatchEnded { reason } => {
            net.stopped = reason == MatchEndReason::ServerShutdown;
            net.notice = Some(
                match reason {
                    MatchEndReason::ServerError => "The match stopped: the server hit a problem.",
                    MatchEndReason::ServerShutdown => "The match stopped: the server shut down.",
                }
                .to_owned(),
            );
            game.leave_match();
        }
        ServerMessage::Error { code, message } => {
            warn!("The server refused a request ({code:?}): {message}");
            net.refused = matches!(code, ErrorCode::ProtocolMismatch | ErrorCode::BadMessage);
            if *game.state.get() == GameState::Multiplayer {
                telemetry.push_lobby(
                    "join_failed",
                    net.lobbies.len(),
                    &protocol::telemetry::label(&format!("{code:?}")),
                );
            }
            #[cfg(not(target_arch = "wasm32"))]
            if code == ErrorCode::ProtocolMismatch {
                // End even a resume attempt immediately. A close/error in
                // the same batch must not overwrite the refusal or retry.
                net.disconnect();
                net.notice = None;
                net.preflight = crate::compatibility::Preflight::refused(
                    &net.url,
                    protocol::mismatch_version(&message),
                );
                return;
            }
            net.notice = Some(refusal(code, message));
        }
        ServerMessage::Pong { .. } => {}
        ServerMessage::Chat { from, text } => net.heard(from, text, now),
    }
}

/// Going back to the main menu leaves the lobby, the match and the server.
fn hang_up(mut net: NonSendMut<NetClient>, mut telemetry: ResMut<Telemetry>) {
    if net.lobby.as_ref().is_some_and(|lobby| !lobby.in_match) {
        telemetry.push_lobby("leave_before_start", net.lobbies.len(), "");
    }
    net.notice = None;
    net.disconnect();
}

pub struct NetPlugin;

impl Plugin for NetPlugin {
    fn build(&self, app: &mut App) {
        app.insert_non_send(NetClient::default())
            .add_systems(OnEnter(GameState::MainMenu), hang_up)
            // Before the session moves the picture on, so a snapshot is
            // shown the frame it arrives.
            .add_systems(Update, pump.before(crate::session::drive_sim));
    }
}

#[cfg(test)]
mod line;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::TEAM_RGB;
    use protocol::SeatChoice;

    #[test]
    fn the_palette_is_the_one_the_protocol_hands_out() {
        assert_eq!(TEAM_RGB.len(), usize::from(protocol::COLOURS));
    }

    fn seat(player: u8, colour: u8) -> SeatInfo {
        SeatInfo {
            player: PlayerId(player),
            name: format!("Player {player}"),
            choice: SeatChoice {
                colour,
                ..SeatChoice::default()
            },
            connected: true,
        }
    }

    /// The game with nothing but what the connection touches: no window,
    /// no rendering.
    fn headless() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<GameState>()
            .init_resource::<MatchRoster>()
            .init_resource::<GameSetupData>()
            .init_resource::<SelectionState>()
            .insert_resource(sim::load_empire_data())
            .insert_non_send(SimSession::default())
            .init_resource::<crate::history::MatchRecord>()
            .insert_resource(crate::account::Account::load_or_make())
            .init_resource::<crate::telemetry::Telemetry>()
            .init_resource::<crate::render::MatchArtLoading>()
            .init_resource::<crate::ui::Tips>()
            .add_plugins(NetPlugin)
            .add_systems(Update, crate::session::drive_sim);
        // Enter the main menu, as the game does on its first frame.
        app.update();
        app
    }

    /// Run frames until `done`, or panic after ten seconds.
    fn until(app: &mut App, what: &str, done: impl Fn(&World) -> bool) {
        let started = std::time::Instant::now();
        while !done(app.world()) {
            assert!(started.elapsed().as_secs() < 10, "timed out waiting {what}");
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.update();
        }
    }

    fn net(world: &World) -> &NetClient {
        world.non_send::<NetClient>()
    }

    fn session(world: &World) -> &SimSession {
        world.non_send::<SimSession>()
    }

    /// A match with a server that is only this: what `say` is given arrives,
    /// and what the game sends goes nowhere. Every frame takes a twentieth
    /// of a second, as a tick does.
    struct Line {
        app: App,
        server: sim::SimRuntime,
        say: Box<dyn Send + Fn(WsEvent) -> std::ops::ControlFlow<()>>,
    }

    impl Line {
        fn in_a_match() -> Self {
            let mut app = headless();
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(50),
            ));
            let setup = SkirmishSetup::against_ai(1, shared::AiDifficulty::Easy);
            let (mut server, _) = sim::SimRuntime::start_match(20, 7, &setup);
            server.step();
            let mut line = Self {
                app,
                server,
                say: Box::new(|_| std::ops::ControlFlow::Continue(())),
            };
            line.connected(false);
            line.update();
            line.frame();
            line.frame();
            let world = line.app.world();
            assert_eq!(
                world.resource::<State<GameState>>().get(),
                &GameState::InGame
            );
            assert!(!net(world).reconnecting());
            line
        }

        /// A connection opens, and the server says what it says to a player
        /// whose seat is in a running match.
        fn connected(&mut self, resumed: bool) {
            // Nobody listens there. The sender is all that is needed of it.
            let options = ewebsock::Options::default();
            let (sender, _) = ewebsock::connect("ws://127.0.0.1:9/", options).unwrap();
            let (receiver, say) = WsReceiver::new();
            self.say = say;
            let mut net = self.app.world_mut().non_send_mut::<NetClient>();
            net.open();
            net.socket = Some((sender, receiver));
            self.tell(ServerMessage::Welcome {
                session: SessionToken(7),
                resumed,
            });
            self.tell(ServerMessage::LobbyState {
                lobby: LobbyInfo {
                    code: protocol::LobbyCode("ABCDE".to_owned()),
                    name: "Game".to_owned(),
                    public: false,
                    host: PlayerId::PLAYER_1,
                    seats: vec![seat(1, 0)],
                    settings: protocol::LobbySettings::default(),
                    in_match: true,
                },
                you: PlayerId::PLAYER_1,
            });
            self.tell(ServerMessage::MatchStarted {
                seed: 7,
                tick_rate: 20,
                setup: SkirmishSetup::against_ai(1, shared::AiDifficulty::Easy),
                you: PlayerId::PLAYER_1,
                roster: vec![seat(1, 0)],
                match_id: protocol::history::MatchId::from_random(3),
            });
            let world = self.server.get_snapshot().unwrap().clone();
            self.tell(ServerMessage::Keyframe(world));
        }

        fn tell(&self, message: ServerMessage) {
            let frame = protocol::encode(&message);
            let _ = (self.say)(WsEvent::Message(WsMessage::Binary(frame)));
        }

        /// The server plays a tick and tells of it.
        fn update(&mut self) {
            let before = self.server.get_snapshot().unwrap().clone();
            self.server.step();
            let after = self.server.get_snapshot().unwrap();
            self.tell(ServerMessage::Update(protocol::diff(&before, after)));
        }

        fn frame(&mut self) {
            self.app.update();
        }

        /// So many seconds in which nothing arrives.
        fn silence(&mut self, seconds: f32) {
            for _ in 0..(seconds * 20.0).round() as u32 {
                self.frame();
            }
        }

        fn net(&self) -> &NetClient {
            net(self.app.world())
        }

        fn order(&mut self) {
            self.app
                .world_mut()
                .non_send_mut::<SimSession>()
                .enqueue(GameCommand::Resign);
        }
    }

    #[test]
    fn a_match_that_goes_quiet_is_told_and_then_taken_up_on_a_new_connection() {
        let mut line = Line::in_a_match();
        line.silence(1.5);
        assert!(!line.net().reconnecting(), "a hiccup");
        line.silence(1.0);
        assert!(line.net().reconnecting());
        assert!(line.net().socket.is_some(), "it may still come back");
        // It does.
        line.update();
        line.frame();
        assert!(!line.net().reconnecting());

        // It doesn't: the connection is given up, and a new one asked for at
        // once.
        line.silence(5.5);
        assert!(line.net().reconnecting());
        assert_eq!(line.net().status, Status::Connecting);
        let state = |line: &Line| {
            line.app
                .world()
                .resource::<State<GameState>>()
                .get()
                .clone()
        };
        assert_eq!(state(&line), GameState::InGame);
        // The seat is taken back, and the match goes on where it is by now.
        for _ in 0..200 {
            line.server.step();
        }
        line.connected(true);
        line.update();
        line.frame();
        line.frame();
        assert!(!line.net().reconnecting());
        assert_eq!(state(&line), GameState::InGame);
        assert!(session(line.app.world()).tick() > 200);
    }

    #[test]
    fn a_whole_world_may_take_a_slow_line_a_while() {
        let mut line = Line::in_a_match();
        line.connected(true);
        line.frame();
        // No update has come on this connection yet, and it asks for signs
        // of life meanwhile.
        line.silence(20.0);
        assert_eq!(line.net().status, Status::Online);
        assert!(!line.net().reconnecting());
        line.silence(11.0);
        assert!(line.net().reconnecting());
    }

    #[test]
    fn an_attempt_nobody_answers_is_given_up() {
        let mut line = Line::in_a_match();
        line.silence(5.5);
        let attempt = |line: &mut Line| {
            // As a network that swallows everything has it.
            let options = ewebsock::Options::default();
            let (sender, _) = ewebsock::connect("ws://127.0.0.1:9/", options).unwrap();
            let (receiver, say) = WsReceiver::new();
            line.say = say;
            let mut net = line.app.world_mut().non_send_mut::<NetClient>();
            net.open();
            net.socket = Some((sender, receiver));
        };
        attempt(&mut line);
        let before = line.net().retry.unwrap().0;
        line.silence(9.0);
        assert!(line.net().socket.is_some());
        line.silence(1.5);
        assert_eq!(line.net().retry.unwrap().0, before + 1);
        assert_eq!(line.net().status, Status::Connecting);
    }

    #[test]
    fn orders_given_while_the_line_is_down_go_out_when_it_is_back() {
        let mut line = Line::in_a_match();
        line.order();
        line.frame();
        assert!(line.net().held.is_empty(), "sent");
        line.silence(1.0);
        line.order();
        line.frame();
        assert_eq!(line.net().held.len(), 1);
        // The line comes back by itself.
        line.update();
        line.frame();
        assert!(line.net().held.is_empty());

        // On a new connection too, those not older than twenty seconds.
        line.silence(5.5);
        line.order();
        line.silence(15.0);
        for _ in 0..KEPT_ORDERS + 5 {
            line.order();
        }
        line.frame();
        assert_eq!(line.net().held.len(), KEPT_ORDERS);
        let now = line.app.world().resource::<Time>().elapsed_secs_f64();
        let mut net = line.app.world_mut().non_send_mut::<NetClient>();
        net.held[0].0 = now - 21.0;
        assert_eq!(net.held(now).len(), KEPT_ORDERS - 1);
        assert!(net.held.is_empty());
    }

    #[test]
    fn a_server_that_said_it_stops_has_the_last_word() {
        let mut line = Line::in_a_match();
        line.tell(ServerMessage::MatchEnded {
            reason: MatchEndReason::ServerShutdown,
        });
        line.frame();
        let _ = (line.say)(WsEvent::Closed);
        line.frame();
        assert!(line.net().reconnecting(), "for the next one");
        // The new server knows nothing of the seat.
        line.connected(false);
        line.frame();
        assert_eq!(
            line.net().notice.as_deref(),
            Some("The match stopped: the server shut down.")
        );
    }

    fn lobby(in_match: bool) -> LobbyInfo {
        LobbyInfo {
            code: protocol::LobbyCode("ABC23".to_owned()),
            name: "Friday game".to_owned(),
            public: false,
            host: PlayerId(2),
            seats: vec![seat(1, 0), seat(2, 1)],
            settings: protocol::LobbySettings::default(),
            in_match,
        }
    }

    /// What the server says of the lobby.
    fn lobby_is(in_match: bool) -> ServerMessage {
        ServerMessage::LobbyState {
            lobby: lobby(in_match),
            you: PlayerId::PLAYER_1,
        }
    }

    /// What it says as a match begins, and the first world of it.
    fn match_begins(seed: u64, tick: u64) -> [ServerMessage; 2] {
        [
            ServerMessage::MatchStarted {
                seed,
                tick_rate: 20,
                setup: SkirmishSetup {
                    extra_humans: 1,
                    ..SkirmishSetup::default()
                },
                you: PlayerId::PLAYER_1,
                roster: lobby(true).seats,
                match_id: protocol::history::MatchId::from_random(seed.into()),
            },
            ServerMessage::Keyframe(shared::WorldSnapshot::new(tick)),
        ]
    }

    /// Take in all of `messages` in one frame, as after a while in a
    /// background tab, and run the next few.
    fn hear(app: &mut App, messages: impl IntoIterator<Item = ServerMessage>) {
        let mut net = app.world_mut().non_send_mut::<NetClient>();
        net.status = Status::Online;
        net.later.extend(
            messages
                .into_iter()
                .map(|message| WsEvent::Message(WsMessage::Binary(protocol::encode(&message)))),
        );
        for _ in 0..4 {
            app.update();
        }
    }

    #[test]
    fn a_match_never_begins_on_the_map_of_the_one_before() {
        use crate::render::TerrainChunk;
        let mut app = headless();
        app.init_resource::<crate::presentation::VisualMap>()
            .init_resource::<crate::presentation::NodeVisuals>()
            .init_resource::<crate::render::ShownBars>()
            .init_resource::<crate::input::BuildingPlacementState>()
            .add_systems(
                OnEnter(GameState::Multiplayer),
                crate::presentation::teardown_match,
            );
        app.world_mut()
            .resource_mut::<NextState<GameState>>()
            .set(GameState::Multiplayer);
        app.update();
        // The match on screen, and how many pieces of ground there are.
        let shown = |app: &mut App| {
            let ground = app
                .world_mut()
                .query::<&TerrainChunk>()
                .iter(app.world())
                .count();
            let world = app.world();
            let state = world.resource::<State<GameState>>().get().clone();
            let session = session(world);
            (state, session.seed, session.tick(), ground)
        };
        // Its ground, laid as it begins, and something selected.
        let play = |app: &mut App| {
            app.world_mut().spawn(TerrainChunk);
            let mut selection = app.world_mut().resource_mut::<SelectionState>();
            selection.select(vec![shared::EntityId(4)]);
        };
        let selected = |app: &App| app.world().resource::<SelectionState>().selected.len();

        hear(
            &mut app,
            [lobby_is(true)].into_iter().chain(match_begins(1, 10)),
        );
        assert_eq!(shown(&mut app), (GameState::InGame, 1, 10, 0));
        play(&mut app);

        // It ended while nobody looked, and the host has begun the next.
        let next = [lobby_is(false), lobby_is(true)];
        hear(&mut app, next.into_iter().chain(match_begins(2, 5)));
        assert_eq!(shown(&mut app), (GameState::InGame, 2, 5, 0));
        assert_eq!(selected(&app), 0, "ids start over with every match");
        play(&mut app);

        // The same with the connection down meanwhile: no word of the end.
        let back = || {
            let welcome = ServerMessage::Welcome {
                session: SessionToken(7),
                resumed: true,
            };
            [welcome, lobby_is(true)].into_iter()
        };
        hear(&mut app, back().chain(match_begins(3, 8)));
        assert_eq!(shown(&mut app), (GameState::InGame, 3, 8, 0));
        play(&mut app);

        // Back in the same match nothing is put away.
        hear(&mut app, back().chain(match_begins(3, 9)));
        assert_eq!(shown(&mut app), (GameState::InGame, 3, 9, 1));
        assert_eq!(selected(&app), 1);

        // Nor is a match entered whose lobby has been left since.
        let gone = [ServerMessage::LeftLobby];
        hear(&mut app, match_begins(4, 1).into_iter().chain(gone));
        assert_eq!(shown(&mut app).0, GameState::Multiplayer);
    }

    /// Hosts and plays a match on a real server. Needs one running, so it
    /// is not part of the usual run:
    ///
    /// ```text
    /// RISE_TEST_SERVER=ws://127.0.0.1:8080/ws cargo test -p client -- --ignored
    /// ```
    #[test]
    #[ignore = "needs a running rise-of-empires-server"]
    fn hosts_and_plays_a_match_on_a_real_server() {
        let url = std::env::var("RISE_TEST_SERVER").expect("RISE_TEST_SERVER");
        let mut app = headless();
        let send =
            |app: &mut App, message| app.world_mut().non_send_mut::<NetClient>().send(message);

        #[cfg(not(target_arch = "wasm32"))]
        if is_official(&url) {
            use crate::compatibility::Gate;
            loop {
                let mut net = app.world_mut().non_send_mut::<NetClient>();
                net.preflight.poll(&url);
                match net.preflight.gate(&url) {
                    Gate::Checking => std::thread::sleep(std::time::Duration::from_millis(5)),
                    Gate::Open => break,
                    blocked => panic!("server check failed: {blocked:?}"),
                }
            }
        }
        app.world_mut()
            .non_send_mut::<NetClient>()
            .connect(&url, "Ada");
        until(&mut app, "to connect", |w| net(w).status == Status::Online);

        send(
            &mut app,
            ClientMessage::CreateLobby {
                name: "Test game".to_owned(),
                public: false,
                settings: protocol::LobbySettings {
                    map: shared::MapKind::Riverlands,
                    opening: shared::Opening::Inland,
                    ai_opponents: 1,
                    ..Default::default()
                },
            },
        );
        until(&mut app, "for the lobby", |w| net(w).lobby.is_some());
        assert!(net(app.world()).is_host());

        send(
            &mut app,
            ClientMessage::SetSeat(SeatChoice {
                empire: Some(shared::EmpireId::new("romans")),
                leader: Some(shared::LeaderId::new("julius_caesar")),
                colour: 2,
            }),
        );
        until(&mut app, "for the seat", |w| {
            net(w).seat().is_some_and(|seat| seat.choice.colour == 2)
        });

        send(&mut app, ClientMessage::StartMatch);
        until(&mut app, "for the match", |w| {
            session(w).current.is_some()
                && *w.resource::<State<GameState>>().get() == GameState::InGame
        });
        let world = app.world();
        assert!(session(world).remote);
        let map = session(world).info.as_ref().unwrap().map();
        assert_eq!(map.kind(), shared::MapKind::Riverlands);
        assert_eq!(map.opening(), shared::Opening::Inland);
        let digest = map.digest();
        assert_eq!(session(world).player, PlayerId::PLAYER_1);
        let roster = world.resource::<MatchRoster>();
        assert_eq!(roster.seats.len(), 2);
        assert_eq!(roster.seats[0].leader, "Julius Caesar");
        // The opponent is named as the server deals it.
        let dealt = session(world).current.as_ref().unwrap().players[1]
            .ruler
            .clone();
        assert_eq!(roster.seats[1].empire_id, dealt.map(|ruler| ruler.empire));
        assert_eq!(
            crate::render::team_rgb(Some(PlayerId::PLAYER_1)),
            TEAM_RGB[2]
        );
        assert!(world.resource::<GameSetupData>().player_setup.is_some());

        // A line of chat comes back from the server, from our seat.
        assert!(app
            .world_mut()
            .non_send_mut::<NetClient>()
            .say("  good luck\n"));
        until(&mut app, "for the chat", |w| !net(w).chat.is_empty());
        let line = net(app.world()).chat[0].clone();
        assert_eq!(
            (line.from, line.name.as_str(), line.text.as_str()),
            (PlayerId::PLAYER_1, "Ada", "good luck")
        );

        // Order a citizen west and watch it go.
        let citizen = |world: &World| {
            let snapshot = session(world).current.clone().unwrap();
            snapshot
                .entities
                .into_iter()
                .find(|entity| {
                    entity.owner == Some(PlayerId::PLAYER_1)
                        && entity.entity_type == shared::EntityType::Unit(shared::UnitType::Citizen)
                })
                .unwrap()
        };
        let before = citizen(app.world());
        app.world_mut()
            .non_send_mut::<SimSession>()
            .enqueue(shared::GameCommand::Move {
                entities: vec![before.id],
                target_x: before.position[0] - 6.0,
                target_z: before.position[2],
                facing: None,
            });
        let tick = session(app.world()).tick();
        until(&mut app, "for 40 ticks", |w| session(w).tick() >= tick + 40);
        let after = citizen(app.world());
        assert_eq!(after.id, before.id);
        assert!(after.position[0] < before.position[0] - 2.0, "{after:?}");
        // Every hash the server sent matched: no resync was needed.
        assert!(!net(app.world()).reconnecting());

        // Drop the connection: the seat is taken back and the match resumes
        // from a keyframe, without leaving the game.
        app.world_mut().non_send_mut::<NetClient>().resync();
        assert!(net(app.world()).reconnecting());
        until(&mut app, "to reconnect", |w| {
            net(w).status == Status::Online && !net(w).reconnecting()
        });
        let tick = session(app.world()).tick();
        until(&mut app, "for the match to go on", |w| {
            session(w).tick() >= tick + 20
        });
        assert_eq!(
            *app.world().resource::<State<GameState>>().get(),
            GameState::InGame
        );

        assert_eq!(
            session(app.world()).info.as_ref().unwrap().map().digest(),
            digest
        );

        // Leaving the lobby leaves the match.
        send(&mut app, ClientMessage::LeaveLobby);
        until(&mut app, "to leave", |w| {
            net(w).lobby.is_none()
                && *w.resource::<State<GameState>>().get() == GameState::Multiplayer
        });
    }

    #[cfg(target_arch = "wasm32")]
    #[test]
    fn a_player_hears_whether_the_game_or_the_server_is_behind() {
        let told = |theirs| {
            refusal(
                ErrorCode::ProtocolMismatch,
                protocol::mismatch_message(theirs),
            )
        };
        assert_eq!(told(PROTOCOL_VERSION + 1), OUTDATED);
        assert_eq!(told(PROTOCOL_VERSION - 1), SERVER_BEHIND);
        // Whatever else a server of another version might say.
        let other = refusal(ErrorCode::ProtocolMismatch, "Update the game.".to_owned());
        assert_eq!(other, OUTDATED);
        // It is said as it is: only what the player can do has a button.
        assert!(OUTDATED.contains("Reload"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_failed_check_cannot_open_the_official_socket() {
        use crate::compatibility::Preflight;
        for preflight in [
            Preflight::Idle,
            Preflight::Unreachable,
            Preflight::refused(DEFAULT_SERVER_URL, Some(PROTOCOL_VERSION + 1)),
            Preflight::refused(DEFAULT_SERVER_URL, Some(PROTOCOL_VERSION - 1)),
        ] {
            let mut net = NetClient {
                preflight,
                ..default()
            };
            net.connect(DEFAULT_SERVER_URL, "Ada");
            assert_eq!(net.status, Status::Offline);
            assert!(net.socket.is_none());
            assert!(net.url.is_empty());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_protocol_refusal_ends_retries_even_if_the_socket_then_fails() {
        use crate::compatibility::Gate;
        let mut line = Line::in_a_match();
        let required = PROTOCOL_VERSION + 1;
        {
            let mut net = line.app.world_mut().non_send_mut::<NetClient>();
            net.status = Status::Connecting;
            net.url = DEFAULT_SERVER_URL.to_owned();
            net.retry = Some((1, 0.0));
        }
        line.tell(ServerMessage::Error {
            code: ErrorCode::ProtocolMismatch,
            message: protocol::mismatch_message(required),
        });
        let _ = (line.say)(WsEvent::Error("reset".into()));
        line.frame();
        line.frame();
        assert_eq!(line.net().status, Status::Offline);
        assert!(!line.net().reconnecting());
        assert!(line.net().token.is_none() && line.net().lobby.is_none());
        assert_eq!(
            line.net().preflight.gate(DEFAULT_SERVER_URL),
            Gate::Update(required)
        );
        assert_eq!(
            *line.app.world().resource::<State<GameState>>().get(),
            GameState::Multiplayer
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_custom_server_must_welcome_us_before_showing_a_lobby() {
        let mut app = headless();
        let mut connection = app.world_mut().non_send_mut::<NetClient>();
        connection.status = Status::Connecting;
        connection.url = "wss://play.example/ws".to_owned();
        connection
            .later
            .push(WsEvent::Message(WsMessage::Binary(protocol::encode(
                &lobby_is(false),
            ))));
        app.update();
        assert_eq!(net(app.world()).status, Status::Offline);
        assert!(net(app.world()).lobby.is_none());
    }

    #[test]
    fn chat_is_named_from_the_lobby_and_kept_short() {
        let mut net = NetClient {
            lobby: Some(lobby(true)),
            ..NetClient::default()
        };
        net.lobby.as_mut().unwrap().seats[1].name = "Ben".to_owned();
        net.heard(PlayerId(2), "hello".to_owned(), 3.5);
        // Someone who has left by the time it arrives.
        net.heard(PlayerId(5), "bye".to_owned(), 4.0);
        // The server itself, which has no seat.
        net.heard(protocol::SERVER, "one more minute".to_owned(), 4.5);
        let names: Vec<&str> = net.chat.iter().map(|line| line.name.as_str()).collect();
        assert_eq!(names, ["Ben", "Player 5", "Server"]);
        assert_eq!(net.chat[0].at, 3.5);

        for n in 0..CHAT_LINES + 5 {
            net.heard(PlayerId(1), n.to_string(), 5.0);
        }
        assert_eq!(net.chat.len(), CHAT_LINES);
        assert_eq!(net.chat[0].text, "5");

        // Nothing to say is not sent (and offline, nothing is).
        assert!(!net.say(" \t "));
        assert!(net.say("hi"));
    }

    #[test]
    fn a_lost_connection_is_retried_only_with_a_seat_to_take_back() {
        let mut net = NetClient {
            status: Status::Online,
            ..NetClient::default()
        };
        net.lost("gone");
        assert_eq!(net.status, Status::Offline);
        assert_eq!(net.notice.as_deref(), Some("gone"));
        assert!(!net.reconnecting());

        let mut net = NetClient {
            status: Status::Online,
            token: Some(SessionToken(7)),
            lobby: Some(LobbyInfo {
                code: protocol::LobbyCode("ABCDE".to_owned()),
                name: "Game".to_owned(),
                public: false,
                host: PlayerId::PLAYER_1,
                seats: vec![seat(1, 0)],
                settings: protocol::LobbySettings::default(),
                in_match: true,
            }),
            ..NetClient::default()
        };
        net.lost("gone");
        assert!(net.reconnecting());
        assert_eq!(net.status, Status::Connecting);
        assert!(net.notice.is_none());
        // The seat is still ours to ask for.
        assert_eq!(net.token, Some(SessionToken(7)));
        assert!(net.lobby.is_some());

        // Until the attempts run out.
        net.retry = Some((MAX_RETRIES, 0.0));
        net.lost("gone for good");
        assert_eq!(net.status, Status::Offline);
        assert!(net.lobby.is_none() && net.token.is_none());
    }
}
