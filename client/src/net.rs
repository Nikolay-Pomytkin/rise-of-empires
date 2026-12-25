//! The connection to a multiplayer server.
//!
//! One WebSocket, on desktop and in the browser alike, carrying `protocol`
//! messages. It is open from the multiplayer screen until the player goes
//! back to the main menu. In a match the server runs the sim: what arrives
//! here goes into [`SimSession`] as snapshots, and the orders the session
//! collects go back out.
//!
//! A dropped connection is retried with the session token the server gave,
//! which takes back the player's seat in the lobby or the running match.

use bevy::ecs::system::{NonSendMut, SystemParam};
use bevy::prelude::*;
use ewebsock::{WsEvent, WsMessage, WsReceiver, WsSender};
use protocol::{
    ClientMessage, ErrorCode, LobbyInfo, LobbySummary, MatchEndReason, SeatInfo, ServerMessage,
    SessionToken, PROTOCOL_VERSION,
};
use shared::{PlayerId, PlayerSetup, SkirmishSetup};

use crate::game_state::{GameSetupData, GameState};
use crate::input::SelectionState;
use crate::session::{MatchRoster, SimSession};
use crate::telemetry::Telemetry;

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
    /// The server refused us outright and is about to hang up; the notice
    /// already says why.
    refused: bool,
    list_timer: f32,
    /// The hello carried this copy's key: the server records our matches
    /// to its account (the game's own server only).
    keyed: bool,
    /// What arrived behind the start of a match while another was still on
    /// screen, from that start on: it is taken in a frame later, once the
    /// other has been put away ([`MatchParams::must_wait`]).
    held: Vec<WsEvent>,
}

impl Default for NetClient {
    fn default() -> Self {
        Self {
            socket: None,
            status: Status::Offline,
            url: String::new(),
            name: String::new(),
            token: None,
            lobbies: Vec::new(),
            lobby: None,
            you: PlayerId::PLAYER_1,
            notice: None,
            chat: Vec::new(),
            retry: None,
            refused: false,
            list_timer: 0.0,
            keyed: false,
            held: Vec::new(),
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

    /// Whether the connection is down and being retried.
    pub fn reconnecting(&self) -> bool {
        self.retry.is_some()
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
        let name = self
            .lobby
            .as_ref()
            .and_then(|lobby| lobby.seats.iter().find(|seat| seat.player == from))
            .map_or_else(|| format!("Player {}", from.0), |seat| seat.name.clone());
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
        // A `wss://` connection needs to be told which cryptography to use,
        // once per process. An error only means it already was.
        #[cfg(not(target_arch = "wasm32"))]
        let _ = rustls::crypto::ring::default_provider().install_default();
        match ewebsock::connect(&self.url, ewebsock::Options::default()) {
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

/// What the player is told when the server speaks another version of the
/// protocol. The multiplayer screen offers the download under it.
pub const OUTDATED: &str = "This version of the game cannot play on that server. Update the game.";

fn refusal(code: ErrorCode, message: String) -> String {
    match code {
        ErrorCode::ProtocolMismatch => OUTDATED.to_owned(),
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

    if net.socket.is_none() && net.held.is_empty() {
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

    let mut events = std::mem::take(&mut net.held);
    if let Some((_, receiver)) = net.socket.as_ref() {
        while let Some(event) = receiver.try_recv() {
            events.push(event);
        }
    }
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
                Ok(message) if game.must_wait(&message) => {
                    game.put_away();
                    net.held = std::iter::once(WsEvent::Message(WsMessage::Binary(frame)))
                        .chain(events)
                        .collect();
                    break;
                }
                Ok(message) => receive(
                    net,
                    &mut game,
                    &mut telemetry,
                    message,
                    time.elapsed_secs_f64(),
                ),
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

    // A connection that could not be brought back takes the match with it.
    if net.status == Status::Offline {
        game.leave_match();
        return;
    }

    for command in std::mem::take(&mut game.session.outgoing) {
        net.send(ClientMessage::Command(command));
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
                net.notice = Some("The server no longer holds your seat.".to_owned());
                game.leave_match();
            }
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
        ServerMessage::Update(delta) => {
            if !game.session.apply_update(delta) {
                warn!("Out of step with the server; asking for the whole world again");
                net.resync();
            }
        }
        ServerMessage::MatchEnded { reason } => {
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
            .add_plugins(NetPlugin);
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
        net.held.extend(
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
        let names: Vec<&str> = net.chat.iter().map(|line| line.name.as_str()).collect();
        assert_eq!(names, ["Ben", "Player 5"]);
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
