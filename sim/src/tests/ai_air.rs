//! Opponents and aircraft, in whole matches: they raid their rivals and answer
//! raids with guns, by the same commands as anyone, and all of that is saved,
//! hashed and the same every time.

use super::air::{afield, airfield, at_tier, building, raid};
use super::combat::{entity, hp, order, RIVAL};
use super::economy::{snapshot, step, ME};
use super::spawn_unit_at;
use crate::systems::Exploration;
use crate::*;
use shared::*;

/// You and a computer opponent on open land in the Modern Age, both with
/// plenty of everything.
fn against(difficulty: AiDifficulty) -> (SimRuntime, Vec<SkirmishLayout>) {
    let setup = SkirmishSetup {
        map: MapKind::Open,
        victory: VictoryCondition::Conquest,
        goals: false,
        ..SkirmishSetup::against_ai(1, difficulty)
    };
    let (mut runtime, bases) = SimRuntime::start_match(20, 4242, &setup);
    for player in [ME, RIVAL] {
        let mut world = runtime.sim_world_mut();
        let state = world.get_player_mut(player).expect("a player");
        state.current_age = AgeId::new("modern_age");
        state.population_cap = 200;
        state.resources = ResourceBundle::splat(3000);
    }
    runtime.capture_snapshot();
    (runtime, bases)
}

/// The opponent's, with an airfield and `count` squadrons by its town.
fn on_wings(difficulty: AiDifficulty, count: usize) -> (SimRuntime, Vec<SkirmishLayout>) {
    let (mut runtime, bases) = against(difficulty);
    at_tier(&mut runtime, RIVAL, UnitType::Squadron, 2);
    let (x, z) = bases[1].start;
    building(
        &mut runtime,
        BuildingType::OilWell,
        RIVAL,
        (x - 12.0, z - 6.0),
    );
    airfield(&mut runtime, RIVAL, (x + 12.0, z - 6.0), count);
    (runtime, bases)
}

fn in_the_air(runtime: &SimRuntime, player: PlayerId) -> Vec<AirState> {
    let mine = |e: &&EntitySnapshot| e.owner == Some(player) && e.airborne();
    let entities = snapshot(runtime).entities.iter();
    entities.filter(mine).filter_map(|e| e.air).collect()
}

fn count(runtime: &SimRuntime, player: PlayerId, kind: BuildingType) -> usize {
    let entities = snapshot(runtime).entities.iter();
    entities
        .filter(|e| e.owner == Some(player) && e.entity_type == EntityType::Building(kind))
        .filter(|e| e.construction.is_none())
        .count()
}

/// The place `tiles` from `a` on the way to `b`.
fn toward(a: (f32, f32), b: (f32, f32), tiles: f32) -> (f32, f32) {
    let share = tiles / shared::distance(a.0, a.1, b.0, b.1);
    let along = |a: f32, b: f32| (a + (b - a) * share).round();
    (along(a.0, b.0), along(a.1, b.1))
}

/// Step until `done`, or give up after `seconds`.
fn within(runtime: &mut SimRuntime, seconds: u32, done: impl Fn(&SimRuntime) -> bool) -> bool {
    for _ in 0..seconds * 20 {
        step(runtime, 1);
        if done(runtime) {
            return true;
        }
    }
    false
}

#[test]
fn opponents_bomb_your_wells_and_come_again() {
    for (difficulty, squadrons) in [(AiDifficulty::Medium, 2), (AiDifficulty::Hard, 3)] {
        let (mut runtime, bases) = on_wings(difficulty, squadrons);
        let place = afield(&mut runtime, &bases, 100.0);
        let wells = [0.0, 8.0].map(|dz| {
            building(
                &mut runtime,
                BuildingType::OilWell,
                ME,
                (place.0, place.1 + dz),
            )
        });
        for (raid, down) in [(1, 30), (2, 90)] {
            let fell = within(&mut runtime, down, |r| {
                let standing = wells.iter().filter(|id| entity(r, **id).is_some());
                standing.count() == wells.len() - raid
            });
            assert!(fell, "{difficulty:?}, raid {raid}");
        }
        // Nobody shot at them, and they had everyone they needed.
        let theirs = |e: &&EntitySnapshot| e.owner == Some(RIVAL) && e.air.is_some();
        let left = snapshot(&runtime).entities.iter().filter(theirs).count();
        assert!(left >= squadrons, "{difficulty:?}: {left}");
    }
}

#[test]
fn an_opponent_looks_first_where_it_has_never_been() {
    let (mut runtime, bases) = on_wings(AiDifficulty::Hard, 3);
    let place = afield(&mut runtime, &bases, 100.0);
    // All it knows is the land about its own town.
    let mut seen = Exploration::new(runtime.map().half());
    seen.see(RIVAL, bases[1].start.0, bases[1].start.1, 40.0);
    runtime.world_mut().insert_resource(seen);
    let well = building(&mut runtime, BuildingType::OilWell, ME, place);
    let up = within(&mut runtime, 10, |r| !in_the_air(r, RIVAL).is_empty());
    assert!(up, "someone goes to look");
    let looking = in_the_air(&runtime, RIVAL);
    assert_eq!(looking.len(), 1, "one is enough: {looking:?}");
    assert_eq!(looking[0].phase, AirPhase::Covering);
    assert!(!looking[0].laden);
    let half = hp(&runtime, well);
    let there = |r: &SimRuntime| r.has_seen(RIVAL, place.0 as i32, place.1 as i32);
    assert!(within(&mut runtime, 30, there), "it gets there");
    assert_eq!(hp(&runtime, well), half, "with no bombs");
    let raided = within(&mut runtime, 90, |r| entity(r, well).is_none());
    assert!(raided, "then they come");
}

#[test]
fn an_opponent_answers_an_airfield_with_guns_that_stop_its_raids() {
    for difficulty in [AiDifficulty::Medium, AiDifficulty::Hard] {
        let (mut runtime, bases) = against(difficulty);
        let (x, z) = bases[1].start;
        let well = building(
            &mut runtime,
            BuildingType::OilWell,
            RIVAL,
            (x - 12.0, z - 6.0),
        );
        for i in 0..12 {
            let place = (x - 5.0 + i as f32, z + 9.0);
            spawn_unit_at(&mut runtime, UnitType::Infantry, RIVAL, place);
        }
        runtime.capture_snapshot();
        assert!(!within(&mut runtime, 20, |r| {
            count(r, RIVAL, BuildingType::AntiAirGun) > 0
        }));
        // An airfield of yours that reaches its well.
        let place = toward(bases[1].start, bases[0].start, 100.0);
        let (field, _) = airfield(&mut runtime, ME, place, 3);
        let guarded = within(&mut runtime, 300, |r| {
            count(r, RIVAL, BuildingType::AntiAirGun) >= 2
        });
        assert!(guarded, "{difficulty:?}: two guns within five minutes");
        // Your raid on the well comes to grief.
        let mut seen = runtime.world_mut().resource_mut::<Exploration>();
        seen.see_all(ME);
        let target = (x - 12.0, z - 6.0);
        order(&mut runtime, ME, raid(&[field], target));
        step(&mut runtime, 60);
        assert_eq!(in_the_air(&runtime, ME).len(), 3);
        within(&mut runtime, 60, |r| in_the_air(r, ME).is_empty());
        let mine = |e: &&EntitySnapshot| e.owner == Some(ME) && e.air.is_some();
        let home = snapshot(&runtime).entities.iter().filter(mine).count();
        assert!(home <= 1, "{difficulty:?}: {home} of three came home");
        assert!(entity(&runtime, well).is_some(), "{difficulty:?}");
    }
}

/// Two opponents who bomb each other, one of them half blind, with guns and
/// soldiers about.
fn a_war_in_the_air() -> SimRuntime {
    let setup = SkirmishSetup {
        map: MapKind::Open,
        victory: VictoryCondition::Conquest,
        goals: false,
        ..SkirmishSetup::against_ai(2, AiDifficulty::Hard)
    };
    let (mut runtime, bases) = SimRuntime::start_match(20, 77, &setup);
    let (one, other) = (bases[1].start, bases[2].start);
    for (player, base, theirs) in [(PlayerId(2), one, other), (PlayerId(3), other, one)] {
        let mut world = runtime.sim_world_mut();
        let state = world.get_player_mut(player).expect("a player");
        state.current_age = AgeId::new("modern_age");
        state.population_cap = 200;
        state.resources = ResourceBundle::splat(3000);
        at_tier(&mut runtime, player, UnitType::Squadron, 2);
        let (x, z) = base;
        // Two wells its squadrons can't guard, one of them with a gun by it,
        // and the rest where they can.
        let between = shared::distance(base.0, base.1, theirs.0, theirs.1);
        let out = toward(base, theirs, between / 2.0 - 12.0);
        for (kind, at) in [
            (BuildingType::OilWell, (x - 12.0, z - 6.0)),
            (BuildingType::University, (x + 6.0, z + 12.0)),
            (BuildingType::OilWell, out),
            (BuildingType::OilWell, (out.0 + 16.0, out.1 + 16.0)),
            (BuildingType::AntiAirGun, (out.0 + 20.0, out.1 + 16.0)),
        ] {
            building(&mut runtime, kind, player, at);
        }
        airfield(&mut runtime, player, toward(base, theirs, 16.0), 3);
        for i in 0..12 {
            let place = (x - 5.0 + i as f32, z + 9.0);
            spawn_unit_at(&mut runtime, UnitType::Infantry, player, place);
        }
    }
    runtime
        .world_mut()
        .resource_mut::<Exploration>()
        .see_all(PlayerId(2));
    runtime.capture_snapshot();
    runtime
}

#[test]
fn a_war_in_the_air_is_the_same_every_time_and_carries_over_in_a_save() {
    let (mut one, mut two) = (a_war_in_the_air(), a_war_in_the_air());
    let hash = |r: &SimRuntime| snapshot(r).compute_hash();
    let mut phases = std::collections::BTreeSet::new();
    for tick in 1..=2_400u32 {
        step(&mut one, 1);
        step(&mut two, 1);
        assert_eq!(hash(&one), hash(&two), "tick {tick}");
        for player in [PlayerId(2), PlayerId(3)] {
            for air in in_the_air(&one, player) {
                phases.insert(format!("{} {:?}", player.0, air.phase));
            }
        }
        if tick % 240 == 0 {
            let saved = one.save().expect("a match that was set up");
            let text = ron::ser::to_string(&saved).expect("written");
            let saved: SavedMatch = ron::from_str(&text).expect("read back");
            let mut restored = SimRuntime::restore(&saved).expect("restores");
            let mut original = SimRuntime::restore(&saved).expect("restores");
            assert_eq!(hash(&one), hash(&restored), "as saved at {tick}");
            for later in 1..=100 {
                step(&mut restored, 1);
                step(&mut original, 1);
                assert_eq!(hash(&original), hash(&restored), "{tick} + {later}");
            }
        }
    }
    for wanted in ["2 Raiding", "3 Covering", "3 Raiding"] {
        assert!(phases.contains(wanted), "{wanted}: {phases:?}");
    }
}
