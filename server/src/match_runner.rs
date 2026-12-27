//! A running match: the simulation on a thread of its own.
//!
//! `SimRuntime` wraps a Bevy `App`, which cannot move between threads, so
//! each match is built and stepped on one dedicated thread for its whole
//! life. Everything else reaches it through a channel of [`MatchInput`].
//!
//! A [`Recorder`] rides along, for the players' histories (`record.rs`).

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use protocol::history::{Ending, MatchId};
use protocol::ServerMessage;
use shared::{GameCommand, PlayerId, SkirmishSetup, StampedCommand, WorldSnapshot};
use sim::SimRuntime;

use crate::metrics::Metrics;
use crate::outbox::Outbox;
use crate::record::{self, HumanSeat, RecordSink, Recorder};

/// What a match is told from outside.
pub enum MatchInput {
    /// An order from a player. The match decides the tick.
    Command {
        player: PlayerId,
        command: GameCommand,
    },
    /// A player's connection joins or rejoins: it is sent the whole world,
    /// then every change after it.
    Attach { player: PlayerId, outbox: Outbox },
    /// A player's connection is gone. Their empire stays in the world.
    Detach { player: PlayerId },
    /// A player gave up their seat: they left the match, or did not come
    /// back in time. Their connection is gone too; their empire stays.
    Left { player: PlayerId },
    /// End the match, for this reason if it is still undecided.
    Stop(Ending),
}

/// How a match starts.
pub struct MatchParams {
    /// For logs.
    pub label: String,
    /// Its id in the players' histories.
    pub id: MatchId,
    /// When it started, in seconds since 1970.
    pub started_at: i64,
    pub seed: u64,
    pub tick_rate: u32,
    pub setup: SkirmishSetup,
    /// The humans, for the record.
    pub humans: Vec<HumanSeat>,
    /// Where the record goes; with none, nothing is recorded.
    pub records: Option<RecordSink>,
    /// An undecided match stopped before this many seconds is not kept.
    pub keep_after: u32,
    pub metrics: Arc<Metrics>,
}

/// Start a match on a new thread and return the channel that feeds it.
///
/// `live` counts running match threads, for the health endpoint and tests.
/// `on_failure` runs if the simulation panics; the thread has stopped by
/// then and other matches are unaffected.
pub fn spawn(
    params: MatchParams,
    live: Arc<AtomicUsize>,
    on_failure: impl FnOnce() + Send + 'static,
) -> std::io::Result<Sender<MatchInput>> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name(format!("match-{}", params.label))
        .spawn(move || {
            live.fetch_add(1, Ordering::SeqCst);
            let label = params.label.clone();
            let metrics = params.metrics.clone();
            // Outside the match, so a panic leaves it to be written.
            let mut recorder = None;
            let outcome = catch_unwind(AssertUnwindSafe(|| run(params, rx, &mut recorder)));
            match outcome {
                Ok(ticks) => tracing::info!(lobby = %label, ticks, "match ended"),
                Err(panic) => {
                    metrics.inc_match_panics();
                    tracing::error!(
                        lobby = %label,
                        "match failed: the simulation panicked: {}",
                        panic_message(panic.as_ref())
                    );
                    if let Some(recorder) = recorder.as_mut() {
                        let written = catch_unwind(AssertUnwindSafe(|| {
                            recorder.stop(Ending::ServerError, None)
                        }));
                        if let Err(panic) = written {
                            tracing::error!(
                                lobby = %label,
                                "the failed match could not be recorded: {}",
                                panic_message(panic.as_ref())
                            );
                        }
                    }
                    on_failure();
                }
            }
            // Counted out only once the record is handed over, so a server
            // shutting down that waits for its matches has their records.
            drop(recorder);
            live.fetch_sub(1, Ordering::SeqCst);
        })?;
    Ok(tx)
}

/// What a panic said, for the log.
fn panic_message(panic: &(dyn std::any::Any + Send)) -> &str {
    panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(it said nothing)")
}

/// Run a match until it is stopped or nothing can reach it any more.
/// Returns the tick it ended on. The match's recorder is put in `recorder`
/// as soon as there is one.
fn run(params: MatchParams, inputs: Receiver<MatchInput>, recorder: &mut Option<Recorder>) -> u64 {
    let (mut runtime, _) = SimRuntime::start_match(params.tick_rate, params.seed, &params.setup);
    runtime.capture_snapshot();
    let mut world = runtime
        .take_snapshot()
        .unwrap_or_else(|| WorldSnapshot::new(0));
    let recorder = recorder.insert(Recorder::start(
        record::Setup {
            id: params.id,
            started_at: params.started_at,
            seed: params.seed,
            tick_rate: params.tick_rate,
            setup: &params.setup,
            humans: &params.humans,
            ages: record::age_order(runtime.tech_tree()),
            keep_after: params.keep_after,
        },
        &world,
        params.records.clone(),
    ));

    let tick = Duration::from_secs(1) / params.tick_rate.max(1);
    let hash_every = u64::from(params.tick_rate.max(1));
    let mut players: BTreeMap<PlayerId, Outbox> = BTreeMap::new();
    let mut sequence = 0u64;
    let mut next_step = Instant::now() + tick;
    let mut sent_bytes = 0u64;

    tracing::info!(
        lobby = %params.label,
        seed = params.seed,
        players = params.setup.player_count(),
        humans = params.setup.human_count(),
        entities = world.entities.len(),
        "match started"
    );

    loop {
        // Take orders until the next tick is due.
        loop {
            let wait = next_step.saturating_duration_since(Instant::now());
            match inputs.recv_timeout(wait) {
                Ok(MatchInput::Command { .. }) if world.drawn() => continue,
                Ok(MatchInput::Command { player, command }) => {
                    // Stamped for the tick about to run, with the player the
                    // connection belongs to. An earlier tick would be
                    // dropped by the simulation as late.
                    sequence += 1;
                    let tick = runtime.current_tick() + 1;
                    recorder.console_order(&command);
                    recorder.order(tick, player, sequence, &command);
                    runtime.enqueue_commands(vec![StampedCommand::new(
                        tick, player, sequence, command,
                    )]);
                }
                Ok(MatchInput::Attach { player, outbox }) => {
                    // The keyframe is the world as of the last update sent,
                    // so the updates that follow apply to it.
                    let frame = protocol::encode(&ServerMessage::Keyframe(world.clone()));
                    tracing::debug!(
                        lobby = %params.label,
                        player = player.0,
                        tick = world.tick,
                        bytes = frame.len(),
                        "keyframe"
                    );
                    if outbox.send_frame(Bytes::from(frame)) {
                        players.insert(player, outbox);
                    }
                }
                Ok(MatchInput::Detach { player }) => {
                    players.remove(&player);
                }
                Ok(MatchInput::Left { player }) => {
                    players.remove(&player);
                    recorder.left(player);
                    // A seat is held through disconnects. Once it is gone for
                    // good, a Classic clock must not win on its behalf.
                    if params.setup.victory == shared::VictoryCondition::Classic && !world.drawn() {
                        sequence += 1;
                        let tick = runtime.current_tick() + 1;
                        recorder.order(tick, player, sequence, &GameCommand::Resign);
                        runtime.enqueue_commands(vec![StampedCommand::new(
                            tick,
                            player,
                            sequence,
                            GameCommand::Resign,
                        )]);
                    }
                }
                Ok(MatchInput::Stop(ending)) => {
                    recorder.stop(ending, Some(&world));
                    return runtime.current_tick();
                }
                Err(RecvTimeoutError::Disconnected) => {
                    recorder.stop(Ending::Abandoned, Some(&world));
                    return runtime.current_tick();
                }
                Err(RecvTimeoutError::Timeout) => break,
            }
        }

        // Keep the terminal keyframe available to reconnecting players,
        // without sending duplicate ticks or recording more commands.
        if world.drawn() {
            next_step = Instant::now() + Duration::from_secs(60);
            continue;
        }
        runtime.step();
        let Some(next) = runtime.take_snapshot() else {
            continue;
        };
        recorder.tick(&next);
        let mut delta = protocol::diff(&world, &next);
        if next.tick % hash_every == 0 {
            delta.hash = Some(next.compute_hash());
        }
        world = next;

        if !players.is_empty() {
            // Everyone is sent the same bytes.
            let frame = Bytes::from(protocol::encode(&ServerMessage::Update(delta)));
            sent_bytes += frame.len() as u64;
            players.retain(|_, outbox| outbox.send_frame(frame.clone()));
        }

        if world.tick % (hash_every * 30) == 0 {
            tracing::debug!(
                lobby = %params.label,
                tick = world.tick,
                connected = players.len(),
                entities = world.entities.len(),
                bytes_per_second = sent_bytes / 30,
                "match"
            );
            sent_bytes = 0;
        }

        next_step += tick;
        let now = Instant::now();
        let behind = now.saturating_duration_since(next_step);
        if behind > Duration::from_secs(1) {
            params.metrics.inc_slow_ticks();
            // The machine could not keep up. Slow the match down instead of
            // running flat out to catch up.
            tracing::warn!(
                lobby = %params.label,
                tick = world.tick,
                behind_ms = behind.as_millis() as u64,
                entities = world.entities.len(),
                "match is running slow: it fell behind its clock and goes on from here"
            );
            next_step = now + tick;
        }
    }
}
