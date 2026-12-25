//! What an online match is like when the line is bad, and when it breaks.
//!
//! A real server, the game's own client code without a window, and between
//! the two a line that can be made as bad as one likes ([`Proxy`]). It all
//! runs in real time, so none of it is part of the usual run:
//!
//! ```text
//! cargo test -p client -- net::line --ignored --nocapture --test-threads 3
//! ```
//!
//! Every test prints lines that begin with `LINE`: what the player would
//! have seen. The server is the one in this workspace, built when the first
//! test asks for it, or the program `RISE_SERVER_BIN` names.

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use protocol::ClientMessage;
use shared::{EntityId, EntityType, GameCommand, PlayerId, UnitType};

use super::{NetClient, NetPlugin, Status};
use crate::game_state::{GameSetupData, GameState};
use crate::input::SelectionState;
use crate::session::{MatchRoster, SimSession};

/// Seconds a tick takes.
const STEP: f64 = 0.05;
/// Seconds between two frames.
const FRAME: f64 = 1.0 / 60.0;

// ---------------------------------------------------------------- the line

/// What the line does to all that crosses it, either way.
#[derive(Clone, Copy, Default)]
struct Line {
    /// How long everything takes, in milliseconds.
    delay: u64,
    /// And at most so much longer, by chance. Nothing overtakes anything, as
    /// on a TCP connection.
    jitter: u64,
    /// Bytes a second it lets through each way; 0 for as many as there are.
    rate: u64,
}

#[derive(Default)]
struct Wire {
    line: Mutex<Line>,
    /// Nothing passes until then, on any connection.
    held: Mutex<Option<Instant>>,
    /// Connections made before this one's number are dead: nothing passes
    /// and nobody is told.
    dead_below: AtomicU64,
    /// New connections are hung up on.
    refuse: AtomicBool,
    /// New connections are taken and never answered.
    swallow: AtomicBool,
    /// Bytes that reached the client.
    down: AtomicU64,
    open: Mutex<Vec<TcpStream>>,
}

/// Stands between the clients and the server.
struct Proxy {
    addr: SocketAddr,
    wire: Arc<Wire>,
    made: Arc<AtomicU64>,
}

impl Proxy {
    fn to(server: SocketAddr, line: Line) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let wire = Arc::new(Wire {
            line: Mutex::new(line),
            ..Wire::default()
        });
        let made = Arc::new(AtomicU64::new(0));
        let (shared, count) = (wire.clone(), made.clone());
        std::thread::spawn(move || {
            let mut kept = Vec::new();
            for client in listener.incoming().map_while(Result::ok) {
                if shared.refuse.load(SeqCst) {
                    continue;
                }
                if shared.swallow.load(SeqCst) {
                    kept.push(client);
                    continue;
                }
                let Ok(far) = TcpStream::connect(server) else {
                    continue;
                };
                let number = count.fetch_add(1, SeqCst);
                for end in [&client, &far] {
                    end.set_nodelay(true).unwrap();
                    shared.open.lock().unwrap().push(end.try_clone().unwrap());
                }
                let ends = (client.try_clone().unwrap(), far.try_clone().unwrap());
                carry(shared.clone(), number, far, client, true);
                carry(shared.clone(), number, ends.0, ends.1, false);
            }
        });
        Self { addr, wire, made }
    }

    fn url(&self) -> String {
        format!("ws://{}/ws", self.addr)
    }

    /// Let nothing through for so long. It all comes at once afterwards.
    fn hold(&self, seconds: f64) {
        *self.wire.held.lock().unwrap() = Some(Instant::now() + Duration::from_secs_f64(seconds));
    }

    /// Every connection there is ends, and both ends are told.
    fn cut(&self) {
        for end in self.wire.open.lock().unwrap().drain(..) {
            let _ = end.shutdown(Shutdown::Both);
        }
    }

    /// Every connection there is goes dead, and nobody is told: the network
    /// the client was on is gone.
    fn vanish(&self) {
        self.wire.dead_below.store(self.made.load(SeqCst), SeqCst);
    }

    fn down(&self) -> u64 {
        self.wire.down.load(SeqCst)
    }
}

/// Carry what `from` says to `to`, as the line has it.
fn carry(wire: Arc<Wire>, number: u64, mut from: TcpStream, mut to: TcpStream, down: bool) {
    // As much as a line has under way before it takes no more.
    let (tx, rx) = mpsc::sync_channel::<(Instant, Vec<u8>)>(64);
    let taken = wire.clone();
    std::thread::spawn(move || {
        let mut chance = number * 2 + u64::from(down) + 1;
        let mut buffer = [0; 1400];
        loop {
            let read = match from.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => read,
            };
            let line = *taken.line.lock().unwrap();
            chance = chance
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let extra = (chance >> 33) % (line.jitter + 1);
            let due = Instant::now() + Duration::from_millis(line.delay + extra);
            if tx.send((due, buffer[..read].to_vec())).is_err() {
                break;
            }
        }
    });
    std::thread::spawn(move || {
        while let Ok((due, bytes)) = rx.recv() {
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            loop {
                let until = *wire.held.lock().unwrap();
                match until.map(|until| until.saturating_duration_since(Instant::now())) {
                    Some(wait) if !wait.is_zero() => {
                        std::thread::sleep(wait.min(Duration::from_millis(5)))
                    }
                    _ => break,
                }
            }
            if wire.dead_below.load(SeqCst) > number {
                // Kept open for as long as the test runs, and mute.
                std::mem::forget((to, rx));
                return;
            }
            let rate = wire.line.lock().unwrap().rate;
            if rate > 0 {
                std::thread::sleep(Duration::from_secs_f64(bytes.len() as f64 / rate as f64));
            }
            if to.write_all(&bytes).is_err() {
                return;
            }
            if down {
                wire.down.fetch_add(bytes.len() as u64, SeqCst);
            }
        }
        let _ = to.shutdown(Shutdown::Both);
    });
}

// -------------------------------------------------------------- the server

struct Server {
    child: Child,
    addr: SocketAddr,
    grace: u32,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn program() -> &'static std::path::Path {
    static PROGRAM: OnceLock<std::path::PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| {
        if let Ok(path) = std::env::var("RISE_SERVER_BIN") {
            return path.into();
        }
        let built = Command::new(env!("CARGO"))
            .args(["build", "-p", "rise-server", "--bin", "rise-server"])
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
            .status()
            .expect("cargo runs");
        assert!(built.success(), "the server builds");
        // Cargo leaves it in a folder that this test lies somewhere in.
        let name = format!("rise-server{}", std::env::consts::EXE_SUFFIX);
        let test = std::env::current_exe().unwrap();
        let mut places = test.ancestors().map(|folder| folder.join(&name));
        places.find(|place| place.is_file()).expect("its program")
    })
}

impl Server {
    /// `grace`: seconds a dropped player's seat is held.
    fn start(grace: u32) -> Self {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = free.local_addr().unwrap();
        drop(free);
        Self::at(addr, grace)
    }

    fn at(addr: SocketAddr, grace: u32) -> Self {
        let child = Command::new(program())
            .env("BIND", "127.0.0.1")
            .env("PORT", addr.port().to_string())
            .env("RECONNECT_GRACE_SECS", grace.to_string())
            .env("RUST_LOG", "warn")
            .env_remove("DATABASE_URL")
            .stdout(Stdio::null())
            .spawn()
            .expect("the server starts");
        let began = Instant::now();
        while TcpStream::connect(addr).is_err() {
            assert!(began.elapsed().as_secs() < 20, "the server answers");
            std::thread::sleep(Duration::from_millis(20));
        }
        Self { child, addr, grace }
    }

    /// Stop it as its host does before starting a new version, or let it
    /// crash, and have a new one there after `seconds`.
    fn restart(&mut self, politely: bool, seconds: f64) {
        if politely {
            let id = self.child.id().to_string();
            Command::new("kill").args(["-TERM", &id]).status().unwrap();
        } else {
            self.child.kill().unwrap();
        }
        let (addr, grace) = (self.addr, self.grace);
        let _ = self.child.wait();
        std::thread::sleep(Duration::from_secs_f64(seconds));
        *self = Self::at(addr, grace);
    }
}

// -------------------------------------------------------------- the player

/// What one frame showed.
#[derive(Clone, Copy)]
struct Frame {
    /// When, in seconds since the player was made.
    at: f64,
    /// Which moment of the match, in ticks.
    picture: f64,
    /// Seconds it took to work out.
    cost: f64,
    /// The warning about the connection was up.
    warned: bool,
}

struct Player {
    app: App,
    began: Instant,
    next: Instant,
    frames: Vec<Frame>,
}

impl Player {
    /// The game with nothing but what an online match touches.
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<GameState>()
            .init_resource::<MatchRoster>()
            .init_resource::<GameSetupData>()
            .init_resource::<SelectionState>()
            .init_resource::<crate::render::MatchArtLoading>()
            .init_resource::<crate::ui::Tips>()
            .insert_resource(sim::load_empire_data())
            .insert_non_send(SimSession::default())
            .init_resource::<crate::history::MatchRecord>()
            .insert_resource(crate::account::Account::load_or_make())
            .init_resource::<crate::telemetry::Telemetry>()
            .add_plugins(NetPlugin)
            .add_systems(
                Update,
                crate::session::drive_sim.run_if(in_state(GameState::InGame)),
            );
        app.update();
        let now = Instant::now();
        Self {
            app,
            began: now,
            next: now,
            frames: Vec::new(),
        }
    }

    fn net(&self) -> &NetClient {
        self.app.world().non_send::<NetClient>()
    }

    fn session(&self) -> &SimSession {
        self.app.world().non_send::<SimSession>()
    }

    fn state(&self) -> GameState {
        self.app
            .world()
            .resource::<State<GameState>>()
            .get()
            .clone()
    }

    fn send(&mut self, message: ClientMessage) {
        self.app
            .world_mut()
            .non_send_mut::<NetClient>()
            .send(message);
    }

    fn order(&mut self, command: GameCommand) {
        self.app
            .world_mut()
            .non_send_mut::<SimSession>()
            .enqueue(command);
    }

    fn now(&self) -> f64 {
        self.began.elapsed().as_secs_f64()
    }

    fn frame(&mut self) {
        std::thread::sleep(self.next.saturating_duration_since(Instant::now()));
        self.next = self.next.max(Instant::now()) + Duration::from_secs_f64(FRAME);
        let began = Instant::now();
        self.app.update();
        let cost = began.elapsed().as_secs_f64();
        let session = self.session();
        let tick = session.tick();
        let before = session.previous.as_ref().map_or(tick, |world| world.tick);
        let picture = before as f64 + f64::from(session.alpha) * (tick - before) as f64;
        self.frames.push(Frame {
            at: began.duration_since(self.began).as_secs_f64(),
            picture,
            cost,
            warned: self.net().reconnecting(),
        });
    }

    fn play(&mut self, seconds: f64) {
        let until = self.now() + seconds;
        while self.now() < until {
            self.frame();
        }
    }

    /// Run frames until `done`, for at most `seconds`. How long it took.
    fn until(&mut self, seconds: f64, done: impl Fn(&Self) -> bool) -> Option<f64> {
        let began = self.now();
        while !done(self) {
            if self.now() - began > seconds {
                return None;
            }
            self.frame();
        }
        Some(self.now() - began)
    }

    fn connect(&mut self, url: &str, name: &str) {
        self.app
            .world_mut()
            .non_send_mut::<NetClient>()
            .connect(url, name);
        self.until(20.0, |p| p.net().status == Status::Online)
            .expect("connects");
    }

    /// Open a lobby and begin its match, with whoever `friend` is.
    fn host(url: &str, friend: Option<&mut Player>) -> Self {
        let mut ada = Self::new();
        ada.connect(url, "Ada");
        ada.send(ClientMessage::CreateLobby {
            name: "Line".to_owned(),
            public: false,
            settings: protocol::LobbySettings {
                map: shared::MapKind::Open,
                ai_opponents: 1,
                ..Default::default()
            },
        });
        ada.until(20.0, |p| p.net().lobby.is_some())
            .expect("a lobby");
        if let Some(ben) = friend {
            let code = ada.net().lobby.as_ref().unwrap().code.clone();
            ben.send(ClientMessage::JoinLobby { code });
            ben.until(20.0, |p| p.net().lobby.is_some()).expect("joins");
        }
        ada.send(ClientMessage::StartMatch);
        ada.until(40.0, Self::playing).expect("a match");
        ada
    }

    fn playing(&self) -> bool {
        self.session().current.is_some() && self.state() == GameState::InGame
    }

    /// Where `unit` is drawn.
    fn drawn(&self, unit: EntityId) -> Option<Vec2> {
        let session = self.session();
        let at = |world: &shared::WorldSnapshot| {
            let found = world.entities.iter().find(|entity| entity.id == unit)?;
            Some(Vec2::new(found.position[0], found.position[2]))
        };
        let now = at(session.current.as_ref()?)?;
        let before = session.previous.as_ref().and_then(at).unwrap_or(now);
        Some(before.lerp(now, session.alpha))
    }

    fn citizen(&self) -> EntityId {
        let session = self.session();
        let world = session.current.as_ref().unwrap();
        world
            .entities
            .iter()
            .find(|entity| {
                entity.owner == Some(session.player)
                    && entity.entity_type == EntityType::Unit(UnitType::Citizen)
            })
            .unwrap()
            .id
    }

    /// Order `unit` to a place `by` tiles along x from `home`.
    fn walk(&mut self, unit: EntityId, home: Vec2, by: f32) {
        self.order(GameCommand::Move {
            entities: vec![unit],
            target_x: home.x + by,
            target_z: home.y,
            facing: None,
        });
    }

    /// Give `count` orders one after the other to someone who stands still.
    /// How long it took each time until the unit was seen to move, in ms.
    fn answers(&mut self, count: usize) -> Vec<f64> {
        let unit = self.citizen();
        let home = self.drawn(unit).unwrap();
        let mut took = Vec::new();
        for turn in 0..count {
            // Until nothing has moved for a third of a second.
            let (mut at, mut since) = (self.drawn(unit), self.now());
            let patience = self.now() + 8.0;
            while self.now() - since < 0.35 && self.now() < patience {
                self.frame();
                if self.drawn(unit) != at {
                    (at, since) = (self.drawn(unit), self.now());
                }
            }
            self.walk(unit, home, if turn % 2 == 0 { -2.0 } else { 0.0 });
            let moved = self.until(5.0, |p| p.drawn(unit) != at);
            took.extend(moved.map(|seconds| seconds * 1000.0));
        }
        took.sort_by(f64::total_cmp);
        took
    }

    fn since(&self, at: f64) -> &[Frame] {
        &self.frames[self.frames.partition_point(|frame| frame.at < at)..]
    }
}

/// How evenly the picture ran over `frames`.
fn evenly(frames: &[Frame]) -> String {
    let (mut stood, mut longest, mut here) = (0.0, 0.0f64, 0.0);
    let (mut jumps, mut farthest, mut off) = (0, 0.0f64, 0.0);
    let whole = frames.last().unwrap().at - frames[0].at;
    for pair in frames.windows(2) {
        let time = pair[1].at - pair[0].at;
        let moved = pair[1].picture - pair[0].picture;
        let due = time / STEP;
        off += (moved - due).abs();
        if moved < due * 0.1 {
            stood += time;
            here += time;
            longest = longest.max(here);
        } else {
            here = 0.0;
        }
        if moved - due > 0.6 {
            jumps += 1;
        }
        farthest = farthest.max(moved - due);
    }
    let ticks = frames.last().unwrap().picture - frames[0].picture;
    format!(
        "still {:4.1}% of the time, longest {:4.0} ms | {:5.1} jumps a minute, farthest {:4.1} ticks | unevenness {:4.1}% | {:4.1} ticks a second",
        100.0 * stood / whole,
        longest * 1000.0,
        jumps as f64 * 60.0 / whole,
        farthest,
        100.0 * off * STEP / whole,
        ticks / whole,
    )
}

/// How evenly the picture runs on a line that holds.
mod picture {
    use super::*;

    fn played_on(name: &str, line: Line) {
        let server = Server::start(300);
        let proxy = Proxy::to(server.addr, line);
        let mut ada = Player::host(&proxy.url(), None);
        ada.play(4.0);
        let took = ada.answers(9);
        let (from, bytes) = (ada.now(), proxy.down());
        ada.play(20.0);
        let rate = (proxy.down() - bytes) as f64 / 20_000.0;
        let resyncs = proxy.made.load(SeqCst) - 1;
        println!(
        "LINE {name:<22} | order to move {:4.0} ms (worst {:4.0}) | {} | {rate:4.1} kB/s | {resyncs} new connections",
        took[took.len() / 2],
        took[took.len() - 1],
        evenly(ada.since(from)),
    );
    }

    macro_rules! lines {
    ($($test:ident: $name:literal, $delay:literal, $jitter:literal, $rate:literal;)*) => {$(
        #[test]
        #[ignore = "real time, with a server of its own"]
        fn $test() {
            played_on($name, Line { delay: $delay, jitter: $jitter, rate: $rate });
        }
    )*};
}

    lines! {
        a_good_line: "none", 0, 0, 0;
        fifty_ms: "50 ms", 50, 0, 0;
        a_hundred_and_fifty_ms: "150 ms", 150, 0, 0;
        four_hundred_ms: "400 ms", 400, 0, 0;
        a_little_jitter: "50 ms + up to 20", 50, 20, 0;
        jitter: "50 ms + up to 60", 50, 60, 0;
        much_jitter: "150 ms + up to 150", 150, 150, 0;
        a_narrow_line: "256 kbit/s, 50 ms", 50, 0, 32_000;
    }
}

/// What becomes of a match whose line doesn't.
mod broken {
    use super::*;

    /// Something befell the line: how the player got over it. `line_back` is when
    /// it was well again, by the player's clock.
    fn got_over(
        name: &str,
        ada: &mut Player,
        proxy: &Proxy,
        began: f64,
        line_back: f64,
        start: u64,
    ) {
        let bytes = proxy.down();
        // The tick the server is at by now, give or take a few.
        let due = |p: &Player| start as f64 + (p.now() - began) / STEP;
        let limit = 60.0;
        let back = ada.until(limit, |p| {
            p.playing() && p.session().tick() as f64 > due(p) - 12.0
        });
        let back = back.map(|_| ada.now() - line_back);
        ada.play(1.0);
        let frames = ada.since(began);
        let warned = frames.iter().find(|f| f.warned).map(|f| f.at - began);
        let worst = frames.iter().map(|f| f.cost).fold(0.0, f64::max);
        let seconds = |at: Option<f64>| at.map_or("never".to_owned(), |at| format!("{at:.1} s"));
        println!(
        "LINE {name:<34} | told after {:>7} | back in the match {:>7} after the line was | fetched {:4.0} kB | longest frame {:5.0} ms | {:?}, says {:?}",
        seconds(warned),
        seconds(back),
        (proxy.down() - bytes) as f64 / 1000.0,
        worst * 1000.0,
        ada.state(),
        ada.net().notice,
    );
    }

    /// Someone to order about, and where they stand.
    fn someone(ada: &Player) -> (EntityId, Vec2) {
        let unit = ada.citizen();
        (unit, ada.drawn(unit).unwrap())
    }

    fn held_back(seconds: f64) {
        let server = Server::start(300);
        let proxy = Proxy::to(
            server.addr,
            Line {
                delay: 25,
                ..Line::default()
            },
        );
        let mut ada = Player::host(&proxy.url(), None);
        ada.play(4.0);
        let (unit, home) = someone(&ada);
        let (began, start) = (ada.now(), ada.session().tick());
        proxy.hold(seconds);
        ada.play(seconds * 0.8);
        ada.walk(unit, home, -4.0);
        ada.play(seconds * 0.2);
        let back = ada.now();
        let name = format!("held back for {seconds} s");
        got_over(&name, &mut ada, &proxy, began, back, start);
        ada.play(2.0);
        let went = ada.drawn(unit).map_or(0.0, |at| at.distance(home));
        println!("LINE {name:<34} | an order given meanwhile: went {went:.1} tiles");
    }

    #[test]
    #[ignore = "real time, with a server of its own"]
    fn held_back_for_two_seconds() {
        held_back(2.0);
    }

    #[test]
    #[ignore = "real time, with a server of its own"]
    fn held_back_for_ten_seconds() {
        held_back(10.0);
    }

    #[test]
    #[ignore = "real time, with a server of its own"]
    fn held_back_for_a_minute() {
        held_back(60.0);
    }

    /// The connection ends, and for `seconds` there is no other to be had.
    fn cut_off(seconds: f64) {
        let server = Server::start(300);
        let proxy = Proxy::to(
            server.addr,
            Line {
                delay: 25,
                ..Line::default()
            },
        );
        let mut ada = Player::host(&proxy.url(), None);
        ada.play(4.0);
        let (unit, home) = someone(&ada);
        let (began, start) = (ada.now(), ada.session().tick());
        proxy.wire.refuse.store(seconds > 0.0, SeqCst);
        proxy.cut();
        ada.play((seconds * 0.8).max(0.5));
        ada.walk(unit, home, -4.0);
        ada.play(seconds * 0.2);
        proxy.wire.refuse.store(false, SeqCst);
        let back = began + seconds;
        let name = format!("cut, no other for {seconds} s");
        got_over(&name, &mut ada, &proxy, began, back, start);
        ada.play(2.0);
        let went = ada.drawn(unit).map_or(0.0, |at| at.distance(home));
        println!("LINE {name:<34} | an order given meanwhile: went {went:.1} tiles");
    }

    #[test]
    #[ignore = "real time, with a server of its own"]
    fn cut_off_for_a_moment() {
        cut_off(0.0);
    }

    #[test]
    #[ignore = "real time, with a server of its own"]
    fn cut_off_for_twenty_seconds() {
        cut_off(20.0);
    }

    /// From one network to another: the old connection is dead and says nothing,
    /// and for `seconds` a new one gets no answer either. With `asleep` no frame
    /// is drawn meanwhile (the lid is shut).
    fn elsewhere(name: &str, seconds: f64, asleep: bool) {
        let server = Server::start(300);
        let proxy = Proxy::to(
            server.addr,
            Line {
                delay: 25,
                ..Line::default()
            },
        );
        let good = Proxy::to(
            server.addr,
            Line {
                delay: 25,
                ..Line::default()
            },
        );
        let mut ben = Player::new();
        ben.connect(&good.url(), "Ben");
        let mut ada = Player::host(&proxy.url(), Some(&mut ben));
        ben.until(40.0, Player::playing).expect("a match");
        ada.play(4.0);
        let (began, start) = (ada.now(), ada.session().tick());
        proxy.vanish();
        proxy.wire.swallow.store(true, SeqCst);
        if asleep {
            std::thread::sleep(Duration::from_secs_f64(seconds));
        } else {
            ada.play(seconds);
        }
        proxy.wire.swallow.store(false, SeqCst);
        let back = ada.now();
        got_over(name, &mut ada, &proxy, began, back, start);
        // What the other one was told of it meanwhile.
        ben.play(0.5);
        let told = |p: &Player| {
            let lobby = p.net().lobby.as_ref().unwrap();
            lobby
                .seats
                .iter()
                .map(|seat| seat.connected)
                .collect::<Vec<_>>()
        };
        println!(
            "LINE {name:<34} | the other sees {:?}, reads {:?}",
            told(&ben),
            ben.net()
                .chat
                .iter()
                .map(|line| &line.text)
                .collect::<Vec<_>>(),
        );
    }

    #[test]
    #[ignore = "real time, with a server of its own"]
    fn from_one_network_to_another() {
        elsewhere("another network, 3 s between", 3.0, false);
    }

    #[test]
    #[ignore = "real time, with a server of its own"]
    fn the_lid_is_shut_for_a_minute() {
        elsewhere("lid shut for 60 s", 60.0, true);
    }

    /// The browser stops drawing a tab in the background, but what the server
    /// sends goes on arriving.
    #[test]
    #[ignore = "real time, with a server of its own"]
    fn a_tab_in_the_background() {
        let server = Server::start(300);
        let proxy = Proxy::to(
            server.addr,
            Line {
                delay: 25,
                ..Line::default()
            },
        );
        let mut ada = Player::host(&proxy.url(), None);
        ada.play(4.0);
        let (began, start) = (ada.now(), ada.session().tick());
        std::thread::sleep(Duration::from_secs(90));
        let back = ada.now();
        got_over("tab hidden for 90 s", &mut ada, &proxy, began, back, start);
    }

    /// The server is stopped (or crashes) under a match and is there again three
    /// seconds later.
    fn restarted(name: &str, politely: bool) {
        let mut server = Server::start(300);
        let proxy = Proxy::to(
            server.addr,
            Line {
                delay: 25,
                ..Line::default()
            },
        );
        let mut ada = Player::host(&proxy.url(), None);
        ada.play(4.0);
        let began = ada.now();
        let restart = std::thread::spawn(move || {
            server.restart(politely, 3.0);
            server
        });
        let mut said = Vec::new();
        while ada.now() - began < 14.0 {
            ada.frame();
            let now = (
                ada.state(),
                ada.net().status,
                ada.net().reconnecting(),
                ada.net().notice.clone(),
            );
            if said.last().map(|(_, last)| last) != Some(&now) {
                said.push((ada.now() - began, now));
            }
        }
        for (at, (state, status, retrying, notice)) in said {
            println!("LINE {name:<24} | {at:4.1} s: {state:?}, {status:?}, retrying {retrying}, says {notice:?}");
        }
        drop(restart.join());
    }

    #[test]
    #[ignore = "real time, with a server of its own"]
    fn the_server_is_restarted() {
        restarted("server restarted", true);
    }

    #[test]
    #[ignore = "real time, with a server of its own"]
    fn the_server_crashes() {
        restarted("server crashed", false);
    }

    /// Someone who comes back once their seat is given up.
    #[test]
    #[ignore = "real time, with a server of its own"]
    fn too_late() {
        let server = Server::start(4);
        let proxy = Proxy::to(
            server.addr,
            Line {
                delay: 25,
                ..Line::default()
            },
        );
        let good = Proxy::to(
            server.addr,
            Line {
                delay: 25,
                ..Line::default()
            },
        );
        let mut ben = Player::new();
        ben.connect(&good.url(), "Ben");
        let mut ada = Player::host(&proxy.url(), Some(&mut ben));
        ben.until(40.0, Player::playing).expect("a match");
        ada.play(2.0);
        let (began, start) = (ada.now(), ada.session().tick());
        proxy.wire.refuse.store(true, SeqCst);
        proxy.cut();
        let mut seen = Vec::new();
        while ada.now() - began < 9.0 {
            ada.frame();
            ben.frame();
            let seats = ben.net().lobby.as_ref().map(|lobby| {
                let seats = lobby.seats.iter();
                seats
                    .map(|seat| (seat.name.clone(), seat.connected))
                    .collect::<Vec<_>>()
            });
            let said: Vec<String> = ben
                .net()
                .chat
                .iter()
                .map(|line| line.text.clone())
                .collect();
            let now = (seats, said);
            if seen.last().map(|(_, last)| last) != Some(&now) {
                seen.push((ada.now() - began, now));
            }
        }
        for (at, now) in seen {
            println!(
                "LINE seat held for 4 s, gone 9 s         | {at:4.1} s: the other sees {now:?}"
            );
        }
        proxy.wire.refuse.store(false, SeqCst);
        let back = ada.now();
        got_over(
            "seat held for 4 s, gone 9 s",
            &mut ada,
            &proxy,
            began,
            back,
            start,
        );
        assert_eq!(ada.session().player, PlayerId(1));
    }
}
