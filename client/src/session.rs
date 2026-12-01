//! Owns `SimRuntime` and steps it on the fixed tick, independent of render FPS.

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use shared::{GameCommand, PlayerId, StampedCommand};

use crate::game_state::GameState;

pub const DEFAULT_TICK_RATE: u32 = 20;
pub const DEFAULT_SEED: u64 = 12345;

/// Client-side view of the authoritative sim.
///
/// `SimRuntime` owns a Bevy `App`, and that app is not `Send`. The session
/// therefore lives in a non-send resource and is stepped on the main thread.
pub struct SimSession {
    pub runtime: Option<sim::SimRuntime>,
    pub tick_rate: u32,
    pub accumulator: f32,
    /// 0 at the previous snapshot, 1 at the current snapshot.
    pub alpha: f32,
    pub previous: Option<shared::WorldSnapshot>,
    pub current: Option<shared::WorldSnapshot>,
    pub next_sequence: u64,
    pub player: PlayerId,
    pub started: bool,
}

impl Default for SimSession {
    fn default() -> Self {
        Self {
            runtime: None,
            tick_rate: DEFAULT_TICK_RATE,
            accumulator: 0.0,
            alpha: 1.0,
            previous: None,
            current: None,
            next_sequence: 0,
            player: PlayerId::PLAYER_1,
            started: false,
        }
    }
}

impl SimSession {
    pub fn start_skirmish(&mut self, tick_rate: u32, seed: u64) {
        let tick_rate = tick_rate.max(1);
        let mut runtime = sim::SimRuntime::init(tick_rate, seed);
        runtime.bootstrap_skirmish();
        runtime.capture_snapshot();
        let snap = runtime.get_snapshot().cloned();
        self.tick_rate = tick_rate;
        self.runtime = Some(runtime);
        self.previous = snap.clone();
        self.current = snap;
        self.accumulator = 0.0;
        self.alpha = 1.0;
        self.next_sequence = 0;
        self.player = PlayerId::PLAYER_1;
        self.started = true;
    }

    /// Stamp a command for the next tick and queue it on the runtime.
    pub fn enqueue(&mut self, command: GameCommand) {
        let Some(runtime) = self.runtime.as_mut() else {
            return;
        };
        let tick = runtime.current_tick().saturating_add(1);
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.saturating_add(1);
        runtime.enqueue_commands(vec![StampedCommand::new(
            tick,
            self.player,
            sequence,
            command,
        )]);
    }

    pub fn tick(&self) -> u64 {
        self.runtime
            .as_ref()
            .map(|runtime| runtime.current_tick())
            .unwrap_or(0)
    }
}

pub struct SessionPlugin;

impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        app.insert_non_send_resource(SimSession::default())
            .add_systems(OnEnter(GameState::InGame), begin_match)
            .add_systems(
                Update,
                drive_sim
                    .after(crate::input::handle_pointer)
                    .run_if(in_state(GameState::InGame)),
            );
    }
}

pub fn begin_match(mut session: NonSendMut<SimSession>) {
    if session.started {
        return;
    }
    session.start_skirmish(DEFAULT_TICK_RATE, DEFAULT_SEED);
    info!(
        "Skirmish ready at {} Hz (seed {})",
        DEFAULT_TICK_RATE, DEFAULT_SEED
    );
}

/// Spend accumulated frame time on whole sim ticks. Rendering never calls `step`.
pub fn drive_sim(time: Res<Time>, mut session: NonSendMut<SimSession>) {
    if !session.started {
        return;
    }
    let step = 1.0 / session.tick_rate as f32;
    session.accumulator = (session.accumulator + time.delta_secs()).min(step * 5.0);

    let mut steps = 0;
    while session.accumulator >= step && steps < 5 {
        session.accumulator -= step;
        if let Some(runtime) = session.runtime.as_mut() {
            runtime.step();
        }
        steps += 1;
    }

    if steps > 0 {
        if let Some(snap) = session
            .runtime
            .as_ref()
            .and_then(|runtime| runtime.get_snapshot().cloned())
        {
            if steps > 1 {
                session.previous = Some(snap.clone());
                session.current = Some(snap);
                session.alpha = 1.0;
                return;
            }
            session.previous = session.current.clone();
            session.current = Some(snap);
        }
    }

    session.alpha = (session.accumulator / step).clamp(0.0, 1.0);
}
