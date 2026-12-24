//! What a server carries: how many matches it runs at once before their
//! ticks come late, and what a match costs from its first minute to its
//! last.
//!
//! Neither is part of the usual run: each takes minutes and wants the
//! machine to itself. Both measure a server they start themselves, here;
//! there is no way to name another.
//!
//! ```text
//! LOAD_MATCHES=20 LOAD_MINUTES=5 LOAD_SERVER_CPUS=0,1 LOAD_OWN_CPUS=2,3 \
//!   cargo test --profile server-release -p rise-server --test load -- --ignored --nocapture matches_at_once
//! LOAD_PLAYERS=8 LOAD_MINUTES=60 \
//!   cargo test --profile server-release -p rise-server --test load -- --ignored --nocapture a_match_by_the_minute
//! ```
//!
//! The players of `matches_at_once` behave as the game does: they give an
//! order now and then and read every update. A few read slowly, a few
//! vanish and come back, a few leave for good.

use std::net::SocketAddr;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use protocol::{
    ClientMessage, LobbyCode, LobbySettings, ServerMessage, SessionToken, PROTOCOL_VERSION,
};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use rise_server::record;
use shared::{
    AiDifficulty, BuildingType, EntitySnapshot, EntityType, GameCommand, MapKind, PlayerId,
    SkirmishSetup, UnitType, WorldSnapshot,
};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

/// A setting from the environment, or what it is without one.
fn setting<T: std::str::FromStr>(name: &str, otherwise: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(otherwise)
}

/// Matches as `humans+computers`, taken in turn: `2+0,1+3,8+0`.
fn mix() -> Vec<(u8, u8)> {
    let text = setting(
        "LOAD_MIX",
        "2+0,1+1,2+2,4+0,1+3,3+1,2+0,4+4,8+0,2+0".to_owned(),
    );
    text.split(',')
        .filter_map(|pair| {
            let (humans, computers) = pair.split_once('+')?;
            Some((humans.parse().ok()?, computers.parse().ok()?))
        })
        .collect()
}

fn level() -> AiDifficulty {
    AiDifficulty::parse(&setting("LOAD_LEVEL", "medium".to_owned())).unwrap_or_default()
}

/// The server under test, a process of its own. It ends with this.
struct Server {
    child: Child,
    addr: SocketAddr,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Server {
    /// Start the server on this machine, on a port the system picks, on
    /// the processors `LOAD_SERVER_CPUS` names (Linux only).
    async fn start(matches: usize) -> Server {
        let port = {
            let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            free.local_addr().unwrap().port()
        };
        let program = env!("CARGO_BIN_EXE_rise-server");
        let mut command = match std::env::var("LOAD_SERVER_CPUS") {
            Ok(cpus) => {
                let mut command = Command::new("taskset");
                command.args(["-c", &cpus, program]);
                command
            }
            Err(_) => Command::new(program),
        };
        let command = command
            .env("BIND", "127.0.0.1")
            .env("PORT", port.to_string())
            .env("MAX_CONNECTIONS", "20000")
            .env("MAX_CONNECTIONS_PER_ADDRESS", "20000")
            .env("RUST_LOG", setting("LOAD_LOG", "error".to_owned()))
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
        if setting("LOAD_LIMITS", 0) == 0 {
            // As many as asked for, whatever a server would allow itself.
            command
                .env("MAX_LOBBIES", (matches + 10).to_string())
                .env("MAX_MATCHES", (matches + 10).to_string());
        }
        let child = command.spawn().expect("the server starts");
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let server = Server { child, addr };
        for _ in 0..200 {
            if TcpStream::connect(addr).await.is_ok() {
                return server;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the server never listened");
    }

    /// Processor time it has used so far, in seconds: all of it, and that
    /// of its match threads alone. And the memory it holds, in megabytes.
    fn used(&self) -> (f64, f64, f64) {
        let pid = self.child.id();
        if cfg!(target_os = "linux") {
            let folder = format!("/proc/{pid}");
            let all = ticks_of(&format!("{folder}/stat"));
            let mut matches = 0.0;
            for task in std::fs::read_dir(format!("{folder}/task"))
                .into_iter()
                .flatten()
                .flatten()
            {
                let task = task.path().display().to_string();
                let name = std::fs::read_to_string(format!("{task}/comm")).unwrap_or_default();
                if name.starts_with("match-") {
                    matches += ticks_of(&format!("{task}/stat"));
                }
            }
            let status = std::fs::read_to_string(format!("{folder}/status")).unwrap_or_default();
            let held = status
                .lines()
                .find_map(|line| line.strip_prefix("VmRSS:"))
                .and_then(|rest| rest.split_whitespace().next()?.parse::<f64>().ok())
                .unwrap_or(0.0);
            return (all, matches, held / 1024.0);
        }
        let asked = Command::new("ps")
            .args(["-o", "rss=,time=", "-p", &pid.to_string()])
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .unwrap_or_default();
        let mut words = asked.split_whitespace();
        let held: f64 = words.next().and_then(|n| n.parse().ok()).unwrap_or(0.0);
        let time = words.next().unwrap_or("0").replace('-', ":");
        let seconds = time
            .split(':')
            .fold(0.0, |sum, part| sum * 60.0 + part.parse().unwrap_or(0.0));
        (seconds, 0.0, held / 1024.0)
    }
}

/// Processor time from a `stat` file under `/proc`, in seconds.
fn ticks_of(path: &str) -> f64 {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    // The name in brackets may hold spaces.
    let Some((_, rest)) = text.rsplit_once(')') else {
        return 0.0;
    };
    let numbers: Vec<f64> = rest
        .split_whitespace()
        .skip(11)
        .take(2)
        .filter_map(|n| n.parse().ok())
        .collect();
    // A hundred to the second on every Linux there is.
    numbers.iter().sum::<f64>() / 100.0
}

/// What is counted while the matches run.
#[derive(Default)]
struct Tally {
    /// Players connected and in a match.
    playing: AtomicUsize,
    /// Matches seen to begin.
    begun: AtomicUsize,
    refused: AtomicUsize,
    /// Connections that ended when the player did not end them.
    dropped: AtomicUsize,
    came_back: AtomicUsize,
    bytes: AtomicU64,
    updates: AtomicU64,
    orders: AtomicU64,
    /// Updates that came this much after the one before, for the players
    /// who read without a pause.
    gaps_100: AtomicU64,
    gaps_250: AtomicU64,
    gaps_1000: AtomicU64,
    worst_gap: AtomicU64,
}

/// How far each match has got, as its first player sees it.
#[derive(Clone, Copy)]
struct Pace {
    tick: u64,
    entities: usize,
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// How a player behaves.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Habit {
    Steady,
    /// Stops reading for some seconds now and then.
    Slow,
    /// Loses the connection and takes the seat back.
    Vanishes,
    /// Leaves the match for good after a while.
    Leaves,
}

struct Player {
    addr: SocketAddr,
    rng: StdRng,
    habit: Habit,
    session: Option<SessionToken>,
    me: PlayerId,
    world: Option<WorldSnapshot>,
    tally: Arc<Tally>,
}

impl Player {
    async fn connect(&mut self) -> Option<Socket> {
        let (mut socket, _) = connect_async(format!("ws://{}/ws", self.addr)).await.ok()?;
        // Small messages both ways: none may wait for the next.
        if let MaybeTlsStream::Plain(stream) = socket.get_ref() {
            let _ = stream.set_nodelay(true);
        }
        let hello = ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
            name: "Player".to_owned(),
            resume: self.session,
            device: None,
        };
        say(&mut socket, &hello).await?;
        Some(socket)
    }

    /// An order such as a player gives: most send citizens somewhere, the
    /// rest train or build.
    fn order(&mut self) -> Option<GameCommand> {
        let world = self.world.as_ref()?;
        let mine = |entity: &&EntitySnapshot| entity.owner == Some(self.me);
        let citizens: Vec<&EntitySnapshot> = world
            .entities
            .iter()
            .filter(mine)
            .filter(|entity| matches!(entity.entity_type, EntityType::Unit(UnitType::Citizen)))
            .collect();
        let town =
            world.entities.iter().filter(mine).find(|entity| {
                entity.entity_type == EntityType::Building(BuildingType::TownCenter)
            })?;
        let rng = &mut self.rng;
        let kind = rng.random_range(0..10);
        if kind < 3 {
            return Some(GameCommand::QueueUnit {
                building: town.id,
                unit_type: UnitType::Citizen,
            });
        }
        let some = rng.random_range(1..=6);
        let entities: Vec<_> = (0..some)
            .filter_map(|_| {
                let at = rng.random_range(0..citizens.len().max(1));
                citizens.get(at).map(|citizen| citizen.id)
            })
            .collect();
        if entities.is_empty() {
            return None;
        }
        let (dx, dz) = (
            rng.random_range(-14.0..14.0_f32),
            rng.random_range(-14.0..14.0_f32),
        );
        let (x, z) = (town.position[0] + dx, town.position[2] + dz);
        if kind < 6 {
            let kinds = [
                BuildingType::Farm,
                BuildingType::LumberCamp,
                BuildingType::Barracks,
                BuildingType::Library,
            ];
            let steps = shared::GRID_STEPS as f32;
            return Some(GameCommand::Build {
                builders: entities,
                building_type: kinds[rng.random_range(0..kinds.len())],
                grid_x: (x * steps) as i32,
                grid_z: (z * steps) as i32,
            });
        }
        Some(GameCommand::Move {
            entities,
            target_x: x,
            target_z: z,
            facing: None,
        })
    }

    /// In the match: read, order, and do as the habit says, until `over`.
    /// Returns once the player is done.
    async fn play(
        &mut self,
        mut socket: Socket,
        pace: Option<&Mutex<Vec<Pace>>>,
        index: usize,
        mut over: watch::Receiver<bool>,
    ) {
        let tally = self.tally.clone();
        let mut next_order = Instant::now() + self.pause(0.5, 4.0);
        let mut act_at = Instant::now() + self.pause(20.0, 90.0);
        let mut last = Instant::now();
        let mut skip_gap = true;
        tally.playing.fetch_add(1, Ordering::Relaxed);
        loop {
            let frame = tokio::select! {
                frame = socket.next() => frame,
                _ = over.changed() => break,
            };
            let Some(Ok(frame)) = frame else {
                tally.dropped.fetch_add(1, Ordering::Relaxed);
                match self.back().await {
                    Some(fresh) => socket = fresh,
                    None => break,
                }
                skip_gap = true;
                continue;
            };
            let Message::Binary(frame) = frame else {
                continue;
            };
            tally.bytes.fetch_add(frame.len() as u64, Ordering::Relaxed);
            match protocol::decode::<ServerMessage>(&frame) {
                Ok(ServerMessage::Keyframe(world)) => {
                    self.world = Some(world);
                    skip_gap = true;
                }
                Ok(ServerMessage::Update(delta)) => {
                    let now = Instant::now();
                    let gap = now.duration_since(last).as_millis() as u64;
                    last = now;
                    tally.updates.fetch_add(1, Ordering::Relaxed);
                    if !std::mem::take(&mut skip_gap) && self.habit != Habit::Slow {
                        for (most, count) in [
                            (100, &tally.gaps_100),
                            (250, &tally.gaps_250),
                            (1000, &tally.gaps_1000),
                        ] {
                            if gap > most {
                                count.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        tally.worst_gap.fetch_max(gap, Ordering::Relaxed);
                    }
                    if let Some(world) = self.world.as_mut() {
                        protocol::apply(world, delta);
                        if let Some(pace) = pace {
                            pace.lock().unwrap()[index] = Pace {
                                tick: world.tick,
                                entities: world.entities.len(),
                            };
                        }
                    }
                }
                Ok(ServerMessage::MatchStarted { you, .. }) => self.me = you,
                Ok(ServerMessage::MatchEnded { .. }) | Err(_) => break,
                Ok(_) => {}
            }

            let now = Instant::now();
            if now >= next_order {
                next_order = now + self.pause(0.5, 4.0);
                if let Some(order) = self.order() {
                    tally.orders.fetch_add(1, Ordering::Relaxed);
                    if say(&mut socket, &ClientMessage::Command(order))
                        .await
                        .is_none()
                    {
                        continue;
                    }
                }
            }
            if now >= act_at {
                act_at = now + self.pause(20.0, 90.0);
                match self.habit {
                    Habit::Steady => {}
                    Habit::Slow => {
                        let pause = self.pause(1.0, 8.0);
                        tokio::time::sleep(pause).await;
                    }
                    Habit::Vanishes => {
                        drop(socket);
                        let pause = self.pause(1.0, 20.0);
                        tokio::time::sleep(pause).await;
                        match self.back().await {
                            Some(fresh) => socket = fresh,
                            None => break,
                        }
                        tally.came_back.fetch_add(1, Ordering::Relaxed);
                        skip_gap = true;
                    }
                    Habit::Leaves => {
                        let _ = say(&mut socket, &ClientMessage::LeaveLobby).await;
                        break;
                    }
                }
            }
        }
        tally.playing.fetch_sub(1, Ordering::Relaxed);
    }

    /// A new connection to the seat this player holds, trying as the game
    /// does.
    async fn back(&mut self) -> Option<Socket> {
        for _ in 0..30 {
            if let Some(mut socket) = self.connect().await {
                if let Some(ServerMessage::Welcome { resumed, .. }) = hear(&mut socket).await {
                    return resumed.then_some(socket);
                }
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        None
    }

    fn pause(&mut self, least: f64, most: f64) -> Duration {
        Duration::from_secs_f64(self.rng.random_range(least..most))
    }
}

async fn say(socket: &mut Socket, message: &ClientMessage) -> Option<()> {
    let frame = Message::binary(protocol::encode(message));
    socket.send(frame).await.ok()
}

async fn hear(socket: &mut Socket) -> Option<ServerMessage> {
    loop {
        match socket.next().await? {
            Ok(Message::Binary(frame)) => return protocol::decode(&frame).ok(),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

/// One player from the first connection to the last.
async fn attend(
    mut player: Player,
    seats: u8,
    computers: u8,
    host: bool,
    code: Arc<watch::Sender<Option<LobbyCode>>>,
    pace: Arc<Mutex<Vec<Pace>>>,
    index: usize,
    over: watch::Receiver<bool>,
) {
    let Some(mut socket) = player.connect().await else {
        player.tally.refused.fetch_add(1, Ordering::Relaxed);
        return;
    };
    let Some(ServerMessage::Welcome { session, .. }) = hear(&mut socket).await else {
        player.tally.refused.fetch_add(1, Ordering::Relaxed);
        return;
    };
    player.session = Some(session);
    let first = if host {
        ClientMessage::CreateLobby {
            name: String::new(),
            public: false,
            settings: LobbySettings {
                map: MapKind::ALL[index % MapKind::ALL.len()],
                ai_opponents: computers,
                difficulty: level(),
                ..LobbySettings::default()
            },
        }
    } else {
        let mut code = code.subscribe();
        let Ok(code) = code
            .wait_for(Option::is_some)
            .await
            .map(|code| code.clone())
        else {
            return;
        };
        ClientMessage::JoinLobby {
            code: code.expect("waited for one"),
        }
    };
    if say(&mut socket, &first).await.is_none() {
        return;
    }
    let mut asked = false;
    while let Some(message) = hear(&mut socket).await {
        match message {
            ServerMessage::LobbyState { lobby, you } => {
                player.me = you;
                if host {
                    code.send_replace(Some(lobby.code.clone()));
                }
                if host && !asked && lobby.seats.len() >= usize::from(seats) {
                    asked = true;
                    if say(&mut socket, &ClientMessage::StartMatch).await.is_none() {
                        return;
                    }
                }
            }
            ServerMessage::MatchStarted { you, .. } => {
                player.me = you;
                if host {
                    player.tally.begun.fetch_add(1, Ordering::Relaxed);
                }
                let pace = host.then_some(&*pace);
                player.play(socket, pace, index, over).await;
                return;
            }
            ServerMessage::Error { code, message } => {
                player.tally.refused.fetch_add(1, Ordering::Relaxed);
                println!("match {index}: refused ({code:?}): {message}");
                return;
            }
            _ => {}
        }
    }
}

/// Opens `LOAD_MATCHES` matches, one every `LOAD_EVERY` seconds, and says
/// every `LOAD_REPORT` seconds how they and the server are doing.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "takes minutes, and the machine to itself"]
async fn matches_at_once() {
    let matches: usize = setting("LOAD_MATCHES", 10);
    let every: f64 = setting("LOAD_EVERY", 0.25);
    let minutes: f64 = setting("LOAD_MINUTES", 3.0);
    let report: f64 = setting("LOAD_REPORT", 30.0);
    if let Ok(cpus) = std::env::var("LOAD_OWN_CPUS") {
        // Keep the players off the server's processors.
        let _ = Command::new("taskset")
            .args(["-acp", &cpus, &std::process::id().to_string()])
            .stdout(Stdio::null())
            .status();
    }
    let server = Server::start(matches).await;
    let tally = Arc::new(Tally::default());
    let start = Pace {
        tick: 0,
        entities: 0,
    };
    let pace = Arc::new(Mutex::new(vec![start; matches]));
    let (stop, over) = watch::channel(false);
    let mix = mix();
    println!(
        "{matches} matches, {} humans and {} computers in every {}, {:?} computers",
        mix.iter()
            .map(|(humans, _)| u32::from(*humans))
            .sum::<u32>(),
        mix.iter().map(|(_, ai)| u32::from(*ai)).sum::<u32>(),
        mix.len(),
        level()
    );

    let addr = server.addr;
    let mut players = tokio::task::JoinSet::new();
    for index in 0..matches {
        let (humans, computers) = mix[index % mix.len()];
        let code = Arc::new(watch::channel(None).0);
        for seat in 0..humans {
            let mut rng = StdRng::seed_from_u64((index * 8 + usize::from(seat)) as u64);
            let habit = match rng.random_range(0..100) {
                // The host stays, to say how the match gets on.
                _ if seat == 0 => Habit::Steady,
                0..=9 => Habit::Slow,
                10..=17 => Habit::Vanishes,
                18..=20 => Habit::Leaves,
                _ => Habit::Steady,
            };
            let player = Player {
                addr,
                rng,
                habit,
                session: None,
                me: PlayerId(0),
                world: None,
                tally: tally.clone(),
            };
            let (code, pace, over) = (code.clone(), pace.clone(), over.clone());
            let wait = Duration::from_secs_f64(every * index as f64);
            players.spawn(async move {
                tokio::time::sleep(wait).await;
                attend(
                    player,
                    humans,
                    computers,
                    seat == 0,
                    code,
                    pace,
                    index,
                    over,
                )
                .await;
            });
        }
    }

    let began = Instant::now();
    let (mut before, mut at) = (server.used(), Instant::now());
    let mut ticks_before: Vec<u64> = vec![0; matches];
    while began.elapsed().as_secs_f64() < minutes * 60.0 {
        tokio::time::sleep(Duration::from_secs_f64(report)).await;
        let (used, now) = (server.used(), Instant::now());
        let seconds = now.duration_since(at).as_secs_f64();
        let seen = pace.lock().unwrap().clone();
        // Those that were running all this time.
        let mut speeds: Vec<f64> = seen
            .iter()
            .zip(&ticks_before)
            .filter(|(now, before)| **before > 0 && now.tick > **before)
            .map(|(now, before)| (now.tick - before) as f64 / seconds)
            .collect();
        speeds.sort_by(f64::total_cmp);
        let mean = speeds.iter().sum::<f64>() / speeds.len().max(1) as f64;
        let take = |count: &AtomicU64| count.swap(0, Ordering::Relaxed);
        let (bytes, updates) = (take(&tally.bytes), take(&tally.updates));
        let playing = tally.playing.load(Ordering::Relaxed);
        println!(
            "{:>5.0} s | {:>3} matches {:>4} players {:>6} entities | server {:.2} cpus (matches {:.2}) {:>5.0} MB | \
             ticks a second: mean {:.2}, slowest {:.2} | waits over 100 ms {}, 250 ms {}, 1 s {}, longest {} ms | \
             {:.0} kB/s out, {:.2} kB/s a player, {:.0} orders/s | dropped {}, back {}, refused {}",
            began.elapsed().as_secs_f64(),
            speeds.len(),
            playing,
            seen.iter().map(|pace| pace.entities).sum::<usize>(),
            (used.0 - before.0) / seconds,
            (used.1 - before.1) / seconds,
            used.2,
            mean,
            speeds.first().copied().unwrap_or(0.0),
            take(&tally.gaps_100),
            take(&tally.gaps_250),
            take(&tally.gaps_1000),
            take(&tally.worst_gap),
            bytes as f64 / seconds / 1e3,
            // Twenty updates a second are one player's.
            bytes as f64 / (updates as f64 / 20.0).max(1.0) / 1e3,
            take(&tally.orders) as f64 / seconds,
            tally.dropped.load(Ordering::Relaxed),
            tally.came_back.load(Ordering::Relaxed),
            tally.refused.load(Ordering::Relaxed),
        );
        ticks_before = seen.iter().map(|pace| pace.tick).collect();
        (before, at) = (used, now);
    }
    let _ = stop.send(true);
    while players.join_next().await.is_some() {}
    tokio::time::sleep(Duration::from_secs(3)).await;
    println!("everyone gone: {:.0} MB", server.used().2);
}

/// Memory this process holds, in megabytes (Linux only).
fn held() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.split_whitespace().next()?.parse::<f64>().ok())
        .unwrap_or(0.0)
        / 1024.0
}

/// Plays a match between computers as fast as it goes, doing what a match
/// thread does after every tick, and says what each five minutes of it cost.
#[test]
#[ignore = "takes minutes, and the machine to itself"]
fn a_match_by_the_minute() {
    let players: u8 = setting("LOAD_PLAYERS", 4);
    let minutes: u64 = setting("LOAD_MINUTES", 60);
    let seed: u64 = setting("LOAD_SEED", 1);
    let map: usize = setting("LOAD_MAP", 0);
    let mut setup = SkirmishSetup::against_ai(players.clamp(2, 8) - 1, level());
    setup.map = MapKind::ALL[map % MapKind::ALL.len()];
    // Nobody is out before their last city is, so the match goes on.
    setup.victory = shared::VictoryCondition::Conquest;
    let before = held();
    let (mut runtime, _) = sim::SimRuntime::start_match(20, seed, &setup);
    runtime.capture_snapshot();
    let mut world = runtime.get_snapshot().cloned().unwrap();
    let mut recorder = record::Recorder::start(
        record::Setup {
            id: protocol::history::MatchId::from_random(7),
            started_at: 0,
            seed,
            tick_rate: 20,
            setup: &setup,
            humans: &[],
            ages: record::age_order(runtime.tech_tree()),
            keep_after: 0,
        },
        &world,
        None,
    );
    println!(
        "{players} players ({:?}), {:?}, seed {seed}: {:.1} MB to begin with",
        setup.difficulty,
        setup.map,
        held() - before
    );
    let each = 5 * 60 * 20;
    let mut steps: Vec<f64> = Vec::new();
    let (mut after, mut bytes) = (0.0, 0usize);
    while world.tick < minutes * 60 * 20 {
        let from = Instant::now();
        runtime.step();
        let stepped = Instant::now();
        let next = runtime.get_snapshot().expect("a snapshot a tick");
        recorder.tick(next);
        let mut delta = protocol::diff(&world, next);
        if next.tick % 20 == 0 {
            delta.hash = Some(next.compute_hash());
        }
        world = next.clone();
        bytes += protocol::encode(&ServerMessage::Update(delta)).len();
        after += stepped.elapsed().as_secs_f64() * 1e3;
        steps.push(stepped.duration_since(from).as_secs_f64() * 1e3);
        if world.tick % each == 0 {
            let ticks = steps.len() as f64;
            let mean = steps.iter().sum::<f64>() / ticks;
            steps.sort_by(f64::total_cmp);
            println!(
                "minute {:>3} | {:>5} entities | a tick {:.2} ms, 1 in 100 over {:.1}, worst {:.1}; the server's part {:.2} | \
                 {:.1}% of a processor | {:.2} kB/s a player, whole world {:.0} kB | {:.0} MB",
                world.tick / 1200,
                world.entities.len(),
                mean,
                steps[steps.len() * 99 / 100],
                steps[steps.len() - 1],
                after / ticks,
                (mean + after / ticks) * 20.0 / 10.0,
                bytes as f64 / ticks * 20.0 / 1e3,
                protocol::encode(&ServerMessage::Keyframe(world.clone())).len() as f64 / 1e3,
                held() - before
            );
            steps.clear();
            (after, bytes) = (0.0, 0);
        }
    }
}
