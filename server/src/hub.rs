//! Sessions and lobbies: who is connected, who sits where, which lobbies
//! are playing.
//!
//! All of it is in memory, behind one lock. Every method is short and never
//! waits: messages go out through [`Outbox`]es, which only queue, and
//! matches are fed through channels.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Instant;

use protocol::history::{
    difficulty_label, map_label, opening_label, victory_label, Ending, MatchId,
};
use protocol::{
    ClientMessage, ErrorCode, LobbyCode, LobbyInfo, LobbySettings, LobbySummary, MatchEndReason,
    SeatChoice, SeatInfo, ServerMessage, SessionToken, LOBBY_CODE_ALPHABET, LOBBY_CODE_CHARS,
    MAX_NAME_CHARS,
};
use serde::Serialize;
use shared::{GameCommand, PlayerId, Ruler, SkirmishSetup, MAX_AI_OPPONENTS, MAX_PLAYERS};

use crate::config::Config;
use crate::match_runner::{self, MatchInput, MatchParams};
use crate::metrics::Metrics;
use crate::outbox::Outbox;
use crate::record::{HumanSeat, KeyHash, RecordSink};

/// Longest empire or leader id a seat may name, in bytes.
const MAX_ID_BYTES: usize = 64;

/// Lines of chat a player may send at once, and how many more they may send
/// a second after that. Each line goes to everyone in the lobby, so chat has
/// a limit of its own, well under the connection's limit on messages.
const CHAT_BURST: f64 = 5.0;
const CHAT_PER_SECOND: f64 = 0.5;

/// Wrong lobby codes one network may try at once, and how many more a
/// second after that: one every ten seconds. A private lobby's code is all
/// that keeps a stranger out of it, and there are few enough codes
/// (`LOBBY_CODE_CHARS` of `LOBBY_CODE_ALPHABET`) that someone trying them
/// as fast as a connection may send would soon come upon one. A player who
/// mistypes theirs a few times is far below this.
const GUESS_BURST: f64 = 10.0;
const GUESS_PER_SECOND: f64 = 0.1;
/// Networks whose guesses are remembered before those with all theirs back
/// are forgotten.
const GUESSERS_KEPT: usize = 10_000;

/// A refused request: the code, and a sentence for the player.
type Refusal = (ErrorCode, &'static str);

/// Take the hub's lock. A panic while it was held does not take the whole
/// server down with it.
pub fn lock(hub: &Mutex<Hub>) -> MutexGuard<'_, Hub> {
    hub.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Hub {
    config: Arc<Config>,
    /// This hub, for a match thread to report a failure to.
    me: Weak<Mutex<Hub>>,
    live_matches: Arc<AtomicUsize>,
    /// Where matches hand their records, when they are kept.
    records: Option<RecordSink>,
    metrics: Arc<Metrics>,
    sessions: HashMap<SessionToken, Session>,
    lobbies: HashMap<LobbyCode, Lobby>,
    /// The wrong lobby codes each network may still try, in memory only.
    guesses: HashMap<IpAddr, Allowance>,
    next_connection: u64,
    next_game: u64,
    /// The server is to stop: no lobby is opened and no match begins.
    retiring: bool,
}

struct Session {
    name: String,
    /// The hash of the key the player's copy of the game sent in its hello:
    /// their matches are recorded to the account it belongs to.
    device: Option<KeyHash>,
    /// `web` or `desktop`.
    platform: &'static str,
    /// The network it first connected from (`http::network_of`): what the
    /// seats held for one address are counted by. In memory only, and
    /// never logged.
    network: IpAddr,
    /// The live connection, if there is one.
    connection: Option<Connection>,
    lobby: Option<LobbyCode>,
    /// When the connection was lost, while the seat is being held.
    dropped_at: Option<Instant>,
    /// Lines of chat it may send now: up to [`CHAT_BURST`], refilled at
    /// [`CHAT_PER_SECOND`].
    chat: Allowance,
}

/// How many of something may be done now: up to `burst`, refilled at
/// `per_second`.
struct Allowance {
    left: f64,
    at: Instant,
    burst: f64,
    per_second: f64,
}

impl Allowance {
    fn new(now: Instant, burst: f64, per_second: f64) -> Self {
        Self {
            left: burst,
            at: now,
            burst,
            per_second,
        }
    }

    /// Bring what is left up to `now`.
    fn refill(&mut self, now: Instant) {
        let since = now.saturating_duration_since(self.at).as_secs_f64();
        self.left = (self.left + since * self.per_second).min(self.burst);
        self.at = now;
    }

    /// Whether one may be done at `now`; if so, it is counted.
    fn spend(&mut self, now: Instant) -> bool {
        self.refill(now);
        if self.left < 1.0 {
            return false;
        }
        self.left -= 1.0;
        true
    }

    /// Whether one may be done at `now`, without counting it.
    fn has_one(&mut self, now: Instant) -> bool {
        self.refill(now);
        self.left >= 1.0
    }

    /// Whether, at `now`, nothing has been spent that has not come back.
    fn is_full(&mut self, now: Instant) -> bool {
        self.refill(now);
        self.left >= self.burst
    }
}

struct Connection {
    id: u64,
    outbox: Outbox,
}

struct Lobby {
    name: String,
    public: bool,
    /// The network it was opened from, whose share of the lobbies it counts
    /// towards for as long as it is there. In memory only, and never logged.
    network: IpAddr,
    settings: LobbySettings,
    /// The human players. A seat's place is its player id, less one. Before
    /// the match a leaver's seat is removed and those behind move up; once
    /// it starts, seats stay put and a leaver's is marked `gone`.
    seats: Vec<Seat>,
    /// Index of the host's seat.
    host: usize,
    game: Option<Game>,
}

struct Seat {
    token: SessionToken,
    name: String,
    choice: SeatChoice,
    /// Left during the match. Their empire stays in the world, idle.
    gone: bool,
}

/// A lobby's running match.
struct Game {
    id: u64,
    /// Its id in the players' histories.
    match_id: MatchId,
    input: Sender<MatchInput>,
    seed: u64,
    tick_rate: u32,
    setup: SkirmishSetup,
    started_at: Instant,
}

/// One seat in a live lobby snapshot for the admin dashboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LiveSeatSnapshot {
    pub player: u8,
    pub name: String,
    pub platform: String,
    pub empire: String,
    pub leader: String,
    pub connected: bool,
    pub dropped_secs: Option<u64>,
    pub gone: bool,
    pub is_host: bool,
}

/// One open or in-match lobby in a live snapshot for the admin dashboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LiveLobbySnapshot {
    pub code: String,
    pub name: String,
    pub public: bool,
    pub map: String,
    pub opening: String,
    pub victory: String,
    pub difficulty: String,
    pub ai_opponents: u8,
    pub host: String,
    pub in_match: bool,
    pub match_id: Option<String>,
    pub match_elapsed_secs: Option<u64>,
    pub seats: Vec<LiveSeatSnapshot>,
}

impl Hub {
    pub fn new(
        config: Arc<Config>,
        live_matches: Arc<AtomicUsize>,
        records: Option<RecordSink>,
        metrics: Arc<Metrics>,
    ) -> Arc<Mutex<Hub>> {
        Arc::new_cyclic(|me| {
            Mutex::new(Hub {
                config,
                me: me.clone(),
                live_matches,
                records,
                metrics,
                sessions: HashMap::new(),
                lobbies: HashMap::new(),
                guesses: HashMap::new(),
                next_connection: 0,
                next_game: 0,
                retiring: false,
            })
        })
    }

    /// A connection has said hello, from `network`, from a copy of the game
    /// whose key hashes to `device`, if it sent one. Returns its session
    /// and a number that tells this connection from an older one on the
    /// same session.
    ///
    /// A network has no more sessions than it may have connections
    /// (`Config::max_connections_per_address`). A seat is held for a player
    /// who dropped, and its lobby or match with it, so someone connecting,
    /// opening a lobby and leaving over and over would otherwise hold every
    /// lobby and match the server allows with one connection at a time.
    /// Past its share, a new session from a network takes the place of the
    /// one from it that has been gone the longest.
    pub fn hello(
        &mut self,
        name: &str,
        resume: Option<SessionToken>,
        device: Option<KeyHash>,
        platform: &'static str,
        network: IpAddr,
        outbox: Outbox,
    ) -> (SessionToken, u64) {
        self.next_connection += 1;
        let id = self.next_connection;

        if let Some(token) = resume {
            if let Some(session) = self.sessions.get_mut(&token) {
                // A connection the server has not yet noticed is dead may
                // still be attached. The new one replaces it.
                if let Some(old) = session.connection.take() {
                    old.outbox.kick();
                }
                outbox.send(&ServerMessage::Welcome {
                    session: token,
                    resumed: true,
                });
                session.connection = Some(Connection { id, outbox });
                session.dropped_at = None;
                // The seat stays the account's it was taken for.
                session.device = session.device.or(device);
                // And is counted where its player now is: one who comes
                // back from another network takes a seat of that one's
                // share, not of the share they left.
                session.network = network;
                if let Some(code) = session.lobby.clone() {
                    self.broadcast_lobby(&code);
                    self.enter_match(&code, token);
                }
                self.keep_to_share(network);
                return (token, id);
            }
        }

        let token = loop {
            let token = SessionToken(rand::random());
            if !self.sessions.contains_key(&token) {
                break token;
            }
        };
        outbox.send(&ServerMessage::Welcome {
            session: token,
            resumed: false,
        });
        self.sessions.insert(
            token,
            Session {
                name: clean_name(name).unwrap_or_else(|| "Player".to_string()),
                device,
                platform,
                network,
                connection: Some(Connection { id, outbox }),
                lobby: None,
                dropped_at: None,
                chat: Allowance::new(Instant::now(), CHAT_BURST, CHAT_PER_SECOND),
            },
        );
        self.keep_to_share(network);
        (token, id)
    }

    /// Give up the seats held for players from `network` who have been gone
    /// the longest, until it has no more sessions than its share.
    fn keep_to_share(&mut self, network: IpAddr) {
        let of_network = |session: &&Session| session.network == network;
        let held = self.sessions.values().filter(of_network).count();
        let over = held.saturating_sub(self.config.max_connections_per_address);
        if over == 0 {
            return;
        }
        let mut gone: Vec<(Instant, SessionToken)> = self
            .sessions
            .iter()
            .filter(|(_, session)| session.network == network)
            .filter_map(|(token, session)| Some((session.dropped_at?, *token)))
            .collect();
        gone.sort_by_key(|(at, _)| *at);
        for (_, token) in gone.into_iter().take(over) {
            let _ = self.leave(token);
            self.sessions.remove(&token);
        }
    }

    /// A message from a connection that has said hello.
    pub fn handle(&mut self, token: SessionToken, connection: u64, message: ClientMessage) {
        if !self.is_current(token, connection) {
            return;
        }
        let leaves = matches!(message, ClientMessage::LeaveLobby);
        let begins = matches!(
            message,
            ClientMessage::CreateLobby { .. }
                | ClientMessage::JoinLobby { .. }
                | ClientMessage::StartMatch
        );
        if self.retiring && begins {
            self.let_go(token);
            return;
        }
        let result = match message {
            ClientMessage::Hello { .. } => Err((ErrorCode::BadMessage, "Already said hello.")),
            ClientMessage::ListLobbies => {
                let list = self.summaries();
                self.send(token, &ServerMessage::LobbyList(list));
                Ok(())
            }
            ClientMessage::CreateLobby {
                name,
                public,
                settings,
            } => self.create_lobby(token, &name, public, settings),
            ClientMessage::JoinLobby { code } => self.join_lobby(token, &code),
            ClientMessage::LeaveLobby => self.leave(token),
            ClientMessage::SetSeat(choice) => self.set_seat(token, choice),
            ClientMessage::UpdateSettings(settings) => self.update_settings(token, settings),
            ClientMessage::StartMatch => self.start_match(token),
            ClientMessage::Command(command) => self.command(token, command),
            ClientMessage::Ping { nonce } => {
                self.send(token, &ServerMessage::Pong { nonce });
                Ok(())
            }
            ClientMessage::Chat { text } => self.chat(token, &text),
        };
        if let Err((code, message)) = result {
            self.send(
                token,
                &ServerMessage::Error {
                    code,
                    message: message.to_string(),
                },
            );
        } else if self.retiring && leaves {
            // Out of the last match they can play here.
            self.let_go(token);
        }
    }

    /// A connection has closed. The session's seat, if it has one, is held
    /// until [`Config::reconnect_grace`] runs out.
    pub fn disconnected(&mut self, token: SessionToken, connection: u64) {
        if !self.is_current(token, connection) {
            return;
        }
        let Some(session) = self.sessions.get_mut(&token) else {
            return;
        };
        session.connection = None;
        let Some(code) = session.lobby.clone() else {
            self.sessions.remove(&token);
            return;
        };
        session.dropped_at = Some(Instant::now());

        if let Some((lobby, seat)) = self.seat(token) {
            if let Some(game) = &lobby.game {
                let _ = game.input.send(MatchInput::Detach {
                    player: player_of(seat),
                });
            }
        }
        self.broadcast_lobby(&code);
    }

    /// Give up the seats of players who have been gone too long.
    pub fn reap(&mut self, now: Instant) {
        let grace = self.config.reconnect_grace;
        let expired: Vec<SessionToken> = self
            .sessions
            .iter()
            .filter(|(_, session)| {
                session
                    .dropped_at
                    .is_some_and(|at| now.saturating_duration_since(at) >= grace)
            })
            .map(|(token, _)| *token)
            .collect();
        for token in expired {
            let _ = self.leave(token);
            self.sessions.remove(&token);
        }
    }

    /// The lobbies anyone may join.
    pub fn summaries(&self) -> Vec<LobbySummary> {
        let mut list: Vec<LobbySummary> = self
            .lobbies
            .iter()
            .filter(|(_, lobby)| {
                lobby.public && lobby.game.is_none() && lobby.seats.len() < usize::from(MAX_PLAYERS)
            })
            .map(|(code, lobby)| LobbySummary {
                code: code.clone(),
                name: lobby.name.clone(),
                host_name: lobby.seats[lobby.host].name.clone(),
                humans: lobby.seats.len() as u8,
                ai_opponents: lobby.ai_count(),
                map: lobby.settings.map,
                opening: lobby.settings.opening,
            })
            .collect();
        list.sort_by(|a, b| a.code.cmp(&b.code));
        list
    }

    /// Lobbies open or playing, and sessions known.
    pub fn counts(&self) -> (usize, usize) {
        (self.lobbies.len(), self.sessions.len())
    }

    /// A snapshot of every open or in-match lobby for the admin dashboard.
    pub fn live_snapshot(&self, now: Instant) -> Vec<LiveLobbySnapshot> {
        let mut list: Vec<LiveLobbySnapshot> = self
            .lobbies
            .iter()
            .map(|(code, lobby)| {
                let host = lobby
                    .seats
                    .get(lobby.host)
                    .map(|seat| seat.name.clone())
                    .unwrap_or_default();
                let seats = lobby
                    .seats
                    .iter()
                    .enumerate()
                    .map(|(index, seat)| {
                        let session = self.sessions.get(&seat.token);
                        let connected =
                            !seat.gone && session.is_some_and(|s| s.connection.is_some());
                        let dropped_secs = if seat.gone {
                            None
                        } else {
                            session
                                .and_then(|s| s.dropped_at)
                                .map(|at| now.saturating_duration_since(at).as_secs())
                        };
                        LiveSeatSnapshot {
                            player: player_of(index).0,
                            name: seat.name.clone(),
                            platform: session.map_or("", |s| s.platform).to_owned(),
                            empire: seat
                                .choice
                                .empire
                                .as_ref()
                                .map(|id| id.0.clone())
                                .unwrap_or_default(),
                            leader: seat
                                .choice
                                .leader
                                .as_ref()
                                .map(|id| id.0.clone())
                                .unwrap_or_default(),
                            connected,
                            dropped_secs,
                            gone: seat.gone,
                            is_host: index == lobby.host,
                        }
                    })
                    .collect();
                LiveLobbySnapshot {
                    code: code.0.clone(),
                    name: lobby.name.clone(),
                    public: lobby.public,
                    map: map_label(lobby.settings.map).to_owned(),
                    opening: opening_label(lobby.settings.opening).to_owned(),
                    victory: victory_label(lobby.settings.victory).to_owned(),
                    difficulty: difficulty_label(lobby.settings.difficulty).to_owned(),
                    ai_opponents: lobby.ai_count(),
                    host,
                    in_match: lobby.game.is_some(),
                    match_id: lobby.game.as_ref().map(|g| g.match_id.to_string()),
                    match_elapsed_secs: lobby
                        .game
                        .as_ref()
                        .map(|g| now.saturating_duration_since(g.started_at).as_secs()),
                    seats,
                }
            })
            .collect();
        list.sort_by(|a, b| {
            b.in_match
                .cmp(&a.in_match)
                .then_with(|| a.code.cmp(&b.code))
        });
        list
    }

    /// The server is to stop, and another may already have taken its place:
    /// nothing begins here from now on. Whoever is in no running match is
    /// told to connect again and let go, their lobby with them. The matches
    /// go on, until [`Self::shutdown`].
    pub fn retire(&mut self) {
        self.retiring = true;
        let playing = |session: &Session| {
            let lobby = session.lobby.as_ref();
            lobby
                .and_then(|code| self.lobbies.get(code))
                .is_some_and(|lobby| lobby.game.is_some())
        };
        let others: Vec<SessionToken> = self
            .sessions
            .iter()
            .filter(|(_, session)| !playing(session))
            .map(|(token, _)| *token)
            .collect();
        for token in others {
            self.let_go(token);
        }
    }

    /// Close a player's connection to a server that is to stop, and tell
    /// them why: they can connect again, to the one that takes its place.
    /// Their seat, if they still have one, is given up.
    fn let_go(&mut self, token: SessionToken) {
        // The code after which the game keeps to what it was told once the
        // connection closes.
        let why = ServerMessage::Error {
            code: ErrorCode::BadMessage,
            message: "The server was updated. Connect again to play.".to_string(),
        };
        let _ = self.leave(token);
        if let Some(connection) = self.sessions.remove(&token).and_then(|s| s.connection) {
            connection.outbox.send(&why);
            connection.outbox.finish();
        }
    }

    /// Matches running with someone there to play them.
    pub fn playing(&self) -> usize {
        let there = |seat: &Seat| {
            !seat.gone
                && self
                    .sessions
                    .get(&seat.token)
                    .is_some_and(|session| session.connection.is_some())
        };
        self.lobbies
            .values()
            .filter(|lobby| lobby.game.is_some() && lobby.seats.iter().any(there))
            .count()
    }

    /// Tell everyone in a match something, as a line of chat from the
    /// server.
    pub fn announce(&self, text: &str) {
        let line = ServerMessage::Chat {
            from: protocol::SERVER,
            text: text.to_owned(),
        };
        for lobby in self.lobbies.values().filter(|lobby| lobby.game.is_some()) {
            for seat in lobby.seats.iter().filter(|seat| !seat.gone) {
                self.send(seat.token, &line);
            }
        }
    }

    /// The server is stopping: end every match and close every connection.
    pub fn shutdown(&mut self) {
        for lobby in self.lobbies.values_mut() {
            if let Some(game) = lobby.game.take() {
                let _ = game.input.send(MatchInput::Stop(Ending::ServerShutdown));
                for seat in lobby.seats.iter().filter(|seat| !seat.gone) {
                    if let Some(connection) = self
                        .sessions
                        .get(&seat.token)
                        .and_then(|session| session.connection.as_ref())
                    {
                        connection.outbox.send(&ServerMessage::MatchEnded {
                            reason: MatchEndReason::ServerShutdown,
                        });
                    }
                }
            }
        }
        for session in self.sessions.values() {
            if let Some(connection) = &session.connection {
                connection.outbox.finish();
            }
        }
        self.lobbies.clear();
        self.sessions.clear();
    }

    fn create_lobby(
        &mut self,
        token: SessionToken,
        name: &str,
        public: bool,
        settings: LobbySettings,
    ) -> Result<(), Refusal> {
        let session = self.sessions.get(&token).ok_or(NOT_IN_LOBBY)?;
        if session.lobby.is_some() {
            return Err((ErrorCode::AlreadyInLobby, "Leave your lobby first."));
        }
        if self.lobbies.len() >= self.config.max_lobbies {
            return Err((
                ErrorCode::ServerFull,
                "The server has no room for another lobby.",
            ));
        }
        validate_settings(settings)?;
        let network = session.network;
        let theirs = self.lobbies.values().filter(|l| l.network == network);
        if theirs.count() >= self.config.max_lobbies_per_address {
            return Err((
                ErrorCode::ServerFull,
                "Your network has as many lobbies open as it may. Join one of them, or wait.",
            ));
        }
        let player = session.name.clone();
        let code = loop {
            let code = random_code();
            if !self.lobbies.contains_key(&code) {
                break code;
            }
        };
        self.lobbies.insert(
            code.clone(),
            Lobby {
                name: clean_name(name).unwrap_or_else(|| clip(&format!("{player}'s game"))),
                public,
                network,
                settings: clamp(settings),
                seats: vec![Seat {
                    token,
                    name: player,
                    choice: SeatChoice::default(),
                    gone: false,
                }],
                host: 0,
                game: None,
            },
        );
        self.sessions.get_mut(&token).ok_or(NOT_IN_LOBBY)?.lobby = Some(code.clone());
        tracing::info!(lobby = %code, public, "lobby opened");
        self.broadcast_lobby(&code);
        Ok(())
    }

    fn join_lobby(&mut self, token: SessionToken, code: &LobbyCode) -> Result<(), Refusal> {
        const NOT_FOUND: Refusal = (ErrorCode::LobbyNotFound, "No lobby has that code.");
        let session = self.sessions.get(&token).ok_or(NOT_IN_LOBBY)?;
        if session.lobby.is_some() {
            return Err((ErrorCode::AlreadyInLobby, "Leave your lobby first."));
        }
        let name = session.name.clone();
        let network = session.network;
        let found = LobbyCode::parse(&code.0).filter(|code| self.lobbies.contains_key(code));
        // A public lobby's code is on the list for anyone to read: joining
        // one is no guess, and a network out of guesses may still do it.
        // For any other code it is not told whether this one is right.
        let listed = found
            .as_ref()
            .and_then(|code| self.lobbies.get(code))
            .is_some_and(|lobby| lobby.public);
        let now = Instant::now();
        if !listed {
            if let Some(guesses) = self.guesses.get_mut(&network) {
                if !guesses.has_one(now) {
                    return Err((
                        ErrorCode::RateLimited,
                        "Too many wrong codes. Wait a little before trying another.",
                    ));
                }
            }
        }
        let Some(code) = found else {
            self.wrong_guess(network, now);
            return Err(NOT_FOUND);
        };
        let lobby = self.lobbies.get_mut(&code).ok_or(NOT_FOUND)?;
        if lobby.game.is_some() {
            return Err((
                ErrorCode::MatchInProgress,
                "That match has already started.",
            ));
        }
        if lobby.seats.len() >= usize::from(MAX_PLAYERS) {
            return Err((ErrorCode::LobbyFull, "That lobby is full."));
        }
        let colour = (0..MAX_PLAYERS)
            .find(|colour| lobby.seats.iter().all(|seat| seat.choice.colour != *colour))
            .unwrap_or(0);
        lobby.seats.push(Seat {
            token,
            name,
            choice: SeatChoice {
                colour,
                ..SeatChoice::default()
            },
            gone: false,
        });
        self.sessions.get_mut(&token).ok_or(NOT_IN_LOBBY)?.lobby = Some(code.clone());
        self.broadcast_lobby(&code);
        Ok(())
    }

    /// Count a lobby code from `network` that no lobby has.
    fn wrong_guess(&mut self, network: IpAddr, now: Instant) {
        if self.guesses.len() >= GUESSERS_KEPT && !self.guesses.contains_key(&network) {
            self.guesses.retain(|_, guesses| !guesses.is_full(now));
        }
        self.guesses
            .entry(network)
            .or_insert_with(|| Allowance::new(now, GUESS_BURST, GUESS_PER_SECOND))
            .spend(now);
    }

    /// Take a player out of their lobby, and out of its match.
    fn leave(&mut self, token: SessionToken) -> Result<(), Refusal> {
        let session = self.sessions.get_mut(&token).ok_or(NOT_IN_LOBBY)?;
        let code = session.lobby.take().ok_or(NOT_IN_LOBBY)?;
        session.dropped_at = None;
        self.send(token, &ServerMessage::LeftLobby);

        let Some(lobby) = self.lobbies.get_mut(&code) else {
            return Ok(());
        };
        if let Some(index) = lobby
            .seats
            .iter()
            .position(|seat| seat.token == token && !seat.gone)
        {
            match &lobby.game {
                Some(game) => {
                    lobby.seats[index].gone = true;
                    let _ = game.input.send(MatchInput::Left {
                        player: player_of(index),
                    });
                }
                None => {
                    lobby.seats.remove(index);
                    if index < lobby.host {
                        lobby.host -= 1;
                    }
                }
            }
        }

        if lobby.seats.iter().all(|seat| seat.gone) {
            if let Some(lobby) = self.lobbies.remove(&code) {
                if let Some(game) = lobby.game {
                    let _ = game.input.send(MatchInput::Stop(Ending::Abandoned));
                }
            }
            tracing::info!(lobby = %code, "lobby closed");
            return Ok(());
        }
        // If the host left, the next player in line takes over. Before the
        // match their seat was removed and the next one moved into its place.
        if lobby.seats.get(lobby.host).is_none_or(|seat| seat.gone) {
            lobby.host = lobby.seats.iter().position(|seat| !seat.gone).unwrap_or(0);
        }
        self.broadcast_lobby(&code);
        Ok(())
    }

    fn set_seat(&mut self, token: SessionToken, mut choice: SeatChoice) -> Result<(), Refusal> {
        let too_long = |id: Option<&str>| id.is_some_and(|id| id.len() > MAX_ID_BYTES);
        if too_long(choice.empire.as_ref().map(|id| id.0.as_str()))
            || too_long(choice.leader.as_ref().map(|id| id.0.as_str()))
        {
            return Err((ErrorCode::BadMessage, "That empire or leader is not known."));
        }
        let (lobby, index) = self.seat_mut(token).ok_or(NOT_IN_LOBBY)?;
        if lobby.game.is_some() {
            return Err(IN_PROGRESS);
        }
        // One colour each: an unusable choice keeps the colour already held.
        let taken = lobby
            .seats
            .iter()
            .enumerate()
            .any(|(other, seat)| other != index && seat.choice.colour == choice.colour);
        if taken || choice.colour >= MAX_PLAYERS {
            choice.colour = lobby.seats[index].choice.colour;
        }
        lobby.seats[index].choice = choice;
        let code = self.lobby_of(token).ok_or(NOT_IN_LOBBY)?;
        self.broadcast_lobby(&code);
        Ok(())
    }

    fn update_settings(
        &mut self,
        token: SessionToken,
        settings: LobbySettings,
    ) -> Result<(), Refusal> {
        let (lobby, index) = self.seat_mut(token).ok_or(NOT_IN_LOBBY)?;
        if index != lobby.host {
            return Err((ErrorCode::NotHost, "Only the host can change the settings."));
        }
        if lobby.game.is_some() {
            return Err(IN_PROGRESS);
        }
        validate_settings(settings)?;
        lobby.settings = clamp(settings);
        let code = self.lobby_of(token).ok_or(NOT_IN_LOBBY)?;
        self.broadcast_lobby(&code);
        Ok(())
    }

    fn start_match(&mut self, token: SessionToken) -> Result<(), Refusal> {
        let running = self
            .lobbies
            .values()
            .filter(|lobby| lobby.game.is_some())
            .count();
        let code = self.lobby_of(token).ok_or(NOT_IN_LOBBY)?;
        let (lobby, index) = self.seat(token).ok_or(NOT_IN_LOBBY)?;
        if index != lobby.host {
            return Err((ErrorCode::NotHost, "Only the host can start the match."));
        }
        if lobby.game.is_some() {
            return Err(IN_PROGRESS);
        }
        if running >= self.config.max_matches {
            return Err((
                ErrorCode::ServerFull,
                "The server has no room for another match.",
            ));
        }

        validate_settings(lobby.settings)?;
        let setup = SkirmishSetup {
            rules: lobby.settings.rules,
            map: lobby.settings.map,
            opening: lobby.settings.opening,
            ai_opponents: lobby.ai_count(),
            difficulty: lobby.settings.difficulty,
            extra_humans: (lobby.seats.len() as u8).saturating_sub(1),
            victory: lobby.settings.victory,
            requirements: lobby.settings.requirements,
            goals: lobby.settings.goals,
            fair_starts: true,
            geography: shared::Geography::CURRENT,
            // Each human leads the empire and leader they chose, in seat
            // order (their player order); the sim deals the computers'.
            rulers: lobby
                .seats
                .iter()
                .map(|seat| {
                    Some(Ruler {
                        empire: seat.choice.empire.clone()?,
                        leader: seat.choice.leader.clone()?,
                    })
                })
                .collect(),
        };
        let seed: u64 = rand::random();
        let tick_rate = self.config.tick_rate;
        let match_id = MatchId::from_random(rand::random());
        let humans: Vec<HumanSeat> = lobby
            .seats
            .iter()
            .enumerate()
            .map(|(index, seat)| {
                let session = self.sessions.get(&seat.token);
                HumanSeat {
                    player: player_of(index),
                    name: seat.name.clone(),
                    device: session.and_then(|session| session.device),
                    platform: session.map_or("", |session| session.platform),
                    choice: seat.choice.clone(),
                }
            })
            .collect();

        self.next_game += 1;
        let id = self.next_game;
        let hub = self.me.clone();
        let failed = code.clone();
        let input = match_runner::spawn(
            MatchParams {
                label: code.0.clone(),
                id: match_id,
                started_at: crate::unix_now(),
                seed,
                tick_rate,
                setup: setup.clone(),
                // Nobody's history would hold a match no copy sent a key
                // for.
                records: self
                    .records
                    .clone()
                    .filter(|_| humans.iter().any(|human| human.device.is_some())),
                humans,
                keep_after: self.config.record_after_seconds,
                metrics: self.metrics.clone(),
            },
            self.live_matches.clone(),
            move || {
                if let Some(hub) = hub.upgrade() {
                    lock(&hub).match_failed(&failed, id);
                }
            },
        )
        .map_err(|err| {
            tracing::error!(lobby = %code, "could not start a match thread: {err}");
            (
                ErrorCode::ServerFull,
                "The server could not start the match.",
            )
        })?;

        let lobby = self.lobbies.get_mut(&code).ok_or(NOT_IN_LOBBY)?;
        lobby.game = Some(Game {
            id,
            match_id,
            input,
            seed,
            tick_rate,
            setup,
            started_at: Instant::now(),
        });
        let tokens: Vec<SessionToken> = lobby.seats.iter().map(|seat| seat.token).collect();
        self.broadcast_lobby(&code);
        for token in tokens {
            self.enter_match(&code, token);
        }
        Ok(())
    }

    fn command(&mut self, token: SessionToken, command: GameCommand) -> Result<(), Refusal> {
        const NOT_IN_MATCH: Refusal = (ErrorCode::NotInMatch, "You are not in a match.");
        let (lobby, index) = self.seat(token).ok_or(NOT_IN_MATCH)?;
        let game = lobby.game.as_ref().ok_or(NOT_IN_MATCH)?;
        // The player is the seat this connection holds. Nothing the client
        // sends says who it is from.
        game.input
            .send(MatchInput::Command {
                player: player_of(index),
                command,
            })
            .map_err(|_| NOT_IN_MATCH)
    }

    /// Pass a line of chat to everyone in the sender's lobby, the sender
    /// included, from the sender's seat. A line with nothing to show is
    /// dropped.
    fn chat(&mut self, token: SessionToken, text: &str) -> Result<(), Refusal> {
        let (lobby, index) = self.seat(token).ok_or(NOT_IN_LOBBY)?;
        let Some(text) = protocol::clean_chat(text) else {
            return Ok(());
        };
        let listeners: Vec<SessionToken> = lobby
            .seats
            .iter()
            .filter(|seat| !seat.gone)
            .map(|seat| seat.token)
            .collect();
        let session = self.sessions.get_mut(&token).ok_or(NOT_IN_LOBBY)?;
        if !session.chat.spend(Instant::now()) {
            return Err((
                ErrorCode::RateLimited,
                "You are chatting too quickly. Wait a moment.",
            ));
        }
        let message = ServerMessage::Chat {
            from: player_of(index),
            text,
        };
        for listener in listeners {
            self.send(listener, &message);
        }
        Ok(())
    }

    /// Tell a player about the match their lobby is playing, and connect
    /// them to it. Does nothing if there is no match or they are not
    /// connected.
    fn enter_match(&self, code: &LobbyCode, token: SessionToken) {
        let Some(lobby) = self.lobbies.get(code) else {
            return;
        };
        let (Some(game), Some(index)) = (
            &lobby.game,
            lobby
                .seats
                .iter()
                .position(|seat| seat.token == token && !seat.gone),
        ) else {
            return;
        };
        let Some(connection) = self
            .sessions
            .get(&token)
            .and_then(|session| session.connection.as_ref())
        else {
            return;
        };
        let player = player_of(index);
        connection.outbox.send(&ServerMessage::MatchStarted {
            seed: game.seed,
            tick_rate: game.tick_rate,
            setup: game.setup.clone(),
            you: player,
            roster: self.roster(lobby),
            match_id: game.match_id,
        });
        // Queued behind `MatchStarted` on the same connection, so the
        // keyframe the match sends arrives after it.
        let _ = game.input.send(MatchInput::Attach {
            player,
            outbox: connection.outbox.clone(),
        });
    }

    /// A match thread died. Its lobby goes back to waiting, with whoever is
    /// still there.
    fn match_failed(&mut self, code: &LobbyCode, game: u64) {
        let Some(lobby) = self.lobbies.get_mut(code) else {
            return;
        };
        if lobby.game.as_ref().map(|running| running.id) != Some(game) {
            return;
        }
        lobby.game = None;
        let host = lobby.seats[lobby.host].token;
        lobby.seats.retain(|seat| !seat.gone);
        lobby.host = lobby
            .seats
            .iter()
            .position(|seat| seat.token == host)
            .unwrap_or(0);
        let tokens: Vec<SessionToken> = lobby.seats.iter().map(|seat| seat.token).collect();
        for token in tokens {
            self.send(
                token,
                &ServerMessage::MatchEnded {
                    reason: MatchEndReason::ServerError,
                },
            );
        }
        self.broadcast_lobby(code);
    }

    /// Send every member the lobby as it now stands.
    fn broadcast_lobby(&self, code: &LobbyCode) {
        let Some(lobby) = self.lobbies.get(code) else {
            return;
        };
        let info = LobbyInfo {
            code: code.clone(),
            name: lobby.name.clone(),
            public: lobby.public,
            host: player_of(lobby.host),
            seats: self.roster(lobby),
            settings: LobbySettings {
                ai_opponents: lobby.ai_count(),
                ..lobby.settings
            },
            in_match: lobby.game.is_some(),
        };
        for (index, seat) in lobby.seats.iter().enumerate() {
            if !seat.gone {
                self.send(
                    seat.token,
                    &ServerMessage::LobbyState {
                        lobby: info.clone(),
                        you: player_of(index),
                    },
                );
            }
        }
    }

    /// The lobby's human players who have not left.
    fn roster(&self, lobby: &Lobby) -> Vec<SeatInfo> {
        lobby
            .seats
            .iter()
            .enumerate()
            .filter(|(_, seat)| !seat.gone)
            .map(|(index, seat)| SeatInfo {
                player: player_of(index),
                name: seat.name.clone(),
                choice: seat.choice.clone(),
                connected: self
                    .sessions
                    .get(&seat.token)
                    .is_some_and(|session| session.connection.is_some()),
            })
            .collect()
    }

    fn send(&self, token: SessionToken, message: &ServerMessage) {
        if let Some(connection) = self
            .sessions
            .get(&token)
            .and_then(|session| session.connection.as_ref())
        {
            connection.outbox.send(message);
        }
    }

    fn is_current(&self, token: SessionToken, connection: u64) -> bool {
        self.sessions
            .get(&token)
            .and_then(|session| session.connection.as_ref())
            .is_some_and(|current| current.id == connection)
    }

    fn lobby_of(&self, token: SessionToken) -> Option<LobbyCode> {
        self.sessions.get(&token)?.lobby.clone()
    }

    /// The lobby a session is in, and the index of its seat.
    fn seat(&self, token: SessionToken) -> Option<(&Lobby, usize)> {
        let lobby = self
            .lobbies
            .get(self.sessions.get(&token)?.lobby.as_ref()?)?;
        let index = lobby
            .seats
            .iter()
            .position(|seat| seat.token == token && !seat.gone)?;
        Some((lobby, index))
    }

    fn seat_mut(&mut self, token: SessionToken) -> Option<(&mut Lobby, usize)> {
        let lobby = self
            .lobbies
            .get_mut(self.sessions.get(&token)?.lobby.as_ref()?)?;
        let index = lobby
            .seats
            .iter()
            .position(|seat| seat.token == token && !seat.gone)?;
        Some((lobby, index))
    }
}

impl Lobby {
    /// Computer opponents the match will have: what the host asked for, as
    /// far as the seats the humans leave allow.
    fn ai_count(&self) -> u8 {
        let humans = (self.seats.len() as u8).min(MAX_PLAYERS);
        self.settings
            .ai_opponents
            .min(MAX_AI_OPPONENTS)
            .min(MAX_PLAYERS - humans)
    }
}

const NOT_IN_LOBBY: Refusal = (ErrorCode::NotInLobby, "You are not in a lobby.");
const IN_PROGRESS: Refusal = (ErrorCode::MatchInProgress, "The match has already started.");

/// The simulation's id for the player in a seat.
fn player_of(seat: usize) -> PlayerId {
    PlayerId(seat as u8 + 1)
}

fn validate_settings(settings: LobbySettings) -> Result<(), Refusal> {
    settings
        .rules
        .validate(settings.victory)
        .map_err(|message| (ErrorCode::BadMessage, message))
}

fn clamp(settings: LobbySettings) -> LobbySettings {
    LobbySettings {
        ai_opponents: settings.ai_opponents.min(MAX_AI_OPPONENTS),
        ..settings
    }
}

fn random_code() -> LobbyCode {
    let code = (0..LOBBY_CODE_CHARS)
        .map(|_| LOBBY_CODE_ALPHABET[rand::random_range(0..LOBBY_CODE_ALPHABET.len())] as char)
        .collect();
    LobbyCode(code)
}

/// A name as it will be shown: only what shows (`protocol::is_shown`), no
/// surrounding space, no longer than the protocol allows. `None` if nothing
/// is left.
fn clean_name(text: &str) -> Option<String> {
    let visible: String = text.chars().filter(|c| protocol::is_shown(*c)).collect();
    let name = clip(visible.trim());
    (!name.is_empty()).then_some(name)
}

fn clip(text: &str) -> String {
    text.chars()
        .take(MAX_NAME_CHARS)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  Ada\n"), Some("Ada".to_string()));
        assert_eq!(clean_name(" \t\u{7} "), None);
        assert_eq!(clean_name("A\u{200b}d\u{202e}a"), Some("Ada".to_string()));
        assert_eq!(clean_name("\u{3164}"), None);
        let long = "x".repeat(200);
        assert_eq!(clean_name(&long).unwrap().chars().count(), MAX_NAME_CHARS);
    }

    #[test]
    fn chat_is_limited_to_a_burst_then_a_steady_trickle() {
        let start = Instant::now();
        let mut allowance = Allowance::new(start, CHAT_BURST, CHAT_PER_SECOND);
        let burst = (0..10).filter(|_| allowance.spend(start)).count();
        assert_eq!(burst as f64, CHAT_BURST);
        let later = |secs: f64| start + std::time::Duration::from_secs_f64(secs);
        // One more line every 1 / CHAT_PER_SECOND seconds.
        let wait = 1.0 / CHAT_PER_SECOND;
        assert!(!allowance.spend(later(wait * 0.9)));
        assert!(allowance.spend(later(wait * 1.05)));
        assert!(!allowance.spend(later(wait * 1.1)));
        // A long pause refills it, but no further than the burst.
        let refilled = (0..10).filter(|_| allowance.spend(later(1000.0))).count();
        assert_eq!(refilled as f64, CHAT_BURST);
    }

    #[test]
    fn wrong_codes_come_back_one_every_ten_seconds() {
        let start = Instant::now();
        let later = |secs: f64| start + std::time::Duration::from_secs_f64(secs);
        let mut guesses = Allowance::new(start, GUESS_BURST, GUESS_PER_SECOND);
        assert!(guesses.is_full(start));
        let burst = (0..30).filter(|_| guesses.spend(start)).count();
        assert_eq!(burst as f64, GUESS_BURST);
        // Looking does not spend.
        assert!(!guesses.has_one(later(9.0)));
        assert!(guesses.has_one(later(10.5)) && guesses.has_one(later(10.5)));
        assert!(guesses.spend(later(10.5)));
        assert!(!guesses.spend(later(11.0)));
        // An hour of trying as fast as it may: 360 more.
        let hour = (0..36_000)
            .filter(|tenth| guesses.spend(later(11.0 + f64::from(*tenth) / 10.0)))
            .count();
        assert!((359..=361).contains(&hour), "{hour}");
        assert!(!guesses.is_full(later(3700.0)));
        assert!(guesses.is_full(later(3800.0)));
    }

    #[test]
    fn codes_use_the_protocols_alphabet() {
        for _ in 0..200 {
            let code = random_code();
            assert_eq!(LobbyCode::parse(&code.0), Some(code));
        }
    }

    #[test]
    fn live_snapshot_reports_lobbies_seats_and_match_elapsed() {
        let config = Arc::new(Config::default());
        let live_matches = Arc::new(AtomicUsize::new(0));
        let metrics = Arc::new(Metrics::new(1_000));
        let hub = Hub::new(config, live_matches, None, metrics);
        let mut hub = lock(&hub);

        let ip: IpAddr = "203.0.113.7".parse().unwrap();
        let (out1, _in1) = Outbox::new();
        let (out2, _in2) = Outbox::new();
        let (tok1, conn1) = hub.hello("Ada", None, None, "web", ip, out1);
        let (tok2, conn2) = hub.hello("Ben", None, None, "desktop", ip, out2);

        hub.handle(
            tok1,
            conn1,
            ClientMessage::CreateLobby {
                name: "Test Game".to_owned(),
                public: true,
                settings: LobbySettings::default(),
            },
        );
        let code = hub.lobby_of(tok1).unwrap();
        hub.handle(tok2, conn2, ClientMessage::JoinLobby { code: code.clone() });
        hub.handle(
            tok1,
            conn1,
            ClientMessage::SetSeat(SeatChoice {
                empire: Some(shared::EmpireId::new("british")),
                leader: Some(shared::LeaderId::new("elizabeth")),
                colour: 0,
            }),
        );
        hub.disconnected(tok2, conn2);

        let (tx, _rx) = std::sync::mpsc::channel();
        let match_id = MatchId::from_random(42);
        let start = Instant::now();
        hub.lobbies.get_mut(&code).unwrap().game = Some(Game {
            id: 1,
            match_id,
            input: tx,
            seed: 7,
            tick_rate: 20,
            setup: SkirmishSetup::default(),
            started_at: start,
        });

        let later = start + std::time::Duration::from_secs(75);
        let snap = hub.live_snapshot(later);
        assert_eq!(snap.len(), 1);
        let lobby = &snap[0];
        assert_eq!(lobby.code, code.0);
        assert_eq!(lobby.name, "Test Game");
        assert!(lobby.public);
        assert_eq!(lobby.host, "Ada");
        assert!(lobby.in_match);
        assert_eq!(
            lobby.match_id.as_deref(),
            Some(match_id.to_string().as_str())
        );
        assert_eq!(lobby.match_elapsed_secs, Some(75));
        assert_eq!(lobby.seats.len(), 2);

        assert_eq!(lobby.seats[0].player, 1);
        assert_eq!(lobby.seats[0].name, "Ada");
        assert_eq!(lobby.seats[0].platform, "web");
        assert_eq!(lobby.seats[0].empire, "british");
        assert_eq!(lobby.seats[0].leader, "elizabeth");
        assert!(lobby.seats[0].connected);
        assert_eq!(lobby.seats[0].dropped_secs, None);
        assert!(!lobby.seats[0].gone);
        assert!(lobby.seats[0].is_host);

        assert_eq!(lobby.seats[1].player, 2);
        assert_eq!(lobby.seats[1].name, "Ben");
        assert_eq!(lobby.seats[1].platform, "desktop");
        assert!(!lobby.seats[1].connected);
        assert!(lobby.seats[1].dropped_secs.is_some());
        assert!(!lobby.seats[1].gone);
        assert!(!lobby.seats[1].is_host);
    }
}
