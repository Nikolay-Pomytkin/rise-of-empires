//! A multiplayer match's record for its players' histories: who played,
//! how it went, how it ended, and its replay.
//!
//! The recorder rides along on the match thread (`match_runner`) and never
//! holds it up: it only notes what happens, and hands what is to be kept to
//! the writer (`accounts::write`) over a channel. It changes nothing about
//! how a match plays.
//!
//! A match's row is written as it starts, so one the server never finishes
//! (it was killed) is still found, and marked unfinished, on the next start.
//! The rest is written once: when someone has won, or when the match stops
//! undecided. One that stops undecided in its first two minutes is not
//! kept.

use std::collections::BTreeMap;

use protocol::history::{Ending, MatchId, Outcome};
use protocol::replay::{Checkpoint, Order, Replay, HASH_EVERY_SECONDS, MAX_REPLAY_BYTES};
use protocol::SeatChoice;
use shared::figures::{figures, Figures, Timeline, TimelineBuilder};
use shared::{AgeId, GameCommand, PlayerId, PlayerStatus, SkirmishSetup, WorldSnapshot};
use tokio::sync::mpsc::UnboundedSender;

/// A match stopped undecided before this many seconds is not kept.
pub const KEEP_AFTER_SECONDS: u32 = 120;

/// The place of each age among the ages, from 1, by id.
pub type AgeOrder = BTreeMap<String, u8>;

/// An age's place in `ages`; 0 for one not known.
fn place(ages: &AgeOrder, age: &AgeId) -> u8 {
    ages.get(&age.0).copied().unwrap_or(0)
}

/// The ages' places, from the tech tree.
pub fn age_order(tree: &sim::data::TechTree) -> AgeOrder {
    tree.ages
        .iter()
        .map(|age| (age.id.clone(), u8::try_from(age.order).unwrap_or(u8::MAX)))
        .collect()
}
/// The most memory a match's orders may take while it is recorded, as
/// [`weight`] reckons it. A match past it goes on, but its replay is not
/// kept: the orders are let go of and no more are noted.
///
/// A replay is only checked against `MAX_REPLAY_BYTES` once the match is
/// over, and an order takes up to eight times its frame in memory (a list
/// of ids is a byte each on the wire, eight here), so a player sending the
/// largest orders the fastest the server lets them would otherwise fill
/// about half a megabyte a second for as long as the match lasts. This is
/// some 140,000 orders of the usual size: eight players giving one a
/// second for five hours.
pub const MOST_ORDER_BYTES: usize = 32 * 1024 * 1024;

/// About what an order takes in memory while it waits for the replay:
/// itself, and at most eight bytes for each byte it is on the wire.
fn weight(command: &GameCommand) -> usize {
    std::mem::size_of::<Order>() + 8 * protocol::encode(command).len()
}

/// How often a running match's length is written, so one the server never
/// finishes is kept with about how long it went on.
const PROGRESS_SECONDS: u32 = 60;

/// The SHA-256 of a device key: all the server keeps of one.
pub type KeyHash = [u8; 32];

/// Where the recorder hands what is to be kept.
pub type RecordSink = UnboundedSender<Record>;

/// What a match hands the writer.
#[derive(Debug)]
pub enum Record {
    /// A match began: its row, and its players'.
    Started(Box<Started>),
    /// How long it has gone on, and whether the developer console has
    /// changed something in it. Written as the match goes, so one the
    /// server never finishes is kept with both.
    Progress {
        id: MatchId,
        seconds: u32,
        console: bool,
    },
    /// It was decided, or it stopped: everything else.
    Finished(Box<Finished>),
    /// It stopped undecided before it was worth keeping.
    Discard { id: MatchId },
    /// Answered once everything handed over before it has been tried: for
    /// a server shutting down.
    Flush(tokio::sync::oneshot::Sender<()>),
}

/// A human seat as the match started.
#[derive(Debug, Clone)]
pub struct HumanSeat {
    pub player: PlayerId,
    pub name: String,
    /// The hash of the key their copy of the game sent, if it sent one.
    pub device: Option<KeyHash>,
    /// `web` or `desktop`.
    pub platform: &'static str,
    pub choice: SeatChoice,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    pub id: MatchId,
    /// Seconds since 1970.
    pub started_at: i64,
    pub game_version: String,
    pub protocol_version: u16,
    pub map: String,
    pub opening: String,
    pub victory: String,
    pub difficulty: String,
    pub requirements: bool,
    pub goals: bool,
    pub humans: u8,
    pub computers: u8,
    pub players: Vec<StartedPlayer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartedPlayer {
    pub player: u8,
    pub human: bool,
    pub name: String,
    pub device: Option<KeyHash>,
    pub platform: &'static str,
    pub empire: String,
    pub leader: String,
    pub colour: u8,
}

#[derive(Debug, Clone)]
pub struct Finished {
    pub id: MatchId,
    pub ended_at: i64,
    pub seconds: u32,
    pub ending: Ending,
    pub players: Vec<PlayerEnd>,
    pub timeline: Timeline,
    /// Stored, as `Replay::to_bytes` gives it; `None` past the size kept.
    pub replay: Option<Vec<u8>>,
    /// The developer console changed something in it: the match is listed
    /// in its player's history and not counted, as a single-player match
    /// reported so is.
    pub console: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerEnd {
    pub player: u8,
    pub outcome: Outcome,
    pub resigned: bool,
    pub left_at: Option<u32>,
    pub defeated_at: Option<u32>,
    pub figures: Figures,
}

/// How a match is started, for its record.
pub struct Setup<'a> {
    pub id: MatchId,
    pub started_at: i64,
    pub seed: u64,
    pub tick_rate: u32,
    pub setup: &'a SkirmishSetup,
    pub humans: &'a [HumanSeat],
    pub ages: AgeOrder,
    /// A match stopped undecided before this is not kept
    /// ([`KEEP_AFTER_SECONDS`]; tests keep every match).
    pub keep_after: u32,
}

/// Follows one match for its record.
pub struct Recorder {
    id: MatchId,
    sink: Option<RecordSink>,
    tick_rate: u64,
    keep_after: u32,
    ages: AgeOrder,
    /// Players 1 to this are in the match.
    players: u8,
    humans: Vec<PlayerId>,
    /// Whether the simulation grants the developer console's orders in
    /// this match: only with one human in it (`SkirmishSetup::allows_cheats`).
    cheats: bool,
    /// One was given.
    console: bool,
    replay: Replay,
    timeline: TimelineBuilder,
    /// Each player's figures as last reckoned (every second), for a match
    /// that ends with nothing left to reckon them from. Those of a player
    /// who left stay as they were when they left.
    figures: BTreeMap<PlayerId, Figures>,
    statuses: BTreeMap<PlayerId, (PlayerStatus, bool)>,
    defeated_at: BTreeMap<PlayerId, u64>,
    left_at: BTreeMap<PlayerId, u64>,
    tick: u64,
    /// What the orders noted so far take, as [`weight`] reckons it.
    order_bytes: usize,
    /// The most they may take ([`MOST_ORDER_BYTES`]).
    most_order_bytes: usize,
    /// The orders took too much and were let go of: there is no replay.
    replay_lost: bool,
    /// Written: nothing more is noted.
    done: bool,
}

impl Recorder {
    /// Start recording the match `setup` describes, whose world before its
    /// first tick is `first`. With no `sink` nothing is kept: the recorder
    /// only goes through the motions.
    pub fn start(setup: Setup, first: &WorldSnapshot, sink: Option<RecordSink>) -> Self {
        let Setup {
            id,
            started_at,
            seed,
            tick_rate,
            setup,
            humans,
            ages,
            keep_after,
        } = setup;
        let roster: Vec<protocol::SeatInfo> = humans
            .iter()
            .map(|seat| protocol::SeatInfo {
                player: seat.player,
                name: seat.name.clone(),
                choice: seat.choice.clone(),
                connected: true,
            })
            .collect();
        let colours = protocol::match_colours(&roster);
        let players = first
            .players
            .iter()
            .filter(|player| player.id.0 <= setup.player_count())
            .map(|player| {
                let seat = humans.iter().find(|seat| seat.player == player.id);
                let ruler = player.ruler.as_ref();
                StartedPlayer {
                    player: player.id.0,
                    human: seat.is_some(),
                    name: seat.map_or_else(String::new, |seat| seat.name.clone()),
                    device: seat.and_then(|seat| seat.device),
                    platform: seat.map_or("", |seat| seat.platform),
                    empire: ruler.map_or_else(String::new, |ruler| ruler.empire.0.clone()),
                    leader: ruler.map_or_else(String::new, |ruler| ruler.leader.0.clone()),
                    colour: colours
                        .get(usize::from(player.id.0.saturating_sub(1)))
                        .copied()
                        .unwrap_or(0),
                }
            })
            .collect();
        let started = Started {
            id,
            started_at,
            game_version: protocol_game_version(),
            protocol_version: protocol::PROTOCOL_VERSION,
            map: protocol::history::map_label(setup.map).to_owned(),
            opening: protocol::history::opening_label(setup.opening).to_owned(),
            victory: protocol::history::victory_label(setup.victory).to_owned(),
            difficulty: protocol::history::difficulty_label(setup.difficulty).to_owned(),
            requirements: setup.requirements,
            goals: setup.goals,
            humans: setup.human_count(),
            computers: setup.ai_opponents,
            players,
        };
        let mut recorder = Self {
            id,
            sink,
            tick_rate: u64::from(tick_rate.max(1)),
            keep_after,
            ages,
            players: setup.player_count(),
            humans: humans.iter().map(|seat| seat.player).collect(),
            cheats: setup.allows_cheats(),
            console: false,
            replay: Replay {
                protocol_version: protocol::PROTOCOL_VERSION,
                game_version: protocol_game_version(),
                seed,
                tick_rate,
                setup: setup.clone(),
                orders: Vec::new(),
                hashes: vec![Checkpoint {
                    tick: first.tick,
                    hash: first.compute_hash(),
                }],
                end_tick: first.tick,
            },
            timeline: TimelineBuilder::new(tick_rate),
            figures: BTreeMap::new(),
            statuses: BTreeMap::new(),
            defeated_at: BTreeMap::new(),
            left_at: BTreeMap::new(),
            tick: first.tick,
            order_bytes: 0,
            most_order_bytes: MOST_ORDER_BYTES,
            replay_lost: false,
            done: false,
        };
        recorder.observe(first);
        recorder.send(Record::Started(Box::new(started)));
        recorder
    }

    /// The match's id.
    pub fn id(&self) -> MatchId {
        self.id
    }

    /// Note an order of the developer console's, where the match grants
    /// them: one person against the computer may have them, as in
    /// single-player, and the match is then kept as one the console changed.
    /// In a match between people the simulation ignores them, and so does
    /// this.
    pub fn console_order(&mut self, command: &GameCommand) {
        if self.cheats && !self.done && is_console_order(command) && !self.console {
            self.console = true;
            // Said at once, not when the match ends: a match the server is
            // stopped in the middle of must not be counted as fair play.
            self.send(Record::Progress {
                id: self.id,
                seconds: self.seconds(),
                console: true,
            });
        }
    }

    /// An order, as the match stamped it.
    ///
    /// Nothing is noted with nowhere to keep it, nor once the orders have
    /// taken more than a match's share of memory ([`MOST_ORDER_BYTES`]):
    /// the match plays on either way, without a replay.
    pub fn order(&mut self, tick: u64, player: PlayerId, sequence: u64, command: &GameCommand) {
        if self.done || self.replay_lost || self.sink.is_none() {
            return;
        }
        self.order_bytes = self.order_bytes.saturating_add(weight(command));
        if self.order_bytes > self.most_order_bytes {
            tracing::warn!(
                id = %self.id,
                tick,
                orders = self.replay.orders.len(),
                most = self.most_order_bytes,
                "a match's orders took too much memory: its replay is not kept"
            );
            self.replay_lost = true;
            self.replay.orders = Vec::new();
            return;
        }
        self.replay.orders.push(Order {
            tick,
            player,
            sequence,
            command: command.clone(),
        });
    }

    /// A player gave up their seat: they left, or did not come back in
    /// time. Left, unless they were already out of the match.
    pub fn left(&mut self, player: PlayerId) {
        if self.done || !self.humans.contains(&player) {
            return;
        }
        let playing = self
            .statuses
            .get(&player)
            .is_none_or(|(status, _)| *status == PlayerStatus::Playing);
        if playing {
            self.left_at.entry(player).or_insert(self.tick);
        }
    }

    /// The world after a tick. A win or a draw completes the record.
    pub fn tick(&mut self, world: &WorldSnapshot) {
        if self.done {
            return;
        }
        self.tick = world.tick;
        self.replay.end_tick = world.tick;
        if world.tick % (self.tick_rate * u64::from(HASH_EVERY_SECONDS)) == 0 {
            self.replay.hashes.push(Checkpoint {
                tick: world.tick,
                hash: world.compute_hash(),
            });
        }
        self.observe(world);
        if world.tick % (self.tick_rate * u64::from(PROGRESS_SECONDS)) == 0 {
            let seconds = self.seconds();
            self.send(Record::Progress {
                id: self.id,
                seconds,
                console: self.console,
            });
        }
        let won = world
            .players
            .iter()
            .any(|player| player.status == PlayerStatus::Won);
        if won || world.drawn() {
            self.finish(Ending::Decided, Some(world));
        }
    }

    /// The match stops undecided, or has been decided already. Writes what
    /// has not been written. `last` is the world as of the last tick, if
    /// there is one to trust: the replay ends with its hash.
    pub fn stop(&mut self, ending: Ending, last: Option<&WorldSnapshot>) {
        if self.done {
            return;
        }
        if self.seconds() < self.keep_after {
            self.done = true;
            self.send(Record::Discard { id: self.id });
            return;
        }
        self.finish(ending, last);
    }

    fn seconds(&self) -> u32 {
        (self.tick / self.tick_rate).min(u64::from(u32::MAX)) as u32
    }

    /// Note who is out and how everyone stands.
    fn observe(&mut self, world: &WorldSnapshot) {
        let ages = &self.ages;
        self.timeline.observe(world, |age| place(ages, age));
        let reckon = world.tick % self.tick_rate == 0 || self.figures.is_empty();
        for player in &world.players {
            if player.id.0 == 0 || player.id.0 > self.players {
                continue;
            }
            if player.status == PlayerStatus::Defeated {
                self.defeated_at.entry(player.id).or_insert(world.tick);
            }
            self.statuses
                .insert(player.id, (player.status, player.resigned));
            if reckon && !self.left_at.contains_key(&player.id) {
                let figures = figures(world, player.id, |age| place(ages, age));
                self.figures.insert(player.id, figures);
            }
        }
    }

    fn finish(&mut self, ending: Ending, last: Option<&WorldSnapshot>) {
        self.done = true;
        // The replay ends with the world it should end on.
        if let Some(world) = last.filter(|world| world.tick == self.replay.end_tick) {
            if self.replay.hashes.last().map(|c| c.tick) != Some(world.tick) {
                self.replay.hashes.push(Checkpoint {
                    tick: world.tick,
                    hash: world.compute_hash(),
                });
            }
        }
        let seconds = self.seconds();
        let second = |tick: u64| (tick / self.tick_rate).min(u64::from(u32::MAX)) as u32;
        let players: Vec<PlayerEnd> = self
            .statuses
            .iter()
            .filter(|(player, _)| self.figures.contains_key(player))
            .map(|(player, (status, resigned))| {
                let human = self.humans.contains(player);
                let defeated = self.defeated_at.get(player).copied();
                let left = self.left_at.get(player).copied();
                let outcome = match status {
                    PlayerStatus::Won => Outcome::Won,
                    // A later defeat or final strike cannot undo a departure.
                    _ if human && left.is_some_and(|l| defeated.is_none_or(|d| l < d)) => {
                        Outcome::Left
                    }
                    PlayerStatus::Draw => Outcome::Draw,
                    PlayerStatus::Defeated => Outcome::Defeated,
                    PlayerStatus::Playing => Outcome::Unfinished,
                };
                PlayerEnd {
                    player: player.0,
                    outcome,
                    resigned: *resigned && outcome == Outcome::Defeated,
                    left_at: left.map(second),
                    defeated_at: defeated.map(second),
                    figures: self.figures.get(player).copied().unwrap_or_default(),
                }
            })
            .collect();
        // Orders stamped for a tick that never ran played no part.
        let end = self.replay.end_tick;
        self.replay.orders.retain(|order| order.tick <= end);
        // Without its orders there is no replay, as the log said then.
        let replay = (!self.replay_lost)
            .then(|| self.replay.to_bytes())
            .and_then(|replay| {
                if replay.len() <= MAX_REPLAY_BYTES {
                    return Some(replay);
                }
                tracing::warn!(
                    id = %self.id,
                    bytes = replay.len(),
                    most = MAX_REPLAY_BYTES,
                    orders = self.replay.orders.len(),
                    "a match's replay was too large to keep"
                );
                None
            });
        let timeline = std::mem::replace(&mut self.timeline, TimelineBuilder::new(1)).finish();
        let finished = Finished {
            id: self.id,
            ended_at: crate::unix_now(),
            seconds,
            ending,
            players,
            timeline,
            replay,
            console: self.console,
        };
        self.send(Record::Finished(Box::new(finished)));
        // Nothing more is noted: let go of the orders.
        self.replay.orders = Vec::new();
    }

    fn send(&self, record: Record) {
        if let Some(sink) = &self.sink {
            // The writer only stops with the server.
            let _ = sink.send(record);
        }
    }
}

/// Whether an order is one only the game's developer console gives: the
/// simulation's cheats. Every one of them is to be listed here.
fn is_console_order(command: &GameCommand) -> bool {
    matches!(
        command,
        GameCommand::GrantResources { .. } | GameCommand::ReachAge { .. }
    )
}

/// The game's version the server was built against: its `protocol` crate's.
fn protocol_game_version() -> String {
    protocol::GAME_VERSION.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{AiDifficulty, MapKind};
    use sim::SimRuntime;
    use tokio::sync::mpsc::unbounded_channel;

    fn seat(player: u8, name: &str) -> HumanSeat {
        HumanSeat {
            player: PlayerId(player),
            name: name.to_owned(),
            device: Some([player; 32]),
            platform: "desktop",
            choice: SeatChoice {
                colour: player,
                ..SeatChoice::default()
            },
        }
    }

    /// A match between two humans and a computer, recorded, played with
    /// `orders` (tick, player, command) until `ticks`, then stopped.
    fn record(
        ticks: u64,
        orders: &[(u64, u8, GameCommand)],
        leaves: &[(u64, u8)],
    ) -> (Vec<Record>, WorldSnapshot) {
        record_with(ticks, orders, leaves, MOST_ORDER_BYTES, true)
    }

    /// As [`record`], with at most `most_order_bytes` of orders held, and
    /// with somewhere to keep the record or (`kept` false) nowhere.
    fn record_with(
        ticks: u64,
        orders: &[(u64, u8, GameCommand)],
        leaves: &[(u64, u8)],
        most_order_bytes: usize,
        kept: bool,
    ) -> (Vec<Record>, WorldSnapshot) {
        let setup = SkirmishSetup {
            map: MapKind::Open,
            ai_opponents: 1,
            difficulty: AiDifficulty::Easy,
            extra_humans: 1,
            ..SkirmishSetup::default()
        };
        let rate = 20;
        let (mut runtime, _) = SimRuntime::start_match(rate, 99, &setup);
        runtime.capture_snapshot();
        let first = runtime.take_snapshot().unwrap();
        let (sink, mut records) = unbounded_channel();
        let humans = [seat(1, "Ada"), seat(2, "Ben")];
        let mut recorder = Recorder::start(
            Setup {
                id: MatchId::from_random(5),
                started_at: 1_000,
                seed: 99,
                tick_rate: rate,
                setup: &setup,
                humans: &humans,
                ages: age_order(runtime.tech_tree()),
                keep_after: KEEP_AFTER_SECONDS,
            },
            &first,
            kept.then_some(sink),
        );
        recorder.most_order_bytes = most_order_bytes;
        let mut sequence = 0;
        let mut world = first;
        for tick in 1..=ticks {
            for (at, player, command) in orders {
                if *at == tick {
                    sequence += 1;
                    recorder.console_order(command);
                    recorder.order(tick, PlayerId(*player), sequence, command);
                    runtime.enqueue_commands(vec![shared::StampedCommand::new(
                        tick,
                        PlayerId(*player),
                        sequence,
                        command.clone(),
                    )]);
                }
            }
            runtime.step();
            world = runtime.take_snapshot().unwrap();
            recorder.tick(&world);
            for (at, player) in leaves {
                if *at == tick {
                    recorder.left(PlayerId(*player));
                }
            }
            assert!(recorder.order_bytes <= most_order_bytes || recorder.replay_lost);
            if recorder.replay_lost || !kept {
                assert!(recorder.replay.orders.is_empty(), "no orders are held");
            }
        }
        recorder.stop(Ending::Abandoned, Some(&world));
        let mut all = Vec::new();
        while let Ok(record) = records.try_recv() {
            all.push(record);
        }
        (all, world)
    }

    fn finished(records: &[Record]) -> &Finished {
        records
            .iter()
            .find_map(|record| match record {
                Record::Finished(finished) => Some(finished.as_ref()),
                _ => None,
            })
            .expect("a finished record")
    }

    #[test]
    fn a_missile_draw_ends_the_replay_once_and_keeps_earlier_results() {
        let setup = SkirmishSetup {
            extra_humans: 2,
            ai_opponents: 1,
            ..SkirmishSetup::default()
        };
        let (mut runtime, _) = SimRuntime::start_match(20, 99, &setup);
        runtime.capture_snapshot();
        let mut world = runtime.get_snapshot().unwrap().clone();
        let (sink, mut records) = unbounded_channel();
        let mut recorder = Recorder::start(
            Setup {
                id: MatchId::from_random(5),
                started_at: 1_000,
                seed: 99,
                tick_rate: 20,
                setup: &setup,
                humans: &[seat(1, "Ada"), seat(2, "Ben"), seat(3, "Cal")],
                ages: age_order(runtime.tech_tree()),
                keep_after: KEEP_AFTER_SECONDS,
            },
            &world,
            Some(sink),
        );
        world.tick = 20;
        world.players[0].status = PlayerStatus::Defeated;
        world.players[0].resigned = true;
        world.players[3].status = PlayerStatus::Defeated;
        recorder.tick(&world);
        recorder.left(PlayerId(2));
        world.tick = 60;
        world.players[1].status = PlayerStatus::Draw;
        world.players[2].status = PlayerStatus::Draw;
        recorder.tick(&world);
        recorder.stop(Ending::Abandoned, Some(&world));
        let mut all = Vec::new();
        while let Ok(record) = records.try_recv() {
            all.push(record);
        }
        assert_eq!(
            all.iter()
                .filter(|r| matches!(r, Record::Finished(_)))
                .count(),
            1
        );
        let result = finished(&all);
        assert_eq!(result.ending, Ending::Decided);
        assert_eq!(result.players.len(), 4);
        let players = &result.players;
        assert_eq!(players[0].outcome, Outcome::Defeated);
        assert!(players[0].resigned);
        assert_eq!(players[0].defeated_at, Some(1));
        assert_eq!(players[1].outcome, Outcome::Left);
        assert_eq!(players[1].left_at, Some(1));
        assert_eq!(players[2].outcome, Outcome::Draw);
        assert_eq!(players[3].outcome, Outcome::Defeated);
        assert!(!players[3].resigned);
        assert_eq!(players[3].defeated_at, Some(1));
        let replay = Replay::from_bytes(result.replay.as_ref().unwrap()).unwrap();
        assert_eq!(replay.end_tick, world.tick);
        assert_eq!(replay.hash_at(world.tick), Some(world.compute_hash()));
    }

    #[test]
    fn a_short_match_left_undecided_is_not_kept() {
        let (records, _) = record(20 * 30, &[], &[]);
        assert!(matches!(records[0], Record::Started(_)));
        assert!(matches!(records.last(), Some(Record::Discard { .. })));
        assert!(!records.iter().any(|r| matches!(r, Record::Finished(_))));
    }

    #[test]
    fn a_match_is_written_as_it_is_decided_and_replays_to_the_same_world() {
        // Ben resigns three minutes in; the computer is still there, so
        // nobody has won; then Ada resigns too and the computer wins.
        let resign_ben = 20 * 180;
        let resign_ada = 20 * 200;
        let ticks = 20 * 210;
        let (records, world) = record(
            ticks,
            &[
                (resign_ben, 2, GameCommand::Resign),
                (resign_ada, 1, GameCommand::Resign),
            ],
            &[],
        );
        let Record::Started(started) = &records[0] else {
            panic!("the match's row comes first");
        };
        assert_eq!(started.players.len(), 3);
        assert_eq!(started.players[0].name, "Ada");
        assert_eq!(started.players[0].device, Some([1; 32]));
        assert!(started.players[1].human);
        assert!(!started.players[2].human);
        assert!(
            !started.players[2].empire.is_empty(),
            "the computer's empire"
        );
        assert_eq!(started.map, "open");
        assert_eq!(
            started.opening,
            protocol::history::opening_label(SkirmishSetup::default().opening)
        );
        assert_eq!(started.difficulty, "easy");

        let finished = finished(&records);
        assert_eq!(finished.ending, Ending::Decided);
        assert_eq!(finished.seconds, resign_ada as u32 / 20);
        let outcome = |player: u8| {
            finished
                .players
                .iter()
                .find(|p| p.player == player)
                .unwrap()
        };
        assert_eq!(outcome(1).outcome, Outcome::Defeated);
        assert!(outcome(1).resigned);
        assert_eq!(outcome(2).defeated_at, Some(180));
        assert_eq!(outcome(3).outcome, Outcome::Won);
        assert!(outcome(3).figures.population > 0);
        assert!(outcome(3).figures.land > 0);
        assert!(!finished.timeline.samples.is_empty());
        assert_eq!(
            Replay::from_bytes(finished.replay.as_ref().unwrap())
                .unwrap()
                .hashes
                .last()
                .map(|checkpoint| checkpoint.tick),
            Some(resign_ada),
            "the replay ends with the world it ended on"
        );
        // Written once: stopping after changes nothing.
        assert_eq!(
            records
                .iter()
                .filter(|r| matches!(r, Record::Finished(_)))
                .count(),
            1
        );

        // The replay plays back to the same world, hash for hash.
        let replay = Replay::from_bytes(finished.replay.as_ref().unwrap()).unwrap();
        assert_eq!(replay.orders.len(), 2);
        assert!(replay.hashes.len() > 20);
        let (mut runtime, _) =
            SimRuntime::start_match(replay.tick_rate, replay.seed, &replay.setup);
        runtime.capture_snapshot();
        assert_eq!(
            runtime.get_snapshot().unwrap().compute_hash(),
            replay.hashes[0].hash,
            "the same world"
        );
        while runtime.current_tick() < replay.end_tick {
            let next = runtime.current_tick() + 1;
            runtime.enqueue_commands(replay.orders_at(next).iter().map(Order::stamped).collect());
            runtime.step();
            if let Some(hash) = replay.hash_at(next) {
                assert_eq!(runtime.get_snapshot().unwrap().compute_hash(), hash);
            }
        }
        let _ = world;
    }

    /// The largest order a frame carries: as many ids as fit.
    fn a_large_order() -> GameCommand {
        GameCommand::Stop {
            entities: (0..1000).map(shared::EntityId).collect(),
        }
    }

    #[test]
    fn a_match_whose_orders_take_too_much_memory_plays_on_without_a_replay() {
        let order = a_large_order();
        assert!(
            protocol::encode(&order).len() <= 2048,
            "an order the server takes"
        );
        // Room for three of them, and one sent every second for three
        // minutes, as a client keeping under the rate limit might.
        let most = 3 * weight(&order) + 100;
        let orders: Vec<(u64, u8, GameCommand)> = (1..=180)
            .map(|second| (second * 20, 2, order.clone()))
            .collect();
        let (records, _) = record_with(20 * 200, &orders, &[], most, true);
        let finished = finished(&records);
        assert_eq!(finished.replay, None, "no replay is kept");
        // The rest of the record is as it would have been.
        assert_eq!(finished.ending, Ending::Abandoned);
        assert_eq!(finished.seconds, 200);
        assert_eq!(finished.players.len(), 3);
        assert!(!finished.timeline.samples.is_empty());

        // Under the limit, the same match keeps its replay, orders and all.
        let (records, _) = record_with(20 * 200, &orders[..3], &[], most, true);
        let replay = Replay::from_bytes(finished_replay(&records)).unwrap();
        assert_eq!(replay.orders.len(), 3);
    }

    #[test]
    fn a_match_recorded_nowhere_holds_no_orders() {
        let orders: Vec<(u64, u8, GameCommand)> = (1..=20)
            .map(|second| (second * 20, 1, a_large_order()))
            .collect();
        // `record_with` looks after every tick.
        let (records, _) = record_with(20 * 30, &orders, &[], MOST_ORDER_BYTES, false);
        assert!(records.is_empty());
    }

    fn finished_replay(records: &[Record]) -> &[u8] {
        finished(records).replay.as_deref().expect("a replay")
    }

    #[test]
    fn the_consoles_orders_are_known_from_a_players() {
        let grant = GameCommand::GrantResources {
            resources: shared::ResourceBundle::splat(1000),
        };
        let age = GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        };
        assert!(is_console_order(&grant) && is_console_order(&age));
        assert!(!is_console_order(&GameCommand::Resign));

        // Between people the simulation ignores them, and the match is
        // kept as any other.
        let (records, _) = record(20 * 150, &[(40, 1, grant), (60, 2, age)], &[]);
        assert!(!finished(&records).console);
    }

    #[test]
    fn a_player_who_leaves_before_the_end_has_left() {
        let ticks = 20 * 150;
        let (records, _) = record(ticks, &[], &[(20 * 100, 2)]);
        let finished = finished(&records);
        assert_eq!(finished.ending, Ending::Abandoned);
        let ben = finished.players.iter().find(|p| p.player == 2).unwrap();
        assert_eq!(ben.outcome, Outcome::Left);
        assert_eq!(ben.left_at, Some(100));
        let ada = finished.players.iter().find(|p| p.player == 1).unwrap();
        assert_eq!(ada.outcome, Outcome::Unfinished);
        assert!(records
            .iter()
            .any(|r| matches!(r, Record::Progress { seconds: 60, .. })));
    }
}
