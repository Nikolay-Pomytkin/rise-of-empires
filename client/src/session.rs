//! Owns `SimRuntime` and steps it on the fixed tick, independent of render FPS.

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use shared::{AiDifficulty, GameCommand, PlayerId, SkirmishSetup, StampedCommand};
use sim::EmpireData;

use crate::game_state::{GameSetupData, GameState};

pub const DEFAULT_TICK_RATE: u32 = 20;
/// A fixed seed, for tests that need the same match every time. A match the
/// player starts gets a seed of its own (see `GameSetupData::seed`).
#[cfg(test)]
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
    /// The seed the current match was started from: its map and its
    /// opponents' temperaments follow from it.
    pub seed: u64,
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
            seed: 0,
        }
    }
}

impl SimSession {
    /// Start a match from `setup`. The local player is player 1; computer
    /// opponents take the ids after it and play inside the sim.
    pub fn start_skirmish(&mut self, tick_rate: u32, seed: u64, setup: &SkirmishSetup) {
        let tick_rate = tick_rate.max(1);
        let (mut runtime, _) = sim::SimRuntime::start_skirmish(tick_rate, seed, setup);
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
        self.seed = seed;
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

/// Who sits in one seat of the match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatKind {
    /// The local player.
    Human,
    Computer(AiDifficulty),
}

/// One empire in the match, for the HUD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seat {
    pub player: PlayerId,
    pub kind: SeatKind,
    /// Empire name, or a plain label when the player picked none.
    pub empire: String,
    /// Leader name; empty when there is none.
    pub leader: String,
    /// The look of the empire's buildings and citizens.
    pub culture: shared::Culture,
}

/// The empires in the current match, in player order. Presentation only:
/// the sim does not know which empire a player leads.
#[derive(Resource, Debug, Clone, Default)]
pub struct MatchRoster {
    pub seats: Vec<Seat>,
}

impl MatchRoster {
    /// Seat the local player, then give each computer opponent an empire,
    /// taken in name order starting after the player's. With more opponents
    /// than other empires, the empires come round again under their next
    /// leader.
    pub fn build(
        player: Option<&shared::PlayerSetup>,
        opponents: &[(PlayerId, AiDifficulty)],
        empires: &EmpireData,
    ) -> Self {
        let all = empires.all_empires();
        let chosen = player.and_then(|setup| empires.get_empire(&setup.empire));
        let leader = player
            .and_then(|setup| empires.get_leader(&setup.leader))
            .map(|(_, leader)| leader.name.clone());

        let mut seats = vec![Seat {
            player: PlayerId::PLAYER_1,
            kind: SeatKind::Human,
            empire: chosen.map_or_else(|| "Your Empire".to_owned(), |empire| empire.name.clone()),
            leader: leader.unwrap_or_default(),
            culture: chosen.map_or_else(shared::Culture::default, |empire| empire.culture),
        }];

        let first = chosen
            .and_then(|mine| all.iter().position(|empire| empire.id == mine.id))
            .map_or(0, |index| index + 1);
        // Everyone but the player's own empire, starting after it.
        let others: Vec<_> = (0..all.len())
            .map(|offset| all[(first + offset) % all.len()])
            .filter(|empire| chosen.is_none_or(|mine| mine.id != empire.id))
            .collect();
        for (index, (id, difficulty)) in opponents.iter().enumerate() {
            let empire = (!others.is_empty()).then(|| others[index % others.len()]);
            // First time round the first leader, second time the second.
            let round = index / others.len().max(1);
            let leader = empire
                .filter(|empire| !empire.leaders.is_empty())
                .map(|empire| &empire.leaders[round % empire.leaders.len()]);
            seats.push(Seat {
                player: *id,
                kind: SeatKind::Computer(*difficulty),
                empire: empire
                    .map_or_else(|| format!("Empire {}", id.0), |empire| empire.name.clone()),
                leader: leader.map(|leader| leader.name.clone()).unwrap_or_default(),
                culture: empire.map_or_else(shared::Culture::default, |empire| empire.culture),
            });
        }
        Self { seats }
    }

    pub fn seat(&self, player: PlayerId) -> Option<&Seat> {
        self.seats.iter().find(|seat| seat.player == player)
    }
}

pub struct SessionPlugin;

impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        app.insert_non_send_resource(SimSession::default())
            .init_resource::<MatchRoster>()
            .add_systems(OnEnter(GameState::InGame), begin_match)
            .add_systems(
                Update,
                drive_sim
                    .after(crate::input::handle_pointer)
                    .run_if(in_state(GameState::InGame)),
            );
    }
}

pub fn begin_match(
    mut session: NonSendMut<SimSession>,
    setup: Res<GameSetupData>,
    empires: Option<Res<EmpireData>>,
    mut roster: ResMut<MatchRoster>,
) {
    if session.started {
        return;
    }
    let skirmish = setup.skirmish_setup();
    crate::render::set_player_colors(crate::render::match_colors(setup.color));
    // Every match has a seed of its own, rolled during setup: the one the
    // settings screen showed the map for.
    let seed = setup.seed;
    session.start_skirmish(DEFAULT_TICK_RATE, seed, &skirmish);

    let opponents = session
        .runtime
        .as_ref()
        .map(|runtime| runtime.ai_players())
        .unwrap_or_default();
    let no_empires = EmpireData::default();
    *roster = MatchRoster::build(
        setup.player_setup.as_ref(),
        &opponents,
        empires.as_deref().unwrap_or(&no_empires),
    );
    info!(
        "Skirmish ready at {} Hz (seed {}) against {} {} computer opponent(s)",
        DEFAULT_TICK_RATE,
        seed,
        skirmish.ai_count(),
        skirmish.difficulty.label()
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

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{PlayerSetup, MAX_AI_OPPONENTS};

    fn opponents(count: u8) -> Vec<(PlayerId, AiDifficulty)> {
        (2..2 + count)
            .map(|id| (PlayerId(id), AiDifficulty::Hard))
            .collect()
    }

    #[test]
    fn a_match_against_opponents_seats_and_steps_them() {
        let mut session = SimSession::default();
        let setup = SkirmishSetup::against_ai(3, AiDifficulty::Easy);
        session.start_skirmish(DEFAULT_TICK_RATE, DEFAULT_SEED, &setup);

        let runtime = session.runtime.as_ref().unwrap();
        assert_eq!(runtime.ai_players().len(), 3);
        assert_eq!(runtime.map().starts().len(), 4);
        assert_eq!(session.current.as_ref().unwrap().players.len(), 4);
        assert_eq!(session.player, PlayerId::PLAYER_1);
        assert_eq!(session.seed, DEFAULT_SEED);
    }

    #[test]
    fn every_opponent_gets_an_empire_other_than_the_players() {
        let empires = sim::load_empire_data();
        let mine = PlayerSetup::new("romans", "julius_caesar");
        let roster = MatchRoster::build(Some(&mine), &opponents(MAX_AI_OPPONENTS), &empires);

        assert_eq!(roster.seats.len(), 8);
        let me = roster.seat(PlayerId::PLAYER_1).unwrap();
        assert_eq!(me.kind, SeatKind::Human);
        assert_eq!(me.empire, empires.get_empire(&mine.empire).unwrap().name);
        assert_eq!(me.leader, "Julius Caesar");

        // Nobody else leads the player's empire, and no two seats share
        // both an empire and a leader, even with more seats than empires.
        assert!(roster.seats[1..]
            .iter()
            .all(|seat| seat.empire != me.empire));
        let mut leaders: Vec<(&str, &str)> = roster
            .seats
            .iter()
            .map(|seat| (seat.empire.as_str(), seat.leader.as_str()))
            .collect();
        leaders.sort_unstable();
        leaders.dedup();
        assert_eq!(leaders.len(), 8, "seats repeat: {:?}", roster.seats);
        // Every other empire is in the match before any comes round again.
        let others = empires.empires.len() - 1;
        let mut first_round: Vec<&str> = roster.seats[1..]
            .iter()
            .take(others)
            .map(|seat| seat.empire.as_str())
            .collect();
        first_round.sort_unstable();
        first_round.dedup();
        assert_eq!(first_round.len(), others.min(7));
        for seat in &roster.seats[1..] {
            assert_eq!(seat.kind, SeatKind::Computer(AiDifficulty::Hard));
            assert!(!seat.leader.is_empty());
            // Each opponent looks like the empire it is named after.
            let empire = empires
                .empires
                .values()
                .find(|empire| empire.name == seat.empire)
                .unwrap();
            assert_eq!(seat.culture, empire.culture);
        }
        // The same choices seat the same empires.
        let again = MatchRoster::build(Some(&mine), &opponents(MAX_AI_OPPONENTS), &empires);
        assert_eq!(roster.seats, again.seats);
    }

    #[test]
    fn a_quick_battle_and_missing_empire_data_still_seat_everyone() {
        let empires = sim::load_empire_data();
        let quick = MatchRoster::build(None, &opponents(2), &empires);
        assert_eq!(quick.seats.len(), 3);
        assert_eq!(quick.seats[0].empire, "Your Empire");

        let bare = MatchRoster::build(None, &opponents(2), &EmpireData::default());
        assert_eq!(bare.seats[2].empire, "Empire 3");
        assert_eq!(MatchRoster::build(None, &[], &empires).seats.len(), 1);
    }
}
