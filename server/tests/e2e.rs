//! End-to-end tests: a real server on a local port, driven by real
//! WebSocket clients speaking the protocol.

use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use protocol::history::{DeviceKey, MatchId};
use protocol::{
    ClientMessage, ErrorCode, LobbyInfo, LobbySettings, MatchEndReason, SeatChoice, ServerMessage,
    SessionToken, PROTOCOL_VERSION,
};
use rise_server::Config;
use shared::{
    AiDifficulty, BuildingType, EmpireId, EntityId, EntitySnapshot, EntityType, GameCommand,
    LeaderId, MapKind, PlayerId, ResourceBundle, Ruler, SkirmishSetup, UnitType, WorldSnapshot,
    GRID_STEPS,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

const PATIENCE: Duration = Duration::from_secs(20);

/// A running server. Dropping `stop` leaves it running; sending on it
/// shuts it down.
struct Server {
    addr: SocketAddr,
    stop: oneshot::Sender<()>,
}

async fn start(config: Config) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel::<()>();
    tokio::spawn(async move {
        let shutdown = async move {
            // A dropped sender must not stop the server.
            if stopped.await.is_err() {
                std::future::pending::<()>().await;
            }
        };
        rise_server::serve(listener, config, shutdown)
            .await
            .unwrap();
    });
    Server { addr, stop }
}

/// Matches run fast in tests.
fn quick() -> Config {
    Config {
        tick_rate: 60,
        ..Config::default()
    }
}

fn settings(ai_opponents: u8) -> LobbySettings {
    LobbySettings {
        map: MapKind::default(),
        ai_opponents,
        difficulty: AiDifficulty::Easy,
        ..LobbySettings::default()
    }
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct Client {
    socket: Socket,
    session: SessionToken,
    resumed: bool,
    /// The world as rebuilt from the keyframe and the updates since.
    world: Option<WorldSnapshot>,
    /// Updates that carried a hash, all of which matched.
    hashes_checked: usize,
}

async fn open(addr: SocketAddr) -> Socket {
    connect_async(format!("ws://{addr}/ws")).await.unwrap().0
}

async fn send_raw(socket: &mut Socket, message: &ClientMessage) {
    socket
        .send(Message::binary(protocol::encode(message)))
        .await
        .unwrap();
}

/// The next protocol message, or `None` once the server has closed.
async fn recv_raw(socket: &mut Socket) -> Option<ServerMessage> {
    loop {
        let frame = timeout(PATIENCE, socket.next())
            .await
            .expect("the server went quiet");
        match frame {
            Some(Ok(Message::Binary(bytes))) => {
                return Some(protocol::decode(&bytes).expect("a readable frame"))
            }
            Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return None,
            Some(Ok(_)) => continue,
        }
    }
}

impl Client {
    async fn connect(addr: SocketAddr, name: &str) -> Client {
        Self::hello(addr, name, None).await
    }

    async fn hello(addr: SocketAddr, name: &str, resume: Option<SessionToken>) -> Client {
        Self::greet(addr, name, resume, None).await
    }

    /// Say hello as the copy of the game `key` is.
    async fn connect_as(addr: SocketAddr, name: &str, key: DeviceKey) -> Client {
        Self::greet(addr, name, None, Some(key)).await
    }

    async fn greet(
        addr: SocketAddr,
        name: &str,
        resume: Option<SessionToken>,
        device: Option<DeviceKey>,
    ) -> Client {
        Self::greet_on(open(addr).await, name, resume, device).await
    }

    /// Connect as someone at the network address `from`, as the host's
    /// proxy would name them.
    async fn connect_from(addr: SocketAddr, name: &str, from: &str) -> Client {
        let mut request = format!("ws://{addr}/ws").into_client_request().unwrap();
        request
            .headers_mut()
            .insert("X-Real-IP", from.parse().unwrap());
        let (socket, _) = connect_async(request).await.unwrap();
        Self::greet_on(socket, name, None, None).await
    }

    async fn greet_on(
        mut socket: Socket,
        name: &str,
        resume: Option<SessionToken>,
        device: Option<DeviceKey>,
    ) -> Client {
        send_raw(
            &mut socket,
            &ClientMessage::Hello {
                protocol_version: PROTOCOL_VERSION,
                name: name.to_string(),
                resume,
                device,
            },
        )
        .await;
        match recv_raw(&mut socket).await {
            Some(ServerMessage::Welcome { session, resumed }) => Client {
                socket,
                session,
                resumed,
                world: None,
                hashes_checked: 0,
            },
            other => panic!("expected a welcome, got {other:?}"),
        }
    }

    async fn send(&mut self, message: ClientMessage) {
        send_raw(&mut self.socket, &message).await;
    }

    /// The next message. Keyframes and updates are applied to `world` on
    /// the way, and every hash the server sends is checked.
    async fn recv(&mut self) -> Option<ServerMessage> {
        let message = recv_raw(&mut self.socket).await?;
        match &message {
            ServerMessage::Keyframe(world) => self.world = Some(world.clone()),
            ServerMessage::Update(delta) => {
                if let Some(world) = self.world.as_mut() {
                    assert_eq!(delta.tick, world.tick + 1, "an update was skipped");
                    let expected = delta.hash;
                    protocol::apply(world, delta.clone());
                    if let Some(expected) = expected {
                        assert_eq!(world.compute_hash(), expected, "tick {}", world.tick);
                        self.hashes_checked += 1;
                    }
                }
            }
            _ => {}
        }
        Some(message)
    }

    /// Read until a message `pick` accepts.
    async fn until<T>(&mut self, mut pick: impl FnMut(ServerMessage) -> Option<T>) -> T {
        loop {
            let message = self.recv().await.expect("the server closed the connection");
            if let Some(found) = pick(message) {
                return found;
            }
        }
    }

    async fn lobby(&mut self) -> (LobbyInfo, PlayerId) {
        self.until(|message| match message {
            ServerMessage::LobbyState { lobby, you } => Some((lobby, you)),
            _ => None,
        })
        .await
    }

    async fn error(&mut self) -> ErrorCode {
        self.until(|message| match message {
            ServerMessage::Error { code, .. } => Some(code),
            _ => None,
        })
        .await
    }

    /// The next line of chat: who it is from, and what it says.
    async fn chat(&mut self) -> (PlayerId, String) {
        self.until(|message| match message {
            ServerMessage::Chat { from, text } => Some((from, text)),
            _ => None,
        })
        .await
    }

    async fn say(&mut self, text: &str) {
        self.send(ClientMessage::Chat {
            text: text.to_string(),
        })
        .await;
    }

    async fn match_started(&mut self) -> (SkirmishSetup, PlayerId) {
        let started = self
            .until(|message| match message {
                ServerMessage::MatchStarted { setup, you, .. } => Some((setup, you)),
                _ => None,
            })
            .await;
        self.until(|message| matches!(message, ServerMessage::Keyframe(_)).then_some(()))
            .await;
        started
    }

    /// The match's start, as `match_started`: who this client is, and the
    /// match's id in the histories.
    async fn started(&mut self) -> (PlayerId, MatchId) {
        let started = self
            .until(|message| match message {
                ServerMessage::MatchStarted { you, match_id, .. } => Some((you, match_id)),
                _ => None,
            })
            .await;
        self.until(|message| matches!(message, ServerMessage::Keyframe(_)).then_some(()))
            .await;
        started
    }

    /// Follow the match until the world reaches `tick`.
    async fn play_to(&mut self, tick: u64) {
        while self.world().tick < tick {
            self.recv().await.expect("the server closed the connection");
        }
    }

    fn world(&self) -> &WorldSnapshot {
        self.world.as_ref().expect("a keyframe")
    }

    fn citizens(&self, player: PlayerId) -> Vec<EntityId> {
        self.world()
            .entities
            .iter()
            .filter(|entity| {
                entity.owner == Some(player)
                    && entity.entity_type == EntityType::Unit(UnitType::Citizen)
            })
            .map(|entity| entity.id)
            .collect()
    }

    fn entity(&self, id: EntityId) -> &EntitySnapshot {
        let entities = &self.world().entities;
        entities
            .iter()
            .find(|entity| entity.id == id)
            .expect("the entity")
    }

    fn position(&self, id: EntityId) -> [f32; 3] {
        self.entity(id).position
    }

    /// One of `player`'s entities of a kind, if they have any.
    fn owned(&self, player: PlayerId, kind: EntityType) -> Option<EntityId> {
        let entities = &self.world().entities;
        entities
            .iter()
            .find(|entity| entity.owner == Some(player) && entity.entity_type == kind)
            .map(|entity| entity.id)
    }

    /// Follow the match until `done`, for at most `ticks` ticks.
    async fn play_until(&mut self, ticks: u64, what: &str, done: impl Fn(&Client) -> bool) {
        let limit = self.world().tick + ticks;
        while !done(self) {
            assert!(self.world().tick < limit, "waited {ticks} ticks for {what}");
            self.recv().await.expect("the server closed the connection");
        }
    }

    async fn create(&mut self, public: bool, ai_opponents: u8) -> LobbyInfo {
        self.send(ClientMessage::CreateLobby {
            name: String::new(),
            public,
            settings: settings(ai_opponents),
        })
        .await;
        self.lobby().await.0
    }

    async fn join(&mut self, lobby: &LobbyInfo) -> (LobbyInfo, PlayerId) {
        self.send(ClientMessage::JoinLobby {
            code: lobby.code.clone(),
        })
        .await;
        self.lobby().await
    }
}

/// A plain HTTP GET, returning the status line and the JSON body.
async fn get(addr: SocketAddr, path: &str, origin: Option<&str>) -> (String, serde_json::Value) {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let origin = origin.map_or(String::new(), |origin| format!("Origin: {origin}\r\n"));
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\n{origin}Connection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    timeout(PATIENCE, stream.read_to_string(&mut response))
        .await
        .unwrap()
        .unwrap();
    let status = response.lines().next().unwrap_or_default().to_string();
    let body = response.split("\r\n\r\n").nth(1).unwrap_or_default();
    let json = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
    (status, json)
}

/// Poll the health endpoint until `ready` accepts it.
async fn health_until(addr: SocketAddr, ready: impl Fn(&serde_json::Value) -> bool) {
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        let (_, health) = get(addr, "/healthz", None).await;
        if ready(&health) {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "health never got there: {health}"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[tokio::test]
async fn friends_join_a_private_lobby_by_code() {
    let server = start(quick()).await;
    let mut ada = Client::connect(server.addr, "Ada").await;
    let mut ben = Client::connect(server.addr, "  Ben\n").await;

    let lobby = ada.create(false, 2).await;
    assert_eq!(lobby.name, "Ada's game");
    assert_eq!(lobby.host, PlayerId(1));
    assert!(!lobby.public && !lobby.in_match);

    // A code that names no lobby, then the real one as someone might type it.
    ben.send(ClientMessage::JoinLobby {
        code: protocol::LobbyCode("ZZZZZ".to_string()),
    })
    .await;
    assert_eq!(ben.error().await, ErrorCode::LobbyNotFound);
    ben.send(ClientMessage::JoinLobby {
        code: protocol::LobbyCode(format!(" {} ", lobby.code.0.to_lowercase())),
    })
    .await;
    let (seen_by_ben, ben_is) = ben.lobby().await;
    let (seen_by_ada, ada_is) = ada.lobby().await;

    assert_eq!(seen_by_ben, seen_by_ada);
    assert_eq!((ada_is, ben_is), (PlayerId(1), PlayerId(2)));
    let names: Vec<&str> = seen_by_ada
        .seats
        .iter()
        .map(|seat| seat.name.as_str())
        .collect();
    assert_eq!(names, ["Ada", "Ben"]);
    assert_ne!(
        seen_by_ada.seats[0].choice.colour,
        seen_by_ada.seats[1].choice.colour
    );

    // Only the host changes the settings.
    ben.send(ClientMessage::UpdateSettings(settings(7))).await;
    assert_eq!(ben.error().await, ErrorCode::NotHost);
    ada.send(ClientMessage::UpdateSettings(settings(7))).await;
    // Two humans leave room for six computer opponents.
    assert_eq!(ben.lobby().await.0.settings.ai_opponents, 6);

    // The host leaves: the next in line takes over, and moves up a seat.
    ada.send(ClientMessage::LeaveLobby).await;
    ada.until(|message| matches!(message, ServerMessage::LeftLobby).then_some(()))
        .await;
    let (after, ben_is) = ben.lobby().await;
    assert_eq!(
        (after.seats.len(), after.host, ben_is),
        (1, PlayerId(1), PlayerId(1))
    );
}

/// A private lobby's code is all that keeps a stranger out. One network
/// may try only so many wrong ones, however many connections it tries
/// them from, and out of tries it is not told whether a code is right.
#[tokio::test]
async fn a_private_lobbys_code_cannot_be_found_by_trying_them_all() {
    let server = start(quick()).await;
    let mut ada = Client::connect_from(server.addr, "Ada", "203.0.113.1").await;
    let lobby = ada.create(false, 0).await;
    let wrong = |n: usize| {
        // Never Ada's: her code would have to be all one letter.
        let letter = ["A", "B", "C", "D", "E", "F", "G", "H", "J", "K"][n % 10];
        protocol::LobbyCode(letter.repeat(5))
    };
    assert!((0..10).all(|n| wrong(n) != lobby.code));

    // Ten wrong codes from one network, over two connections.
    let mut eve = Client::connect_from(server.addr, "Eve", "203.0.113.66").await;
    let mut eve_again = Client::connect_from(server.addr, "Eve", "203.0.113.66").await;
    for n in 0..10 {
        let guesser = if n % 2 == 0 { &mut eve } else { &mut eve_again };
        guesser
            .send(ClientMessage::JoinLobby { code: wrong(n) })
            .await;
        assert_eq!(guesser.error().await, ErrorCode::LobbyNotFound, "guess {n}");
    }
    // No eleventh, on either, nor on a new connection; and the right code
    // is answered no differently.
    let mut eve_anew = Client::connect_from(server.addr, "Eve", "203.0.113.66").await;
    for guesser in [&mut eve, &mut eve_again, &mut eve_anew] {
        guesser
            .send(ClientMessage::JoinLobby { code: wrong(0) })
            .await;
        assert_eq!(guesser.error().await, ErrorCode::RateLimited);
        guesser
            .send(ClientMessage::JoinLobby {
                code: lobby.code.clone(),
            })
            .await;
        assert_eq!(guesser.error().await, ErrorCode::RateLimited);
    }
    let (_, health) = get(server.addr, "/healthz", None).await;
    assert_eq!(health["lobbies"], 1);

    // A public lobby's code is on the list, so joining one is no guess:
    // someone else at Eve's address can still get into it.
    let mut cat = Client::connect_from(server.addr, "Cat", "203.0.113.3").await;
    let open = cat.create(true, 0).await;
    let (joined, _) = eve_anew.join(&open).await;
    assert_eq!(joined.seats.len(), 2);

    // Ada's friend, elsewhere, mistypes it once and then joins.
    let mut ben = Client::connect_from(server.addr, "Ben", "203.0.113.2").await;
    ben.send(ClientMessage::JoinLobby { code: wrong(3) }).await;
    assert_eq!(ben.error().await, ErrorCode::LobbyNotFound);
    let (joined, ben_is) = ben.join(&lobby).await;
    assert_eq!((joined.seats.len(), ben_is), (2, PlayerId(2)));
}

#[tokio::test]
async fn only_public_lobbies_are_listed() {
    let server = start(quick()).await;
    let mut ada = Client::connect(server.addr, "Ada").await;
    let mut ben = Client::connect(server.addr, "Ben").await;
    let mut cat = Client::connect(server.addr, "Cat").await;

    let private = ada.create(false, 0).await;
    let public = ben.create(true, 3).await;

    cat.send(ClientMessage::ListLobbies).await;
    let list = cat
        .until(|message| match message {
            ServerMessage::LobbyList(list) => Some(list),
            _ => None,
        })
        .await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].code, public.code);
    assert_eq!((list[0].humans, list[0].ai_opponents), (1, 3));
    assert_eq!(list[0].host_name, "Ben");
    assert_eq!(list[0].opening, shared::Opening::Random);

    let (status, json) = get(server.addr, "/lobbies", None).await;
    assert!(status.contains("200"), "{status}");
    let codes: Vec<&str> = json
        .as_array()
        .unwrap()
        .iter()
        .map(|lobby| lobby["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, [public.code.0.as_str()]);
    assert!(!json.to_string().contains(&private.code.0));

    // A lobby that is playing is no longer offered.
    ben.send(ClientMessage::StartMatch).await;
    ben.match_started().await;
    let (_, json) = get(server.addr, "/lobbies", None).await;
    assert_eq!(json.as_array().unwrap().len(), 0);
    cat.send(ClientMessage::JoinLobby { code: public.code })
        .await;
    assert_eq!(cat.error().await, ErrorCode::MatchInProgress);
}

#[tokio::test]
async fn the_server_runs_the_match_and_decides_who_gave_each_order() {
    let server = start(quick()).await;
    let mut ada = Client::connect(server.addr, "Ada").await;
    let mut ben = Client::connect(server.addr, "Ben").await;
    let lobby = ada.create(false, 1).await;
    ben.join(&lobby).await;

    ben.send(ClientMessage::Command(GameCommand::Stop {
        entities: vec![],
    }))
    .await;
    assert_eq!(ben.error().await, ErrorCode::NotInMatch);
    ben.send(ClientMessage::StartMatch).await;
    assert_eq!(ben.error().await, ErrorCode::NotHost);

    ada.send(ClientMessage::StartMatch).await;
    let (setup, ada_is) = ada.match_started().await;
    let (_, ben_is) = ben.match_started().await;
    assert_eq!((ada_is, ben_is), (PlayerId(1), PlayerId(2)));
    assert_eq!((setup.human_count(), setup.ai_count()), (2, 1));
    // Everyone is sent the whole world: three bases.
    for player in 1..=3 {
        assert_eq!(ada.citizens(PlayerId(player)).len(), 3, "player {player}");
    }

    let adas = ada.citizens(ada_is)[0];
    let bens = ada.citizens(ben_is)[0];
    let (adas_start, bens_start) = (ada.position(adas), ada.position(bens));
    let go_west = |unit, from: [f32; 3]| {
        ClientMessage::Command(GameCommand::Move {
            entities: vec![unit],
            target_x: from[0] - 8.0,
            target_z: from[2],
            facing: None,
        })
    };

    // Ada orders her own citizen, and tries to order Ben's.
    ada.send(go_west(adas, adas_start)).await;
    ada.send(go_west(bens, bens_start)).await;
    let tick = ada.world().tick + 150;
    ada.play_to(tick).await;
    assert!(
        ada.position(adas)[0] < adas_start[0] - 1.0,
        "{adas_start:?} -> {:?}",
        ada.position(adas)
    );
    assert_eq!(ada.position(bens), bens_start, "Ada moved Ben's citizen");

    // Ben can.
    ben.send(go_west(bens, bens_start)).await;
    let tick = ada.world().tick + 150;
    ada.play_to(tick).await;
    ben.play_to(tick).await;
    assert!(ada.position(bens)[0] < bens_start[0] - 1.0);

    // Both rebuilt the same world, and it is the server's.
    assert_eq!(ada.world().compute_hash(), ben.world().compute_hash());
    assert!(ada.hashes_checked >= 4, "{}", ada.hashes_checked);
    assert!(ben.hashes_checked >= 4, "{}", ben.hashes_checked);
}

#[tokio::test]
async fn each_player_leads_the_empire_they_chose() {
    let server = start(quick()).await;
    let mut ada = Client::connect(server.addr, "Ada").await;
    let mut ben = Client::connect(server.addr, "Ben").await;
    let lobby = ada.create(false, 1).await;
    ben.join(&lobby).await;
    let (info, _) = ada.lobby().await;
    let colour = info.seats[0].choice.colour;

    // Ada chooses Julius Caesar's Romans; Ben chooses nothing.
    let caesar = Ruler {
        empire: EmpireId::new("romans"),
        leader: LeaderId::new("julius_caesar"),
    };
    ada.send(ClientMessage::SetSeat(SeatChoice {
        empire: Some(caesar.empire.clone()),
        leader: Some(caesar.leader.clone()),
        colour,
    }))
    .await;
    ada.send(ClientMessage::StartMatch).await;
    let (setup, seed) = ada
        .until(|message| match message {
            ServerMessage::MatchStarted { setup, seed, .. } => Some((setup, seed)),
            _ => None,
        })
        .await;
    ada.until(|message| matches!(message, ServerMessage::Keyframe(_)).then_some(()))
        .await;
    assert_eq!(setup.rulers, vec![Some(caesar.clone()), None]);

    // The world says so too: Ada's bonuses count, Ben has none, and the
    // computer opponent is dealt an empire of its own.
    let players = &ada.world().players;
    assert_eq!(players[0].ruler, Some(caesar));
    assert_eq!(players[1].ruler, None);
    let computer = players[2].ruler.as_ref().expect("the computer leads one");
    assert_ne!(computer.empire.0, "romans");
    // Any client can tell which, from the setup and the seed it was sent.
    let dealt = sim::rulers_of(&setup, seed, &sim::load_empire_data());
    assert_eq!(dealt[2].as_ref(), Some(computer));
}

#[tokio::test]
async fn players_chat_in_their_lobby_and_its_match() {
    let server = start(quick()).await;
    let mut ada = Client::connect(server.addr, "Ada").await;
    let mut ben = Client::connect(server.addr, "Ben").await;
    let mut cat = Client::connect(server.addr, "Cat").await;

    // Nobody to talk to outside a lobby.
    cat.say("hello?").await;
    assert_eq!(cat.error().await, ErrorCode::NotInLobby);

    let lobby = ada.create(false, 0).await;
    ben.join(&lobby).await;
    // Cat hosts a lobby of their own, and hears nothing from this one.
    cat.create(false, 0).await;

    // A line goes to everyone in the lobby, the sender too, cleaned and
    // from the sender's seat.
    ben.say("  hi Ada\n").await;
    let hi = (PlayerId(2), "hi Ada".to_string());
    assert_eq!(ada.chat().await, hi);
    assert_eq!(ben.chat().await, hi);
    // Nothing to say is not passed on.
    ada.say(" \t ").await;
    ada.say("glhf").await;
    let glhf = (PlayerId(1), "glhf".to_string());
    assert_eq!(ben.chat().await, glhf);
    assert_eq!(ada.chat().await, glhf);

    // In the match too, cut to the protocol's length.
    ada.send(ClientMessage::StartMatch).await;
    ada.match_started().await;
    ben.match_started().await;
    ben.say(&"x".repeat(1000)).await;
    let (from, text) = ada.chat().await;
    assert_eq!(from, PlayerId(2));
    assert_eq!(text.chars().count(), protocol::MAX_CHAT_CHARS);

    // Chat has a limit of its own.
    for n in 0..12 {
        ben.say(&format!("spam {n}")).await;
    }
    assert_eq!(ben.error().await, ErrorCode::RateLimited);

    // Cat, in another lobby, heard none of it.
    cat.say("anyone?").await;
    assert_eq!(cat.chat().await, (PlayerId(1), "anyone?".to_string()));
}

#[tokio::test]
async fn a_cheat_is_ignored_in_a_match_between_people() {
    const FORTUNE: u32 = 1_000_000;
    let server = start(quick()).await;
    let grant = || {
        ClientMessage::Command(GameCommand::GrantResources {
            resources: ResourceBundle::splat(FORTUNE),
        })
    };
    let gold = |client: &Client, player: PlayerId| {
        let players = &client.world().players;
        let state = players.iter().find(|state| state.id == player);
        state.expect("the player").resources.gold
    };

    // Two people: the developer console's grant does nothing for anyone.
    let mut ada = Client::connect(server.addr, "Ada").await;
    let mut ben = Client::connect(server.addr, "Ben").await;
    let lobby = ada.create(false, 0).await;
    ben.join(&lobby).await;
    ada.send(ClientMessage::StartMatch).await;
    let (setup, ada_is) = ada.match_started().await;
    let (_, ben_is) = ben.match_started().await;
    assert!(!setup.allows_cheats());
    ada.send(grant()).await;
    let tick = ada.world().tick + 30;
    ada.play_to(tick).await;
    assert!(gold(&ada, ada_is) < FORTUNE, "{}", gold(&ada, ada_is));
    assert!(gold(&ada, ben_is) < FORTUNE, "{}", gold(&ada, ben_is));

    // One person against the computer wrongs nobody: there the same order
    // is granted, as it is in single-player, and only to its sender.
    let mut cat = Client::connect(server.addr, "Cat").await;
    cat.create(false, 1).await;
    cat.send(ClientMessage::StartMatch).await;
    let (setup, cat_is) = cat.match_started().await;
    assert!(setup.allows_cheats());
    cat.send(grant()).await;
    let tick = cat.world().tick + 30;
    cat.play_to(tick).await;
    assert!(gold(&cat, cat_is) >= FORTUNE, "{}", gold(&cat, cat_is));
    assert!(gold(&cat, PlayerId(2)) < FORTUNE);
}

#[tokio::test]
async fn classic_custom_rules_are_authoritative_and_leaving_ends_a_bid() {
    let server = start(quick()).await;
    let mut host = Client::connect(server.addr, "Ada").await;
    let mut guest = Client::connect(server.addr, "Ben").await;
    let mut choice = LobbySettings {
        victory: shared::VictoryCondition::Classic,
        rules: shared::MatchRules {
            start_age: 3,
            final_age: 2,
            peace: shared::Peace::FiveMinutes,
            stock: shared::StartingStock::Stocked,
            fast_economy: true,
        },
        ..settings(0)
    };
    host.send(ClientMessage::CreateLobby {
        name: String::new(),
        public: false,
        settings: choice,
    })
    .await;
    assert_eq!(host.error().await, ErrorCode::BadMessage);
    let lobby = host.create(false, 0).await;
    guest.join(&lobby).await;
    host.lobby().await;
    choice.rules.start_age = 1;
    host.send(ClientMessage::UpdateSettings(choice)).await;
    assert_eq!(host.error().await, ErrorCode::BadMessage);
    choice.rules.start_age = 3;
    choice.rules.final_age = 4;
    guest.send(ClientMessage::UpdateSettings(choice)).await;
    assert_eq!(guest.error().await, ErrorCode::NotHost);
    host.send(ClientMessage::UpdateSettings(choice)).await;
    assert_eq!(guest.lobby().await.0.settings, choice);
    host.send(ClientMessage::StartMatch).await;
    let (setup, me) = host.match_started().await;
    assert_eq!(setup.rules, choice.rules);
    assert_eq!(setup.victory, choice.victory);
    assert_eq!(guest.match_started().await.0, setup);
    assert!(host
        .world()
        .players
        .iter()
        .all(|p| p.current_age.0 == "medieval_age" && p.resources.wood >= 550));
    let token = guest.session;
    drop(guest);
    host.until(|msg| match msg {
        ServerMessage::LobbyState { lobby, .. }
            if lobby.seats.iter().any(|seat| !seat.connected) =>
        {
            Some(())
        }
        _ => None,
    })
    .await;
    host.play_to(host.world().tick + 3).await;
    assert!(host
        .world()
        .players
        .iter()
        .all(|p| p.status == shared::PlayerStatus::Playing));
    let mut guest = Client::hello(server.addr, "Ben", Some(token)).await;
    assert_eq!(guest.match_started().await.0, setup);
    guest.send(ClientMessage::LeaveLobby).await;
    host.play_until(60, "last standing", |c| {
        c.world()
            .players
            .iter()
            .any(|p| p.id == me && p.status == shared::PlayerStatus::Won)
    })
    .await;
}

#[tokio::test]
async fn the_hosts_wonder_requirements_reach_the_match() {
    let server = start(quick()).await;

    // Unless the host says otherwise, a wonder asks for what it requires.
    let mut ada = Client::connect(server.addr, "Ada").await;
    ada.create(false, 1).await;
    ada.send(ClientMessage::StartMatch).await;
    let (setup, _) = ada.match_started().await;
    assert!(setup.requirements);

    // A host who switches the requirements off plays without them.
    let mut ben = Client::connect(server.addr, "Ben").await;
    ben.create(false, 1).await;
    ben.send(ClientMessage::UpdateSettings(LobbySettings {
        requirements: false,
        ..settings(1)
    }))
    .await;
    ben.send(ClientMessage::StartMatch).await;
    let (setup, _) = ben.match_started().await;
    assert!(!setup.requirements);
}

#[tokio::test]
async fn riverlands_and_the_hosts_opening_reach_the_match() {
    let server = start(quick()).await;
    let mut host = Client::connect(server.addr, "Ada").await;
    host.create(false, 1).await;
    host.send(ClientMessage::UpdateSettings(LobbySettings {
        map: MapKind::Riverlands,
        opening: shared::Opening::Inland,
        ..settings(1)
    }))
    .await;
    host.send(ClientMessage::StartMatch).await;
    let (setup, _) = host.match_started().await;
    assert_eq!(setup.map, MapKind::Riverlands);
    assert_eq!(setup.opening, shared::Opening::Inland);
    assert_eq!(setup.geography, shared::Geography::CURRENT);
}

#[tokio::test]
async fn the_hosts_goals_reach_the_match() {
    let server = start(quick()).await;

    // Unless the host says otherwise, a match has its goals.
    let mut ada = Client::connect(server.addr, "Ada").await;
    ada.create(false, 1).await;
    ada.send(ClientMessage::StartMatch).await;
    let (setup, _) = ada.match_started().await;
    assert!(setup.goals);

    // A host who switches the goals off plays without them.
    let mut ben = Client::connect(server.addr, "Ben").await;
    ben.create(false, 1).await;
    ben.send(ClientMessage::UpdateSettings(LobbySettings {
        goals: false,
        ..settings(1)
    }))
    .await;
    ben.send(ClientMessage::StartMatch).await;
    let (setup, _) = ben.match_started().await;
    assert!(!setup.goals);
}

#[tokio::test]
async fn a_scout_explores_in_a_match_the_server_runs() {
    let server = start(quick()).await;
    // One person against the computer, where the developer's grant is
    // honoured: it pays for a barracks without a quarry first.
    let mut ada = Client::connect(server.addr, "Ada").await;
    ada.create(false, 1).await;
    ada.send(ClientMessage::StartMatch).await;
    let (_, me) = ada.match_started().await;
    let order = |command| ClientMessage::Command(command);
    ada.send(order(GameCommand::GrantResources {
        resources: ResourceBundle::splat(2_000),
    }))
    .await;

    // A barracks beside the town center, on the first site the server takes.
    let town = EntityType::Building(BuildingType::TownCenter);
    let town = ada.owned(me, town).expect("a town center");
    let [x, _, z] = ada.position(town);
    let (x, z) = (x.round() as i32, z.round() as i32);
    let barracks = EntityType::Building(BuildingType::Barracks);
    for (dx, dz) in [(-6, 0), (0, -6), (6, 0), (0, 6), (-6, -6), (6, 6)] {
        ada.send(order(GameCommand::Build {
            builders: ada.citizens(me),
            building_type: BuildingType::Barracks,
            grid_x: (x + dx) * GRID_STEPS,
            grid_z: (z + dz) * GRID_STEPS,
        }))
        .await;
        let tick = ada.world().tick + 10;
        ada.play_to(tick).await;
        if ada.owned(me, barracks).is_some() {
            break;
        }
    }
    let barracks = ada.owned(me, barracks).expect("a site for the barracks");
    ada.play_until(1_500, "the barracks to be built", |ada| {
        ada.entity(barracks).construction.is_none()
    })
    .await;

    // It trains a scout, which waits for orders.
    ada.send(order(GameCommand::QueueUnit {
        building: barracks,
        unit_type: UnitType::Scout,
    }))
    .await;
    let scout = EntityType::Unit(UnitType::Scout);
    ada.play_until(300, "the scout", |ada| ada.owned(me, scout).is_some())
        .await;
    let scout = ada.owned(me, scout).unwrap();
    assert!(!ada.entity(scout).exploring);

    // Sent exploring, it says so and goes, by itself.
    ada.send(order(GameCommand::Explore {
        scouts: vec![scout],
    }))
    .await;
    ada.play_until(60, "the scout to set off", |ada| {
        ada.entity(scout).exploring
    })
    .await;
    let from = ada.position(scout);
    let tick = ada.world().tick + 120;
    ada.play_to(tick).await;
    let to = ada.position(scout);
    let walked = (to[0] - from[0]).hypot(to[2] - from[2]);
    assert!(ada.entity(scout).exploring && walked > 5.0, "{walked}");

    // Any other order calls it off.
    ada.send(order(GameCommand::Stop {
        entities: vec![scout],
    }))
    .await;
    ada.play_until(60, "the scout to stop", |ada| !ada.entity(scout).exploring)
        .await;
    // Every hash the server sent on the way matched the rebuilt world.
    assert!(ada.hashes_checked >= 4, "{}", ada.hashes_checked);
}

#[tokio::test]
async fn a_dropped_player_takes_their_seat_back() {
    let server = start(quick()).await;
    let mut ada = Client::connect(server.addr, "Ada").await;
    let mut ben = Client::connect(server.addr, "Ben").await;
    let lobby = ada.create(false, 0).await;
    ben.join(&lobby).await;
    ada.send(ClientMessage::StartMatch).await;
    ada.match_started().await;
    ben.match_started().await;
    ben.play_to(20).await;

    // Ben's connection dies without a goodbye.
    let session = ben.session;
    drop(ben);
    let held = ada
        .until(|message| match message {
            ServerMessage::LobbyState { lobby, .. } => lobby
                .seats
                .iter()
                .any(|seat| !seat.connected)
                .then_some(lobby),
            _ => None,
        })
        .await;
    assert_eq!(held.seats.len(), 2, "the seat is held");

    let mut ben = Client::hello(server.addr, "ignored", Some(session)).await;
    assert!(ben.resumed);
    assert_eq!(ben.session, session);
    let (back, ben_is) = ben.lobby().await;
    assert!(back.in_match && back.seats.iter().all(|seat| seat.connected));
    assert_eq!(back.seats[1].name, "Ben", "a session keeps its name");
    let (_, again) = ben.match_started().await;
    assert_eq!((ben_is, again), (PlayerId(2), PlayerId(2)));
    assert!(ben.world().tick >= 20, "the match went on without him");

    // He follows the match again, and still commands his empire.
    let citizen = ben.citizens(PlayerId(2))[0];
    let start = ben.position(citizen);
    ben.send(ClientMessage::Command(GameCommand::Move {
        entities: vec![citizen],
        target_x: start[0] - 8.0,
        target_z: start[2],
        facing: None,
    }))
    .await;
    let tick = ben.world().tick + 150;
    ben.play_to(tick).await;
    assert!(ben.position(citizen)[0] < start[0] - 1.0);
    assert!(ben.hashes_checked >= 2);

    // A token the server does not know starts a new session.
    let stranger = Client::hello(server.addr, "Eve", Some(SessionToken(42))).await;
    assert!(!stranger.resumed);
    assert_ne!(stranger.session, SessionToken(42));
}

#[tokio::test]
async fn a_match_everyone_has_left_is_shut_down() {
    let server = start(Config {
        reconnect_grace: Duration::from_millis(300),
        ..quick()
    })
    .await;
    let mut ada = Client::connect(server.addr, "Ada").await;
    let mut ben = Client::connect(server.addr, "Ben").await;
    let lobby = ada.create(true, 1).await;
    ben.join(&lobby).await;
    ada.send(ClientMessage::StartMatch).await;
    ada.match_started().await;
    ben.match_started().await;
    health_until(server.addr, |health| health["matches"] == 1).await;

    // Ada leaves. The match goes on; Ben keeps his player and hosts.
    ada.send(ClientMessage::LeaveLobby).await;
    ada.until(|message| matches!(message, ServerMessage::LeftLobby).then_some(()))
        .await;
    let (after, ben_is) = ben
        .until(|message| match message {
            ServerMessage::LobbyState { lobby, you } => {
                (lobby.seats.len() == 1).then_some((lobby, you))
            }
            _ => None,
        })
        .await;
    assert_eq!((after.host, ben_is), (PlayerId(2), PlayerId(2)));
    let tick = ben.world().tick + 30;
    ben.play_to(tick).await;

    // Ben drops and does not come back.
    drop(ben);
    health_until(server.addr, |health| {
        health["matches"] == 0 && health["lobbies"] == 0 && health["sessions"] == 1
    })
    .await;

    ada.send(ClientMessage::JoinLobby { code: lobby.code })
        .await;
    assert_eq!(ada.error().await, ErrorCode::LobbyNotFound);
}

#[tokio::test]
async fn health_reports_the_release_and_wire_version_separately() {
    let server = start(quick()).await;
    let (_, health) = get(server.addr, "/healthz", None).await;
    assert_eq!(health["game_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(health["protocol_version"], PROTOCOL_VERSION);
}

#[tokio::test]
async fn clients_that_break_the_protocol_are_turned_away() {
    let server = start(quick()).await;

    // An older game.
    let mut socket = open(server.addr).await;
    send_raw(
        &mut socket,
        &ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION + 1,
            name: "Old".to_string(),
            resume: None,
            device: None,
        },
    )
    .await;
    assert!(matches!(
        recv_raw(&mut socket).await,
        Some(ServerMessage::Error {
            code: ErrorCode::ProtocolMismatch,
            ..
        })
    ));
    assert!(
        recv_raw(&mut socket).await.is_none(),
        "the connection closes"
    );

    // Anything but a hello first.
    let mut socket = open(server.addr).await;
    send_raw(&mut socket, &ClientMessage::ListLobbies).await;
    assert!(matches!(
        recv_raw(&mut socket).await,
        Some(ServerMessage::Error {
            code: ErrorCode::BadMessage,
            ..
        })
    ));
    assert!(recv_raw(&mut socket).await.is_none());

    // Noise after the hello.
    let mut client = Client::connect(server.addr, "Ada").await;
    client
        .socket
        .send(Message::binary(vec![0xff; 12]))
        .await
        .unwrap();
    assert_eq!(client.error().await, ErrorCode::BadMessage);
    assert!(client.recv().await.is_none());

    // A frame larger than any message needs.
    let mut client = Client::connect(server.addr, "Ada").await;
    let huge = ClientMessage::CreateLobby {
        name: "x".repeat(protocol::MAX_CLIENT_FRAME_BYTES * 2),
        public: true,
        settings: settings(0),
    };
    let _ = client
        .socket
        .send(Message::binary(protocol::encode(&huge)))
        .await;
    assert!(client.recv().await.is_none());
    let (_, json) = get(server.addr, "/lobbies", None).await;
    assert_eq!(json.as_array().unwrap().len(), 0);

    // A flood is slowed down, not cut off.
    let mut client = Client::connect(server.addr, "Ada").await;
    for nonce in 0..300 {
        client.send(ClientMessage::Ping { nonce }).await;
    }
    assert_eq!(client.error().await, ErrorCode::RateLimited);
    tokio::time::sleep(Duration::from_millis(200)).await;
    client.send(ClientMessage::Ping { nonce: 9999 }).await;
    client
        .until(|message| matches!(message, ServerMessage::Pong { nonce: 9999 }).then_some(()))
        .await;
}

#[tokio::test]
async fn other_websites_cannot_connect() {
    let server = start(Config {
        allowed_origins: vec!["https://game.example".to_string()],
        ..quick()
    })
    .await;
    let connect = |origin: Option<&'static str>| async move {
        let mut request = format!("ws://{}/ws", server.addr)
            .into_client_request()
            .unwrap();
        if let Some(origin) = origin {
            request
                .headers_mut()
                .insert("Origin", origin.parse().unwrap());
        }
        connect_async(request).await.is_ok()
    };
    assert!(connect(Some("https://game.example")).await);
    assert!(!connect(Some("https://evil.example")).await);
    // The desktop game sends no origin.
    assert!(connect(None).await);

    let (status, _) = get(server.addr, "/lobbies", Some("https://evil.example")).await;
    assert!(status.contains("403"), "{status}");
    let (status, _) = get(server.addr, "/lobbies", Some("https://game.example")).await;
    assert!(status.contains("200"), "{status}");
}

/// A server whose name goes through Cloudflare can still be reached by its
/// host's own name. Asked to, it answers only what Cloudflare passed on:
/// here the test stands in for the host's proxy, which names who reached it.
#[tokio::test]
async fn a_server_can_answer_only_what_came_through_cloudflare() {
    let server = start(Config {
        cloudflare_only: true,
        ..quick()
    })
    .await;
    let lobbies = |headers: &'static [(&'static str, &'static str)]| async move {
        request(server.addr, "GET", "/lobbies", headers, "").await.0
    };
    // Straight to the host: nobody, or someone who is not Cloudflare,
    // whatever they say of themselves.
    let status = lobbies(&[]).await;
    assert!(status.contains("403"), "{status}");
    let status = lobbies(&[
        ("X-Real-IP", "203.0.113.7"),
        ("CF-Connecting-IP", "172.70.1.1"),
    ])
    .await;
    assert!(status.contains("403"), "{status}");
    // Through Cloudflare.
    let status = lobbies(&[
        ("X-Real-IP", "172.70.1.1"),
        ("CF-Connecting-IP", "203.0.113.7"),
    ])
    .await;
    assert!(status.contains("200"), "{status}");

    // The game's socket and the reports are the same.
    let connect = |near: Option<&'static str>| async move {
        let mut request = format!("ws://{}/ws", server.addr)
            .into_client_request()
            .unwrap();
        if let Some(near) = near {
            request
                .headers_mut()
                .insert("X-Real-IP", near.parse().unwrap());
        }
        connect_async(request).await.is_ok()
    };
    assert!(!connect(None).await);
    assert!(!connect(Some("203.0.113.7")).await);
    assert!(connect(Some("2606:4700::6810:1")).await);
    let report = usage_report('a', protocol::telemetry::Event::launch_plain());
    let (status, _) = request(server.addr, "POST", "/events", &[], &report).await;
    assert!(status.contains("403"), "{status}");

    // The host's health check comes through no proxy, and is answered.
    let (status, health) = get(server.addr, "/healthz", None).await;
    assert!(status.contains("200"), "{status}");
    assert_eq!(health["status"], "ok");

    // A server not asked to answers everyone, as before.
    let open = start(quick()).await;
    let (status, _) = request(open.addr, "GET", "/lobbies", &[], "").await;
    assert!(status.contains("200"), "{status}");
}

/// The limit by address goes by who Cloudflare says the visitor is only
/// where the request came through Cloudflare: someone reaching the server
/// past it cannot name a new visitor with every request.
#[tokio::test]
async fn a_made_up_visitor_does_not_get_past_the_limit_by_address() {
    let server = start(quick()).await;
    let report = usage_report('a', protocol::telemetry::Event::launch_plain());
    let mut taken = 0;
    for visitor in 0..60 {
        let made_up = format!("198.51.100.{visitor}");
        let (status, _) = request(
            server.addr,
            "POST",
            "/events",
            &[("X-Real-IP", "203.0.113.7"), ("CF-Connecting-IP", &made_up)],
            &report,
        )
        .await;
        if status.contains("204") {
            taken += 1;
        } else {
            assert!(status.contains("429"), "{status}");
        }
    }
    assert!((40..=45).contains(&taken), "{taken} taken");
    // Through Cloudflare, each visitor has a limit of their own.
    for visitor in 0..60 {
        let visitor = format!("198.51.100.{visitor}");
        let (status, _) = request(
            server.addr,
            "POST",
            "/events",
            &[("X-Real-IP", "172.70.1.1"), ("CF-Connecting-IP", &visitor)],
            &report,
        )
        .await;
        assert!(status.contains("204"), "{status}");
    }
}

/// With a secret that Cloudflare adds under the server's own name, only what
/// carries it is answered: not what reaches the host directly, and not what
/// comes from a Cloudflare address without it (another customer's code).
/// What carries it is Cloudflare's word on who the visitor is.
#[tokio::test]
async fn a_server_can_answer_only_what_carries_its_edges_secret() {
    const SECRET: &str = "test-only-xxxxxxxxxxxxxxxxxxxxxxxx";
    let server = start(Config {
        edge_secret: Some(SECRET.to_owned()),
        ..quick()
    })
    .await;
    let lobbies = |headers: &'static [(&'static str, &'static str)]| async move {
        request(server.addr, "GET", "/lobbies", headers, "").await.0
    };
    let status = lobbies(&[]).await;
    assert!(status.contains("403"), "{status}");
    let status = lobbies(&[("X-Edge-Secret", "test-only-xxxxxxxxxxxxxxxxxxxxxxx")]).await;
    assert!(status.contains("403"), "{status}");
    // From one of Cloudflare's addresses, without it.
    let status = lobbies(&[
        ("X-Real-IP", "172.70.1.1"),
        ("CF-Connecting-IP", "203.0.113.7"),
    ])
    .await;
    assert!(status.contains("403"), "{status}");
    // Nor does the server's own mark, written by the sender, stand in.
    let status = lobbies(&[("X-Rise-Through-Edge", "1")]).await;
    assert!(status.contains("403"), "{status}");
    let status = lobbies(&[("X-Edge-Secret", SECRET)]).await;
    assert!(status.contains("200"), "{status}");

    // The game's socket is the same.
    let connect = |secret: Option<&'static str>| async move {
        let mut request = format!("ws://{}/ws", server.addr)
            .into_client_request()
            .unwrap();
        if let Some(secret) = secret {
            request
                .headers_mut()
                .insert("X-Edge-Secret", secret.parse().unwrap());
        }
        connect_async(request).await.is_ok()
    };
    assert!(!connect(None).await);
    assert!(connect(Some(SECRET)).await);

    // The host's health check comes through no proxy, and is answered.
    let (status, health) = get(server.addr, "/healthz", None).await;
    assert!(status.contains("200"), "{status}");
    assert_eq!(health["status"], "ok");

    // With the secret, each visitor Cloudflare names has a limit of their
    // own, wherever the request reached the host from.
    let report = usage_report('a', protocol::telemetry::Event::launch_plain());
    for visitor in 0..60 {
        let visitor = format!("198.51.100.{visitor}");
        let (status, _) = request(
            server.addr,
            "POST",
            "/events",
            &[("X-Edge-Secret", SECRET), ("CF-Connecting-IP", &visitor)],
            &report,
        )
        .await;
        assert!(status.contains("204"), "{status}");
    }

    // On a server with no secret, the mark written by a sender is thrown
    // away: made-up visitors are still counted as the one address.
    let open = start(quick()).await;
    let mut taken = 0;
    for visitor in 0..60 {
        let made_up = format!("198.51.100.{visitor}");
        let (status, _) = request(
            open.addr,
            "POST",
            "/events",
            &[
                ("X-Real-IP", "203.0.113.7"),
                ("X-Rise-Through-Edge", "1"),
                ("CF-Connecting-IP", &made_up),
            ],
            &report,
        )
        .await;
        if status.contains("204") {
            taken += 1;
        }
    }
    assert!((40..=45).contains(&taken), "{taken} taken");
}

/// One network address has a share of the connections, and no more seats
/// held for it than that: someone connecting, opening a lobby and leaving,
/// over and over, does not hold every lobby the server allows.
#[tokio::test]
async fn one_address_has_a_share_of_the_connections_and_of_the_seats_held() {
    let server = start(Config {
        max_connections_per_address: 2,
        ..quick()
    })
    .await;
    let connects = |from: Option<&'static str>| async move {
        let mut request = format!("ws://{}/ws", server.addr)
            .into_client_request()
            .unwrap();
        if let Some(from) = from {
            request
                .headers_mut()
                .insert("X-Real-IP", from.parse().unwrap());
        }
        connect_async(request).await.map(|(socket, _)| socket)
    };

    // Two connections from here, and no third.
    let mut ada = Client::connect(server.addr, "Ada").await;
    let mut ben = Client::connect(server.addr, "Ben").await;
    let refused = connects(None).await.err().expect("no third connection");
    assert!(refused.to_string().contains("429"), "{refused}");
    // Someone elsewhere is not kept out with them; nor are two on one IPv6
    // network told apart.
    let elsewhere = connects(Some("203.0.113.7")).await.unwrap();
    let one = connects(Some("2001:db8:1:2::1")).await.unwrap();
    let two = connects(Some("2001:db8:1:2:aaaa::2")).await.unwrap();
    assert!(connects(Some("2001:db8:1:2:bbbb::3")).await.is_err());
    drop((elsewhere, one, two));

    // Both open a lobby and drop: their seats are held, and the lobbies.
    ada.create(false, 0).await;
    ben.create(false, 0).await;
    drop(ada);
    health_until(server.addr, |health| health["connections"] == 1).await;
    drop(ben);
    health_until(server.addr, |health| {
        health["connections"] == 0 && health["lobbies"] == 2 && health["sessions"] == 2
    })
    .await;

    // Someone new from the same address takes the place of whoever has
    // been gone the longest, and so on: never more than the share.
    let mut cyd = Client::connect(server.addr, "Cyd").await;
    health_until(server.addr, |health| {
        health["lobbies"] == 1 && health["sessions"] == 2
    })
    .await;
    let dee = Client::connect(server.addr, "Dee").await;
    health_until(server.addr, |health| {
        health["lobbies"] == 0 && health["sessions"] == 2
    })
    .await;
    // Those connected are left as they are.
    cyd.create(false, 0).await;
    drop(dee);
    health_until(server.addr, |health| {
        health["connections"] == 1 && health["lobbies"] == 1
    })
    .await;
}

/// One address opens only so many lobbies, those in a match among them.
#[tokio::test]
async fn one_address_has_a_share_of_the_lobbies() {
    let server = start(Config {
        max_lobbies_per_address: 2,
        ..quick()
    })
    .await;
    let (here, elsewhere) = ("203.0.113.7", "203.0.113.8");
    let mut ada = Client::connect_from(server.addr, "Ada", here).await;
    let mut ben = Client::connect_from(server.addr, "Ben", here).await;
    let mut cyd = Client::connect_from(server.addr, "Cyd", here).await;
    let mut dee = Client::connect_from(server.addr, "Dee", elsewhere).await;
    let another = || ClientMessage::CreateLobby {
        name: String::new(),
        public: true,
        settings: settings(0),
    };

    let lobby = ada.create(true, 0).await;
    ben.create(true, 0).await;
    cyd.send(another()).await;
    assert_eq!(cyd.error().await, ErrorCode::ServerFull);
    // Joining one that is open is as ever, and so is opening one elsewhere.
    dee.create(true, 0).await;
    cyd.join(&lobby).await;
    // One in a match counts like one that waits.
    ada.send(ClientMessage::StartMatch).await;
    ada.match_started().await;
    let mut eve = Client::connect_from(server.addr, "Eve", here).await;
    eve.send(another()).await;
    assert_eq!(eve.error().await, ErrorCode::ServerFull);
    // One closed makes room for another.
    ben.send(ClientMessage::LeaveLobby).await;
    health_until(server.addr, |health| health["lobbies"] == 2).await;
    eve.create(true, 0).await;
}

/// A seat is counted where its player now is. One who comes back from
/// another network takes a seat of that network's share, and no longer one
/// of the share they left.
#[tokio::test]
async fn a_seat_taken_up_again_from_elsewhere_is_counted_there() {
    let server = start(Config {
        max_connections_per_address: 1,
        ..quick()
    })
    .await;
    let says_hello = |name: &'static str, from: &'static str, resume: Option<SessionToken>| async move {
        let mut request = format!("ws://{}/ws", server.addr)
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("X-Real-IP", from.parse().unwrap());
        let mut socket = connect_async(request).await.unwrap().0;
        let hello = ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
            name: name.to_string(),
            resume,
            device: None,
        };
        send_raw(&mut socket, &hello).await;
        match recv_raw(&mut socket).await {
            Some(ServerMessage::Welcome { session, resumed }) => Client {
                socket,
                session,
                resumed,
                world: None,
                hashes_checked: 0,
            },
            other => panic!("expected a welcome, got {other:?}"),
        }
    };
    let (home, away) = ("203.0.113.7", "198.51.100.9");

    // Ada opens a lobby at home, and takes her seat up again from away.
    let mut ada = says_hello("Ada", home, None).await;
    ada.create(false, 0).await;
    let seat = ada.session;
    drop(ada);
    health_until(server.addr, |health| health["connections"] == 0).await;
    let ada = says_hello("Ada", away, Some(seat)).await;
    assert!(ada.resumed);
    drop(ada);
    health_until(server.addr, |health| {
        health["connections"] == 0 && health["lobbies"] == 1 && health["sessions"] == 1
    })
    .await;

    // Someone new at home does not take her place: her seat is not of
    // that share any more.
    let ben = says_hello("Ben", home, None).await;
    health_until(server.addr, |health| {
        health["lobbies"] == 1 && health["sessions"] == 2
    })
    .await;
    // Someone new where she last was does.
    let cyd = says_hello("Cyd", away, None).await;
    health_until(server.addr, |health| {
        health["lobbies"] == 0 && health["sessions"] == 2
    })
    .await;
    drop((ben, cyd));
}

#[tokio::test]
async fn players_are_told_when_the_server_stops() {
    let server = start(quick()).await;
    let mut ada = Client::connect(server.addr, "Ada").await;
    ada.create(false, 0).await;
    ada.send(ClientMessage::StartMatch).await;
    ada.match_started().await;
    ada.play_to(5).await;

    server.stop.send(()).unwrap();
    let reason = ada
        .until(|message| match message {
            ServerMessage::MatchEnded { reason } => Some(reason),
            _ => None,
        })
        .await;
    assert_eq!(reason, MatchEndReason::ServerShutdown);
    loop {
        if ada.recv().await.is_none() {
            break;
        }
    }
}

/// Whether the server at `addr` still takes connections.
async fn listens(addr: SocketAddr) -> bool {
    TcpStream::connect(addr).await.is_ok()
}

/// Read until the server closes the connection: the last refusal it sent.
async fn let_go(client: &mut Client) -> Option<(ErrorCode, String)> {
    let mut why = None;
    while let Some(message) = client.recv().await {
        if let ServerMessage::Error { code, message } = message {
            why = Some((code, message));
        }
    }
    why
}

#[tokio::test]
async fn matches_go_on_for_a_while_on_a_server_asked_to_stop() {
    let server = start(Config {
        drain: Duration::from_secs(3),
        ..quick()
    })
    .await;
    let mut ada = Client::connect(server.addr, "Ada").await;
    ada.create(false, 0).await;
    ada.send(ClientMessage::StartMatch).await;
    ada.match_started().await;
    // Ben waits in a lobby of his own, Cyd looks at the list.
    let mut ben = Client::connect(server.addr, "Ben").await;
    ben.create(true, 0).await;
    let mut cyd = Client::connect(server.addr, "Cyd").await;

    let asked = std::time::Instant::now();
    server.stop.send(()).unwrap();
    // Those two are told to connect again, and let go at once.
    for waiting in [&mut ben, &mut cyd] {
        let (code, why) = let_go(waiting).await.expect("told why");
        assert_eq!(code, ErrorCode::BadMessage);
        assert!(why.contains("Connect again"), "{why}");
    }
    assert!(asked.elapsed() < Duration::from_secs(2));

    // Ada is told how long she has, and plays on.
    let (from, text) = ada.chat().await;
    assert_eq!(from, protocol::SERVER);
    assert!(text.contains("less than a minute"), "{text}");
    let tick = ada.world().tick + 60;
    ada.play_to(tick).await;
    assert!(ada.hashes_checked > 0);
    let reason = ada
        .until(|message| match message {
            ServerMessage::MatchEnded { reason } => Some(reason),
            _ => None,
        })
        .await;
    assert_eq!(reason, MatchEndReason::ServerShutdown);
    let took = asked.elapsed();
    assert!(took >= Duration::from_secs(3), "it ended after {took:?}");
    assert!(let_go(&mut ada).await.is_none());
}

#[tokio::test]
async fn a_server_asked_to_stop_is_gone_once_nobody_plays() {
    let server = start(Config {
        drain: Duration::from_secs(600),
        ..quick()
    })
    .await;
    let mut ada = Client::connect(server.addr, "Ada").await;
    ada.create(false, 0).await;
    ada.send(ClientMessage::StartMatch).await;
    ada.match_started().await;
    server.stop.send(()).unwrap();
    let (_, text) = ada.chat().await;
    assert!(text.contains("10 more minutes"), "{text}");
    // Nothing keeps her here once she leaves, nor the server up.
    ada.send(ClientMessage::LeaveLobby).await;
    let (_, why) = let_go(&mut ada).await.expect("told why");
    assert!(why.contains("Connect again"), "{why}");
    for _ in 0..100 {
        if !listens(server.addr).await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the server is still there");
}

#[tokio::test]
async fn a_connection_with_nothing_to_carry_is_kept_alive() {
    let server = start(Config {
        keep_alive: Duration::from_millis(100),
        ..quick()
    })
    .await;
    // Someone waiting in a lobby: nothing is sent either way.
    let mut ada = Client::connect(server.addr, "Ada").await;
    ada.create(false, 0).await;
    let mut pings = 0;
    while pings < 3 {
        let frame = timeout(PATIENCE, ada.socket.next())
            .await
            .expect("the server went quiet");
        match frame {
            Some(Ok(Message::Ping(_))) => pings += 1,
            Some(Ok(_)) => {}
            other => panic!("the connection ended: {other:?}"),
        }
    }
    // And it is still a connection: the lobby answers.
    ada.say("still here").await;
    let (_, text) = ada.chat().await;
    assert_eq!(text, "still here");
}

/// A plain HTTP request with headers and a body of its own, returning the
/// status line and the body. Chunked responses are decoded.
async fn request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (String, String) {
    let (status, _, body) = exchange(addr, method, path, headers, body.as_bytes()).await;
    let status_line = format!("HTTP/1.1 {status}");
    (status_line, String::from_utf8_lossy(&body).into_owned())
}

/// Status code, raw header block (lower-cased names), and decoded body.
async fn exchange(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    // An origin check can return 403 before it reads a body. Send the
    // request together so a late body write doesn't reset the closing socket.
    let mut request = request.into_bytes();
    request.extend_from_slice(body);
    stream.write_all(&request).await.unwrap();
    let mut response = Vec::new();
    timeout(PATIENCE, stream.read_to_end(&mut response))
        .await
        .unwrap()
        .unwrap();
    let split = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("an answer");
    let head = String::from_utf8_lossy(&response[..split]).to_string();
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    let raw_body = response[split + 4..].to_vec();
    let body = if header_line(&head, "transfer-encoding")
        .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"))
    {
        decode_chunked(&raw_body)
    } else {
        raw_body
    };
    (status, head, body)
}

fn header_line<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    let prefix = format!("{name}:");
    head.lines().find_map(|line| {
        let line = line.trim();
        line.get(..prefix.len())
            .filter(|got| got.eq_ignore_ascii_case(&prefix))
            .map(|_| line[prefix.len()..].trim())
    })
}

fn header_has(head: &str, name: &str) -> bool {
    header_line(head, name).is_some()
}

fn decode_chunked(mut input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let Some(idx) = input.windows(2).position(|window| window == b"\r\n") else {
            break;
        };
        let size_line = std::str::from_utf8(&input[..idx]).unwrap_or("");
        let size = usize::from_str_radix(size_line.trim(), 16).unwrap_or(0);
        input = &input[idx + 2..];
        if size == 0 {
            break;
        }
        if input.len() < size {
            out.extend_from_slice(input);
            break;
        }
        out.extend_from_slice(&input[..size]);
        input = &input[size..];
        if input.starts_with(b"\r\n") {
            input = &input[2..];
        }
    }
    out
}

fn json_of(body: &[u8]) -> serde_json::Value {
    serde_json::from_slice(body).unwrap_or(serde_json::Value::Null)
}

async fn stats_json(
    addr: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, String, serde_json::Value) {
    let (status, head, bytes) = exchange(addr, method, path, headers, body.as_bytes()).await;
    (status, head, json_of(&bytes))
}

/// A corner of a real Postgres database for one test: a schema of its
/// own, so tests can run side by side, removed at the end by `remove`.
///
/// The tests that use one are ignored by default, since they need a
/// database: `TEST_DATABASE_URL=postgres://… cargo test -p rise-server -- --include-ignored`
/// runs them, as CI does.
struct Scratch {
    /// The database's address, as given.
    database: String,
    schema: String,
}

impl Scratch {
    async fn new(name: &str) -> Self {
        let database = std::env::var("TEST_DATABASE_URL")
            .expect("set TEST_DATABASE_URL to a Postgres database to run this test");
        let schema = format!(
            "rise_test_{}_{name}_{:08x}",
            std::process::id(),
            rand::random::<u32>()
        );
        let scratch = Self { database, schema };
        scratch
            .run(format!("CREATE SCHEMA {}", scratch.schema))
            .await;
        scratch
    }

    /// The address a server is given: the same database, looking only at
    /// this test's schema.
    fn url(&self) -> String {
        let join = if self.database.contains('?') {
            '&'
        } else {
            '?'
        };
        format!(
            "{}{join}options[search_path]={}",
            self.database, self.schema
        )
    }

    /// Run a statement as the test itself, from outside the server.
    ///
    /// The server under test is still running, with statements of its own
    /// under way. One that takes two tables in another order than this
    /// statement does can leave each waiting for the other. Postgres then
    /// ends one of the two ("deadlock detected", code 40P01), and when that
    /// is this one it is run again.
    async fn run(&self, statement: String) {
        const DEADLOCK: &str = "40P01";
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&self.url())
            .await
            .expect("TEST_DATABASE_URL should name a Postgres that answers");
        let mut tries = 0;
        loop {
            let done = sqlx::query(sqlx::AssertSqlSafe(statement.clone()))
                .execute(&pool)
                .await;
            match done {
                Ok(_) => break,
                Err(sqlx::Error::Database(error))
                    if error.code().as_deref() == Some(DEADLOCK) && tries < 5 =>
                {
                    tries += 1;
                }
                Err(error) => panic!("{statement}: {error}"),
            }
        }
        pool.close().await;
    }

    async fn remove(self) {
        self.run(format!("DROP SCHEMA {} CASCADE", self.schema))
            .await;
    }

    /// Single-player matches of the account `key` belongs to, long ago and a
    /// minute apart, each with its timeline.
    async fn played(&self, key: &DeviceKey, matches: std::ops::Range<i64>) {
        let copy = protocol::history::hex(&rise_server::accounts::key_hash(key));
        let (first, last) = (matches.start, matches.end - 1);
        // In one statement: a match no player holds is one to clean up.
        self.run(format!(
            "WITH played AS (
                 SELECT md5('{copy}' || n)::uuid AS id, to_timestamp(60 * n) AS at, account_id
                 FROM generate_series({first}, {last}) n, devices WHERE key_hash = '\\x{copy}'
             ), made AS (
                 INSERT INTO matches (id, kind, started_at, touched_at, game_version,
                                      protocol_version, map, victory, difficulty, requirements,
                                      goals, humans, computers, ending)
                 SELECT id, 'single', at, at, '0.7.0', 46, 'islands', 'conquest', 'hard', TRUE,
                        TRUE, 1, 1, 'decided' FROM played
             ), joined AS (
                 INSERT INTO match_players (match_id, player, account_id, human, name, empire,
                                            leader, colour)
                 SELECT id, 1, account_id, TRUE, 'Ada', 'british', 'elizabeth', 0 FROM played
             )
             INSERT INTO match_timelines (match_id, data, expires_at)
             SELECT id, '{TIMELINE}', now() + interval '1 day' FROM played"
        ))
        .await;
    }

    /// The test's own way into the schema, for more than one statement.
    async fn pool(&self) -> sqlx::PgPool {
        sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect(&self.url())
            .await
            .expect("TEST_DATABASE_URL should name a Postgres that answers")
    }

    /// Wait until `statements` of this schema's wait for a lock.
    async fn waiting(&self, statements: i64) {
        let pool = self.pool().await;
        let deadline = tokio::time::Instant::now() + PATIENCE;
        loop {
            // A lock on a row is waited for as one on whoever holds it, so
            // it names no table: go by the tables the waiting one has open.
            let waiting: i64 = sqlx::query_scalar(
                "SELECT COUNT(DISTINCT w.pid) FROM pg_locks w
                 JOIN pg_locks t ON t.pid = w.pid AND t.locktype = 'relation'
                 JOIN pg_class c ON c.oid = t.relation
                 WHERE NOT w.granted AND c.relnamespace = $1::regnamespace",
            )
            .bind(&self.schema)
            .fetch_one(&pool)
            .await
            .unwrap();
            if waiting >= statements {
                break;
            }
            assert!(tokio::time::Instant::now() < deadline, "nothing waits");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        pool.close().await;
    }

    /// The one number a statement comes to, read as the test itself.
    async fn number(&self, statement: &'static str) -> i64 {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&self.url())
            .await
            .expect("TEST_DATABASE_URL should name a Postgres that answers");
        let number = sqlx::query_scalar(statement)
            .fetch_one(&pool)
            .await
            .unwrap();
        pool.close().await;
        number
    }
}

fn feedback_fixture() -> protocol::feedback::Report {
    use protocol::feedback::{CameraView, Context, GameContext, Mode, Report, SelectedEntity};
    Report {
        id: "ad8f1ee4793b414abaea546ba3095390".to_owned(),
        message: "Show a Rally marker  near Town Centers — merci!".to_owned(),
        screenshot: None,
        context: Context::Match(GameContext {
            version: "0.12.0".to_owned(),
            protocol_version: PROTOCOL_VERSION,
            platform: "web".to_owned(),
            mode: Mode::Skirmish,
            seed: u64::MAX,
            map: MapKind::Open,
            opening: shared::Opening::Waterside,
            opponents: 2,
            difficulty: AiDifficulty::Easy,
            victory: shared::VictoryCondition::Capital,
            requirements: true,
            goals: false,
            tick: 245,
            tick_rate: 20,
            age: "ancient_age".to_owned(),
            ruler: None,
            resources: ResourceBundle::new(70, 120, 40),
            population: 4,
            population_cap: 20,
            camera: Some(CameraView {
                grid: [1.5, -3.0],
                zoom: 1.0,
            }),
            selected: vec![SelectedEntity {
                id: EntityId(1),
                kind: EntityType::Unit(UnitType::Citizen),
                owner: Some(PlayerId::PLAYER_1),
                grid: [0.0, 0.0],
                health: Some((10, 10)),
                construction: None,
            }],
        }),
    }
}

#[tokio::test]
async fn feedback_requires_storage_and_applies_browser_and_body_limits() {
    use protocol::feedback::{MAX_BODY_BYTES, MAX_MESSAGE_BYTES, PATH};

    let server = start(Config {
        allowed_origins: vec!["https://game.example".to_owned()],
        ..quick()
    })
    .await;
    let addr = server.addr;
    let browser = [
        ("Origin", "https://game.example"),
        ("Content-Type", "application/json"),
    ];
    let (status, head, _) = exchange(
        addr,
        "OPTIONS",
        PATH,
        &[
            browser[0],
            ("Access-Control-Request-Method", "POST"),
            ("Access-Control-Request-Headers", "content-type"),
        ],
        b"",
    )
    .await;
    assert_eq!(status, 204);
    assert_eq!(
        header_line(&head, "access-control-allow-origin"),
        Some("https://game.example")
    );
    assert!(header_line(&head, "access-control-allow-headers")
        .unwrap()
        .contains("content-type"));
    assert!(header_line(&head, "access-control-allow-methods")
        .unwrap()
        .contains("POST"));

    let mut report = feedback_fixture();
    let good = serde_json::to_string(&report).unwrap();
    assert_eq!(
        exchange(
            addr,
            "POST",
            PATH,
            &[("Origin", "https://other.example")],
            good.as_bytes()
        )
        .await
        .0,
        403
    );
    assert_eq!(exchange(addr, "GET", PATH, &[], b"").await.0, 405);
    assert_eq!(
        exchange(
            addr,
            "POST",
            PATH,
            &browser,
            &vec![b'x'; MAX_BODY_BYTES + 1]
        )
        .await
        .0,
        413
    );
    let (status, head, response) = stats_json(addr, "POST", PATH, &browser, &good).await;
    assert_eq!(status, 503);
    assert_eq!(response["code"], "feedback_unavailable");
    assert_eq!(
        header_line(&head, "access-control-allow-origin"),
        Some("https://game.example")
    );

    for message in ["  ".to_owned(), "x".repeat(MAX_MESSAGE_BYTES + 1)] {
        report.message = message;
        let body = serde_json::to_vec(&report).unwrap();
        assert_eq!(exchange(addr, "POST", PATH, &browser, &body).await.0, 400);
    }
    report.message = "Please allow a wider camera zoom.".to_owned();
    let protocol::feedback::Context::Match(context) = &mut report.context else {
        unreachable!()
    };
    context.selected = context
        .selected
        .repeat(protocol::feedback::MAX_SELECTION + 1);
    let body = serde_json::to_vec(&report).unwrap();
    assert_eq!(exchange(addr, "POST", PATH, &browser, &body).await.0, 400);
    assert_eq!(
        exchange(addr, "POST", PATH, &browser, good.as_bytes())
            .await
            .0,
        429
    );
    server.stop.send(()).unwrap();
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn feedback_is_kept_privately_and_a_retry_does_not_duplicate_it() {
    use protocol::feedback::{Context, PATH};

    let scratch = Scratch::new("feedback").await;
    let server = start(Config {
        database_url: Some(scratch.url()),
        ..quick()
    })
    .await;
    let addr = server.addr;
    let pool = sqlx::PgPool::connect(&scratch.url()).await.unwrap();
    timeout(PATIENCE, async {
        while !sqlx::query_scalar::<_, bool>("SELECT to_regclass('player_feedback') IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap()
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the server prepares the feedback table");
    health_until(addr, |health| health["events"] == "kept").await;

    let mut report = feedback_fixture();
    let good = serde_json::to_string(&report).unwrap();
    let (first, retry) = tokio::join!(
        stats_json(addr, "POST", PATH, &[], &good),
        stats_json(addr, "POST", PATH, &[], &good),
    );
    for (status, head, receipt) in [first, retry] {
        assert_eq!(status, 200, "{receipt}");
        assert_eq!(receipt, serde_json::json!({"id": report.id}));
        assert_eq!(header_line(&head, "cache-control"), Some("no-store"));
    }
    let (message, context) = sqlx::query_as::<_, (String, String)>(
        "SELECT message, context::text FROM player_feedback WHERE id = $1",
    )
    .bind(&report.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(message, report.message);
    assert_eq!(
        serde_json::from_str::<Context>(&context).unwrap(),
        report.context
    );
    assert_eq!(
        scratch.number("SELECT COUNT(*) FROM player_feedback").await,
        1
    );
    assert_eq!(scratch.number("SELECT COUNT(*) FROM events").await, 0);

    report.message.push_str(" Changed.");
    let conflict = serde_json::to_string(&report).unwrap();
    assert_eq!(stats_json(addr, "POST", PATH, &[], &conflict).await.0, 409);
    scratch
        .run("ALTER TABLE player_feedback ADD CHECK (message <> 'Reject this fixture')".to_owned())
        .await;
    report.id = "bd8f1ee4793b414abaea546ba3095390".to_owned();
    report.message = "Reject this fixture".to_owned();
    let rejected = serde_json::to_string(&report).unwrap();
    assert_eq!(stats_json(addr, "POST", PATH, &[], &rejected).await.0, 503);
    assert_eq!(
        scratch.number("SELECT COUNT(*) FROM player_feedback").await,
        1
    );

    scratch.run("DROP TABLE player_feedback".to_owned()).await;
    let another_network = [("X-Real-IP", "203.0.113.7")];
    assert_eq!(
        stats_json(addr, "POST", PATH, &another_network, &good)
            .await
            .0,
        503
    );
    assert_eq!(exchange(addr, "GET", PATH, &[], b"").await.0, 405);
    server.stop.send(()).unwrap();
    pool.close().await;
    scratch.remove().await;
}

fn menu_feedback() -> protocol::feedback::Report {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use protocol::feedback::{Context, MenuContext, MenuMode, Report};

    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 1, 1);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fastest);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[255, 64, 0]).unwrap();
    writer.finish().unwrap();

    Report {
        id: "d".repeat(32),
        message: "<private> A note from the menu.".to_owned(),
        context: Context::Menu(MenuContext {
            version: "0.17.0".to_owned(),
            protocol_version: PROTOCOL_VERSION,
            platform: "web".to_owned(),
            mode: MenuMode::MainMenu,
        }),
        screenshot: Some(STANDARD.encode(png)),
    }
}

#[tokio::test]
async fn feedback_checks_the_image_and_preserves_the_original_metadata_limit() {
    use protocol::feedback::{MAX_METADATA_BYTES, PATH};

    let server = start(quick()).await;
    let addr = server.addr;
    let mut report = menu_feedback();
    let good = serde_json::to_string(&report).unwrap();
    assert_eq!(stats_json(addr, "POST", PATH, &[], &good).await.0, 503);
    let oversized = format!("{}{good}", " ".repeat(MAX_METADATA_BYTES));
    assert_eq!(stats_json(addr, "POST", PATH, &[], &oversized).await.0, 413);
    report.screenshot = Some("bm90IHBuZw==".to_owned());
    let bad = serde_json::to_string(&report).unwrap();
    let (status, _, refusal) = stats_json(addr, "POST", PATH, &[], &bad).await;
    assert_eq!(status, 400);
    assert!(!refusal.to_string().contains(&report.message));
    assert_eq!(
        exchange(addr, "GET", "/stats/api/feedback", &[], &[])
            .await
            .0,
        404
    );
    server.stop.send(()).unwrap();
}

#[tokio::test]
async fn feedback_reads_require_stats_auth_before_looking_for_a_report() {
    let server = start(Config {
        database_url: Some(NO_DATABASE.to_owned()),
        stats_token: Some(STATS_TOKEN.to_owned()),
        ..quick()
    })
    .await;
    for path in [
        "/stats/api/feedback",
        "/stats/api/feedback/invalid/screenshot",
    ] {
        let (status, head, _) = stats_json(server.addr, "GET", path, &[], "").await;
        assert_eq!(status, 401);
        assert_eq!(header_line(&head, "cache-control"), Some("no-store"));
        assert!(!header_has(&head, "access-control-allow-origin"));
        let wrong = [("Authorization", "Bearer a-player-key")];
        assert_eq!(
            stats_json(server.addr, "GET", path, &wrong, "").await.0,
            401
        );
    }
    server.stop.send(()).unwrap();
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn feedback_inbox_preserves_legacy_rows_and_fetches_an_attachment_only_on_demand() {
    use protocol::feedback::PATH;
    const INBOX: &str = "/stats/api/feedback";
    let scratch = Scratch::new("inbox").await;
    let legacy = feedback_fixture();
    let pool = scratch.pool().await;
    scratch
        .run(
            "CREATE TABLE player_feedback (
                id TEXT PRIMARY KEY, received_at TIMESTAMPTZ DEFAULT now(),
                message TEXT NOT NULL, context JSONB NOT NULL
            )"
            .to_owned(),
        )
        .await;
    sqlx::query(
        "INSERT INTO player_feedback (id, received_at, message, context)
         VALUES ($1, to_timestamp(1), $2, $3::jsonb)",
    )
    .bind(&legacy.id)
    .bind(&legacy.message)
    .bind(serde_json::to_string(&legacy.context).unwrap())
    .execute(&pool)
    .await
    .unwrap();
    let server = start_keeping(&scratch).await;
    let addr = server.addr;
    timeout(PATIENCE, async {
        while sqlx::query("SELECT screenshot FROM player_feedback LIMIT 0")
            .execute(&pool)
            .await
            .is_err()
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the server upgrades the feedback table");

    let mut report = menu_feedback();
    let good = serde_json::to_string(&report).unwrap();
    for _ in 0..2 {
        let (status, _, receipt) = stats_json(addr, "POST", PATH, &[], &good).await;
        assert_eq!(status, 200);
        assert_eq!(receipt, serde_json::json!({ "id": report.id }));
    }
    let screenshot = report.screenshot.take().unwrap();
    let changed = serde_json::to_string(&report).unwrap();
    assert_eq!(stats_json(addr, "POST", PATH, &[], &changed).await.0, 409);

    let login = serde_json::json!({ "token": STATS_TOKEN }).to_string();
    let (_, head, _) = stats_json(
        addr,
        "POST",
        "/stats/api/auth/login",
        &[("Content-Type", "application/json")],
        &login,
    )
    .await;
    let cookie = header_line(&head, "set-cookie")
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let auth = [("Cookie", cookie)];
    let picture = format!("{INBOX}/{}/screenshot", report.id);
    for path in [INBOX, &picture] {
        assert_eq!(stats_json(addr, "GET", path, &[], "").await.0, 401);
    }
    let (status, head, page) =
        stats_json(addr, "GET", &format!("{INBOX}?limit=1"), &auth, "").await;
    assert_eq!(status, 200);
    assert_eq!(header_line(&head, "cache-control"), Some("no-store"));
    assert_eq!(page["total"], 2);
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    let first = &page["items"][0];
    assert_eq!(first["id"], report.id);
    assert_eq!(first["message"], report.message);
    assert_eq!(first["context"]["mode"], "main_menu");
    assert_eq!(first["has_screenshot"], true);
    assert!(!page.to_string().contains(&screenshot));
    let (_, _, page) = stats_json(addr, "GET", &format!("{INBOX}?offset=1"), &auth, "").await;
    let second = &page["items"][0];
    assert_eq!(second["id"], legacy.id);
    assert_eq!(second["context"]["seed"], u64::MAX.to_string());
    assert_eq!(second["context"]["selected"][0]["id"], "1");
    assert_eq!(second["has_screenshot"], false);
    let missing = format!("{INBOX}/{}/screenshot", legacy.id);
    assert_eq!(stats_json(addr, "GET", &missing, &auth, "").await.0, 404);
    let (status, head, body) = stats_json(addr, "GET", &picture, &auth, "").await;
    assert_eq!(status, 200);
    assert_eq!(header_line(&head, "cache-control"), Some("no-store"));
    assert_eq!(body, serde_json::json!({ "screenshot": screenshot }));

    let (status, csv) = request(addr, "GET", "/stats/events.csv", &auth, "").await;
    assert!(status.contains("200"));
    assert!(!csv.contains(&report.message) && !csv.contains(&screenshot));
    assert_eq!(scratch.number("SELECT COUNT(*) FROM events").await, 0);
    server.stop.send(()).unwrap();
    pool.close().await;
    scratch.remove().await;
}

/// An address no database answers at: nothing listens on port 1.
const NO_DATABASE: &str = "postgres://nobody@127.0.0.1:1/nothing";

const STATS_TOKEN: &str = "a-password-for-tests";

/// `Authorization` for the stats page: HTTP Basic, any user name.
fn basic(password: &str) -> String {
    use base64::Engine as _;
    let pair = format!("owner:{password}");
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(pair)
    )
}

fn usage_report(install: char, event: protocol::telemetry::Event) -> String {
    usage_report_on(
        &install.to_string().repeat(32),
        "0123456789abcdef",
        event,
        None,
    )
}

fn usage_report_on(
    install: &str,
    session: &str,
    event: protocol::telemetry::Event,
    device_hash: Option<String>,
) -> String {
    telemetry_report(install, session, event, device_hash).to_json()
}

fn match_start(
    number: u32,
    mode: &str,
    map: &str,
    opponents: u8,
    humans: u8,
    difficulty: &str,
    victory: &str,
    empire: &str,
    leader: &str,
) -> protocol::telemetry::Event {
    protocol::telemetry::Event::MatchStart {
        number,
        mode: mode.to_owned(),
        map: map.to_owned(),
        opponents,
        humans,
        difficulty: difficulty.to_owned(),
        victory: victory.to_owned(),
        empire: empire.to_owned(),
        leader: leader.to_owned(),
        requirements: true,
        goals: true,
        opening: String::new(),
        match_id: String::new(),
        quick_battle: false,
        rules: None,
    }
}

fn match_progress(number: u32, fps: u16) -> protocol::telemetry::Event {
    protocol::telemetry::Event::MatchProgress {
        number,
        played: 60,
        clock: 60,
        age: 1,
        fps,
        observed: None,
        interactions: None,
        render_scale_x100: 0,
    }
}

fn with_match_id(
    mut event: protocol::telemetry::Event,
    match_id: &str,
) -> protocol::telemetry::Event {
    if let protocol::telemetry::Event::MatchStart { match_id: slot, .. } = &mut event {
        *slot = match_id.to_owned();
    }
    event
}

fn hex32(digit: char) -> String {
    digit.to_string().repeat(32)
}

fn session_hex(digit: char) -> String {
    digit.to_string().repeat(16)
}

fn telemetry_report(
    install: &str,
    session: &str,
    event: protocol::telemetry::Event,
    device_hash: Option<String>,
) -> protocol::telemetry::Report {
    protocol::telemetry::Report {
        install: install.to_owned(),
        session: session.to_owned(),
        version: "0.6.0".to_owned(),
        platform: "web".to_owned(),
        device_hash,
        event,
    }
}

fn event_meta(agent: &str) -> rise_server::events::EventMeta {
    rise_server::events::EventMeta {
        agent: agent.to_owned(),
        ..rise_server::events::EventMeta::default()
    }
}

fn bearer_stats() -> String {
    format!("Bearer {STATS_TOKEN}")
}

fn is_64_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

async fn keep_event(
    store: &rise_server::events::Store,
    at: i64,
    install: &str,
    session: &str,
    event: protocol::telemetry::Event,
) {
    store
        .keep(
            at,
            &event_meta(""),
            &telemetry_report(install, session, event, None),
        )
        .await
        .unwrap();
}

/// POST a usage report as the desktop game does; the status line.
async fn post_report(addr: SocketAddr, report: &str) -> String {
    request(
        addr,
        "POST",
        "/events",
        &[("Content-Type", "application/json")],
        report,
    )
    .await
    .0
}

/// A server keeping its reports in `scratch`, once it is keeping them.
async fn start_keeping(scratch: &Scratch) -> Server {
    let server = start(Config {
        database_url: Some(scratch.url()),
        stats_token: Some(STATS_TOKEN.to_owned()),
        database_retry: Duration::from_millis(50),
        ..quick()
    })
    .await;
    health_until(server.addr, |health| health["events"] == "kept").await;
    server
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn usage_reports_are_kept_and_added_up_on_the_stats_page() {
    use protocol::telemetry::Event;

    let scratch = Scratch::new("kept").await;
    let server = start_keeping(&scratch).await;
    let addr = server.addr;

    // As a browser sends one (plain text, by itself) and as the desktop
    // game does (JSON). The match start carries the same User-Agent so
    // performance groups see chrome/130/windows.
    let chrome = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                  (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36";
    let launch = usage_report('a', Event::launch_plain());
    let (status, _) = request(
        addr,
        "POST",
        "/events",
        &[
            ("Content-Type", "text/plain;charset=UTF-8"),
            ("User-Agent", chrome),
        ],
        &launch,
    )
    .await;
    assert!(status.contains("204"), "{status}");
    let start = usage_report(
        'a',
        match_start(
            1, "skirmish", "islands", 2, 1, "hard", "capital", "koreans", "sejong",
        ),
    );
    let (status, _) = request(
        addr,
        "POST",
        "/events",
        &[("Content-Type", "application/json"), ("User-Agent", chrome)],
        &start,
    )
    .await;
    assert!(status.contains("204"), "{status}");
    let status = post_report(addr, &usage_report('b', Event::launch_plain())).await;
    assert!(status.contains("204"), "{status}");
    // One that isn't a report is turned away, and not kept.
    let odd = launch.replace(&"a".repeat(32), "someone@example.com");
    assert!(post_report(addr, &odd).await.contains("400"));

    // The SPA login shell is public; player data is not in it.
    let (status, body) = request(addr, "GET", "/stats", &[], "").await;
    assert!(status.contains("200"), "{status}");
    assert!(
        body.contains("Rise of Empires") && body.contains("Stats"),
        "{body}"
    );
    assert!(!body.contains("koreans"), "{body}");
    assert!(!body.contains(&"a".repeat(32)), "{body}");
    assert!(!body.contains("Who is playing"), "{body}");
    let wrong = basic("not-the-password-at-all");
    let (status, _) = request(addr, "GET", "/stats", &[("Authorization", &wrong)], "").await;
    assert!(status.contains("401"), "{status}");

    let right = basic(STATS_TOKEN);
    let (status, page) = request(
        addr,
        "GET",
        "/stats?days=7",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert!(status.contains("200"), "{status}");
    assert!(!page.contains(&"a".repeat(32)), "{page}");

    let (status, _, me) = stats_json(addr, "GET", "/stats/api/auth/me", &[], "").await;
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["authenticated"], false);
    let (status, _, me) = stats_json(
        addr,
        "GET",
        "/stats/api/auth/me",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["authenticated"], true);
    let bearer = bearer_stats();
    let (status, _, me) = stats_json(
        addr,
        "GET",
        "/stats/api/auth/me",
        &[("Authorization", &bearer)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["authenticated"], true);
    let login = serde_json::json!({ "token": STATS_TOKEN }).to_string();
    let (status, head, me) = stats_json(
        addr,
        "POST",
        "/stats/api/auth/login",
        &[("Content-Type", "application/json")],
        &login,
    )
    .await;
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["authenticated"], true);
    let set_cookie = header_line(&head, "set-cookie").expect("a session cookie");
    assert!(
        set_cookie.starts_with("rise_stats_session=")
            && set_cookie.contains("HttpOnly")
            && set_cookie.to_ascii_lowercase().contains("samesite=strict"),
        "{set_cookie}"
    );
    let cookie = set_cookie.split(';').next().unwrap();
    let (status, _, me) =
        stats_json(addr, "GET", "/stats/api/auth/me", &[("Cookie", cookie)], "").await;
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["authenticated"], true);

    let (status, head, overview) = stats_json(addr, "GET", "/stats/api/overview", &[], "").await;
    assert_eq!(status, 401, "{overview}");
    assert!(
        !header_has(&head, "www-authenticate"),
        "JSON 401 must not challenge Basic: {head}"
    );
    let (status, head, _) = stats_json(
        addr,
        "GET",
        "/stats/api/overview",
        &[("Authorization", &wrong)],
        "",
    )
    .await;
    assert_eq!(status, 401);
    assert!(!header_has(&head, "www-authenticate"), "{head}");
    let (status, _, overview) = stats_json(
        addr,
        "GET",
        "/stats/api/overview?days=7",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{overview}");
    assert_eq!(overview["kpis"]["players"]["value"].as_f64(), Some(2.0));

    let (status, _, meta) = stats_json(
        addr,
        "GET",
        "/stats/api/meta",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{meta}");
    assert_eq!(meta["storage"]["total_events"].as_i64(), Some(3));

    let (status, _, gameplay) = stats_json(
        addr,
        "GET",
        "/stats/api/gameplay?days=7",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{gameplay}");
    let empires = gameplay["empires"].as_array().unwrap();
    assert!(
        empires.iter().any(|row| row["key"] == "koreans"),
        "{gameplay}"
    );

    let (status, _, performance) = stats_json(
        addr,
        "GET",
        "/stats/api/performance?days=7",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{performance}");
    let agents = performance["by_agent"].as_array().unwrap();
    assert!(
        agents.iter().any(|row| {
            row["key"]
                .as_str()
                .is_some_and(|key| key.starts_with("chrome/") && key.ends_with("/windows"))
        }),
        "{performance}"
    );

    let (status, csv) = request(
        addr,
        "GET",
        "/stats/events.csv?days=7",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert!(status.contains("200"), "{status}");
    let header = csv.lines().next().unwrap_or_default();
    assert!(header.contains("country,lang,device_hash"), "{csv}");
    assert_eq!(csv.lines().count(), 4, "{csv}");
    assert!(csv.contains("\"match_start\""), "{csv}");
    let (status, _) = request(addr, "GET", "/stats/events.csv", &[], "").await;
    assert!(status.contains("401"), "{status}");

    // A server started again on the same database still has them.
    let _ = server.stop.send(());
    let again = start_keeping(&scratch).await;
    let (status, _, meta) = stats_json(
        again.addr,
        "GET",
        "/stats/api/meta",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{meta}");
    assert_eq!(meta["storage"]["total_events"].as_i64(), Some(3));
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn the_store_keeps_reads_and_forgets_reports() {
    use protocol::telemetry::{Event, Report};
    use rise_server::events::Store;
    use rise_server::metrics::SampleDelta;

    let report = |install: &str, event: Event| Report {
        install: install.repeat(32),
        session: "0123456789abcdef".to_owned(),
        version: "0.6.0".to_owned(),
        platform: "web".to_owned(),
        device_hash: None,
        event,
    };
    let scratch = Scratch::new("store").await;
    let store = Store::new(&scratch.url()).unwrap();
    // Nothing is kept before the table is made.
    assert!(!store.answering());
    assert!(store
        .keep(50, &event_meta(""), &report("a", Event::launch_plain()))
        .await
        .is_err());
    store.prepare().await.unwrap();
    // Making it again changes nothing: a server starting on a database
    // that has reports does just that.
    store.prepare().await.unwrap();
    assert!(store.answering());

    let start = match_start(
        1,
        "skirmish",
        "open",
        2,
        1,
        "easy",
        "capital",
        "british",
        "elizabeth",
    );
    store
        .keep(100, &event_meta(""), &report("a", Event::launch_plain()))
        .await
        .unwrap();
    store
        .keep(
            200,
            &event_meta("chrome/windows"),
            &report("b", start.clone()),
        )
        .await
        .unwrap();
    store
        .keep(
            86_400,
            &event_meta(""),
            &report(
                "a",
                Event::TutorialStep {
                    number: None,
                    step: 2,
                    of: 9,
                    skipped: 0,
                },
            ),
        )
        .await
        .unwrap();
    assert_eq!(store.count().await, Ok(3));

    let kept = store
        .since(150, 2)
        .await
        .unwrap()
        .expect("no more than two");
    assert_eq!(kept.len(), 2);
    // More than may be read at once are not read at all.
    assert!(store.since(150, 1).await.unwrap().is_none());
    assert!(store.since(0, 2).await.unwrap().is_none());
    assert_eq!(kept[0].event, start);
    assert_eq!(kept[0].agent, "chrome/windows");
    assert_eq!(
        (kept[1].at, kept[1].install.as_str()),
        (86_400, &*"a".repeat(32))
    );

    // "a" is heard from in the window, and was first heard from before it.
    let first = store.first_seen(250).await.unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[&"a".repeat(32)], 100);
    let first_at: i64 = sqlx::query_scalar(
        "SELECT EXTRACT(EPOCH FROM first_at)::bigint FROM install_first_seen WHERE install = $1",
    )
    .bind("a".repeat(32))
    .fetch_one(store.pool())
    .await
    .unwrap();
    assert_eq!(first_at, 100);

    store
        .keep_sample(
            300,
            4,
            3,
            2,
            1,
            SampleDelta {
                slow_ticks: 5,
                panics: 1,
                kicked_slow: 0,
                protocol_mismatches: 0,
                rate_limited: 2,
                mail_failures: 0,
            },
        )
        .await
        .unwrap();
    let (connections, slow_ticks): (i32, i32) = sqlx::query_as(
        "SELECT connections, slow_ticks FROM server_samples
         WHERE EXTRACT(EPOCH FROM at)::bigint = 300",
    )
    .fetch_one(store.pool())
    .await
    .unwrap();
    assert_eq!((connections, slow_ticks), (4, 5));

    // A line a report, with the time written out and the event as the
    // database holds it.
    let csv = store.csv(0, 10).await.unwrap();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 4, "{csv}");
    assert!(lines[1].starts_with("1970-01-01T00:01:40Z,\"aaaa"), "{csv}");
    assert!(lines[3].starts_with("1970-01-02T00:00:00Z,"), "{csv}");
    assert!(lines[3].contains(",\"tutorial_step\",\"{"), "{csv}");
    assert!(lines[3].contains("\"\"step\"\": 2"), "{csv}");
    assert_eq!(store.csv(0, 1).await.unwrap().lines().count(), 2);

    assert_eq!(store.forget_before(250).await, Ok(2));
    assert_eq!(store.count().await, Ok(1));
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn stats_cookie_login_logout_and_auth_rate_limiting() {
    let scratch = Scratch::new("cookie").await;
    let server = start_keeping(&scratch).await;
    let addr = server.addr;

    let (status, _, me) = stats_json(addr, "GET", "/stats/api/auth/me", &[], "").await;
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["authenticated"], false);

    let wrong = serde_json::json!({ "token": "not-the-password-at-all" }).to_string();
    let (status, _, body) = stats_json(
        addr,
        "POST",
        "/stats/api/auth/login",
        &[("Content-Type", "application/json")],
        &wrong,
    )
    .await;
    assert_eq!(status, 401, "{body}");

    let login = serde_json::json!({ "token": STATS_TOKEN }).to_string();
    let (status, head, me) = stats_json(
        addr,
        "POST",
        "/stats/api/auth/login",
        &[("Content-Type", "application/json")],
        &login,
    )
    .await;
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["authenticated"], true);
    let set_cookie = header_line(&head, "set-cookie").expect("a session cookie");
    assert!(
        set_cookie.starts_with("rise_stats_session=")
            && set_cookie.contains("HttpOnly")
            && set_cookie.to_ascii_lowercase().contains("samesite=strict"),
        "{set_cookie}"
    );
    let cookie = set_cookie.split(';').next().unwrap();
    let (status, _, overview) = stats_json(
        addr,
        "GET",
        "/stats/api/overview",
        &[("Cookie", cookie)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{overview}");
    let (status, _, meta) =
        stats_json(addr, "GET", "/stats/api/meta", &[("Cookie", cookie)], "").await;
    assert_eq!(status, 200, "{meta}");

    let (status, head, _) = stats_json(addr, "POST", "/stats/api/auth/logout", &[], "").await;
    assert_eq!(status, 204);
    let cleared = header_line(&head, "set-cookie").expect("a cookie being cleared");
    assert!(
        cleared.starts_with("rise_stats_session=")
            && cleared.to_ascii_lowercase().contains("max-age=0"),
        "{cleared}"
    );

    let burst_ip = "203.0.113.99";
    let mut saw_401 = 0;
    let mut saw_429 = 0;
    for _ in 0..12 {
        let (status, _, _) = stats_json(
            addr,
            "POST",
            "/stats/api/auth/login",
            &[
                ("Content-Type", "application/json"),
                ("X-Real-IP", burst_ip),
            ],
            &wrong,
        )
        .await;
        match status {
            401 => {
                assert_eq!(saw_429, 0, "429 must follow the burst, not precede it");
                saw_401 += 1;
            }
            429 => saw_429 += 1,
            other => panic!("failed login: {other}"),
        }
    }
    assert!(saw_401 >= 1 && saw_401 <= 10, "burst of 401s: {saw_401}");
    assert!(
        saw_429 >= 1,
        "429 after the burst: {saw_401} then {saw_429}"
    );

    // That address waits, whatever it brings now. Every other goes on.
    let right = bearer_stats();
    for (from, wanted) in [(burst_ip, 429), ("203.0.113.98", 200)] {
        let headers = [("Content-Type", "application/json"), ("X-Real-IP", from)];
        let (status, _, body) =
            stats_json(addr, "POST", "/stats/api/auth/login", &headers, &login).await;
        assert_eq!(status, wanted, "{body}");
        for brought in [("Authorization", right.as_str()), ("Cookie", cookie)] {
            for path in ["/stats/api/overview", "/stats/api/auth/me"] {
                let headers = [brought, ("X-Real-IP", from)];
                let (status, _, body) = stats_json(addr, "GET", path, &headers, "").await;
                assert_eq!(status, wanted, "{path}: {body}");
            }
        }
    }

    // Asking who one is takes a try as well, with a wrong password or a
    // wrong cookie. Fetching the page takes none.
    let stale = rise_server::stats_api::sign_session("another-password", rise_server::unix_now());
    let stale = format!("rise_stats_session={stale}");
    for (from, brought) in [
        ("203.0.113.97", ("Authorization", "Bearer another-password")),
        ("203.0.113.96", ("Cookie", stale.as_str())),
    ] {
        let headers = [brought, ("X-Real-IP", from)];
        if brought.0 == "Cookie" {
            for _ in 0..12 {
                assert_eq!(stats_json(addr, "GET", "/stats", &headers, "").await.0, 200);
            }
        }
        for _ in 0..10 {
            let (status, _, me) = stats_json(addr, "GET", "/stats/api/auth/me", &headers, "").await;
            assert_eq!((status, &me["authenticated"]), (200, &false.into()), "{me}");
        }
        let (status, _, body) = stats_json(addr, "GET", "/stats/api/auth/me", &headers, "").await;
        assert_eq!(status, 429, "{body}");
    }
    scratch.remove().await;
}

/// The stats pages read every match number a report can hold.
#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn stats_read_the_largest_match_number() {
    let scratch = Scratch::new("number").await;
    let server = start_keeping(&scratch).await;
    let store = rise_server::events::Store::new(&scratch.url()).unwrap();
    store.prepare().await.unwrap();
    let begun = match_start(
        u32::MAX,
        "skirmish",
        "islands",
        1,
        1,
        "hard",
        "capital",
        "koreans",
        "sejong",
    );
    let at = rise_server::unix_now() - 60;
    keep_event(&store, at, &hex32('a'), &session_hex('a'), begun).await;
    let right = basic(STATS_TOKEN);
    for page in ["overview", "gameplay", "performance", "retention"] {
        let path = format!("/stats/api/{page}?days=7");
        let headers = [("Authorization", right.as_str())];
        let (status, _, body) = stats_json(server.addr, "GET", &path, &headers, "").await;
        assert_eq!(status, 200, "{page}: {body}");
    }
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn audience_counts_reporting_installs_and_matching_starts() {
    use protocol::telemetry::Event;
    use rise_server::events::{EventMeta, Store};
    use serde_json::json;

    let scratch = Scratch::new("audience").await;
    let server = start_keeping(&scratch).await;
    let store = Store::new(&scratch.url()).unwrap();
    store.prepare().await.unwrap();
    let day = 86_400;
    let from = rise_server::unix_now() - 4 * day;
    let to = from + 3 * day;
    let start = |n, mode| {
        match_start(
            n, mode, "open", 1, 1, "easy", "capital", "koreans", "sejong",
        )
    };
    let solo = |n| start(n, "skirmish");
    let launch = Event::launch_plain;
    // A changes countries and languages. The first known values tie on
    // timestamp, so insertion order decides. The next play is exactly 24h later.
    // B starts too late. C was already here, starts twice just under 24h apart,
    // then repeats the second report and comes back only to the menu.
    for (offset, install, session, country, lang, event) in [
        (0, 'a', '1', "", "", launch()),
        (10, 'a', '1', "US", "en-us", solo(1)),
        (10, 'a', '1', "CA", "fr-ca", start(2, "multiplayer")),
        (day + 10, 'a', '2', "CA", "en-ca", solo(1)),
        (0, 'b', '1', "US", "en-us", launch()),
        (3 * day + 1, 'b', '1', "US", "en-us", solo(1)),
        (-1, 'c', '1', "GB", "en-gb", launch()),
        (1, 'c', '1', "FR", "fr-fr", solo(1)),
        (day, 'c', '1', "FR", "fr-fr", solo(2)),
        (2 * day, 'c', '1', "FR", "fr-fr", solo(2)),
        (2 * day, 'c', '2', "FR", "fr-fr", launch()),
        (3 * day, 'd', '1', "", "", solo(1)),
        (1, 'e', '1', "US", "en-us", match_progress(1, 30)),
        (2, 'f', '1', "US", "en-us", solo(1)),
        (2, '7', '1', "DE", "de", solo(1)),
        (2, '8', '1', "DE", "de", solo(1)),
        (2, '9', '1', "DE", "de", solo(1)),
    ] {
        let mut report = telemetry_report(&hex32(install), &session_hex(session), event, None);
        if install == 'e' {
            report.platform = "linux".to_owned();
        }
        if install == 'f' {
            report.version = "0.7.0".to_owned();
        }
        if install == '9' {
            report.device_hash = Some("9".repeat(64));
        }
        let meta = EventMeta {
            country: country.to_owned(),
            lang: lang.to_owned(),
            ip_hash: if install == '8' {
                "8".repeat(64)
            } else {
                String::new()
            },
            ..EventMeta::default()
        };
        store.keep(from + offset, &meta, &report).await.unwrap();
    }
    health_until(server.addr, |health| health["accounts"] == "kept").await;
    scratch
        .run(
            "WITH account AS (
                 INSERT INTO accounts(id, created_at, last_seen_at, email)
                 VALUES (gen_random_uuid(), now(), now(), 'dev@example.org') RETURNING id
             ), device AS (
                 INSERT INTO devices(key_hash, account_id, created_at, last_seen_at, platform)
                 SELECT decode(repeat('9',64), 'hex'), id, now(), now(), 'web' FROM account
             )
             INSERT INTO stats_exclusions(kind, value) VALUES
                 ('install', repeat('7',32)), ('ip_hash', repeat('8',64)), ('email', 'dev@example.org')"
                .to_owned(),
        )
        .await;

    let path = format!("/stats/api/performance?from={from}&to={to}");
    assert_eq!(stats_json(server.addr, "GET", &path, &[], "").await.0, 401);
    let right = basic(STATS_TOKEN);
    let get = async |filters: &str| {
        let (status, _, body) = stats_json(
            server.addr,
            "GET",
            &format!("{path}{filters}"),
            &[("Authorization", &right)],
            "",
        )
        .await;
        assert_eq!(status, 200, "{body}");
        body
    };
    let all = get("").await;
    assert_eq!(
        all["audience"],
        json!({
            "players": 6, "sessions": 8, "matches": 7, "starters": 4,
            "new_installs": 5, "activated": 3, "activation_pct": 60.0,
            "return_eligible": 3, "returned": 1, "return_pct": 33.3
        })
    );
    assert_eq!(
        all["countries"],
        json!([
            {
                "country": "US", "players": 4, "sessions": 5, "matches": 4, "starters": 2,
                "new_installs": 4, "activated": 2, "activation_pct": 50.0,
                "return_eligible": 2, "returned": 1, "return_pct": 50.0
            },
            {
                "country": "", "players": 1, "sessions": 1, "matches": 1, "starters": 1,
                "new_installs": 1, "activated": 1, "activation_pct": 100.0,
                "return_eligible": 0, "returned": 0, "return_pct": null
            },
            {
                "country": "FR", "players": 1, "sessions": 2, "matches": 2, "starters": 1,
                "new_installs": 0, "activated": 0, "activation_pct": null,
                "return_eligible": 1, "returned": 0, "return_pct": 0.0
            }
        ])
    );
    assert_eq!(
        all["languages"],
        json!([
            {"lang": "en-us", "players": 4}, {"lang": "", "players": 1}, {"lang": "fr-fr", "players": 1}
        ])
    );

    // Filtering precedes attribution. A's later reports qualify for Canada,
    // but the US slice only has one start and no return.
    let canada = get("&country=ca").await;
    assert_eq!(canada["countries"][0]["country"], "CA");
    assert_eq!(canada["audience"]["returned"], 1);
    assert_eq!(
        canada["languages"],
        json!([{"lang": "(other)", "players": 1}])
    );
    let us = get("&country=US&platform=web&version=0.6.0").await;
    assert_eq!(
        us["audience"],
        json!({
            "players": 2, "sessions": 2, "matches": 1, "starters": 1,
            "new_installs": 2, "activated": 1, "activation_pct": 50.0,
            "return_eligible": 1, "returned": 0, "return_pct": 0.0
        })
    );
    // A single mixed session qualifies. Its skirmish doesn't count as a second start.
    let multiplayer = get("&mode=multiplayer").await;
    assert_eq!(multiplayer["audience"]["players"], 1);
    assert_eq!(multiplayer["audience"]["sessions"], 1);
    assert_eq!(multiplayer["audience"]["matches"], 1);
    let included = get("&exclude_dev=0").await;
    assert_eq!(included["audience"]["players"], 9);
    assert_eq!(included["audience"]["activated"], 6);
    assert_eq!(included["audience"]["return_eligible"], 6);
    let empty = get("&country=JP").await;
    assert_eq!(empty["audience"]["players"], 0);
    assert_eq!(empty["audience"]["activation_pct"], json!(null));
    assert_eq!(empty["audience"]["return_pct"], json!(null));
    assert_eq!(empty["countries"], json!([]));
    assert_eq!(empty["languages"], json!([]));
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn audience_keeps_the_long_tail_in_its_denominators() {
    use rise_server::stats_db::{performance, QueryFilter, ResolvedExclusions};

    let scratch = Scratch::new("audience_tail").await;
    let store = rise_server::events::Store::new(&scratch.url()).unwrap();
    store.prepare().await.unwrap();
    // More than the former 100-country cap. One unknown language, one
    // five-install tag and 104 singletons, each on a different install.
    scratch.run(
        "WITH added AS (
             INSERT INTO events (at, install, session, version, platform, agent, country, lang, kind, data)
             SELECT now() - interval '1 hour', md5(n::text), '1', 'test', 'web', '',
                    chr(65 + n/26) || chr(65 + n%26),
                    CASE WHEN n = 0 THEN '' WHEN n <= 5 THEN 'en' ELSE 'fr-' || n END,
                    'launch', '{}'
             FROM generate_series(0,109) n RETURNING install, at
         ) INSERT INTO install_first_seen SELECT install, at FROM added".to_owned()
    ).await;
    let mut filter = QueryFilter::from_params(&Default::default(), rise_server::unix_now());
    let excluded = ResolvedExclusions::empty();
    let ages = Default::default();
    for (platform, named, other) in [(None, 50, 55), (Some("web".to_owned()), 1, 104)] {
        filter.platform = platform;
        let report = performance(store.pool(), &filter, &excluded, &ages)
            .await
            .unwrap();
        assert_eq!(report.audience.players, 110);
        assert_eq!(report.countries.len(), 110);
        assert_eq!(report.languages.len(), named + 2);
        let count = |lang: &str| {
            report
                .languages
                .iter()
                .find(|r| r.lang == lang)
                .unwrap()
                .players
        };
        assert_eq!(count(""), 1);
        assert_eq!(count("en"), 5);
        assert_eq!(count("(other)"), other);
        assert_eq!(report.languages.iter().map(|r| r.players).sum::<i64>(), 110);
    }
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn gameplay_counts_drop_off_per_player_with_evidence_in_the_period() {
    use protocol::telemetry::{Event, Interactions, MatchExit, PlacementOutcome::*};
    use rise_server::events::Store;
    use rise_server::stats_db::{gameplay, QueryFilter, ResolvedExclusions};

    let scratch = Scratch::new("drop_off").await;
    let server = start_keeping(&scratch).await;
    let store = Store::new(&scratch.url()).unwrap();
    store.prepare().await.unwrap();
    let install = hex32('a');
    let session = session_hex('a');
    let now = rise_server::unix_now();
    let at = now - 10;
    let start =
        |number, mode| match_start(number, mode, "open", 1, 1, "easy", "capital", "british", "");
    let end = |number, exit, interactions| Event::MatchEnd {
        number,
        result: "left".into(),
        played: 20,
        clock: 20,
        age: 1,
        fps: 60,
        console: false,
        resigned: false,
        render_scale_x100: 100,
        match_id: String::new(),
        classic_win: String::new(),
        observed: None,
        exit,
        interactions,
    };
    let panic = |number| Event::ClientError {
        site: None,
        source: "panic".into(),
        message: "Rust panic".into(),
        number,
    };
    let sample = Interactions {
        skipped_tutorial: true,
        lumber_camp: [(Issued, 1), (NeedsResource, 2), (Occupied, 1)].into(),
        mine: [(OutsideBorders, 1)].into(),
        ..Default::default()
    };
    let mut earlier = match_progress(1, 0);
    if let Event::MatchProgress { interactions, .. } = &mut earlier {
        *interactions = Some(Interactions {
            lumber_camp: [(NeedsResource, 1)].into(),
            ..Default::default()
        });
    }
    for n in 1..=5 {
        keep_event(&store, at, &install, &session, start(n, "tutorial")).await;
    }
    let menu = end(1, Some(MatchExit::Menu), Some(sample));
    // Exercise the same writer, validation and ingestion path as a game.
    let json = telemetry_report(&install, &session, menu.clone(), None).to_json();
    assert!(
        post_report(server.addr, &json.replace("occupied", "free_text"))
            .await
            .contains("400")
    );
    assert!(post_report(server.addr, &json).await.contains("204"));
    for event in [
        start(1, "tutorial"),
        menu,
        earlier,
        end(
            2,
            Some(MatchExit::PartComplete),
            Some(Interactions::default()),
        ),
        panic(Some(3)),
        panic(Some(3)),     // Same match, two reports.
        end(4, None, None), // A legacy "left" provides no cause.
        match_progress(5, 0),
        panic(None), // An unlinked error cannot explain this match.
        Event::ClientError {
            site: None,
            source: "ws_error".into(),
            message: "Disconnected".into(),
            number: None,
        },
        panic(Some(99)), // No start.
    ] {
        keep_event(&store, at, &install, &session, event).await;
    }
    // Skirmishes in this same session and a resolved, resumed game.
    for n in [6, 7] {
        let mut event = start(n, "skirmish");
        if let Event::MatchStart {
            quick_battle,
            rules,
            ..
        } = &mut event
        {
            *quick_battle = n == 6;
            *rules = Some(Default::default());
        }
        keep_event(&store, at, &install, &session, event).await;
    }
    let mut draw = end(6, None, Some(Interactions::default()));
    if let Event::MatchEnd { result, .. } = &mut draw {
        *result = "draw".into();
    }
    for event in [
        draw,
        end(6, None, None),
        panic(Some(6)),
        end(7, Some(MatchExit::Load), None),
    ] {
        keep_event(&store, at, &install, &session, event).await;
    }
    keep_event(&store, at, &hex32('b'), &session, start(3, "tutorial")).await;
    // Lookback metadata and future errors must not affect this period.
    keep_event(
        &store,
        now - 32 * 86400,
        &install,
        &session,
        start(8, "tutorial"),
    )
    .await;
    keep_event(&store, at, &install, &session, match_progress(8, 30)).await;
    keep_event(&store, now + 3600, &install, &session, panic(Some(5))).await;

    let (status, _, body) = stats_json(
        server.addr,
        "GET",
        "/stats/api/gameplay?days=7&refresh=1",
        &[("Authorization", &basic(STATS_TOKEN))],
        "",
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let modes = &body["drop_off"]["modes"];
    assert_eq!(modes["quick_battle"]["decided"], 1);
    assert_eq!(modes["quick_battle"]["fatal"], 0);
    assert_eq!(modes["custom"]["intentional"], 1);
    assert_eq!(modes["tutorial"]["starts"], 6);
    assert_eq!(modes["tutorial"]["missing_end"], 2);

    let mut filter = QueryFilter::from_params(&Default::default(), rise_server::unix_now());
    filter.mode = Some("tutorial".into());
    let excluded = ResolvedExclusions {
        installs: vec![hex32('b')],
        ..Default::default()
    };
    let data = gameplay(store.pool(), &filter, &excluded, &Default::default())
        .await
        .unwrap()
        .drop_off;
    assert_eq!(data.modes.len(), 1);
    let t = &data.modes["tutorial"];
    assert_eq!((t.starts, t.sampled, t.skipped), (5, 2, 1));
    assert_eq!(
        (
            t.intentional,
            t.part_complete,
            t.fatal,
            t.unexplained,
            t.missing_end
        ),
        (1, 1, 1, 1, 1)
    );
    let camp = &data.placements["lumber_camp"];
    assert_eq!((camp.attempts, camp.rejected, camp.affected), (4, 3, 1));
    assert_eq!(camp.reasons["needs_resource"], 2);
    assert_eq!(data.placements["mine"].reasons["outside_borders"], 1);
    filter.mode = Some("skirmish".into());
    let data = gameplay(store.pool(), &filter, &excluded, &Default::default())
        .await
        .unwrap()
        .drop_off;
    assert!(data.placements.is_empty() && !data.modes.contains_key("tutorial"));
    drop(store);
    drop(server);
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn campaign_discovery_counts_distinct_reporting_installs_in_the_window() {
    use protocol::telemetry::{CampaignAction::*, Event};
    use rise_server::events::Store;
    use rise_server::stats_db::{gameplay, QueryFilter, ResolvedExclusions};

    let scratch = Scratch::new("discovery").await;
    let server = start_keeping(&scratch).await;
    let store = Store::new(&scratch.url()).unwrap();
    store.prepare().await.unwrap();
    let to = rise_server::unix_now() - 30;
    let from = to - 60;
    let action = |action, campaign_discovery| Event::Campaign {
        action,
        turn: u32::from(action != Setup),
        campaign_discovery,
    };
    let mut launch = Event::launch_plain();
    if let Event::Launch {
        campaign_discovery, ..
    } = &mut launch
    {
        *campaign_discovery = true;
    }
    // Keep the version constant. Neither version nor a later upgrade
    // is evidence that an earlier campaign could report discovery.
    for (who, session, at, event) in [
        ('1', 'a', from, action(Setup, true)),
        ('1', 'a', from, action(Setup, true)),
        ('1', 'a', from, action(Historical, true)),
        ('1', 'a', from, action(FirstOrder, true)),
        ('1', 'b', to, action(Shuffled, true)),
        ('1', 'b', to, action(FirstOrder, true)),
        ('1', 'b', to, action(Resumed, true)),
        ('1', 'b', to, action(FirstOrderAfterResume, true)),
        ('2', 'a', to, action(Setup, true)),
        ('3', 'a', to, action(Resumed, true)),
        ('3', 'a', to, action(Resumed, true)),
        ('3', 'a', to, action(FirstOrderAfterResume, true)),
        ('4', 'a', from - 1, action(Historical, true)),
        ('4', 'a', to, action(FirstOrder, true)),
        ('5', 'a', from, action(Historical, false)),
        ('5', 'a', from, action(Resumed, false)),
        ('5', 'a', from, action(Attack, false)),
        ('5', 'b', to, launch.clone()),
        ('6', 'a', from, Event::launch_plain()),
        ('6', 'a', to, action(Shuffled, false)),
        ('7', 'a', to, launch),
        ('8', 'a', to + 1, action(Setup, true)),
    ] {
        keep_event(&store, at, &hex32(who), &session_hex(session), event).await;
    }
    let url = format!("/stats/api/gameplay?from={from}&to={to}&refresh=1");
    for (query, reporting, supported) in [("", 7, 6), ("&mode=campaign", 6, 4)] {
        let (status, _, body) = stats_json(
            server.addr,
            "GET",
            &format!("{url}{query}"),
            &[("Authorization", &basic(STATS_TOKEN))],
            "",
        )
        .await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(
            body["campaign_discovery"],
            serde_json::json!({
                "reporting": reporting, "supported": supported, "setup": 2, "started": 1,
                "first_order": 2, "resumed": 2, "first_order_after_resume": 2,
            })
        );
        // A legacy resolved attack is still a single battle resolution.
        let actions = body["campaign"].as_array().unwrap();
        assert_eq!(actions.len(), 4);
        assert_eq!(
            actions.iter().find(|r| r["action"] == "attack").unwrap()["events"],
            1
        );
        assert_eq!(body["activity"]["matches"], 0);
    }
    let mut filter = QueryFilter::from_params(&Default::default(), to);
    filter.from = from;
    let excluded = ResolvedExclusions {
        installs: vec![hex32('1')],
        ..Default::default()
    };
    for (mode, platform, expected) in [
        (None, None, (6, 5, 1, 0, 1)),
        (Some("skirmish"), None, (0, 0, 0, 0, 0)),
        (None, Some("linux"), (0, 0, 0, 0, 0)),
    ] {
        filter.mode = mode.map(str::to_owned);
        filter.platform = platform.map(str::to_owned);
        let d = gameplay(store.pool(), &filter, &excluded, &Default::default())
            .await
            .unwrap()
            .campaign_discovery;
        assert_eq!(
            (d.reporting, d.supported, d.setup, d.started, d.first_order),
            expected
        );
    }

    // Exercise HTTP validation and the hand-written report encoder too.
    let json =
        telemetry_report(&hex32('9'), &session_hex('a'), action(Setup, true), None).to_json();
    assert!(post_report(server.addr, &json).await.contains("204"));
    assert!(
        post_report(server.addr, &json.replace("\"setup\"", "\"typed text\""))
            .await
            .contains("400")
    );
    drop(store);
    drop(server);
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn gameplay_merges_observations_and_keeps_board_actions_separate() {
    use protocol::telemetry::{observed, CampaignAction, Event};
    use rise_server::events::Store;

    let scratch = Scratch::new("gameplay").await;
    let server = start_keeping(&scratch).await;
    let store = Store::new(&scratch.url()).unwrap();
    store.prepare().await.unwrap();
    let at = rise_server::unix_now() - 5;
    let id = MatchId::from_random(42).to_string();
    let rules = shared::MatchRules {
        start_age: 2,
        final_age: 7,
        stock: shared::StartingStock::Rich,
        peace: shared::Peace::FiveMinutes,
        fast_economy: true,
    };
    // Two players, several samples, one Classic match. Only the second
    // player saw the finish. The first player left before it ended.
    for (who, bits) in [('1', observed::CARAVAN), ('2', observed::LAUNCH)] {
        let mut start = with_match_id(
            match_start(
                1,
                "multiplayer",
                "open",
                0,
                2,
                "easy",
                "classic",
                "romans",
                "",
            ),
            &id,
        );
        if let Event::MatchStart { rules: r, .. } = &mut start {
            *r = Some(rules);
        }
        let mut sample = match_progress(1, 60);
        if let Event::MatchProgress { observed, .. } = &mut sample {
            *observed = Some(bits);
        }
        for event in [start, sample.clone(), sample] {
            keep_event(&store, at, &hex32(who), &session_hex(who), event).await;
        }
    }
    keep_event(
        &store,
        at,
        &hex32('2'),
        &session_hex('2'),
        Event::MatchEnd {
            number: 1,
            result: "won".into(),
            played: 601,
            clock: 601,
            age: 7,
            fps: 60,
            console: false,
            resigned: false,
            render_scale_x100: 100,
            match_id: id,
            classic_win: "wonders".into(),
            observed: Some(observed::SILO | observed::LAUNCH),
            exit: None,
            interactions: None,
        },
    )
    .await;
    // A legacy start is not a negative observation. A new campaign
    // sample with no bits counts, and tutorials never do.
    for (n, mode) in [(2, "loaded"), (3, "campaign"), (4, "tutorial")] {
        let mut start = match_start(n, mode, "open", 1, 1, "easy", "capital", "british", "");
        let mut sample = match_progress(n, 60);
        if mode != "loaded" {
            if let Event::MatchStart { rules: r, .. } = &mut start {
                *r = Some(rules);
            }
            if let Event::MatchProgress { observed, .. } = &mut sample {
                *observed = Some(if mode == "tutorial" {
                    observed::RUINS
                } else {
                    0
                });
            }
        }
        for event in [start, sample] {
            keep_event(&store, at, &hex32('3'), &session_hex('3'), event).await;
        }
    }
    // The campaign need not have launched a single battle yet.
    for turn in [2, 4] {
        let event = Event::Campaign {
            action: CampaignAction::CardPlayed,
            turn,
            campaign_discovery: false,
        };
        let json = telemetry_report(&hex32('4'), &session_hex('4'), event, None).to_json();
        let status = post_report(server.addr, &json).await;
        assert!(status.contains("204"), "{status}");
    }
    let auth = basic(STATS_TOKEN);
    for query in ["", "&mode=campaign", "&mode=multiplayer", "&platform=linux"] {
        let (status, _, body) = stats_json(
            server.addr,
            "GET",
            &format!("/stats/api/gameplay?days=7&refresh=1{query}"),
            &[("Authorization", &auth)],
            "",
        )
        .await;
        assert_eq!(status, 200, "{body}");
        let a = &body["activity"];
        let actions = &body["campaign"];
        assert_eq!(body["campaign_discovery"]["supported"], 0);
        assert_eq!(body["campaign_discovery"]["first_order"], 0);
        if query.is_empty() || query == "&mode=campaign" {
            assert_eq!(actions[0]["action"], "card_played", "{body}");
            assert_eq!(actions[0]["installs"], 1);
            assert_eq!(actions[0]["events"], 2);
            assert_eq!(actions[0]["median_turn"], 3.0);
        } else {
            assert_eq!(actions, &serde_json::json!([]));
        }
        if query == "&platform=linux" {
            assert_eq!(a["matches"], 0);
        } else if query == "&mode=campaign" {
            assert_eq!(a["matches"], 1);
            assert_eq!(a["sampled"], 1);
            assert_eq!(a["setups"], 0);
            assert_eq!(body["rules"]["custom_setup"], 0);
        } else {
            assert_eq!(a["matches"], if query.is_empty() { 3 } else { 1 });
            assert_eq!(a["sampled"], if query.is_empty() { 2 } else { 1 });
            assert_eq!(
                a["features"],
                serde_json::json!({"caravan":1,"launch":1,"silo":1})
            );
            assert_eq!(a["setups"], 1);
            assert_eq!(a["start_ages"]["2"], 1);
            assert_eq!(a["final_ages"]["7"], 1);
            assert_eq!(a["stock"]["rich"], 1);
            assert_eq!(a["peace"]["five"], 1);
            assert_eq!(a["economy"]["fast"], 1);
            assert_eq!(a["classic_wins"]["wonders"], 1);
        }
    }
    let mut filter = rise_server::stats_db::QueryFilter::from_params(
        &Default::default(),
        rise_server::unix_now(),
    );
    filter.exclude_dev = true;
    let excluded = rise_server::stats_db::ResolvedExclusions {
        installs: vec![hex32('2'), hex32('4')],
        ..Default::default()
    };
    let report =
        rise_server::stats_db::gameplay(store.pool(), &filter, &excluded, &Default::default())
            .await
            .unwrap();
    assert!(report.campaign.is_empty());
    assert_eq!(report.activity.features.len(), 1);
    assert_eq!(report.activity.features["caravan"], 1);
    assert!(report.activity.classic_wins.is_empty());
    drop(store);
    drop(server);
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn stats_sql_accuracy_and_exclusions() {
    use protocol::telemetry::Event;
    use rise_server::events::Store;

    let scratch = Scratch::new("sqlacc").await;
    let server = start_keeping(&scratch).await;
    let addr = server.addr;
    let right = basic(STATS_TOKEN);
    let store = Store::new(&scratch.url()).unwrap();
    store.prepare().await.unwrap();
    let now = rise_server::unix_now();

    let d7_install = hex32('d');
    let d7_session = session_hex('d');
    keep_event(
        &store,
        now - 9 * 86_400,
        &d7_install,
        &d7_session,
        Event::launch_plain(),
    )
    .await;
    keep_event(
        &store,
        now - 86_400,
        &d7_install,
        &d7_session,
        Event::launch_plain(),
    )
    .await;

    let shared_id = MatchId::from_random(0x51a7).to_string();
    let start_a = with_match_id(
        match_start(
            1,
            "multiplayer",
            "islands",
            1,
            2,
            "hard",
            "capital",
            "koreans",
            "sejong",
        ),
        &shared_id,
    );
    let start_b = with_match_id(
        match_start(
            1,
            "multiplayer",
            "islands",
            1,
            2,
            "hard",
            "capital",
            "british",
            "elizabeth",
        ),
        &shared_id,
    );
    keep_event(&store, now - 60, &hex32('1'), &session_hex('1'), start_a).await;
    keep_event(&store, now - 60, &hex32('2'), &session_hex('2'), start_b).await;

    let (status, _, overview) = stats_json(
        addr,
        "GET",
        "/stats/api/overview?days=7",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{overview}");
    assert_eq!(
        overview["kpis"]["matches_started"]["value"].as_f64(),
        Some(1.0),
        "{overview}"
    );

    let fps_install = hex32('f');
    let fps_session = session_hex('f');
    keep_event(
        &store,
        now - 30,
        &fps_install,
        &fps_session,
        match_start(
            1,
            "skirmish",
            "open",
            2,
            1,
            "easy",
            "capital",
            "british",
            "elizabeth",
        ),
    )
    .await;
    for _ in 0..10 {
        keep_event(
            &store,
            now - 20,
            &fps_install,
            &fps_session,
            match_progress(1, 60),
        )
        .await;
    }
    keep_event(
        &store,
        now - 15,
        &fps_install,
        &fps_session,
        match_start(
            2,
            "skirmish",
            "open",
            2,
            1,
            "easy",
            "capital",
            "british",
            "elizabeth",
        ),
    )
    .await;
    keep_event(
        &store,
        now - 10,
        &fps_install,
        &fps_session,
        match_progress(2, 20),
    )
    .await;

    let attr_install = hex32('b');
    let attr_headers = [
        ("Content-Type", "application/json"),
        ("CF-IPCountry", "FR"),
        ("Accept-Language", "fr-FR,fr;q=0.9"),
    ];
    let launch = Event::Launch {
        campaign_discovery: false,
        referrer: "https://example.com/play".to_owned(),
        utm_source: "newsletter".to_owned(),
        utm_campaign: "winter".to_owned(),
        gpu: "Apple M3".to_owned(),
        viewport_w: 1440,
        viewport_h: 900,
        dpr_x100: 200,
        cores: 8,
        render_scale: "high".to_owned(),
    };
    for event in [
        launch,
        Event::Lobby {
            action: "open_screen".to_owned(),
            public_lobbies: 0,
            detail: String::new(),
        },
        Event::ClientError {
            site: None,
            number: None,
            source: "webgl".to_owned(),
            message: "context lost".to_owned(),
        },
        Event::ClientError {
            number: None,
            source: "teardown".into(),
            message: "Rust panic".into(),
            site: Some("winit-web:683:69".into()),
        },
        match_start(
            1, "skirmish", "islands", 2, 1, "easy", "capital", "koreans", "sejong",
        ),
    ] {
        let (status, _) = request(
            addr,
            "POST",
            "/events",
            &attr_headers,
            &usage_report_on(&attr_install, &session_hex('b'), event, None),
        )
        .await;
        assert!(status.contains("204"), "{status}");
    }

    let exclude_install = hex32('e');
    let (status, _) = request(
        addr,
        "POST",
        "/events",
        &[("Content-Type", "application/json")],
        &usage_report_on(
            &exclude_install,
            &session_hex('e'),
            Event::launch_plain(),
            None,
        ),
    )
    .await;
    assert!(status.contains("204"), "{status}");

    let (status, _, performance) = stats_json(
        addr,
        "GET",
        "/stats/api/performance?days=7&refresh=1",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{performance}");
    let web = performance["by_platform"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["key"] == "web")
        .expect("web platform group");
    assert_eq!(web["p50"].as_f64(), Some(40.0), "{performance}");
    assert!(
        performance["countries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["country"] == "FR"),
        "{performance}"
    );
    assert!(
        performance["languages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["lang"] == "fr-fr"),
        "{performance}"
    );
    assert!(
        performance["attribution"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| {
                row["referrer"] == "https://example.com/play"
                    && row["utm_source"] == "newsletter"
                    && row["utm_campaign"] == "winter"
            }),
        "{performance}"
    );
    assert!(
        performance["client_errors_summary"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["source"] == "webgl"),
        "{performance}"
    );
    for section in ["client_errors_summary", "client_errors_recent"] {
        assert!(
            performance[section]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["source"] == "teardown"
                    && row["message"] == "Rust panic · winit-web:683:69"),
            "{performance}"
        );
    }
    assert!(
        performance["by_gpu"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["key"] == "Apple M3"),
        "{performance}"
    );

    // The basics done and on into the next part; the same from an older
    // game, whose tutorial ended there; and a start from the second part,
    // whose first eight steps nobody did.
    for (who, reports) in [
        ('7', vec![(8, 26, 0), (9, 26, 0)]),
        ('8', vec![(3, 8, 0), (8, 8, 0)]),
        ('9', vec![(9, 26, 8), (11, 26, 8)]),
    ] {
        let (install, session) = (hex32(who), session_hex(who));
        let start = match_start(
            1,
            "tutorial",
            "open",
            1,
            1,
            "peaceful",
            "capital",
            "british",
            "elizabeth",
        );
        keep_event(&store, now - 9, &install, &session, start).await;
        for (step, of, skipped) in reports {
            let done = Event::TutorialStep {
                number: (of == 26).then_some(1),
                step,
                of,
                skipped,
            };
            keep_event(&store, now - 8, &install, &session, done).await;
        }
    }

    let (status, _, retention) = stats_json(
        addr,
        "GET",
        "/stats/api/retention?days=7&refresh=1",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{retention}");
    let d7 = &retention["headline"]["d7"];
    assert!(
        d7["eligible"].as_i64().unwrap_or(0) >= 1,
        "D7 eligible must not be 0 of 0: {retention}"
    );
    assert!(
        d7["returned"].as_i64().unwrap_or(0) >= 1,
        "D7 returned must not be 0 of 0: {retention}"
    );
    assert!(
        retention["lobby_funnel"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["action"] == "open_screen"),
        "{retention}"
    );

    let tutorial = &retention["tutorial"];
    assert_eq!(tutorial["started"], 3, "{tutorial}");
    let steps = tutorial["steps"].as_array().unwrap();
    let reached: Vec<i64> = steps
        .iter()
        .map(|row| row["players"].as_i64().unwrap())
        .collect();
    assert_eq!(steps[8]["title"], "Build a library", "{tutorial}");
    assert_eq!(reached[..12], [2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 0]);

    // Nine loads and the graphics error above reach the alert threshold.
    // Page warnings and the teardown panic stay visible only in Performance.
    for source in std::iter::repeat_n("load", 9).chain(["page"]) {
        keep_event(
            &store,
            now - 10,
            &attr_install,
            &session_hex('b'),
            Event::ClientError {
                source: source.into(),
                message: "Test".into(),
                number: None,
                site: None,
            },
        )
        .await;
    }
    let players_of = |body: &serde_json::Value| {
        body["kpis"]["players"]["value"]
            .as_f64()
            .unwrap_or_else(|| panic!("{body}"))
    };
    let (status, _, included) = stats_json(
        addr,
        "GET",
        "/stats/api/overview?days=7&exclude_dev=0&refresh=1",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{included}");
    assert!(
        included["alerts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|alert| alert["detail"] == "10 client errors in selected window"),
        "{}",
        included["alerts"]
    );
    let included_n = players_of(&included);

    let ip_body = serde_json::json!({
        "kind": "ip",
        "value": "203.0.113.42",
        "note": "office",
    })
    .to_string();
    let (status, _, entry) = stats_json(
        addr,
        "POST",
        "/stats/api/exclusions",
        &[
            ("Authorization", right.as_str()),
            ("Content-Type", "application/json"),
        ],
        &ip_body,
    )
    .await;
    assert_eq!(status, 200, "{entry}");
    assert_eq!(entry["kind"], "ip_hash");
    let hashed = entry["value"].as_str().unwrap();
    assert!(is_64_hex(hashed), "{entry}");
    assert_ne!(hashed, "203.0.113.42");
    assert!(!hashed.contains("203.0.113"), "{entry}");

    let install_body = serde_json::json!({
        "kind": "install",
        "value": exclude_install,
    })
    .to_string();
    let (status, _, entry) = stats_json(
        addr,
        "POST",
        "/stats/api/exclusions",
        &[
            ("Authorization", right.as_str()),
            ("Content-Type", "application/json"),
        ],
        &install_body,
    )
    .await;
    assert_eq!(status, 200, "{entry}");
    assert_eq!(entry["kind"], "install");
    let exclusion_id = entry["id"].as_i64().expect("db exclusion id");
    assert!(exclusion_id > 0, "{entry}");

    let (status, _, dropped) = stats_json(
        addr,
        "GET",
        "/stats/api/overview?days=7&exclude_dev=1",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{dropped}");
    assert_eq!(players_of(&dropped), included_n - 1.0, "{dropped}");
    let (status, _, still) = stats_json(
        addr,
        "GET",
        "/stats/api/overview?days=7&exclude_dev=0",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{still}");
    assert_eq!(players_of(&still), included_n, "{still}");

    let (status, _, _) = stats_json(
        addr,
        "DELETE",
        &format!("/stats/api/exclusions/{exclusion_id}"),
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 204);
    let (status, _, restored) = stats_json(
        addr,
        "GET",
        "/stats/api/overview?days=7&exclude_dev=1",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{restored}");
    assert_eq!(players_of(&restored), included_n, "{restored}");
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn stats_matches_page_combines_history_and_reported_attempts() {
    use protocol::telemetry::{CampaignAction, Event, Interactions, MatchExit};
    use rise_server::events::Store;

    let scratch = Scratch::new("attempts").await;
    let server = start_keeping(&scratch).await;
    let addr = server.addr;
    health_until(addr, |health| health["accounts"] == "kept").await;
    let store = Store::new(&scratch.url()).unwrap();
    store.prepare().await.unwrap();
    let id = MatchId::from_random(923);
    let body = single_report(id, true, false);
    let (status, _) = api_json(addr, "POST", "/history/single", Some(&key(42)), &body).await;
    assert_eq!(status, 204);
    let install = hex32('a');
    let session = session_hex('b');
    let at = rise_server::unix_now() - 200;
    let start = |number, mode| {
        match_start(
            number,
            mode,
            "open",
            1,
            1,
            "easy",
            "capital",
            "british",
            "elizabeth",
        )
    };
    let step = |number, step, skipped| Event::TutorialStep {
        number,
        step,
        of: 26,
        skipped,
    };
    let end = |number, result: &str, exit| Event::MatchEnd {
        number,
        result: result.into(),
        exit,
        played: 93,
        clock: 1200,
        age: 2,
        fps: 60,
        console: false,
        resigned: false,
        observed: None,
        interactions: None,
        render_scale_x100: 100,
        match_id: String::new(),
        classic_win: String::new(),
    };
    let mut skip = match_progress(3, 60);
    if let Event::MatchProgress { interactions, .. } = &mut skip {
        *interactions = Some(Interactions {
            skipped_tutorial: true,
            ..Default::default()
        });
    }
    for (delta, event) in [
        (0, start(1, "tutorial")),
        (1, step(Some(1), 8, 0)),
        (2, end(1, "left", Some(MatchExit::PartComplete))),
        (3, start(2, "campaign")),
        (3, start(2, "campaign")),
        (4, end(2, "left", Some(MatchExit::Menu))),
        (5, end(2, "won", None)),
        (6, start(3, "tutorial")),
        (7, step(Some(3), 10, 8)),
        (8, step(Some(3), 9, 8)),
        (9, step(None, 26, 0)), // Ambiguous, even when only one start is in range.
        (10, skip),
        (11, start(u32::MAX, "campaign")),
        (
            12,
            Event::Campaign {
                action: CampaignAction::AutoDefense,
                turn: 3,
                campaign_discovery: true,
            },
        ),
        (13, with_match_id(start(5, "skirmish"), &id.to_string())),
        (14, match_progress(6, 60)), // Orphan
    ] {
        keep_event(&store, at + delta, &install, &session, event).await;
    }
    let get = async |params: &str| {
        let (status, _, body) = stats_json(
            addr,
            "GET",
            &format!("/stats/api/matches?days=7&{params}"),
            &[("Authorization", &basic(STATS_TOKEN))],
            "",
        )
        .await;
        assert_eq!(status, 200, "{body}");
        body
    };
    let all = get("").await;
    assert_eq!(all["total"], 5, "{all}");
    let items = all["items"].as_array().unwrap();
    assert_eq!(items.len(), 5);
    assert!(!all.to_string().contains(&install));
    assert!(!all.to_string().contains(&session));
    let history = items.iter().find(|item| item["kind"] == "single").unwrap();
    assert_eq!(history["id"], id.to_string());
    assert_eq!(history["victory"], "conquest");
    assert!(history.get("report").is_none());
    assert_eq!(history["players"][0]["name"], "Ada");
    let page = get("limit=2&offset=1").await;
    assert_eq!(page["total"], 5);
    assert_eq!(page["items"].as_array().unwrap(), &items[1..3]);
    let empty = get("offset=5").await;
    assert_eq!(empty["total"], 5);
    assert_eq!(empty["items"], serde_json::json!([]));

    let tutorials = get("mode=tutorial").await;
    assert_eq!(tutorials["total"], 2);
    let retry = &tutorials["items"][0];
    assert_eq!(retry["kind"], "tutorial");
    assert_eq!(retry["ending"], "no_end");
    assert_eq!(retry["seconds"], 60);
    assert_eq!(
        retry["report"],
        serde_json::json!({
            "step":10,"of":26,"skipped":8,"skipped_tutorial":true,
            "platform":"web","empire":"british","leader":"elizabeth","result":null,"exit":null
        })
    );
    assert!(retry["id"].as_str().unwrap().starts_with("report-"));
    assert_eq!(retry["players"], serde_json::json!([]));
    assert!(retry["replay_bytes"].is_null());
    assert_eq!(tutorials["items"][1]["ending"], "part_complete");
    assert_eq!(tutorials["items"][1]["report"]["step"], 8);
    let narrow = get(&format!("from={}&to={}&kind=tutorial", at + 6, at + 11)).await;
    assert_eq!(narrow["total"], 1);
    assert_eq!(narrow["items"][0], *retry);

    let battles = get("kind=campaign").await;
    assert_eq!(battles["total"], 2);
    assert!(battles["items"][0]["seconds"].is_null());
    assert_eq!(battles["items"][1]["ending"], "decided");
    assert_eq!(battles["items"][1]["report"]["result"], "won");
    assert!(battles["items"][1]["report"]["exit"].is_null());
    assert_eq!(battles["items"][1]["seconds"], 93);
    for (filter, total) in [
        ("mode=campaign&ending=decided", 1),
        ("mode=skirmish", 1),
        ("kind=single", 1),
        ("kind=tutorial&ending=part_complete", 1),
        ("kind=tutorial&ending=no_end", 1),
        ("mode=campaign&kind=tutorial", 0),
        ("platform=web&map=open&empire=british", 4),
        ("version=0.6.0", 4),
        ("platform=macos", 0),
        ("country=NZ", 0),
        ("q=Ada", 1),
        ("console=0", 3),
        ("console=1", 0),
    ] {
        assert_eq!(get(filter).await["total"], total, "{filter}");
    }

    // A single tutorial in another session can still use older step reports.
    let old = session_hex('c');
    keep_event(&store, at + 20, &install, &old, start(1, "tutorial")).await;
    keep_event(&store, at + 21, &install, &old, step(None, 3, 0)).await;
    let legacy = get("kind=tutorial").await;
    assert_eq!(legacy["items"][0]["report"]["step"], 3);
    assert!(legacy["items"][0]["seconds"].is_null());
    scratch
        .run(format!(
            "INSERT INTO stats_exclusions(kind, value) VALUES ('install','{install}')"
        ))
        .await;
    assert_eq!(get("").await["total"], 1);
    assert_eq!(get("exclude_dev=0").await["total"], 6);
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn stats_admin_matches_accounts_and_replay_download() {
    use protocol::telemetry::Event;
    use shared::PlayerStatus;

    let scratch = Scratch::new("admin").await;
    let mailbox = Mailbox::open().await;
    let server = start_signing_in(&scratch, &mailbox).await;
    health_until(server.addr, |health| health["events"] == "kept").await;
    let addr = server.addr;
    let right = basic(STATS_TOKEN);
    let (ada_key, ben_key) = (key(30), key(31));

    let ask = serde_json::json!({ "email": "ada@example.com" }).to_string();
    let (status, _) = api_json(addr, "POST", "/account/signin/start", Some(&ada_key), &ask).await;
    assert_eq!(status, 204);
    let (_, code) = mailbox.last();
    let body = serde_json::json!({ "email": "ada@example.com", "code": code }).to_string();
    let (status, account) = api_json(
        addr,
        "POST",
        "/account/signin/finish",
        Some(&ada_key),
        &body,
    )
    .await;
    assert_eq!(status, 200, "{account}");
    assert_eq!(account["email"], "ada@example.com");

    let mut ada = Client::connect_as(addr, "Ada", ada_key).await;
    let mut ben = Client::connect_as(addr, "Ben", ben_key).await;
    let lobby = ada.create(false, 0).await;
    ben.join(&lobby).await;
    ada.send(ClientMessage::StartMatch).await;
    let (ada_id, id) = ada.started().await;
    ben.started().await;

    let (status, _, live) = stats_json(
        addr,
        "GET",
        "/stats/api/live",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{live}");
    assert!(
        live["counts"]["live_matches"].as_u64().unwrap_or(0) >= 1,
        "{live}"
    );

    ada.play_to(20).await;
    let citizen = ada.citizens(ada_id)[0];
    let [x, _, z] = ada.position(citizen);
    ada.send(ClientMessage::Command(GameCommand::Move {
        entities: vec![citizen],
        target_x: x + 3.0,
        target_z: z,
        facing: None,
    }))
    .await;
    ada.play_to(80).await;
    ben.send(ClientMessage::Command(GameCommand::Resign)).await;
    ada.play_until(600, "Ben's resignation to settle the match", |ada| {
        ada.world()
            .players
            .iter()
            .any(|player| player.id == ada_id && player.status == PlayerStatus::Won)
    })
    .await;
    written(addr, &ada_key, id).await;

    let tel_install = hex32('a');
    let (status, _) = request(
        addr,
        "POST",
        "/events",
        &[("Content-Type", "application/json")],
        &usage_report_on(
            &tel_install,
            &session_hex('a'),
            Event::launch_plain(),
            Some(ada_key.key_hash_hex()),
        ),
    )
    .await;
    assert!(status.contains("204"), "{status}");

    let (status, _, gameplay) = stats_json(
        addr,
        "GET",
        "/stats/api/gameplay?days=7",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{gameplay}");
    assert!(
        !gameplay["authoritative_pvp"].as_array().unwrap().is_empty(),
        "{gameplay}"
    );
    assert!(
        gameplay["authoritative_pve"].as_array().is_some(),
        "{gameplay}"
    );
    assert!(
        gameplay["authoritative_endings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["kind"] == "multiplayer" && row["ending"] == "decided"),
        "{gameplay}"
    );

    let (status, _, matches) = stats_json(
        addr,
        "GET",
        "/stats/api/matches",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{matches}");
    assert!(
        matches["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["id"] == id.to_string()),
        "{matches}"
    );

    let (status, _, detail) = stats_json(
        addr,
        "GET",
        &format!("/stats/api/matches/{id}"),
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{detail}");
    let series = detail["timeline"]["series"]
        .as_array()
        .expect("timeline.series");
    assert!(
        series.iter().any(|row| {
            row["population"]
                .as_array()
                .is_some_and(|vals| !vals.is_empty())
        }),
        "{detail}"
    );
    assert!(
        detail["players"]
            .as_array()
            .unwrap()
            .iter()
            .any(|player| player["email"] == "ada@example.com"),
        "{detail}"
    );

    let (player_status, _, player_bytes) = api(
        addr,
        "GET",
        &format!("/history/{id}/replay"),
        Some(&ada_key),
        &[],
        b"",
    )
    .await;
    assert_eq!(player_status, 200);
    assert!(!player_bytes.is_empty());
    let (admin_status, admin_head, admin_bytes) = exchange(
        addr,
        "GET",
        &format!("/stats/api/matches/{id}/replay"),
        &[("Authorization", &right)],
        b"",
    )
    .await;
    assert_eq!(admin_status, 200, "{admin_head}");
    assert_eq!(admin_bytes, player_bytes);
    let content_type = header_line(&admin_head, "content-type").unwrap_or_default();
    assert!(content_type.contains("octet-stream"), "{admin_head}");
    let disposition = header_line(&admin_head, "content-disposition").unwrap_or_default();
    assert!(disposition.contains(".rrpl"), "{admin_head}");

    let (status, _, accounts) = stats_json(
        addr,
        "GET",
        "/stats/api/accounts",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{accounts}");
    let ada_row = accounts["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["email"] == "ada@example.com")
        .cloned()
        .expect("signed-in Ada");
    assert!(
        ada_row["linked_events"].as_i64().unwrap_or(0) >= 1,
        "{ada_row}"
    );
    assert!(
        ada_row["device_count"].as_i64().unwrap_or(0) >= 1,
        "{ada_row}"
    );
    let account_id = ada_row["id"].as_str().expect("account id").to_owned();

    let (status, _, account) = stats_json(
        addr,
        "GET",
        &format!("/stats/api/accounts/{account_id}"),
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{account}");
    assert!(
        !account["devices"].as_array().unwrap().is_empty(),
        "{account}"
    );
    assert!(
        account["recent_matches"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["id"] == id.to_string()),
        "{account}"
    );
    let telemetry = &account["telemetry"];
    assert!(
        telemetry["total_events"].as_i64().unwrap_or(0) >= 1,
        "{account}"
    );
    assert!(
        telemetry["installs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row == &tel_install),
        "{account}"
    );
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn reports_are_kept_again_once_the_database_is_back() {
    use protocol::telemetry::Event;

    let scratch = Scratch::new("back").await;
    let server = start_keeping(&scratch).await;
    let report = usage_report('a', Event::launch_plain());
    assert!(post_report(server.addr, &report).await.contains("204"));

    // The table goes, as if the database had been set up afresh under the
    // server. The next report finds out and is lost.
    scratch.run("DROP TABLE events".to_owned()).await;
    let status = post_report(server.addr, &report).await;
    assert!(status.contains("503"), "{status}");

    // The server makes the table again by itself, and keeps what follows.
    health_until(server.addr, |health| health["events"] == "kept").await;
    assert!(post_report(server.addr, &report).await.contains("204"));
    let right = basic(STATS_TOKEN);
    let (status, _, meta) = stats_json(
        server.addr,
        "GET",
        "/stats/api/meta",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{meta}");
    assert_eq!(meta["storage"]["total_events"].as_i64(), Some(1));
    scratch.remove().await;
}

fn presence(install: char, session: char, platform: &str, seq: u32, open: bool) -> String {
    protocol::telemetry::Presence {
        install: hex32(install),
        session: session_hex(session),
        platform: platform.into(),
        mode: None,
        seq,
        open,
    }
    .to_json()
}

#[tokio::test]
async fn presence_checks_origin_size_and_shape_and_has_a_separate_quota() {
    use protocol::telemetry::{Event, MAX_REPORT_BYTES, PRESENCE_PATH};

    let server = start(Config {
        allowed_origins: vec!["https://game.example".to_owned()],
        ..quick()
    })
    .await;
    let addr = server.addr;
    let post = |headers: Vec<(&'static str, &'static str)>, body: String| async move {
        exchange(addr, "POST", PRESENCE_PATH, &headers, body.as_bytes())
            .await
            .0
    };
    let good = presence('a', '1', "web", 1, true);
    let elsewhere = vec![("Origin", "https://evil.example")];
    assert_eq!(post(elsewhere, good.clone()).await, 403);
    let home = vec![
        ("Origin", "https://game.example"),
        ("Content-Type", "text/plain"),
    ];
    assert_eq!(post(home, good.clone()).await, 204);
    assert_eq!(post(vec![], "not json".into()).await, 400);
    assert_eq!(post(vec![], presence('a', '1', "web", 0, true)).await, 400);
    assert_eq!(post(vec![], "x".repeat(MAX_REPORT_BYTES + 1)).await, 413);

    let mut limited = false;
    for _ in 0..60 {
        if post(vec![], good.clone()).await == 429 {
            limited = true;
            break;
        }
    }
    assert!(limited);
    let report = usage_report('a', Event::launch_plain());
    assert!(post_report(addr, &report).await.contains("204"));
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn live_presence_is_private_counts_each_install_once_and_writes_no_events() {
    use protocol::telemetry::PRESENCE_PATH;

    let scratch = Scratch::new("presence").await;
    let server = start_keeping(&scratch).await;
    let addr = server.addr;
    let right = basic(STATS_TOKEN);
    let path = "/stats/api/live";
    assert_eq!(exchange(addr, "GET", path, &[], &[]).await.0, 401);
    for (install, session, platform, seq, open, web, native) in [
        ('a', '1', "web", 1, true, 1, 0),
        ('a', '2', "web", 1, true, 1, 0),
        ('b', '3', "native", 1, true, 1, 1),
        ('a', '1', "web", 2, false, 1, 1),
        ('a', '2', "web", 2, false, 0, 1),
        ('a', '2', "web", 1, true, 0, 1),
        ('b', '3', "native", 2, false, 0, 0),
    ] {
        let body = presence(install, session, platform, seq, open);
        assert_eq!(
            exchange(addr, "POST", PRESENCE_PATH, &[], body.as_bytes())
                .await
                .0,
            204
        );
        let (status, _, live) =
            stats_json(addr, "GET", path, &[("Authorization", &right)], "").await;
        assert_eq!(status, 200, "{live}");
        assert_eq!(
            live["presence"],
            serde_json::json!({
                "total": web + native, "web": web, "native": native, "expires_after_secs": 150,
                "modes": {"menu":0, "tutorial":0, "single_player":0, "multiplayer":0,
                          "campaign":0, "replay":0, "unknown":web + native}
            })
        );
        assert_eq!(live["counts"]["connections"], 0);
    }
    assert_eq!(scratch.number("SELECT COUNT(*) FROM events").await, 0);
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn presence_peaks_keep_simultaneous_counts_and_utc_days_with_gaps() {
    use rise_server::{events::Store, stats::DAY, stats_db::presence_history};
    let scratch = Scratch::new("peaks").await;
    let store = Store::new(&scratch.url()).unwrap();
    store.prepare().await.unwrap();
    let today = 100 * DAY;
    let now = today + 61;
    let since = today - DAY + 300;
    for (at, web, native) in [
        (today - 30 * DAY, 90, 1), // Outside both ranges.
        (today - 29 * DAY, 0, 0),  // Zero is a real observation.
        (since - 1, 4, 4),         // Daily only.
        (since, 3, 2),
        (since + 10, 1, 7),
        (since + 20, 7, 1), // Later tie in the same bucket.
        (today - 3, 3, 2),
        (today, 0, 7),
        (today + 20, 4, 5),
        (today + 51, 5, 0), // Restart in the same bucket.
    ] {
        store.keep_presence_peak(at, web, native).await.unwrap();
    }
    let (history, daily) = presence_history(store.pool(), now).await.unwrap();
    let points = |items: &[rise_server::stats_db::PresencePeak]| {
        items
            .iter()
            .map(|p| (p.at, p.total, p.web, p.native))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        points(&history),
        [
            (since + 10, 8, 1, 7),
            (today - 3, 5, 3, 2),
            (today + 20, 9, 4, 5)
        ]
    );
    assert_eq!(
        points(&daily),
        [
            (today - 29 * DAY, 0, 0, 0),
            (since - 1, 8, 4, 4),
            (today + 20, 9, 4, 5)
        ]
    );
    store.forget_before(today + 1).await.unwrap();
    let (history, daily) = presence_history(store.pool(), now).await.unwrap();
    assert_eq!(points(&history), [(today + 20, 9, 4, 5)]);
    assert_eq!(points(&daily), points(&history));
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn background_sampler_keeps_only_platform_totals_without_an_open_dashboard() {
    use protocol::telemetry::PRESENCE_PATH;
    let scratch = Scratch::new("presence_live").await;
    let server = start_keeping(&scratch).await;
    for (install, session, platform, mode) in [
        ('a', '1', "web", "tutorial"),
        ('a', '2', "web", "menu"),
        ('b', '3', "native", "single_player"),
    ] {
        let mut body: serde_json::Value =
            serde_json::from_str(&presence(install, session, platform, 1, true)).unwrap();
        body["mode"] = mode.into();
        assert_eq!(
            exchange(
                server.addr,
                "POST",
                PRESENCE_PATH,
                &[],
                body.to_string().as_bytes()
            )
            .await
            .0,
            204
        );
    }
    timeout(PATIENCE, async {
        while scratch
            .number("SELECT count(*) FROM presence_peaks WHERE web=1 AND native=1")
            .await
            == 0
        {
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    })
    .await
    .expect("dashboard-independent sampler writes a peak");
    let (status, _, live) = stats_json(
        server.addr,
        "GET",
        "/stats/api/live",
        &[("Authorization", &basic(STATS_TOKEN))],
        "",
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(live["presence"]["total"], 2);
    assert_eq!(live["presence"]["modes"]["tutorial"], 1);
    assert_eq!(live["presence"]["modes"]["single_player"], 1);
    for name in ["presence_history", "daily_peaks"] {
        let peak = live[name].as_array().unwrap().last().unwrap();
        assert_eq!(peak["total"], 2);
        assert_eq!(peak["web"], 1);
        assert_eq!(peak["native"], 1);
        assert_eq!(peak.as_object().unwrap().len(), 4);
    }
    assert!(!live.to_string().contains(&hex32('a')));
    assert_eq!(scratch.number("SELECT COUNT(*) FROM events").await, 0);
    scratch.remove().await;
}

#[tokio::test]
async fn what_is_not_a_usage_report_is_turned_away() {
    use protocol::telemetry::{Event, MAX_REPORT_BYTES};

    let server = start(Config {
        allowed_origins: vec!["https://game.example".to_owned()],
        ..quick()
    })
    .await;
    let post = |headers: Vec<(&'static str, &'static str)>, body: String| async move {
        request(server.addr, "POST", "/events", &headers, &body)
            .await
            .0
    };
    let good = usage_report('a', Event::launch_plain());

    assert!(post(vec![], "not json".to_owned()).await.contains("400"));
    // The right shape with an id that isn't one.
    let odd = good.replace(&"a".repeat(32), "someone@example.com");
    assert!(post(vec![], odd).await.contains("400"));
    // A kind this server doesn't know.
    let newer = good.replace("launch", "something_new");
    assert!(post(vec![], newer).await.contains("400"));
    // Far too long to be one.
    let long = format!("{{\"padding\":\"{}\"}}", "x".repeat(MAX_REPORT_BYTES));
    assert!(post(vec![], long).await.contains("413"));
    // From a website that isn't the game's.
    let elsewhere = vec![("Origin", "https://evil.example")];
    assert!(post(elsewhere, good.clone()).await.contains("403"));
    // And from the game's, which is taken.
    let home = vec![("Origin", "https://game.example")];
    assert!(post(home, good.clone()).await.contains("204"));
    // Only a POST is one.
    let (status, _) = request(server.addr, "GET", "/events", &[], "").await;
    assert!(status.contains("405"), "{status}");
}

#[tokio::test]
async fn one_sender_cannot_flood_the_reports() {
    use protocol::telemetry::Event;

    let server = start(quick()).await;
    let report = usage_report('a', Event::launch_plain());
    let mut taken = 0;
    let mut refused = 0;
    for _ in 0..60 {
        let (status, _) = request(
            server.addr,
            "POST",
            "/events",
            &[("X-Real-IP", "203.0.113.7")],
            &report,
        )
        .await;
        if status.contains("204") {
            taken += 1;
        } else if status.contains("429") {
            refused += 1;
        }
    }
    assert!((40..=45).contains(&taken), "{taken} taken");
    assert_eq!(taken + refused, 60);
    // Someone else is not held back with them.
    let (status, _) = request(
        server.addr,
        "POST",
        "/events",
        &[("X-Real-IP", "203.0.113.8")],
        &report,
    )
    .await;
    assert!(status.contains("204"), "{status}");
}

#[tokio::test]
async fn without_a_database_reports_are_dropped_and_there_is_no_stats_page() {
    use protocol::telemetry::Event;

    let server = start(Config {
        stats_token: Some(STATS_TOKEN.to_owned()),
        ..quick()
    })
    .await;
    let (_, health) = get(server.addr, "/healthz", None).await;
    assert_eq!(health["events"], "off");
    // The game is not told: it has done its part.
    let report = usage_report('a', Event::launch_plain());
    let status = post_report(server.addr, &report).await;
    assert!(status.contains("204"), "{status}");
    let right = basic(STATS_TOKEN);
    let (status, _) = request(
        server.addr,
        "GET",
        "/stats",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert!(status.contains("404"), "{status}");

    // Nor is there a page without a password set, whatever is sent.
    let open = start(Config {
        database_url: Some(NO_DATABASE.to_owned()),
        ..quick()
    })
    .await;
    let (status, _) = request(open.addr, "GET", "/stats", &[("Authorization", &right)], "").await;
    assert!(status.contains("404"), "{status}");
}

#[tokio::test]
async fn a_database_that_is_away_never_stops_the_server() {
    use protocol::telemetry::Event;

    let report = usage_report('a', Event::launch_plain());
    let right = basic(STATS_TOKEN);
    // One that doesn't answer, and an address that isn't one at all.
    for database in [NO_DATABASE, "not a database's address"] {
        let server = start(Config {
            database_url: Some(database.to_owned()),
            stats_token: Some(STATS_TOKEN.to_owned()),
            ..quick()
        })
        .await;
        // The server is up and says the reports are not kept.
        let (status, health) = get(server.addr, "/healthz", None).await;
        assert!(status.contains("200"), "{status}");
        assert_eq!(health["events"], "unavailable", "{database}");
        // People play all the same.
        let mut ada = Client::connect(server.addr, "Ada").await;
        ada.create(false, 1).await;
        // A report is lost, at once.
        let status = post_report(server.addr, &report).await;
        assert!(status.contains("503"), "{status}");
        // The SPA still loads; the JSON API says the database is away.
        let (status, body) = request(server.addr, "GET", "/stats", &[], "").await;
        assert!(status.contains("200"), "{status}");
        assert!(
            body.contains("Rise of Empires") && body.contains("Stats"),
            "{body}"
        );
        let (status, page) = request(
            server.addr,
            "GET",
            "/stats",
            &[("Authorization", &right)],
            "",
        )
        .await;
        assert!(status.contains("200"), "{status}");
        assert!(
            page.contains("Rise of Empires") && page.contains("Stats"),
            "{page}"
        );
        let (status, _, overview) = stats_json(
            server.addr,
            "GET",
            "/stats/api/overview",
            &[("Authorization", &right)],
            "",
        )
        .await;
        assert_eq!(status, 503, "{database}: {overview}");
        assert!(
            overview["error"]
                .as_str()
                .is_some_and(|error| error.to_ascii_lowercase().contains("not answering")),
            "{database}: {overview}"
        );
    }
}

// Accounts and match histories.

fn key(byte: u8) -> DeviceKey {
    DeviceKey([byte; 32])
}

/// A request to the accounts API as the game makes one: the status, the
/// head of the answer and its body.
async fn api(
    addr: SocketAddr,
    method: &str,
    path: &str,
    key: Option<&DeviceKey>,
    headers: &[(&str, &str)],
    body: &[u8],
) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    if let Some(key) = key {
        request.push_str(&format!("Authorization: {}\r\n", key.bearer()));
    }
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    stream.write_all(request.as_bytes()).await.unwrap();
    stream.write_all(body).await.unwrap();
    let mut response = Vec::new();
    timeout(PATIENCE, stream.read_to_end(&mut response))
        .await
        .unwrap()
        .unwrap();
    let split = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("an answer");
    let head = String::from_utf8_lossy(&response[..split]).to_lowercase();
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    let body = &response[split + 4..];
    // What is sent as it is read comes in pieces.
    let body = if header_has(&head, "transfer-encoding") {
        decode_chunked(body)
    } else {
        body.to_vec()
    };
    (status, head, body)
}

/// The same, with JSON both ways.
async fn api_json(
    addr: SocketAddr,
    method: &str,
    path: &str,
    key: Option<&DeviceKey>,
    body: &str,
) -> (u16, serde_json::Value) {
    let (status, _, body) = api(
        addr,
        method,
        path,
        key,
        &[("Content-Type", "application/json")],
        body.as_bytes(),
    )
    .await;
    let json = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    (status, json)
}

/// A server keeping histories in `scratch`, every match however short.
async fn start_recording(scratch: &Scratch) -> Server {
    let server = start(Config {
        database_url: Some(scratch.url()),
        database_retry: Duration::from_millis(50),
        record_after_seconds: 0,
        ..quick()
    })
    .await;
    health_until(server.addr, |health| health["accounts"] == "kept").await;
    server
}

/// The entry for `id` in `key`'s history, once `done` accepts it.
async fn entry_until(
    addr: SocketAddr,
    key: &DeviceKey,
    id: MatchId,
    done: impl Fn(&serde_json::Value) -> bool,
) -> serde_json::Value {
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        let (status, page) = api_json(addr, "GET", "/history", Some(key), "").await;
        let entry = page["entries"].as_array().and_then(|entries| {
            entries
                .iter()
                .find(|entry| entry["id"] == id.to_string())
                .cloned()
        });
        if let Some(entry) = entry.filter(|entry| status == 200 && done(entry)) {
            return entry;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the match never got there in the history: {status} {page}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The entry for `id` once its match has been written to the end.
async fn written(addr: SocketAddr, key: &DeviceKey, id: MatchId) -> serde_json::Value {
    entry_until(addr, key, id, |entry| entry["ending"] != "running").await
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn a_match_is_recorded_to_its_players_histories_and_replays_hash_for_hash() {
    use protocol::replay::Replay;
    use shared::PlayerStatus;

    let scratch = Scratch::new("recorded").await;
    let server = start_recording(&scratch).await;
    let (ada_key, ben_key) = (key(1), key(2));
    let mut ada = Client::connect_as(server.addr, "Ada", ada_key).await;
    let mut ben = Client::connect_as(server.addr, "Ben", ben_key).await;
    let lobby = ada.create(false, 0).await;
    ben.join(&lobby).await;
    ada.send(ClientMessage::StartMatch).await;
    let (ada_id, id) = ada.started().await;
    let (_, ben_sees) = ben.started().await;
    assert_eq!(id, ben_sees, "one match, one id");

    // Something for the replay to play: Ada walks a citizen.
    ada.play_to(20).await;
    let citizen = ada.citizens(ada_id)[0];
    let [x, _, z] = ada.position(citizen);
    ada.send(ClientMessage::Command(GameCommand::Move {
        entities: vec![citizen],
        target_x: x + 3.0,
        target_z: z,
        facing: None,
    }))
    .await;
    ada.play_to(80).await;
    ben.send(ClientMessage::Command(GameCommand::Resign)).await;
    ada.play_until(600, "Ben's resignation to settle the match", |ada| {
        ada.world()
            .players
            .iter()
            .any(|player| player.id == ada_id && player.status == PlayerStatus::Won)
    })
    .await;

    let entry = written(server.addr, &ada_key, id).await;
    assert_eq!(entry["kind"], "multiplayer");
    assert_eq!(entry["outcome"], "won");
    assert_eq!(entry["ending"], "decided");
    assert_eq!(entry["rivals"][0]["name"], "Ben");
    assert_eq!(entry["rivals"][0]["outcome"], "defeated");
    let bens = written(server.addr, &ben_key, id).await;
    assert_eq!(bens["outcome"], "defeated");
    assert_eq!(bens["resigned"], true);

    let (status, page) = api_json(server.addr, "GET", "/history", Some(&ada_key), "").await;
    assert_eq!(status, 200);
    assert_eq!(page["summary"]["multiplayer"]["matches"], 1);
    assert_eq!(page["summary"]["multiplayer"]["wins"], 1);
    assert_eq!(page["summary"]["single"]["matches"], 0);

    let path = format!("/history/{id}");
    let (status, detail) = api_json(server.addr, "GET", &path, Some(&ada_key), "").await;
    assert_eq!(status, 200, "{detail}");
    let players = detail["players"].as_array().unwrap();
    assert_eq!(players.len(), 2);
    assert_eq!(players[0]["name"], "Ada");
    assert_eq!(players[0]["you"], true);
    assert_eq!(players[1]["you"], false);
    assert!(players[0]["figures"]["population"].as_u64().unwrap() > 0);
    assert!(detail["replay_bytes"].as_u64().unwrap() > 0);

    // Nobody else reads it, and nobody without a key.
    let (status, _) = api_json(server.addr, "GET", &path, Some(&key(3)), "").await;
    assert_eq!(status, 404);
    let (status, page) = api_json(server.addr, "GET", "/history", Some(&key(3)), "").await;
    assert_eq!(
        (status, page["entries"].as_array().map(Vec::len)),
        (200, Some(0))
    );
    let (status, refusal) = api_json(server.addr, "GET", "/history", None, "").await;
    assert_eq!((status, refusal["code"].as_str()), (401, Some("no_key")));
    let replay_path = format!("/history/{id}/replay");
    let (status, _, _) = api(server.addr, "GET", &replay_path, Some(&key(3)), &[], b"").await;
    assert_eq!(status, 404);

    // The replay plays the same match again, hash for hash, to its end.
    let (status, _, bytes) = api(server.addr, "GET", &replay_path, Some(&ada_key), &[], b"").await;
    assert_eq!(status, 200);
    let replay = Replay::from_bytes(&bytes).expect("a replay this build reads");
    assert!(replay.is_sound());
    assert!(replay
        .orders
        .iter()
        .any(|order| matches!(order.command, GameCommand::Resign)));
    let (mut runtime, _) =
        sim::SimRuntime::start_match(replay.tick_rate, replay.seed, &replay.setup);
    runtime.capture_snapshot();
    assert_eq!(
        runtime.get_snapshot().unwrap().compute_hash(),
        replay.hashes[0].hash,
        "the same world to begin with"
    );
    let mut checked = 1;
    while runtime.current_tick() < replay.end_tick {
        let next = runtime.current_tick() + 1;
        let orders = replay.orders_at(next).iter().map(|order| order.stamped());
        runtime.enqueue_commands(orders.collect());
        runtime.step();
        if let Some(hash) = replay.hash_at(next) {
            assert_eq!(
                runtime.get_snapshot().unwrap().compute_hash(),
                hash,
                "tick {next}"
            );
            checked += 1;
        }
    }
    assert!(checked >= 2, "the world it ended on is checked too");
    let end = runtime.get_snapshot().unwrap();
    let ada_at_end = end.players.iter().find(|player| player.id == ada_id);
    assert_eq!(
        ada_at_end.map(|player| player.status),
        Some(PlayerStatus::Won)
    );
    scratch.remove().await;
}

/// One person against the computer may use the developer console, as in
/// single-player. The match is then kept as a single-player one reported
/// so is: listed, marked, and not counted.
#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn a_match_the_console_changed_is_listed_and_not_counted() {
    let scratch = Scratch::new("console").await;
    let server = start_recording(&scratch).await;
    let cat_key = key(31);
    // Two matches alone against the computer, the console used in the
    // first only.
    for console in [true, false] {
        let mut cat = Client::connect_as(server.addr, "Cat", cat_key.clone()).await;
        cat.create(false, 1).await;
        cat.send(ClientMessage::StartMatch).await;
        let (cat_is, id) = cat.started().await;
        cat.play_to(10).await;
        if console {
            cat.send(ClientMessage::Command(GameCommand::GrantResources {
                resources: ResourceBundle::splat(1_000_000),
            }))
            .await;
            cat.play_until(300, "the grant", |cat| {
                let players = &cat.world().players;
                players
                    .iter()
                    .any(|player| player.id == cat_is && player.resources.gold >= 1_000_000)
            })
            .await;
            // It is written while the match is still going: a server
            // stopped now would leave the match marked.
            let mut marked = 0;
            for _ in 0..100 {
                marked = scratch
                    .number(
                        "SELECT COUNT(*) FROM matches WHERE ending = 'running' AND console_used",
                    )
                    .await;
                if marked == 1 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            assert_eq!(marked, 1, "the running match is marked");
        }
        let tick = cat.world().tick + 20;
        cat.play_to(tick).await;
        cat.send(ClientMessage::LeaveLobby).await;
        cat.until(|message| matches!(message, ServerMessage::LeftLobby).then_some(()))
            .await;
        let entry = written(server.addr, &cat_key, id).await;
        assert_eq!(entry["console"], console, "{entry}");
    }
    let (_, page) = api_json(server.addr, "GET", "/history", Some(&cat_key), "").await;
    assert_eq!(page["entries"].as_array().map(Vec::len), Some(2));
    assert_eq!(page["summary"]["multiplayer"]["matches"], 1, "{page}");
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn a_match_the_server_stops_under_its_players_stays_in_their_history() {
    let scratch = Scratch::new("stopped").await;
    let server = start_recording(&scratch).await;
    let ada_key = key(4);
    let mut ada = Client::connect_as(server.addr, "Ada", ada_key).await;
    ada.create(false, 1).await;
    ada.send(ClientMessage::StartMatch).await;
    let (_, id) = ada.started().await;
    ada.play_to(60).await;
    // Written as it starts, so a server killed outright still leaves it.
    let running = entry_until(server.addr, &ada_key, id, |entry| {
        entry["ending"] == "running"
    })
    .await;
    assert_eq!(running["outcome"], "unfinished");

    let _ = server.stop.send(());
    ada.until(|message| {
        matches!(
            message,
            ServerMessage::MatchEnded {
                reason: MatchEndReason::ServerShutdown
            }
        )
        .then_some(())
    })
    .await;

    // A match a server killed outright left running, unheard of since.
    let orphan = MatchId::from_random(12345);
    scratch
        .run(format!(
            "INSERT INTO matches (id, kind, started_at, game_version, protocol_version, map,
                                  victory, difficulty, requirements, goals, humans, computers,
                                  seconds, ending, touched_at)
             VALUES ('{orphan}', 'multiplayer', now() - interval '1 hour', '0.7.0',
                     {PROTOCOL_VERSION}, 'open', 'capital', 'easy', TRUE, TRUE, 1, 1, 600,
                     'running', now() - interval '10 minutes')"
        ))
        .await;
    scratch
        .run(format!(
            "INSERT INTO match_players (match_id, player, account_id, human, name, empire,
                                        leader, colour)
             SELECT '{orphan}', 1, account_id, TRUE, 'Ada', 'british', 'elizabeth', 0
             FROM devices"
        ))
        .await;

    let again = start_recording(&scratch).await;
    let entry = written(again.addr, &ada_key, id).await;
    assert_eq!(entry["ending"], "server_shutdown");
    assert_eq!(entry["outcome"], "unfinished");
    let closed = written(again.addr, &ada_key, orphan).await;
    assert_eq!(closed["ending"], "server_shutdown");
    assert_eq!(closed["seconds"], 600);
    scratch.remove().await;
}

/// A single-player report as the game sends one.
fn single_report(id: MatchId, decided: bool, console: bool) -> String {
    let figures = |age: u8, population: u32| {
        serde_json::json!({
            "age": age, "population": population, "army": 3, "land": 120, "income": 250,
            "wonders": 0, "goals": 1, "loot": 40
        })
    };
    let (won, lost) = if decided {
        ("won", "defeated")
    } else {
        ("unfinished", "unfinished")
    };
    serde_json::json!({
        "id": id,
        "game_version": "0.7.0",
        "seconds": 900,
        "map": "islands",
        "victory": "conquest",
        "difficulty": "hard",
        "requirements": true,
        "goals": true,
        "decided": decided,
        "console": console,
        "players": [
            {"player": 1, "name": "Ada", "human": true, "you": true, "empire": "british",
             "leader": "elizabeth", "colour": 0, "outcome": won, "figures": figures(3, 40)},
            {"player": 2, "name": "", "human": false, "empire": "franks",
             "leader": "charlemagne", "colour": 1, "outcome": lost, "defeated_at": 880,
             "figures": figures(2, 0)}
        ],
        "timeline": null
    })
    .to_string()
}

/// What a player's copy asks for at the same moment takes the same rows in
/// the same order: the account's before the copy's and the matches'. So the
/// second waits for the first, and neither is given up.
#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn two_requests_of_one_player_wait_in_turn() {
    let scratch = Scratch::new("turns").await;
    let server = start_recording(&scratch).await;
    let addr = server.addr;
    let ada = key(31);
    let report = |id| single_report(MatchId::from_random(id), true, false);
    let (status, _) = api_json(addr, "POST", "/history/single", Some(&ada), &report(3100)).await;
    assert_eq!(status, 204);

    let pool = scratch.pool().await;
    for (method, path, body, next) in [
        (
            "POST",
            "/history/single",
            report(3101),
            "UPDATE devices SET last_seen_at = now()",
        ),
        (
            "DELETE",
            "/account",
            "{}".to_owned(),
            "UPDATE match_players SET human = human",
        ),
    ] {
        // The first has the account's row, and not yet the next.
        let mut first = pool.begin().await.unwrap();
        sqlx::query("UPDATE accounts SET last_seen_at = now()")
            .execute(&mut *first)
            .await
            .unwrap();
        let second =
            tokio::spawn(async move { api_json(addr, method, path, Some(&ada), &body).await });
        scratch.waiting(1).await;
        sqlx::query(next).execute(&mut *first).await.expect(path);
        first.commit().await.unwrap();
        let (status, answer) = second.await.unwrap();
        assert_eq!(status, 204, "{path}: {answer}");
    }
    pool.close().await;
    scratch.remove().await;
}

/// Of two that wait for each other the database gives one up. That one is
/// told to come again, and everybody else goes on being answered.
#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn one_request_given_up_leaves_the_rest_alone() {
    let scratch = Scratch::new("givenup").await;
    let server = start(Config {
        database_url: Some(scratch.url()),
        // Long enough to be seen, had the server taken it for gone.
        database_retry: Duration::from_secs(600),
        ..quick()
    })
    .await;
    let addr = server.addr;
    health_until(addr, |health| health["accounts"] == "kept").await;
    let (ada, ben) = (key(32), key(33));
    for (id, who) in [(3200, &ada), (3201, &ben)] {
        let report = single_report(MatchId::from_random(id), true, false);
        let (status, _) = api_json(addr, "POST", "/history/single", Some(who), &report).await;
        assert_eq!(status, 204);
    }

    // Someone holds the copy's row and then wants the account's, which the
    // server takes first. They have more patience than the server, so it is
    // the server's that the database gives up.
    let pool = scratch.pool().await;
    let mut holding = pool.begin().await.unwrap();
    for statement in [
        "SET LOCAL deadlock_timeout = '60s'",
        "UPDATE devices SET last_seen_at = now()",
    ] {
        sqlx::query(statement).execute(&mut *holding).await.unwrap();
    }
    let asking =
        tokio::spawn(async move { api_json(addr, "GET", "/account", Some(&ada), "").await });
    scratch.waiting(1).await;
    sqlx::query("UPDATE accounts SET last_seen_at = now()")
        .execute(&mut *holding)
        .await
        .unwrap();
    holding.commit().await.unwrap();
    let (status, answer) = asking.await.unwrap();
    assert_eq!(
        (status, answer["code"].as_str()),
        (503, Some("unavailable"))
    );

    health_until(addr, |health| health["accounts"] == "kept").await;
    let (status, page) = api_json(addr, "GET", "/history", Some(&ben), "").await;
    assert_eq!(status, 200, "{page}");
    pool.close().await;
    scratch.remove().await;
}

/// Deleting an account takes the matches that only it held, and looks at no
/// others: what nobody holds for another reason is for the cleaning.
#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn deleting_an_account_takes_its_own_matches() {
    use rise_server::accounts::{key_hash, SingleKept, Store};

    // No server, whose cleaning would come in between.
    let scratch = Scratch::new("own").await;
    let store = Store::new(&scratch.url()).unwrap();
    store.prepare().await.unwrap();
    let (ada, ben) = (key(38), key(39));
    for (who, id) in [(&ada, 3800), (&ben, 3900)] {
        let report = single_report(MatchId::from_random(id), true, false);
        let report = serde_json::from_str(&report).unwrap();
        let now = rise_server::unix_now();
        let kept = store.keep_single(&key_hash(who), "web", &report, now).await;
        assert_eq!(kept, Ok(SingleKept::Kept));
    }
    // Three more of Ada's, the first of which nobody holds any longer.
    scratch.played(&ada, 1..4).await;
    let let_go = "UPDATE match_players SET account_id = NULL
                  WHERE match_id IN (SELECT id FROM matches WHERE started_at = to_timestamp(60))";
    scratch.run(let_go.to_owned()).await;

    let deleted = store.delete_account(&key_hash(&ada), None).await;
    assert_eq!(deleted, Ok(Ok(())));
    let (all, bens) = (
        "SELECT COUNT(*) FROM matches",
        "SELECT COUNT(*) FROM match_players WHERE account_id IS NOT NULL",
    );
    assert_eq!(scratch.number(all).await, 2);
    assert_eq!(scratch.number(bens).await, 1);
    scratch.remove().await;
}

/// The timeline of a match over before the first sample.
const TIMELINE: &str = r#"{"every":10,"players":[1,2],"samples":[],"ages":[]}"#;

/// A history of a few hundred matches is downloaded whole, each with its
/// timeline, oldest first. An account's downloads go one at a time, and one
/// network asks for a few an hour.
#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn a_long_history_is_downloaded_whole_and_in_turn() {
    let scratch = Scratch::new("export").await;
    let server = start_recording(&scratch).await;
    let addr = server.addr;
    let ada = key(34);
    let export = move |from: &'static str| async move {
        let headers = [("X-Real-IP", from)];
        let (status, _, body) =
            api(addr, "GET", "/account/export", Some(&ada), &headers, b"").await;
        let held: serde_json::Value = serde_json::from_slice(&body).expect("whole JSON");
        (status, held)
    };
    let (here, elsewhere) = ("203.0.113.41", "203.0.113.42");

    // Nothing is held for a stranger.
    let nothing = serde_json::json!({ "account": null, "matches": [] });
    assert_eq!(export(here).await, (200, nothing));

    let report = single_report(MatchId::from_random(3400), true, false);
    let (status, _) = api_json(addr, "POST", "/history/single", Some(&ada), &report).await;
    assert_eq!(status, 204);
    scratch.played(&ada, 1..301).await;
    let (status, held) = export(here).await;
    assert_eq!(status, 200);
    assert_eq!(held["devices"].as_array().map(Vec::len), Some(1));
    let matches = held["matches"].as_array().expect("matches");
    assert_eq!(matches.len(), 301);
    let with_timeline = matches.iter().filter(|m| m["timeline"].is_object());
    assert_eq!(with_timeline.count(), 300);
    assert!(matches.is_sorted_by_key(|m| m["entry"]["started_at"].as_i64().unwrap()));

    // While one is on its way, there is no other for the same account.
    let pool = scratch.pool().await;
    let mut holding = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE match_timelines")
        .execute(&mut *holding)
        .await
        .unwrap();
    let first = tokio::spawn(export(here));
    scratch.waiting(1).await;
    let (status, refusal) = export(elsewhere).await;
    assert_eq!((status, refusal["code"].as_str()), (429, Some("slow_down")));
    holding.commit().await.unwrap();
    assert_eq!(first.await.unwrap().0, 200);

    // Those were two of the five a network has.
    for _ in 0..3 {
        assert_eq!(export(here).await.0, 200);
    }
    assert_eq!(export(here).await.0, 429);
    assert_eq!(export(elsewhere).await.0, 200);
    pool.close().await;
    scratch.remove().await;
}

/// An account holds its newest single-player matches and the timelines of
/// the newest of them, and so does one that a guest's were brought into. A
/// match played with others stays: it is theirs too.
#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn an_account_holds_its_newest_matches() {
    use rise_server::accounts::{key_hash, SingleKept, Store, MOST_SINGLE, MOST_TIMELINES};
    use rise_server::mail::Purpose;

    const SINGLE: &str = "SELECT COUNT(*) FROM matches WHERE kind = 'single'";
    const TIMELINES: &str = "SELECT COUNT(*) FROM match_timelines";
    let scratch = Scratch::new("newest").await;
    let store = Store::new(&scratch.url()).unwrap();
    store.prepare().await.unwrap();
    let keep = async |key: &DeviceKey, id: u128| {
        let report = single_report(MatchId::from_random(id), true, false);
        let mut report: protocol::history::SingleReport = serde_json::from_str(&report).unwrap();
        report.timeline = serde_json::from_str(TIMELINE).unwrap();
        let kept = store
            .keep_single(&key_hash(key), "web", &report, 2_000_000_000)
            .await;
        assert_eq!(kept, Ok(SingleKept::Kept));
    };
    let (ada, ben) = (key(36), key(37));
    keep(&ada, 3600).await;
    scratch.played(&ada, 1..MOST_SINGLE + 6).await;
    scratch
        .run("UPDATE matches SET kind = 'multiplayer' WHERE started_at = to_timestamp(60)".into())
        .await;
    keep(&ada, 3601).await;
    assert_eq!(scratch.number(SINGLE).await, MOST_SINGLE);
    assert_eq!(scratch.number(TIMELINES).await, MOST_TIMELINES + 1);

    keep(&ben, 3700).await;
    scratch.played(&ben, 20_000..20_500).await;
    for copy in [&ada, &ben] {
        let (copy, email) = (key_hash(copy), "ada@example.com");
        let codes = store.ask_codes(&copy, Some(email), Purpose::SignIn).await;
        let codes = codes.unwrap().unwrap();
        let account = store.sign_in(&copy, "web", email, &codes[0].code).await;
        assert!(matches!(account, Ok(Ok(_))), "{account:?}");
    }
    assert_eq!(scratch.number(SINGLE).await, MOST_SINGLE);
    assert_eq!(scratch.number(TIMELINES).await, MOST_TIMELINES + 1);
    // The newest of both, and the one with others.
    let kept = "SELECT COUNT(*) FROM matches WHERE kind = 'multiplayer'
                OR started_at > to_timestamp(60 * 20000 - 1)";
    assert_eq!(scratch.number(kept).await, 1 + 500 + 3);
    scratch.remove().await;
}

/// Anyone can report a single-player match, under a key made up on the
/// spot, and each is kept. They are taken by weight, so one network cannot
/// fill the database with them.
#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn one_network_reports_only_so_much_of_single_player_matches() {
    let scratch = Scratch::new("weight").await;
    let server = start_recording(&scratch).await;
    let addr = server.addr;
    let report = |from: &'static str, key: DeviceKey, body: String| async move {
        let headers = [("Content-Type", "application/json"), ("X-Real-IP", from)];
        let (status, _, answer) = api(
            addr,
            "POST",
            "/history/single",
            Some(&key),
            &headers,
            body.as_bytes(),
        )
        .await;
        let answer: serde_json::Value =
            serde_json::from_slice(&answer).unwrap_or(serde_json::Value::Null);
        (status, answer["code"].as_str().map(str::to_owned))
    };
    // A report as large as one may be: a real one, padded out.
    let large = |id: u128| {
        let report = single_report(MatchId::from_random(id), true, false);
        format!("{report}{}", " ".repeat(250 * 1024 - report.len()))
    };

    // Eight of them at once from one network, each under a new key.
    for n in 0..8u8 {
        let (status, _) = report("203.0.113.9", key(100 + n), large(1000 + u128::from(n))).await;
        assert_eq!(status, 204, "report {n}");
    }
    // No ninth, whatever key it comes with.
    let (status, code) = report("203.0.113.9", key(120), large(2000)).await;
    assert_eq!((status, code.as_deref()), (429, Some("slow_down")));
    // What is turned away is not kept.
    let (_, page) = api_json(addr, "GET", "/history", Some(&key(120)), "").await;
    assert_eq!(page["entries"].as_array().map(Vec::len), Some(0), "{page}");
    // Someone elsewhere is not held back with them.
    let small = single_report(MatchId::from_random(2001), true, false);
    let (status, _) = report("203.0.113.10", key(122), small).await;
    assert_eq!(status, 204);
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn single_player_matches_are_kept_for_their_reporter_alone() {
    let scratch = Scratch::new("single").await;
    let server = start_recording(&scratch).await;
    let (ada, ben) = (key(5), key(6));
    let addr = server.addr;
    let first = MatchId::from_random(1);
    let (status, _) = api_json(
        addr,
        "POST",
        "/history/single",
        Some(&ada),
        &single_report(first, true, false),
    )
    .await;
    assert_eq!(status, 204);

    let (status, page) = api_json(addr, "GET", "/history?kind=single", Some(&ada), "").await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(page["entries"][0]["outcome"], "won");
    assert_eq!(page["entries"][0]["kind"], "single");
    assert_eq!(page["entries"][0]["rivals"][0]["human"], false);
    assert_eq!(page["summary"]["single"]["matches"], 1);
    assert_eq!(page["summary"]["single"]["wins"], 1);
    assert_eq!(page["summary"]["single"]["empire"], "british");
    let (_, page) = api_json(addr, "GET", "/history?kind=multiplayer", Some(&ada), "").await;
    assert_eq!(page["entries"].as_array().map(Vec::len), Some(0));

    // A saved match carried on reports again: an undecided report never
    // undoes a decided one.
    let (status, _) = api_json(
        addr,
        "POST",
        "/history/single",
        Some(&ada),
        &single_report(first, false, false),
    )
    .await;
    assert_eq!(status, 204);
    let entry = written(addr, &ada, first).await;
    assert_eq!(entry["outcome"], "won");

    // The id is Ada's: nobody else reports it.
    let (status, refusal) = api_json(
        addr,
        "POST",
        "/history/single",
        Some(&ben),
        &single_report(first, true, false),
    )
    .await;
    assert_eq!((status, refusal["code"].as_str()), (409, Some("not_yours")));

    // One where the console changed something is listed, not counted.
    let cheated = MatchId::from_random(2);
    let (status, _) = api_json(
        addr,
        "POST",
        "/history/single",
        Some(&ada),
        &single_report(cheated, true, true),
    )
    .await;
    assert_eq!(status, 204);
    let (_, page) = api_json(addr, "GET", "/history", Some(&ada), "").await;
    assert_eq!(page["entries"].as_array().map(Vec::len), Some(2));
    assert_eq!(page["summary"]["single"]["matches"], 1);

    // What no game makes is turned away.
    let (status, _) = api_json(addr, "POST", "/history/single", Some(&ada), "{\"id\": 1}").await;
    assert_eq!(status, 400);
    let two_winners =
        single_report(MatchId::from_random(3), true, false).replace("defeated", "won");
    let (status, refusal) =
        api_json(addr, "POST", "/history/single", Some(&ada), &two_winners).await;
    assert_eq!(
        (status, refusal["code"].as_str()),
        (400, Some("bad_request"))
    );

    // A report the game could only send days later is dated by when its
    // match ended; one dated further back than a game keeps reports, or
    // still to come, is dated within reason.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("the clock is past 1970")
        .as_secs() as i64;
    let day = 86_400;
    for (seed, ended_at, began) in [
        (4, now - 3 * day, now - 3 * day - 900),
        (5, now - 400 * day, now - 30 * day - 900),
        (6, now + day, now - 900),
    ] {
        let id = MatchId::from_random(seed);
        let mut report: serde_json::Value =
            serde_json::from_str(&single_report(id, true, false)).expect("a report");
        report["ended_at"] = ended_at.into();
        let (status, _) = api_json(
            addr,
            "POST",
            "/history/single",
            Some(&ada),
            &report.to_string(),
        )
        .await;
        assert_eq!(status, 204);
        let entry = written(addr, &ada, id).await;
        let started_at = entry["started_at"].as_i64().expect("a date");
        assert!((started_at - began).abs() < 120, "{seed}: {entry}");
    }
    scratch.remove().await;
}

#[tokio::test]
async fn the_history_answers_the_games_pages_and_no_others() {
    let server = start(Config {
        allowed_origins: vec!["https://game.example".to_owned()],
        ..quick()
    })
    .await;
    let addr = server.addr;
    // A browser asks first whether the game's page may send its key.
    let asking = [
        ("Origin", "https://game.example"),
        ("Access-Control-Request-Method", "GET"),
        ("Access-Control-Request-Headers", "authorization"),
    ];
    let (status, head, _) = api(addr, "OPTIONS", "/history", None, &asking, b"").await;
    assert_eq!(status, 204, "{head}");
    assert!(
        head.contains("access-control-allow-origin: https://game.example"),
        "{head}"
    );
    assert!(
        head.contains("access-control-allow-headers: authorization, content-type"),
        "{head}"
    );
    let other = [("Origin", "https://evil.example")];
    let (status, _, _) = api(addr, "OPTIONS", "/history", None, &other, b"").await;
    assert_eq!(status, 403);
    let (status, _, _) = api(addr, "GET", "/account", Some(&key(7)), &other, b"").await;
    assert_eq!(status, 403);

    // With no database there is no history, and the game is told so.
    let page = [("Origin", "https://game.example")];
    let (status, head, body) = api(addr, "GET", "/account", Some(&key(7)), &page, b"").await;
    assert_eq!(status, 503);
    assert!(
        head.contains("access-control-allow-origin: https://game.example"),
        "{head}"
    );
    let refusal: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(refusal["code"], "off");
    let (_, health) = get(addr, "/healthz", None).await;
    assert_eq!(health["accounts"], "off");
}

/// A stand-in for the email service: takes every email handed to it, and
/// answers as Cloudflare's API does, or as Resend's at `/emails`, or with
/// that service's refusal while `failing` is set.
struct Mailbox {
    addr: SocketAddr,
    mail: std::sync::Arc<std::sync::Mutex<Vec<serde_json::Value>>>,
    failing: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Mailbox {
    async fn open() -> Mailbox {
        use std::sync::atomic::Ordering;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let mailbox = Mailbox {
            addr,
            mail: Default::default(),
            failing: Default::default(),
        };
        let (mail, failing) = (mailbox.mail.clone(), mailbox.failing.clone());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let (mail, failing) = (mail.clone(), failing.clone());
                tokio::spawn(async move {
                    let mut taken = Vec::new();
                    let mut buffer = [0u8; 4096];
                    let (head, length) = loop {
                        let read = stream.read(&mut buffer).await.unwrap_or(0);
                        if read == 0 {
                            return;
                        }
                        taken.extend_from_slice(&buffer[..read]);
                        if let Some(end) = taken.windows(4).position(|w| w == b"\r\n\r\n") {
                            let head = String::from_utf8_lossy(&taken[..end]).to_lowercase();
                            let length = head
                                .lines()
                                .find_map(|line| line.strip_prefix("content-length:"))
                                .and_then(|value| value.trim().parse::<usize>().ok())
                                .unwrap_or(0);
                            taken.drain(..end + 4);
                            break (head, length);
                        }
                    };
                    while taken.len() < length {
                        let read = stream.read(&mut buffer).await.unwrap_or(0);
                        if read == 0 {
                            break;
                        }
                        taken.extend_from_slice(&buffer[..read]);
                    }
                    let header = |name: &str| {
                        head.lines()
                            .find_map(|line| line.strip_prefix(&format!("{name}:")))
                            .map(|value| value.trim().to_owned())
                    };
                    let mut email: serde_json::Value =
                        serde_json::from_slice(&taken).unwrap_or_default();
                    // Where it was handed over: `post /emails http/1.1`.
                    let path = head
                        .lines()
                        .next()
                        .and_then(|line| line.split_whitespace().nth(1))
                        .unwrap_or_default()
                        .to_owned();
                    let resend = path == "/emails";
                    email["path"] = path.into();
                    email["authorization"] = header("authorization").into();
                    email["idempotency"] = header("idempotency-key").into();
                    let (status, said) = match (failing.load(Ordering::SeqCst), resend) {
                        (true, true) => (
                            "403 Forbidden",
                            serde_json::json!({
                                "statusCode": 403,
                                "name": "validation_error",
                                "message": "The mail.example domain is not verified.",
                            }),
                        ),
                        (true, false) => (
                            "403 Forbidden",
                            serde_json::json!({
                                "success": false,
                                "errors": [{
                                    "code": 10204,
                                    "message": "email.sending.error.email.sender_not_configured",
                                }],
                                "messages": [],
                                "result": null,
                            }),
                        ),
                        (false, true) => ("200 OK", serde_json::json!({ "id": "1" })),
                        (false, false) => (
                            "200 OK",
                            serde_json::json!({
                                "success": true,
                                "errors": [],
                                "messages": [],
                                "result": {
                                    "message_id": "<1@mail.example>",
                                    "delivered": [],
                                    "queued": email["to"].clone(),
                                    "permanent_bounces": [],
                                    "suppressed_recipients": [],
                                },
                            }),
                        ),
                    };
                    if !failing.load(Ordering::SeqCst) {
                        mail.lock().unwrap().push(email);
                    }
                    let said = said.to_string();
                    let answer = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}",
                        said.len()
                    );
                    let _ = stream.write_all(answer.as_bytes()).await;
                });
            }
        });
        mailbox
    }

    fn count(&self) -> usize {
        self.mail.lock().unwrap().len()
    }

    /// The last email handed over for `address`, and the code in it.
    fn last_to(&self, address: &str) -> (serde_json::Value, String) {
        let email = self
            .mail
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|email| email["to"][0] == address)
            .cloned()
            .expect("an email to that address");
        let code = code_in(&email);
        (email, code)
    }

    /// The last email handed over, and the code in it.
    fn last(&self) -> (serde_json::Value, String) {
        let email = self.mail.lock().unwrap().last().cloned().expect("an email");
        let code = code_in(&email);
        (email, code)
    }
}

/// The six-digit code in an email's text.
fn code_in(email: &serde_json::Value) -> String {
    email["text"]
        .as_str()
        .unwrap_or_default()
        .split_whitespace()
        .find(|word| word.len() == 6 && word.bytes().all(|b| b.is_ascii_digit()))
        .expect("a code in the email")
        .to_owned()
}

/// A server keeping histories in `scratch` and handing its sign-in emails
/// to `mailbox`, as to Cloudflare.
async fn start_signing_in(scratch: &Scratch, mailbox: &Mailbox) -> Server {
    let server = start(Config {
        cloudflare_account_id: Some("acct123".to_owned()),
        cloudflare_api_token: Some("cf_test_token".to_owned()),
        cloudflare_api_url: format!("http://{}", mailbox.addr),
        ..signing_in(scratch)
    })
    .await;
    health_until(server.addr, |health| {
        health["accounts"] == "kept" && health["email"] == "on"
    })
    .await;
    let (_, health) = get(server.addr, "/healthz", None).await;
    assert_eq!(health["email_by"], "cloudflare");
    server
}

/// The settings of a server that keeps histories in `scratch` and has an
/// address to send sign-in emails from, and nobody yet to send them.
fn signing_in(scratch: &Scratch) -> Config {
    Config {
        database_url: Some(scratch.url()),
        database_retry: Duration::from_millis(50),
        record_after_seconds: 0,
        signin_from: Some("Rise <signin@mail.example>".to_owned()),
        stats_token: Some(STATS_TOKEN.to_owned()),
        ..quick()
    }
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn a_server_with_resend_s_key_alone_still_sends_through_resend() {
    let scratch = Scratch::new("resend").await;
    let mailbox = Mailbox::open().await;
    let server = start(Config {
        resend_api_key: Some("re_test_key".to_owned()),
        resend_url: format!("http://{}/emails", mailbox.addr),
        // Half of Cloudflare's pair is not Cloudflare.
        cloudflare_account_id: Some("acct123".to_owned()),
        cloudflare_api_url: format!("http://{}", mailbox.addr),
        ..signing_in(&scratch)
    })
    .await;
    let addr = server.addr;
    health_until(addr, |health| {
        health["accounts"] == "kept" && health["email"] == "on"
    })
    .await;
    let (_, health) = get(addr, "/healthz", None).await;
    assert_eq!(health["email_by"], "resend");

    let ask = serde_json::json!({ "email": "ada@example.com" }).to_string();
    let first = key(40);
    let (status, _) = api_json(addr, "POST", "/account/signin/start", Some(&first), &ask).await;
    assert_eq!(status, 204);
    let (email, code) = mailbox.last();
    assert_eq!(email["path"], "/emails");
    assert_eq!(email["to"][0], "ada@example.com");
    assert_eq!(email["from"], "Rise <signin@mail.example>");
    assert_eq!(email["authorization"], "bearer re_test_key");
    assert!(email["idempotency"]
        .as_str()
        .is_some_and(|key| key.starts_with("rise-code-")));
    // The code signs in as any other.
    let body = serde_json::json!({ "email": "ada@example.com", "code": code }).to_string();
    let (status, account) =
        api_json(addr, "POST", "/account/signin/finish", Some(&first), &body).await;
    assert_eq!(status, 200, "{account}");
    assert_eq!(account["email"], "ada@example.com");

    // Resend's refusal spoils the code and says so, as Cloudflare's does.
    mailbox
        .failing
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let ask = serde_json::json!({ "email": "bo@example.com" }).to_string();
    let (status, refusal) =
        api_json(addr, "POST", "/account/signin/start", Some(&key(41)), &ask).await;
    assert_eq!(
        (status, refusal["code"].as_str()),
        (502, Some("mail_failed"))
    );
    drop(server);
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn signing_in_by_email_carries_a_history_to_another_copy() {
    let scratch = Scratch::new("signin").await;
    let mailbox = Mailbox::open().await;
    let server = start_signing_in(&scratch, &mailbox).await;
    let addr = server.addr;
    let (first, second) = (key(10), key(11));
    let ask = |email: &str| serde_json::json!({ "email": email }).to_string();
    let hand_in =
        |email: &str, code: &str| serde_json::json!({ "email": email, "code": code }).to_string();

    // A guest with a match of its own.
    let firsts = MatchId::from_random(100);
    let (status, _) = api_json(
        addr,
        "POST",
        "/history/single",
        Some(&first),
        &single_report(firsts, true, false),
    )
    .await;
    assert_eq!(status, 204);
    let (status, account) = api_json(addr, "GET", "/account", Some(&first), "").await;
    assert_eq!(status, 200);
    assert_eq!(account["email"], serde_json::Value::Null);
    assert_eq!(account["signin"], true);

    // Asks for a code: one email, the code in it and in the link.
    let (status, _) = api_json(
        addr,
        "POST",
        "/account/signin/start",
        Some(&first),
        &ask(" Ada@Example.com "),
    )
    .await;
    assert_eq!(status, 204);
    let (email, code) = mailbox.last();
    // Handed to Cloudflare as its API takes one: the account in the path,
    // the sender's name and address apart, and no name to send it once by.
    assert_eq!(email["path"], "/accounts/acct123/email/sending/send");
    assert_eq!(email["to"][0], "ada@example.com");
    assert_eq!(
        email["from"],
        serde_json::json!({ "address": "signin@mail.example", "name": "Rise" })
    );
    assert_eq!(email["authorization"], "bearer cf_test_token");
    assert_eq!(email["idempotency"], serde_json::Value::Null);
    assert!(email["text"]
        .as_str()
        .unwrap()
        .contains(&format!("/signin/#{code}")));
    // Not another straight away.
    let (status, refusal) = api_json(
        addr,
        "POST",
        "/account/signin/start",
        Some(&first),
        &ask("ada@example.com"),
    )
    .await;
    assert_eq!((status, refusal["code"].as_str()), (429, Some("slow_down")));
    assert_eq!(mailbox.count(), 1);

    // A wrong code is counted; the right one signs in.
    let wrong = if code == "000000" { "111111" } else { "000000" };
    let (status, refusal) = api_json(
        addr,
        "POST",
        "/account/signin/finish",
        Some(&first),
        &hand_in("ada@example.com", wrong),
    )
    .await;
    assert_eq!(
        (status, refusal["code"].as_str()),
        (400, Some("wrong_code"))
    );
    assert!(refusal["message"]
        .as_str()
        .unwrap()
        .contains("4 more tries"));
    let (status, account) = api_json(
        addr,
        "POST",
        "/account/signin/finish",
        Some(&first),
        &hand_in("ada@example.com", &code),
    )
    .await;
    assert_eq!(status, 200, "{account}");
    assert_eq!(account["email"], "ada@example.com");
    // A code works once.
    let (status, refusal) = api_json(
        addr,
        "POST",
        "/account/signin/finish",
        Some(&first),
        &hand_in("ada@example.com", &code),
    )
    .await;
    assert_eq!((status, refusal["code"].as_str()), (400, Some("no_code")));

    // Another copy, a guest with a match of its own, signs in to the same
    // address: its history joins the account's.
    let seconds = MatchId::from_random(101);
    let (status, _) = api_json(
        addr,
        "POST",
        "/history/single",
        Some(&second),
        &single_report(seconds, true, false),
    )
    .await;
    assert_eq!(status, 204);
    let (status, _) = api_json(
        addr,
        "POST",
        "/account/signin/start",
        Some(&second),
        &ask("ada@example.com"),
    )
    .await;
    assert_eq!(status, 204);
    let (_, code) = mailbox.last();
    // A code works only on the copy it was asked for.
    let (status, _) = api_json(
        addr,
        "POST",
        "/account/signin/finish",
        Some(&first),
        &hand_in("ada@example.com", &code),
    )
    .await;
    assert_eq!(status, 400);
    let (status, account) = api_json(
        addr,
        "POST",
        "/account/signin/finish",
        Some(&second),
        &hand_in("ada@example.com", &code),
    )
    .await;
    assert_eq!(
        (status, account["email"].as_str()),
        (200, Some("ada@example.com"))
    );
    for copy in [&first, &second] {
        let (_, page) = api_json(addr, "GET", "/history", Some(copy), "").await;
        assert_eq!(page["entries"].as_array().map(Vec::len), Some(2), "{page}");
        assert_eq!(page["summary"]["single"]["matches"], 2);
    }

    // A copy asks for one code a minute, whatever it is for: let a minute
    // pass.
    let a_minute_passes = || {
        scratch.run(
            "UPDATE signin_codes SET created_at = created_at - interval '2 minutes'".to_owned(),
        )
    };
    a_minute_passes().await;

    // A new address: a code to it, and one to the current address, since
    // a copy's key alone must never move an account.
    let (status, _) = api_json(
        addr,
        "POST",
        "/account/email/start",
        Some(&first),
        &ask("ada@new.example"),
    )
    .await;
    assert_eq!(status, 204);
    let (email, code) = mailbox.last_to("ada@new.example");
    assert!(
        !email["text"].as_str().unwrap().contains("http"),
        "no link but to sign in"
    );
    let (confirm, current_code) = mailbox.last_to("ada@example.com");
    assert!(
        confirm["subject"].as_str().unwrap().contains("move"),
        "{confirm}"
    );
    let change = |code: &str, current_code: &str| {
        serde_json::json!({
            "email": "ada@new.example",
            "code": code,
            "current_code": current_code,
        })
        .to_string()
    };
    let wrong_current = if current_code == "000000" {
        "111111"
    } else {
        "000000"
    };
    let (status, refusal) = api_json(
        addr,
        "POST",
        "/account/email/finish",
        Some(&first),
        &change(&code, wrong_current),
    )
    .await;
    assert_eq!(
        (status, refusal["code"].as_str()),
        (400, Some("wrong_code"))
    );
    assert!(
        refusal["message"]
            .as_str()
            .unwrap()
            .contains("your current address"),
        "{refusal}"
    );
    // The new address's code is still good: nothing was spent.
    let (status, account) = api_json(
        addr,
        "POST",
        "/account/email/finish",
        Some(&first),
        &change(&code, &current_code),
    )
    .await;
    assert_eq!(
        (status, account["email"].as_str()),
        (200, Some("ada@new.example"))
    );

    // Everything held, for the player to download.
    let (status, held) = api_json(addr, "GET", "/account/export", Some(&first), "").await;
    assert_eq!(status, 200);
    assert_eq!(held["account"]["email"], "ada@new.example");
    assert_eq!(held["devices"].as_array().map(Vec::len), Some(2));
    assert_eq!(held["matches"].as_array().map(Vec::len), Some(2));
    assert!(
        !held.to_string().contains(&first.to_hex()),
        "never the key itself"
    );

    // Signing the second copy out: it is a stranger again.
    let (status, _) = api_json(addr, "POST", "/account/signout", Some(&second), "{}").await;
    assert_eq!(status, 204);
    let (_, account) = api_json(addr, "GET", "/account", Some(&second), "").await;
    assert_eq!(account["email"], serde_json::Value::Null);
    let (_, page) = api_json(addr, "GET", "/history", Some(&second), "").await;
    assert_eq!(page["entries"].as_array().map(Vec::len), Some(0));

    // Deleting a signed-in account takes the code sent to its address.
    a_minute_passes().await;
    let (status, refusal) = api_json(addr, "DELETE", "/account", Some(&first), "{}").await;
    assert_eq!(
        (status, refusal["code"].as_str()),
        (400, Some("code_needed"))
    );
    let (status, _) = api_json(addr, "POST", "/account/delete/start", Some(&first), "").await;
    assert_eq!(status, 204);
    let (email, code) = mailbox.last();
    assert_eq!(email["to"][0], "ada@new.example");
    assert!(email["subject"].as_str().unwrap().contains("delete"));
    let body = serde_json::json!({ "code": code }).to_string();
    let (status, _) = api_json(addr, "DELETE", "/account", Some(&first), &body).await;
    assert_eq!(status, 204);
    let (_, page) = api_json(addr, "GET", "/history", Some(&first), "").await;
    assert_eq!(page["entries"].as_array().map(Vec::len), Some(0));
    let (_, account) = api_json(addr, "GET", "/account", Some(&first), "").await;
    assert_eq!(account["email"], serde_json::Value::Null);

    // An email that can't be sent spoils its code and says so.
    mailbox
        .failing
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let third = key(12);
    let (status, refusal) = api_json(
        addr,
        "POST",
        "/account/signin/start",
        Some(&third),
        &ask("cy@example.com"),
    )
    .await;
    assert_eq!(
        (status, refusal["code"].as_str()),
        (502, Some("mail_failed"))
    );
    mailbox
        .failing
        .store(false, std::sync::atomic::Ordering::SeqCst);

    // The stats count today's codes. Just after midnight UTC the minutes
    // taken off above have put some of these in yesterday.
    scratch
        .run("UPDATE signin_codes SET created_at = now()".to_owned())
        .await;

    // The stats API counts the codes asked for (the one not sent too).
    // The public shell still leaks no addresses.
    let right = basic(STATS_TOKEN);
    let (status, page) = request(addr, "GET", "/stats", &[("Authorization", &right)], "").await;
    assert!(status.contains("200"), "{status}");
    assert!(!page.contains("example"), "no address on the stats page");
    let (status, _, signins) = stats_json(
        addr,
        "GET",
        "/stats/api/signins",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{signins}");
    assert_eq!(signins["today_total"].as_i64(), Some(6), "{signins}");
    let recent = signins["recent"].as_array().expect("recent audit rows");
    let has = |email: &str, purpose: &str| {
        recent
            .iter()
            .any(|row| row["email"] == email && row["purpose"] == purpose)
    };
    assert_eq!(
        recent
            .iter()
            .filter(|row| row["email"] == "ada@example.com" && row["purpose"] == "signin")
            .count(),
        2,
        "{signins}"
    );
    assert!(has("ada@new.example", "change"), "{signins}");
    assert!(has("ada@example.com", "confirm"), "{signins}");
    assert!(has("ada@new.example", "delete"), "{signins}");
    assert!(has("cy@example.com", "signin"), "{signins}");
    let (status, _, overview) = stats_json(
        addr,
        "GET",
        "/stats/api/overview",
        &[("Authorization", &right)],
        "",
    )
    .await;
    assert_eq!(status, 200, "{overview}");
    assert_eq!(
        overview["kpis"]["emails_today"].as_i64(),
        Some(6),
        "{overview}"
    );

    // Past the day's emails, sign-in is busy until tomorrow.
    scratch
        .run(
            "INSERT INTO signin_codes (key_hash, email, purpose, code_hash, created_at, expires_at)
             SELECT '\\x00', 'someone@example.com', 'signin', '\\x00', now(), now()
             FROM generate_series(1, 90)"
                .to_owned(),
        )
        .await;
    let (status, refusal) = api_json(
        addr,
        "POST",
        "/account/signin/start",
        Some(&key(13)),
        &ask("dee@example.com"),
    )
    .await;
    assert_eq!((status, refusal["code"].as_str()), (503, Some("busy")));
    scratch.remove().await;
}

/// Anyone can ask for a code to sign in, with a new key and a new address
/// each time, until the day's emails are spent. Some are kept back for
/// those already signed in, so that does not also stop a player deleting
/// their account or moving it to another address.
#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn the_days_sign_ins_spent_leave_a_player_able_to_delete_their_account() {
    use rise_server::signin::{ALL_PER_DAY, KEPT_FOR_ACCOUNTS, KEPT_TO_DELETE};

    let scratch = Scratch::new("kept").await;
    let mailbox = Mailbox::open().await;
    let server = start_signing_in(&scratch, &mailbox).await;
    let addr = server.addr;
    let ada = key(21);
    let ask = |email: &str| serde_json::json!({ "email": email }).to_string();
    let codes = |purpose: &str, count: i64| {
        format!(
            "INSERT INTO signin_codes (key_hash, email, purpose, code_hash, created_at, expires_at)
             SELECT '\\x00', 'someone@example.com', '{purpose}', '\\x00', now(), now()
             FROM generate_series(1, {count})"
        )
    };

    // Ada signs in.
    let (status, _) = api_json(
        addr,
        "POST",
        "/account/signin/start",
        Some(&ada),
        &ask("ada@example.com"),
    )
    .await;
    assert_eq!(status, 204);
    let (_, code) = mailbox.last();
    let body = serde_json::json!({ "email": "ada@example.com", "code": code }).to_string();
    let (status, account) =
        api_json(addr, "POST", "/account/signin/finish", Some(&ada), &body).await;
    assert_eq!(status, 200, "{account}");
    // (A minute passes: a copy asks for one code a minute.)
    scratch
        .run("UPDATE signin_codes SET created_at = created_at - interval '2 minutes'".to_owned())
        .await;

    // Someone spends the rest of the day's sign-ins, less one.
    let sign_ins = ALL_PER_DAY - KEPT_FOR_ACCOUNTS;
    scratch.run(codes("signin", sign_ins - 2)).await;
    let (status, _) = api_json(
        addr,
        "POST",
        "/account/signin/start",
        Some(&key(22)),
        &ask("ben@example.com"),
    )
    .await;
    assert_eq!(status, 204, "the last of the day's sign-ins");
    let (status, refusal) = api_json(
        addr,
        "POST",
        "/account/signin/start",
        Some(&key(23)),
        &ask("cy@example.com"),
    )
    .await;
    assert_eq!((status, refusal["code"].as_str()), (503, Some("busy")));

    // Ada can still ask for the code that deletes her account.
    let sent = mailbox.count();
    let (status, _) = api_json(addr, "POST", "/account/delete/start", Some(&ada), "").await;
    assert_eq!(status, 204);
    assert_eq!(mailbox.count(), sent + 1);
    let (email, _) = mailbox.last();
    assert_eq!(email["to"][0], "ada@example.com");

    // The last few of the day's are for deleting an account and nothing
    // else. Moving to another address takes two emails, and with those the
    // day would pass where changes of address stop.
    let minute_passes =
        "UPDATE signin_codes SET created_at = created_at - interval '2 minutes'".to_owned();
    let so_far = sign_ins + 1;
    let changes_stop = ALL_PER_DAY - KEPT_TO_DELETE;
    scratch.run(minute_passes.clone()).await;
    scratch
        .run(codes("delete", changes_stop - so_far - 1))
        .await;
    let (status, refusal) = api_json(
        addr,
        "POST",
        "/account/email/start",
        Some(&ada),
        &ask("ada@new.example"),
    )
    .await;
    assert_eq!((status, refusal["code"].as_str()), (503, Some("busy")));
    assert_eq!(mailbox.count(), sent + 1);
    // Ada can still ask for a code to delete her account,
    let (status, _) = api_json(addr, "POST", "/account/delete/start", Some(&ada), "").await;
    assert_eq!(status, 204);
    assert_eq!(mailbox.count(), sent + 2);

    // until the day's emails are all spent.
    scratch.run(minute_passes).await;
    scratch.run(codes("delete", KEPT_TO_DELETE)).await;
    let (status, refusal) = api_json(addr, "POST", "/account/delete/start", Some(&ada), "").await;
    assert_eq!((status, refusal["code"].as_str()), (503, Some("busy")));
    assert_eq!(mailbox.count(), sent + 2);
    scratch.remove().await;
}

#[tokio::test]
#[ignore = "needs a Postgres database: TEST_DATABASE_URL"]
async fn a_deleted_player_is_a_former_player_in_the_others_history() {
    use shared::PlayerStatus;

    let scratch = Scratch::new("former").await;
    let server = start_recording(&scratch).await;
    let (ada_key, ben_key) = (key(20), key(21));
    let mut ada = Client::connect_as(server.addr, "Ada", ada_key).await;
    let mut ben = Client::connect_as(server.addr, "Ben", ben_key).await;
    let lobby = ada.create(false, 0).await;
    ben.join(&lobby).await;
    ada.send(ClientMessage::StartMatch).await;
    let (ada_id, id) = ada.started().await;
    ben.started().await;
    ada.play_to(30).await;
    ben.send(ClientMessage::Command(GameCommand::Resign)).await;
    ada.play_until(600, "the match to be settled", |ada| {
        ada.world()
            .players
            .iter()
            .any(|player| player.id == ada_id && player.status == PlayerStatus::Won)
    })
    .await;
    written(server.addr, &ben_key, id).await;

    // Ben, a guest, deletes his account at once: no code.
    let (status, _) = api_json(server.addr, "DELETE", "/account", Some(&ben_key), "").await;
    assert_eq!(status, 204);
    let (_, page) = api_json(server.addr, "GET", "/history", Some(&ben_key), "").await;
    assert_eq!(page["entries"].as_array().map(Vec::len), Some(0));
    // Ada still has the match, with Ben's name gone.
    let entry = written(server.addr, &ada_key, id).await;
    assert_eq!(entry["rivals"][0]["name"], "Former player");
    let (_, detail) = api_json(
        server.addr,
        "GET",
        &format!("/history/{id}"),
        Some(&ada_key),
        "",
    )
    .await;
    assert_eq!(detail["players"][1]["name"], "Former player");
    assert_eq!(detail["players"][1]["outcome"], "defeated");
    // And sign-in is off on a server that can't send email.
    let ask = serde_json::json!({ "email": "ada@example.com" }).to_string();
    let (status, refusal) = api_json(
        server.addr,
        "POST",
        "/account/signin/start",
        Some(&ada_key),
        &ask,
    )
    .await;
    assert_eq!(
        (status, refusal["code"].as_str()),
        (503, Some("signin_off"))
    );
    scratch.remove().await;
}
