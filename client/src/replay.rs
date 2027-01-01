//! Watching a multiplayer match again (`docs/accounts-plan.md`).
//!
//! A replay (`protocol::replay::Replay`) is the match's seed and settings,
//! every human order with the tick it ran at, and the state hash every
//! ten seconds. Watching one is the third way a [`SimSession`] runs, beside
//! its own match and a server's: a sim here plays the match again from the
//! seed, takes the recorded orders and none from the viewer (computer
//! opponents decide again inside the sim, as they did), and checks each
//! recorded hash as it passes. At the first that differs it stops, with a
//! notice: a replay is the orders, not a film, and plays right only under
//! the rules it was recorded under.
//!
//! The view opens on the whole map; the replay bar (`ui::replay_bar`)
//! pauses, sets the speed, restarts, jumps ahead (by running the sim as fast
//! as it goes, a slice of each frame) and shows the match as any one player
//! saw it, with their fog and their resource bar.

use bevy::platform::time::Instant;
use bevy::prelude::*;
use protocol::history::MatchId;
use protocol::replay::Replay;
use protocol::SeatInfo;
use shared::PlayerId;

use crate::game_state::GameState;
use crate::session::{MatchInfo, MatchRoster, SimSession};

/// Times as fast as the match was played.
pub const SPEEDS: [f32; 5] = [0.5, 1.0, 2.0, 4.0, 8.0];
/// Where a replay starts: as fast as it was played.
const FIRST_SPEED: usize = 1;
/// Milliseconds of each frame a jump ahead may spend running the sim.
const JUMP_SLICE_MS: u128 = 24;

/// A replay to watch, on its way into the match (`session::begin_match`).
pub struct Watch {
    pub replay: Replay,
    /// The humans in it, as the history has them: names, empires, colours.
    pub humans: Vec<SeatInfo>,
    /// The player whose history it was opened from.
    pub viewer: PlayerId,
    /// Its entry in that history, to go back to.
    pub entry: MatchId,
}

/// The replay chosen on the Profile page, until the match takes it.
#[derive(Resource, Default)]
pub struct PendingReplay(pub Option<Watch>);

/// A replay being watched: [`SimSession::watching`].
pub struct Playback {
    replay: Replay,
    pub humans: Vec<SeatInfo>,
    pub viewer: PlayerId,
    pub entry: MatchId,
    /// Index into [`SPEEDS`].
    pub speed: usize,
    pub paused: bool,
    /// Let presentation see the replacement before the next tick runs.
    restarted: bool,
    /// Running on as fast as it goes, to this tick.
    pub jump_to: Option<u64>,
    /// The first tick at which the world was not the one recorded: the
    /// replay stops there.
    pub broken: Option<u64>,
    /// Showing the whole map, rather than what the viewed player saw.
    pub whole_map: bool,
    /// Counts the jumps and restarts: whatever keeps news from one snapshot
    /// to the next starts over after one (`settle_after_jumps`).
    pub jumps: u32,
}

impl Playback {
    pub fn end_tick(&self) -> u64 {
        self.replay.end_tick
    }

    pub fn tick_rate(&self) -> u32 {
        self.replay.tick_rate.max(1)
    }

    /// The game version the match was played on.
    pub fn version(&self) -> &str {
        &self.replay.game_version
    }
}

/// Run the sim one tick of the replay: with the orders recorded for it, and
/// checking the world against the hash recorded at it. False when the
/// replay can't go on: at its end, or no longer the match recorded.
fn step(session: &mut SimSession) -> bool {
    let (Some(runtime), Some(playback)) = (session.runtime.as_mut(), session.watching.as_mut())
    else {
        return false;
    };
    let next = runtime.current_tick() + 1;
    if playback.broken.is_some() || next > playback.replay.end_tick {
        return false;
    }
    // A recording with ticks after a draw is corrupt. The runtime stays
    // on the final tick, so a seek could otherwise keep chasing its end.
    if runtime
        .get_snapshot()
        .is_some_and(shared::WorldSnapshot::drawn)
    {
        playback.broken = Some(next);
        return false;
    }
    let orders = playback.replay.orders_at(next);
    runtime.enqueue_commands(orders.iter().map(|order| order.stamped()).collect());
    runtime.step();
    if let Some(hash) = playback.replay.hash_at(next) {
        let now = runtime
            .get_snapshot()
            .map(|snapshot| playback.replay.checkpoint_hash(snapshot));
        if now != Some(hash) {
            warn!("The replay differs from the match recorded at tick {next}");
            playback.broken = Some(next);
        }
    }
    true
}

impl SimSession {
    /// Whether a replay is being watched: orders are not taken, and nothing
    /// of it is saved or reported.
    pub fn watching(&self) -> bool {
        self.watching.is_some()
    }

    /// Start watching `watch`'s replay, from its first tick.
    pub fn start_replay(&mut self, watch: Watch) {
        let Watch {
            replay,
            humans,
            viewer,
            entry,
        } = watch;
        let playback = Playback {
            replay,
            humans,
            viewer,
            entry,
            speed: FIRST_SPEED,
            paused: false,
            restarted: false,
            jump_to: None,
            broken: None,
            whole_map: true,
            jumps: 0,
        };
        self.play_from_the_start(playback, viewer);
    }

    /// Play `playback`'s replay again from its first tick, as `player`
    /// saw it.
    fn play_from_the_start(&mut self, mut playback: Playback, player: PlayerId) {
        let replay = &playback.replay;
        let tick_rate = replay.tick_rate.max(1);
        let first = replay.hash_at(0);
        let (runtime, same) =
            sim::SimRuntime::start_replay(tick_rate, replay.seed, &replay.setup, first);
        let snapshot = runtime.get_snapshot().cloned();
        playback.broken = (!same).then_some(0);
        let placed = (runtime.nodes().to_vec(), runtime.rares().to_vec());
        let info = MatchInfo::new(replay.seed, &replay.setup, placed);
        let seed = replay.seed;
        *self = Self {
            runtime: Some(runtime),
            info: Some(info),
            tick_rate,
            started: true,
            seed,
            player,
            watching: Some(playback),
            ..Self::default()
        };
        if let Some(snapshot) = snapshot {
            self.show(snapshot, true);
        }
    }

    /// Back to the replay's first tick.
    pub fn restart_replay(&mut self) {
        let Some(mut playback) = self.watching.take() else {
            return;
        };
        playback.jump_to = None;
        playback.jumps += 1;
        playback.restarted = true;
        let player = self.player;
        self.play_from_the_start(playback, player);
    }

    /// Go to `tick`: ahead by running on, back by starting over and running
    /// on from there.
    pub fn seek_replay(&mut self, tick: u64) {
        let now = self.tick();
        let Some(playback) = self.watching.as_mut() else {
            return;
        };
        let tick = tick.min(playback.replay.end_tick);
        if tick == now {
            return;
        }
        if tick < now {
            self.restart_replay();
        }
        if let Some(playback) = self.watching.as_mut() {
            playback.jump_to = Some(tick).filter(|&tick| tick > 0);
        }
    }

    /// Spend `seconds` of frame time on the replay, at its speed; or a
    /// slice of the frame on a jump ahead.
    pub(crate) fn advance_replay(&mut self, seconds: f32) {
        let now = self.tick();
        let Some(playback) = self.watching.as_mut() else {
            return;
        };
        let restarted = std::mem::take(&mut playback.restarted);
        if let Some(target) = playback.jump_to {
            self.jump_ahead(target);
            return;
        }
        // Hold the exact pose between ticks. Completing the tick here would
        // move units forward on pause and back again when play resumes.
        if playback.paused || restarted {
            return;
        }
        if playback.broken.is_some() || now >= playback.replay.end_tick {
            self.accumulator = 0.0;
            self.alpha = 1.0;
            return;
        }
        let speed = SPEEDS[playback.speed.min(SPEEDS.len() - 1)];
        let step_seconds = 1.0 / self.tick_rate as f32;
        // As in a match of the player's own, a long stall is not made up.
        let most = (5.0 * speed).ceil() as u32;
        self.accumulator = (self.accumulator + seconds * speed).min(step_seconds * most as f32);
        let ticks = ((self.accumulator / step_seconds + 1e-4) as u32).min(most);
        self.accumulator = (self.accumulator - ticks as f32 * step_seconds).max(0.0);
        // The world before the last tick run: what the picture moves on
        // from, as in `advance`.
        let mut before = None;
        let mut ran = 0;
        for tick in 0..ticks {
            if tick > 0 {
                if let Some(world) = self.runtime.as_ref().and_then(|r| r.get_snapshot()) {
                    self.naval_fire.observe(world, self.current.as_ref());
                }
            }
            if ticks > 1 && tick + 1 == ticks {
                before = self
                    .runtime
                    .as_ref()
                    .and_then(|runtime| runtime.get_snapshot().cloned());
            }
            if !step(self) {
                break;
            }
            ran += 1;
        }
        if ran > 0 {
            let last = self
                .runtime
                .as_ref()
                .and_then(|runtime| runtime.get_snapshot().cloned());
            if let Some(last) = last {
                if ran == ticks && before.is_some() {
                    self.current = before;
                }
                self.show(last, false);
            }
        }
        self.alpha = (self.accumulator / step_seconds).clamp(0.0, 1.0);
    }

    /// Run on toward `target` for a slice of this frame. The picture stays
    /// where it was until the jump is done, and then shows where it ended.
    fn jump_ahead(&mut self, target: u64) {
        let started = Instant::now();
        let mut done = false;
        loop {
            let tick = self
                .runtime
                .as_ref()
                .map_or(target, |runtime| runtime.current_tick());
            if tick >= target || !step(self) {
                done = true;
                break;
            }
            if started.elapsed().as_millis() >= JUMP_SLICE_MS {
                break;
            }
        }
        if !done {
            return;
        }
        if let Some(playback) = self.watching.as_mut() {
            playback.jump_to = None;
            playback.jumps += 1;
        }
        let last = self
            .runtime
            .as_ref()
            .and_then(|runtime| runtime.get_snapshot().cloned());
        if let Some(last) = last {
            self.show(last, true);
        }
    }

    /// The tick a jump has reached, while one is under way.
    pub fn jump_reached(&self) -> Option<(u64, u64)> {
        let target = self.watching.as_ref()?.jump_to?;
        let now = self.runtime.as_ref()?.current_tick();
        Some((now, target))
    }
}

/// Set the match up for watching `watch`'s replay: the session, and what
/// the rest of the game reads of who is in it.
pub fn begin(
    watch: Watch,
    session: &mut SimSession,
    roster: &mut MatchRoster,
    setup: &mut crate::game_state::GameSetupData,
    empires: &sim::EmpireData,
) {
    crate::render::set_player_colors(protocol::match_colours(&watch.humans));
    let viewer = watch.viewer;
    let seed = watch.replay.seed;
    session.start_replay(watch);
    *roster = roster_for(session, viewer, empires);
    setup.lead(ruler_of(session, viewer).as_ref());
    info!("Watching a replay (seed {seed}) as player {}", viewer.0);
}

/// The roster of the replay's match, with `you` as the one whose eyes the
/// match is seen through.
fn roster_for(session: &SimSession, you: PlayerId, empires: &sim::EmpireData) -> MatchRoster {
    let Some(playback) = session.watching.as_ref() else {
        return MatchRoster::default();
    };
    let replay = &playback.replay;
    MatchRoster::multiplayer(&playback.humans, you, &replay.setup, replay.seed, empires)
}

/// The empire and leader `player` led, as the sim has it.
fn ruler_of(session: &SimSession, player: PlayerId) -> Option<shared::Ruler> {
    session
        .current
        .as_ref()?
        .players
        .iter()
        .find(|p| p.id == player)?
        .ruler
        .clone()
}

/// Watch the match as `view` saw it, or the whole map (`None`).
#[allow(clippy::too_many_arguments)]
pub fn look_as(
    view: Option<PlayerId>,
    session: &mut SimSession,
    selection: &mut crate::input::SelectionState,
    fog: Option<&mut crate::fog::FogOfWar>,
    roster: &mut MatchRoster,
    setup: &mut crate::game_state::GameSetupData,
    camera: &mut crate::camera::CameraHome,
    empires: &sim::EmpireData,
) {
    let Some(playback) = session.watching.as_mut() else {
        return;
    };
    playback.whole_map = view.is_none();
    let mut fog = fog;
    if let Some(fog) = fog.as_deref_mut() {
        fog.reveal_all = view.is_none();
    }
    let Some(player) = view.filter(|player| *player != session.player) else {
        return;
    };
    // Their resource bar, their notices and their fog, from what they had
    // seen by now (`fog::update_fog` asks the sim once the fog is new).
    if let Some(fog) = fog {
        fog.forget();
    }
    session.player = player;
    selection.active_player = player;
    selection.clear();
    *roster = roster_for(session, player, empires);
    setup.lead(ruler_of(session, player).as_ref());
    camera.go_home_again();
}

/// After a jump or a restart, what compares one snapshot with the one
/// before starts over: news of everything skipped would be a flood.
#[allow(clippy::too_many_arguments)]
fn settle_after_jumps(
    session: NonSend<SimSession>,
    mut seen: Local<Option<u32>>,
    fog: Option<ResMut<crate::fog::FogOfWar>>,
    mut news: ResMut<crate::ui::BattleNews>,
    mut log: ResMut<crate::ui::EventLog>,
) {
    let Some(playback) = session.watching.as_ref() else {
        *seen = None;
        return;
    };
    if *seen == Some(playback.jumps) {
        return;
    }
    let first = seen.is_none();
    *seen = Some(playback.jumps);
    if first {
        return;
    }
    *news = crate::ui::BattleNews::default();
    log.start_over();
    if let Some(mut fog) = fog {
        fog.forget();
    }
}

/// A replay begins seen whole. The fog is made with the match, after the
/// replay has begun, so it is told the first frame it is there.
fn reveal_from_the_start(session: NonSend<SimSession>, fog: Option<ResMut<crate::fog::FogOfWar>>) {
    let (Some(playback), Some(mut fog)) = (session.watching.as_ref(), fog) else {
        return;
    };
    if fog.is_added() {
        fog.reveal_all = playback.whole_map;
    }
}

pub struct ReplayPlugin;

impl Plugin for ReplayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PendingReplay>().add_systems(
            Update,
            (
                reveal_from_the_start,
                settle_after_jumps
                    .after(crate::session::drive_sim)
                    .before(crate::ui::watch_the_war),
            )
                .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use protocol::replay::{Checkpoint, Order};
    use shared::{GameCommand, SkirmishSetup};

    /// A match between two people, recorded as a server would: every order
    /// with its tick and the hash every `every` ticks.
    fn recorded(ticks: u64, every: u64) -> Replay {
        recorded_against(0, ticks, every)
    }

    /// The same with `opponents` computer opponents in it.
    fn recorded_against(opponents: u8, ticks: u64, every: u64) -> Replay {
        let setup = SkirmishSetup {
            extra_humans: 1,
            ..SkirmishSetup::against_ai(opponents, shared::AiDifficulty::Hard)
        };
        let (mut runtime, _) = sim::SimRuntime::start_match(20, 7, &setup);
        runtime.capture_snapshot();
        let mut hashes = vec![Checkpoint {
            tick: 0,
            hash: runtime.get_snapshot().unwrap().compute_hash(),
        }];
        let orders = vec![Order {
            tick: 5,
            player: PlayerId(2),
            sequence: 0,
            command: GameCommand::Resign,
        }];
        while runtime.current_tick() < ticks {
            let next = runtime.current_tick() + 1;
            let due: Vec<_> = orders
                .iter()
                .filter(|order| order.tick == next)
                .map(Order::stamped)
                .collect();
            runtime.enqueue_commands(due);
            runtime.step();
            if next % every == 0 || next == ticks {
                hashes.push(Checkpoint {
                    tick: next,
                    hash: runtime.get_snapshot().unwrap().compute_hash(),
                });
            }
        }
        Replay {
            protocol_version: protocol::PROTOCOL_VERSION,
            game_version: env!("CARGO_PKG_VERSION").to_owned(),
            seed: 7,
            tick_rate: 20,
            setup,
            orders,
            hashes,
            end_tick: ticks,
        }
    }

    fn watch(replay: Replay) -> SimSession {
        let mut session = SimSession::default();
        session.start_replay(Watch {
            replay,
            humans: Vec::new(),
            viewer: PlayerId(1),
            entry: MatchId::from_random(1),
        });
        session
    }

    /// A running replay for tests that supply their own snapshots.
    pub(crate) fn short_replay() -> SimSession {
        watch(recorded(20, 20))
    }

    fn run_to_the_end(session: &mut SimSession) {
        for _ in 0..10_000 {
            session.advance_replay(0.25);
            if session.tick() >= session.watching.as_ref().unwrap().end_tick() {
                return;
            }
        }
        panic!("the replay never ended");
    }

    #[test]
    fn a_paused_missile_waits_and_replay_cannot_step_beyond_a_draw() {
        use std::time::Duration;
        // Bring a match and a replay to the same last two ticks.
        let mut session = watch(recorded(10, 10));
        let mut saved = session.runtime.as_mut().unwrap().save().unwrap();
        saved.missiles.fired = shared::launch_limit(saved.players.len()) as u8;
        saved.missiles.strikes.push(shared::Strike {
            silo: shared::EntityId(1),
            owner: PlayerId(1),
            target: (0, 0),
            impact: 2,
        });
        let runtime = sim::SimRuntime::restore(&saved).unwrap();
        session.show(runtime.get_snapshot().unwrap().clone(), true);
        session.runtime = Some(runtime);
        let playback = session.watching.take();
        let mut app = App::new();
        app.insert_non_send(session)
            .insert_resource(State::new(GameState::Paused))
            .init_resource::<Time>()
            .init_resource::<crate::render::MatchArtLoading>()
            .init_resource::<crate::ui::Tips>()
            .add_systems(Update, crate::session::drive_sim);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(30));
        app.update();
        assert_eq!(app.world().non_send::<SimSession>().tick(), 0);
        app.insert_resource(State::new(GameState::InGame));
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(50));
        app.update();
        assert_eq!(app.world().non_send::<SimSession>().tick(), 1);
        app.update();
        let mut session = app.world_mut().non_send_mut::<SimSession>();
        assert!(session.current.as_ref().unwrap().drawn());
        session.enqueue(GameCommand::Resign);
        assert!(session
            .runtime
            .as_mut()
            .unwrap()
            .save()
            .unwrap()
            .commands
            .is_empty());
        session.watching = playback;
        session.runtime = Some(sim::SimRuntime::restore(&saved).unwrap());
        assert!(step(&mut session));
        assert!(step(&mut session));
        assert!(!step(&mut session));
        assert_eq!(session.watching.as_ref().unwrap().broken, Some(3));
    }

    #[test]
    fn a_replay_plays_the_match_again_hash_for_hash() {
        let mut session = watch(recorded(120, 20));
        assert!(session.watching());
        assert_eq!(session.watching.as_ref().unwrap().broken, None);
        run_to_the_end(&mut session);
        let playback = session.watching.as_ref().unwrap();
        assert_eq!(playback.broken, None);
        // The recorded resignation ran: player 2 is out, and player 1 won.
        let end = session.current.as_ref().unwrap();
        let status = |id| {
            end.players
                .iter()
                .find(|p| p.id == PlayerId(id))
                .unwrap()
                .status
        };
        assert_eq!(status(2), shared::PlayerStatus::Defeated);
        assert_eq!(status(1), shared::PlayerStatus::Won);
        // It stops at its end.
        session.advance_replay(1.0);
        assert_eq!(session.tick(), 120);
    }

    #[test]
    fn a_replay_names_whom_the_opponents_led() {
        let empires = sim::load_empire_data();
        let mut session = watch(recorded_against(3, 40, 20));
        session.watching.as_mut().unwrap().humans = [1, 2]
            .map(|id| protocol::SeatInfo {
                player: PlayerId(id),
                name: format!("Player {id}"),
                choice: protocol::SeatChoice::default(),
                connected: true,
            })
            .into();
        // Whoever's eyes it is seen through.
        for you in [1, 2].map(PlayerId) {
            let roster = roster_for(&session, you, &empires);
            assert_eq!(roster.seats.len(), 5);
            for seat in &roster.seats[2..] {
                let led = ruler_of(&session, seat.player).expect("they lead an empire");
                let (empire, leader) = empires.get_leader(&led.leader).unwrap();
                assert_eq!((&seat.empire, &seat.leader), (&empire.name, &leader.name));
            }
        }
    }

    #[test]
    fn a_replay_stops_where_the_world_is_not_the_one_recorded() {
        let mut replay = recorded(120, 20);
        replay.hashes[3].hash ^= 1;
        let broken_at = replay.hashes[3].tick;
        let mut session = watch(replay);
        run_to_the_end_or_stop(&mut session);
        assert_eq!(session.watching.as_ref().unwrap().broken, Some(broken_at));
        assert_eq!(session.tick(), broken_at);

        // A world this build makes differently stops it before it starts.
        let mut other = recorded(40, 20);
        other.hashes[0].hash ^= 1;
        let session = watch(other);
        assert_eq!(session.watching.as_ref().unwrap().broken, Some(0));
    }

    fn run_to_the_end_or_stop(session: &mut SimSession) {
        for _ in 0..1_000 {
            session.advance_replay(0.25);
        }
    }

    #[test]
    fn a_replay_jumps_ahead_and_back() {
        let mut session = watch(recorded(200, 20));
        session.seek_replay(150);
        for _ in 0..1_000 {
            session.advance_replay(0.0);
            if session.jump_reached().is_none() {
                break;
            }
        }
        assert_eq!(session.tick(), 150);
        let jumps = session.watching.as_ref().unwrap().jumps;
        assert!(jumps >= 1);
        // Back: from the start again, then on to there.
        session.seek_replay(30);
        for _ in 0..1_000 {
            session.advance_replay(0.0);
            if session.jump_reached().is_none() {
                break;
            }
        }
        assert_eq!(session.tick(), 30);
        assert!(session.watching.as_ref().unwrap().jumps > jumps);
        assert_eq!(session.watching.as_ref().unwrap().broken, None);
    }

    #[test]
    fn replay_restart_shows_tick_zero_even_at_top_speed() {
        let mut session = short_replay();
        session.watching.as_mut().unwrap().speed = SPEEDS.len() - 1;
        session.advance_replay(0.05);
        assert_eq!(session.tick(), 8);
        session.restart_replay();
        session.advance_replay(0.05);
        assert_eq!(session.tick(), 0);
        assert!(!crate::presentation::snapshots_advanced(&session));
        session.advance_replay(0.05);
        assert_eq!(session.tick(), 8);
    }

    #[test]
    fn replay_pause_keeps_the_fraction_of_a_tick_on_resume() {
        let mut session = short_replay();
        session.advance_replay(0.075);
        assert_eq!(session.tick(), 1);
        assert!((session.alpha - 0.5).abs() < 1e-5);
        session.watching.as_mut().unwrap().paused = true;
        session.advance_replay(1.);
        assert!((session.alpha - 0.5).abs() < 1e-5);
        session.watching.as_mut().unwrap().paused = false;
        session.advance_replay(0.0125);
        assert_eq!(session.tick(), 1);
        assert!((session.alpha - 0.75).abs() < 1e-5);
    }

    #[test]
    fn a_paused_replay_and_its_speeds() {
        let mut session = watch(recorded(200, 20));
        session.watching.as_mut().unwrap().paused = true;
        session.advance_replay(1.0);
        assert_eq!(session.tick(), 0);
        let playback = session.watching.as_mut().unwrap();
        playback.paused = false;
        playback.speed = SPEEDS.len() - 1;
        // Eight times as fast: a quarter of a second is forty ticks.
        for _ in 0..4 {
            session.advance_replay(0.0625);
        }
        assert_eq!(session.tick(), 40);
    }

    #[test]
    fn the_viewer_gives_no_orders() {
        let mut session = watch(recorded(40, 20));
        session.enqueue(GameCommand::Resign);
        run_to_the_end(&mut session);
        assert_eq!(session.watching.as_ref().unwrap().broken, None);
        let end = session.current.as_ref().unwrap();
        let me = end.players.iter().find(|p| p.id == PlayerId(1)).unwrap();
        assert_eq!(me.status, shared::PlayerStatus::Won);
    }

    #[test]
    fn esc_pauses_a_replay_past_the_end_of_its_match() {
        let pauses = |session: SimSession| {
            let mut keys = ButtonInput::<KeyCode>::default();
            keys.press(KeyCode::Escape);
            let mut app = App::new();
            app.insert_resource(keys)
                .init_resource::<crate::input::BuildingPlacementState>()
                .init_resource::<crate::input::InputState>()
                .init_resource::<crate::ui::DevConsole>()
                .init_resource::<crate::ui::ChatBox>()
                .init_resource::<crate::ui::Tips>()
                .init_resource::<crate::settings::Settings>()
                .insert_resource(crate::ui::BattleNews::at_the_end())
                .init_resource::<NextState<GameState>>()
                .insert_non_send(session)
                .add_systems(Update, crate::game_state::handle_pause_input);
            app.update();
            matches!(
                app.world().resource::<NextState<GameState>>(),
                NextState::Pending(GameState::Paused)
            )
        };
        // The end-of-match screen keeps Esc; a replay has none, so nothing
        // would ever let it go.
        assert!(!pauses(SimSession::default()));
        assert!(pauses(watch(recorded(40, 20))));
    }

    #[test]
    fn a_replay_begins_with_the_whole_map_shown() {
        let mut app = App::new();
        app.insert_non_send(watch(recorded(40, 20)))
            .add_systems(Update, reveal_from_the_start);
        app.update();
        // The fog comes with the match, after the replay has begun.
        let fog = crate::fog::FogOfWar::new(64, Handle::default(), Handle::default());
        assert!(!fog.reveal_all);
        app.insert_resource(fog);
        app.update();
        assert!(app.world().resource::<crate::fog::FogOfWar>().reveal_all);
        // Later the view picker has the say.
        app.world_mut()
            .resource_mut::<crate::fog::FogOfWar>()
            .reveal_all = false;
        app.update();
        assert!(!app.world().resource::<crate::fog::FogOfWar>().reveal_all);
    }
}
