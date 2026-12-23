//! Opponents and aircraft, in whole matches: they raid their rivals and answer
//! raids with guns, by the same commands as anyone, and all of that is saved,
//! hashed and the same every time.

use super::air::{afield, airfield, at_tier, building, raid};
use super::combat::{entity, order, RIVAL};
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
        let left = squadrons_left(&runtime, RIVAL);
        assert!(left >= squadrons, "{difficulty:?}: {left}");
    }
}

/// All `player` has explored is the land about `places`, each this far.
fn has_been(runtime: &mut SimRuntime, player: PlayerId, places: &[((f32, f32), f32)]) {
    let mut seen = Exploration::new(runtime.map().half());
    for &((x, z), far) in places {
        seen.see(player, x, z, far);
    }
    runtime.world_mut().insert_resource(seen);
}

#[test]
fn one_squadron_looks_at_your_city_and_shows_the_others_what_to_bomb() {
    let (mut runtime, bases) = on_wings(AiDifficulty::Hard, 3);
    let (yours, its) = (bases[0].start, bases[1].start);
    // It has only seen where your land begins, not what stands there.
    let edge = toward(yours, its, 20.0);
    has_been(&mut runtime, RIVAL, &[(its, 40.0), (edge, 4.0)]);
    let place = toward(yours, its, 9.0);
    let well = building(&mut runtime, BuildingType::OilWell, ME, place);
    let up = within(&mut runtime, 10, |r| !in_the_air(r, RIVAL).is_empty());
    assert!(up, "someone goes to look");
    // One is enough: nobody follows.
    let knows = |r: &SimRuntime| r.has_seen(RIVAL, place.0 as i32, place.1 as i32);
    let mut most = 0;
    while !knows(&runtime) {
        step(&mut runtime, 1);
        most = most.max(in_the_air(&runtime, RIVAL).len());
        assert!(runtime.current_tick() < 60 * 20, "it gets there");
    }
    assert_eq!(most, 1);
    // What it finds there is worth a raid by the others.
    let raided = within(&mut runtime, 40, |r| entity(r, well).is_none());
    assert!(raided, "then they come");
}

/// A computer opponent's town with an oil well and a dozen infantry, and an
/// airfield of yours with three squadrons in reach of it: the opponent's
/// well, your airfield, and where both are. You know the whole map, and it
/// only its town.
type Raided = (SimRuntime, (EntityId, (f32, f32)), (EntityId, (f32, f32)));

fn within_your_reach(difficulty: AiDifficulty) -> Raided {
    let (mut runtime, bases) = against(difficulty);
    let (x, z) = bases[1].start;
    let at = (x - 12.0, z - 6.0);
    let well = building(&mut runtime, BuildingType::OilWell, RIVAL, at);
    for i in 0..12 {
        let place = (x - 5.0 + i as f32, z + 9.0);
        spawn_unit_at(&mut runtime, UnitType::Infantry, RIVAL, place);
    }
    let place = toward(bases[1].start, bases[0].start, 100.0);
    let (field, _) = airfield(&mut runtime, ME, place, 3);
    has_been(&mut runtime, RIVAL, &[(bases[1].start, 40.0)]);
    let mut seen = runtime.world_mut().resource_mut::<Exploration>();
    seen.see_all(ME);
    runtime.capture_snapshot();
    (runtime, (well, at), (field, place))
}

fn guns(runtime: &SimRuntime) -> usize {
    count(runtime, RIVAL, BuildingType::AntiAirGun)
}

fn squadrons_left(runtime: &SimRuntime, player: PlayerId) -> usize {
    let of = |e: &&EntitySnapshot| e.owner == Some(player) && e.air.is_some();
    snapshot(runtime).entities.iter().filter(of).count()
}

#[test]
fn an_opponent_answers_an_airfield_its_scout_has_found_with_guns_that_stop_raids() {
    for difficulty in [AiDifficulty::Medium, AiDifficulty::Hard] {
        let (mut runtime, _, (field, place)) = within_your_reach(difficulty);
        // It knows of neither airfield nor squadrons.
        assert!(!within(&mut runtime, 40, |r| guns(r) > 0));
        let passes = (place.0 + 8.0, place.1);
        spawn_unit_at(&mut runtime, UnitType::Scout, RIVAL, passes);
        let guarded = within(&mut runtime, 300, |r| guns(r) >= 2);
        assert!(guarded, "{difficulty:?}: two guns within five minutes");
        // A raid on what they guard comes to grief.
        let gun = EntityType::Building(BuildingType::AntiAirGun);
        let mut standing = snapshot(&runtime).entities.iter();
        let gun = standing.find(|e| e.entity_type == gun && e.construction.is_none());
        let at = gun.expect("a gun").position;
        order(&mut runtime, ME, raid(&[field], (at[0], at[2])));
        step(&mut runtime, 60);
        assert_eq!(in_the_air(&runtime, ME).len(), 3);
        within(&mut runtime, 60, |r| in_the_air(r, ME).is_empty());
        let home = squadrons_left(&runtime, ME);
        assert!(home <= 1, "{difficulty:?}: {home} of three came home");
    }
}

#[test]
fn an_opponent_answers_the_first_raid_on_it_with_guns() {
    for difficulty in [AiDifficulty::Medium, AiDifficulty::Hard] {
        let (mut runtime, (well, at), (field, _)) = within_your_reach(difficulty);
        assert!(!within(&mut runtime, 20, |r| guns(r) > 0));
        order(&mut runtime, ME, raid(&[field], at));
        let fell = within(&mut runtime, 40, |r| entity(r, well).is_none());
        assert!(
            fell && guns(&runtime) == 0,
            "{difficulty:?}: nobody saw it coming"
        );
        assert_eq!(squadrons_left(&runtime, ME), 3);
        let guarded = within(&mut runtime, 300, |r| guns(r) >= 2);
        assert!(guarded, "{difficulty:?}: two guns within five minutes");
    }
}

#[test]
fn aircraft_over_an_opponents_town_send_none_of_its_soldiers_anywhere() {
    // Where its soldiers are, second by second, while three squadrons circle
    // over its town and while they stay at home.
    let watched = |over_it: bool| {
        let (mut runtime, bases) = against(AiDifficulty::Hard);
        let (x, z) = bases[1].start;
        for i in 0..12 {
            let place = (x - 5.0 + i as f32, z + 9.0);
            spawn_unit_at(&mut runtime, UnitType::Infantry, RIVAL, place);
        }
        // It knows of the airfield either way, and lays the same guns.
        let place = toward(bases[1].start, bases[0].start, 100.0);
        let (field, _) = airfield(&mut runtime, ME, place, 3);
        let mut seen = runtime.world_mut().resource_mut::<Exploration>();
        seen.see_all(RIVAL);
        if over_it {
            let there = GameCommand::Cover {
                bases: vec![field],
                target_x: x + 10.0,
                target_z: z - 10.0,
            };
            order(&mut runtime, ME, there);
        } else {
            step(&mut runtime, 1);
        }
        let mut soldiers = Vec::new();
        let mut circling = 0;
        for _ in 0..40 {
            step(&mut runtime, 20);
            let theirs = |e: &&EntitySnapshot| {
                e.owner == Some(RIVAL) && e.entity_type == EntityType::Unit(UnitType::Infantry)
            };
            let entities = snapshot(&runtime).entities.iter();
            soldiers.extend(entities.filter(theirs).take(12).map(|e| e.position));
            let near = |e: &&EntitySnapshot| {
                e.airborne() && shared::distance(e.position[0], e.position[2], x, z) < 30.0
            };
            circling += snapshot(&runtime).entities.iter().filter(near).count();
        }
        (soldiers, circling > 20)
    };
    let (quiet, nobody) = watched(false);
    let (raided, there) = watched(true);
    assert!(there && !nobody);
    // (Someone who lays a gun there may push past one of them.)
    let strayed = |(a, b): (&[f32; 3], &[f32; 3])| shared::distance(a[0], a[2], b[0], b[2]) > 1.0;
    assert_eq!(quiet.len(), raided.len());
    assert_eq!(quiet.iter().zip(&raided).filter(|p| strayed(*p)).count(), 0);
}

/// Two opponents who bomb each other, one of whom has yet to see what stands
/// on the other's land.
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
        // A university in its town, an airfield on the way to the other's,
        // and off to its left, too far for its squadrons to guard, a well and
        // a university with a gun.
        let school = toward(base, theirs, 9.0);
        building(&mut runtime, BuildingType::University, player, school);
        let field = toward(base, theirs, 100.0);
        let left = (
            field.0 - (base.1 - field.1) * 0.6,
            field.1 + (base.0 - field.0) * 0.6,
        );
        for (kind, dx, dz) in [
            (BuildingType::OilWell, 0.0, 0.0),
            (BuildingType::University, 20.0, 0.0),
            (BuildingType::AntiAirGun, 20.0, 6.0),
        ] {
            let at = (left.0.round() + dx, left.1.round() + dz);
            building(&mut runtime, kind, player, at);
        }
        airfield(&mut runtime, player, field, 3);
        for i in 0..12 {
            let place = (base.0 - 5.0 + i as f32, base.1 + 9.0);
            spawn_unit_at(&mut runtime, UnitType::Infantry, player, place);
        }
    }
    has_been(
        &mut runtime,
        PlayerId(3),
        &[(other, 40.0), (toward(one, other, 20.0), 4.0)],
    );
    let mut seen = runtime.world_mut().resource_mut::<Exploration>();
    seen.see_all(PlayerId(2));
    runtime.capture_snapshot();
    runtime
}

#[test]
fn a_war_in_the_air_is_the_same_every_time_and_carries_over_in_a_save() {
    let (mut one, mut two) = (a_war_in_the_air(), a_war_in_the_air());
    let mut restored: Option<SimRuntime> = None;
    let hash = |r: &SimRuntime| snapshot(r).compute_hash();
    let mut phases = std::collections::BTreeSet::new();
    let mut remembers = false;
    for tick in 1..=2_400u32 {
        step(&mut one, 1);
        step(&mut two, 1);
        assert_eq!(hash(&one), hash(&two), "tick {tick}");
        if let Some(restored) = &mut restored {
            step(restored, 1);
            assert_eq!(hash(&one), hash(restored), "carried on until {tick}");
        }
        for player in [PlayerId(2), PlayerId(3)] {
            for air in in_the_air(&one, player) {
                phases.insert(format!("{} {:?}", player.0, air.phase));
            }
        }
        if tick % 240 == 0 {
            let saved = one.save().expect("a match that was set up");
            let text = ron::ser::to_string(&saved).expect("written");
            // Somebody knows of squadrons that have come through a raid.
            remembers |= text.contains("raids:1");
            let saved: SavedMatch = ron::from_str(&text).expect("read back");
            let next = SimRuntime::restore(&saved).expect("restores");
            assert_eq!(hash(&one), hash(&next), "as saved at {tick}");
            restored = Some(next);
        }
    }
    for wanted in ["2 Raiding", "3 Raiding"] {
        assert!(phases.contains(wanted), "{wanted}: {phases:?}");
    }
    assert!(remembers);
}
