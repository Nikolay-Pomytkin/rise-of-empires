//! Aircraft: raids, cover, what brings them down, and the bases they need.

use super::combat::{at, entity, hp, order, until, RIVAL};
use super::economy::{snapshot, step, ME};
use super::{spawn_finished, spawn_site, spawn_unit_at};
use crate::components::{AirBase, Airborne, Inside, LastHit, Mission, Squadron, UnderConstruction};
use crate::systems::{berths, TAKE_OFF_GAP};
use crate::*;
use shared::*;

const RATE: u32 = 20;

/// Two humans on open land, in `age` with everything a town may need.
pub(crate) fn air_match(age: &str) -> (SimRuntime, Vec<SkirmishLayout>) {
    let setup = SkirmishSetup {
        map: MapKind::Open,
        extra_humans: 1,
        victory: VictoryCondition::Conquest,
        goals: false,
        ..SkirmishSetup::default()
    };
    let (mut runtime, bases) = SimRuntime::start_match(RATE, 4242, &setup);
    for player in [ME, RIVAL] {
        let mut world = runtime.sim_world_mut();
        let state = world.get_player_mut(player).expect("a player");
        state.current_age = AgeId::new(age);
        state.population_cap = 500;
        state.resources = ResourceBundle::splat(5000);
    }
    runtime.capture_snapshot();
    (runtime, bases)
}

/// Raise `player`'s units to `tier` of `unit`, by its research.
pub(super) fn at_tier(runtime: &mut SimRuntime, player: PlayerId, unit: UnitType, tier: u8) {
    let ids: Vec<String> = GameData::embedded()
        .tech_tree
        .techs
        .iter()
        .filter(|tech| {
            tech.effects.iter().any(
                |e| matches!(e, TechEffect::UnitUpgrade { unit: u, tier: t } if *u == unit && *t <= tier),
            )
        })
        .map(|tech| tech.id.clone())
        .collect();
    let mut world = runtime.sim_world_mut();
    let state = world.get_player_mut(player).unwrap();
    for id in ids {
        if !state.researched_techs.contains(&id) {
            state.researched_techs.push(id);
        }
    }
}

pub(crate) fn building(
    runtime: &mut SimRuntime,
    kind: BuildingType,
    player: PlayerId,
    at: (f32, f32),
) -> EntityId {
    let def = runtime.building_def(kind).expect("a definition").clone();
    spawn_finished(runtime, &def, player, at)
}

/// `count` squadrons of `player`'s at home at `base`, armed and ready.
pub(super) fn squadrons(
    runtime: &mut SimRuntime,
    player: PlayerId,
    base: EntityId,
    count: usize,
) -> Vec<EntityId> {
    let place = at(runtime, base);
    (0..count)
        .map(|_| {
            let id = spawn_unit_at(runtime, UnitType::Squadron, player, place);
            let entity = runtime.sim_world_mut().get_bevy_entity(id).unwrap();
            runtime
                .world_mut()
                .entity_mut(entity)
                .insert((Inside(base), Squadron::at_home(base)));
            id
        })
        .collect()
}

/// An airfield of `player`'s with `count` squadrons.
pub(crate) fn airfield(
    runtime: &mut SimRuntime,
    player: PlayerId,
    place: (f32, f32),
    count: usize,
) -> (EntityId, Vec<EntityId>) {
    let base = building(runtime, BuildingType::Airfield, player, place);
    runtime.capture_snapshot();
    let home = squadrons(runtime, player, base, count);
    runtime.capture_snapshot();
    (base, home)
}

pub(crate) fn raid(bases: &[EntityId], (x, z): (f32, f32)) -> GameCommand {
    GameCommand::Raid {
        bases: bases.to_vec(),
        target_x: x,
        target_z: z,
        squadrons: None,
    }
}

fn cover(bases: &[EntityId], (x, z): (f32, f32)) -> GameCommand {
    GameCommand::Cover {
        bases: bases.to_vec(),
        target_x: x,
        target_z: z,
    }
}

fn air(runtime: &SimRuntime, id: EntityId) -> Option<AirState> {
    entity(runtime, id)?.air
}

fn phase(runtime: &SimRuntime, id: EntityId) -> Option<AirPhase> {
    air(runtime, id).map(|air| air.phase)
}

fn oil(runtime: &SimRuntime, player: PlayerId) -> u32 {
    snapshot(runtime)
        .players
        .iter()
        .find(|p| p.id == player)
        .unwrap()
        .resources
        .oil
}

fn set_oil(runtime: &mut SimRuntime, player: PlayerId, oil: u32) {
    let mut world = runtime.sim_world_mut();
    world.get_player_mut(player).unwrap().resources.oil = oil;
}

/// Land nobody holds, `away` tiles from player 1's town and as far again from
/// the rival's, which both have seen.
pub(super) fn afield(runtime: &mut SimRuntime, bases: &[SkirmishLayout], away: f32) -> (f32, f32) {
    let ((x, z), rival) = (bases[0].start, bases[1].start);
    let length = shared::distance(x, z, rival.0, rival.1);
    // Square to the line between the two.
    let side = ((rival.1 - z) / length, -(rival.0 - x) / length);
    let place = (x + side.0 * away, z + side.1 * away);
    let mut seen = runtime
        .world_mut()
        .resource_mut::<crate::systems::Exploration>();
    for player in [ME, RIVAL] {
        seen.see(player, place.0, place.1, 40.0);
    }
    place
}

/// Every squadron's definition at `tier`.
pub(super) fn def(tier: u8) -> UnitDef {
    GameData::embedded()
        .unit_defs
        .for_tier(UnitType::Squadron, tier)
        .unwrap()
        .clone()
}

/// Take a building down, as its last blow would.
fn fell(runtime: &mut SimRuntime, id: EntityId, by: PlayerId) {
    let entity = runtime.sim_world_mut().get_bevy_entity(id).unwrap();
    let mut target = runtime.world_mut().entity_mut(entity);
    target.get_mut::<Health>().unwrap().current = 0;
    target.insert(LastHit(by));
}

#[test]
fn an_airfield_waits_for_its_age_and_an_oil_well_and_trains_three_squadrons() {
    let (mut runtime, bases) = air_match("enlightenment_age");
    let builders = bases[0].citizens.clone();
    let (x, z) = bases[0].start;
    let site = |dx: i32| GameCommand::Build {
        builders: builders.clone(),
        building_type: BuildingType::Airfield,
        grid_x: tile_grid_step(x.round() as i32 + dx),
        grid_z: tile_grid_step(z.round() as i32),
    };
    let fields = |runtime: &SimRuntime| {
        snapshot(runtime)
            .entities
            .iter()
            .filter(|e| e.entity_type == EntityType::Building(BuildingType::Airfield))
            .map(|e| e.id)
            .collect::<Vec<_>>()
    };
    let spot = |runtime: &mut SimRuntime| {
        // The first site along the row that will do.
        for dx in [8, -8, 7, -7, 9, -9] {
            order(runtime, ME, site(dx));
            if !fields(runtime).is_empty() {
                return true;
            }
        }
        false
    };
    // Before its age, and before there is oil to fly on.
    building(&mut runtime, BuildingType::OilWell, ME, (x + 16.0, z + 4.0));
    assert!(!spot(&mut runtime), "not in the Enlightenment Age");
    let (mut runtime, bases) = air_match("industrial_age");
    let _ = bases;
    assert!(!spot(&mut runtime), "not without an oil well");
    building(&mut runtime, BuildingType::OilWell, ME, (x + 16.0, z + 4.0));
    assert!(spot(&mut runtime), "an airfield is laid");
    let base = fields(&runtime)[0];
    // A second in the same city is refused.
    for dx in [8, -8] {
        order(&mut runtime, ME, site(dx));
    }
    assert_eq!(fields(&runtime).len(), 1);
    // A foundation is no base.
    assert_eq!(entity(&runtime, base).unwrap().air_base, None);
    until(&mut runtime, 20 * 120, |r| {
        entity(r, base).unwrap().construction.is_none()
    });
    assert_eq!(
        entity(&runtime, base).unwrap().air_base,
        Some(AirBaseState {
            squadrons: 3,
            cover: None
        })
    );

    let before = snapshot(&runtime).players[0].population;
    let train = GameCommand::QueueUnit {
        building: base,
        unit_type: UnitType::Squadron,
    };
    for _ in 0..5 {
        order(&mut runtime, ME, train.clone());
    }
    let queue = |runtime: &SimRuntime| {
        entity(runtime, base)
            .and_then(|e| e.production_queue.as_ref())
            .map_or(0, |q| q.items.len())
    };
    assert_eq!(queue(&runtime), 3, "no more than it has room for");
    until(&mut runtime, 20 * 60, |r| queue(r) == 0);
    let flown: Vec<_> = snapshot(&runtime)
        .entities
        .iter()
        .filter(|e| e.air.is_some())
        .cloned()
        .collect();
    assert_eq!(flown.len(), 3);
    for squadron in &flown {
        // At home, out of sight, armed and ready.
        assert_eq!(squadron.inside, Some(base));
        let air = squadron.air.unwrap();
        assert_eq!((air.base, air.phase), (Some(base), AirPhase::Ready));
        assert_eq!(squadron.combat, None);
    }
    assert_eq!(snapshot(&runtime).players[0].population, before + 9);
    // Full, though nothing is in training.
    order(&mut runtime, ME, train);
    assert_eq!(queue(&runtime), 0);
}

#[test]
fn a_raid_flies_out_bombs_comes_home_and_rearms() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 80.0);
    let town = bases[0].start;
    let (base, home) = airfield(&mut runtime, ME, town, 3);
    let well = building(&mut runtime, BuildingType::OilWell, RIVAL, place);
    let castle = building(
        &mut runtime,
        BuildingType::Castle,
        RIVAL,
        (place.0 + 7.0, place.1),
    );
    let stock = oil(&runtime, ME);
    // Room in store for what they bring down.
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .resources
        .wood = 0;
    let def = def(1);
    let flight = def.flight.unwrap();
    order(&mut runtime, ME, raid(&[base], (place.0 - 3.0, place.1)));

    // One after another, each burning its oil as it goes.
    assert_eq!(phase(&runtime, home[0]), Some(AirPhase::Raiding));
    assert_eq!(phase(&runtime, home[1]), Some(AirPhase::Ready));
    assert_eq!(oil(&runtime, ME), stock - flight.oil);
    step(&mut runtime, TAKE_OFF_GAP * 2);
    assert!(home
        .iter()
        .all(|id| phase(&runtime, *id) == Some(AirPhase::Raiding)));
    assert_eq!(oil(&runtime, ME), stock - 3 * flight.oil);
    let out = air(&runtime, home[0]).unwrap();
    assert_eq!((out.base, out.target), (Some(base), Some(well)));
    assert_eq!(out.place, Some([place.0 - 3.0, place.1]));
    assert!(out.laden);
    let flying = entity(&runtime, home[0]).unwrap();
    assert!(flying.airborne() && flying.inside.is_none());

    // In the air it takes no orders of its own: to go elsewhere, to stop, or
    // to be got rid of.
    let straight = air(&runtime, home[0]).unwrap().heading;
    for command in [
        GameCommand::Move {
            entities: home.clone(),
            target_x: town.0 - 30.0,
            target_z: town.1,
            facing: None,
        },
        GameCommand::Stop {
            entities: home.clone(),
        },
        GameCommand::Delete {
            entities: home.clone(),
        },
    ] {
        order(&mut runtime, ME, command);
    }
    let now = air(&runtime, home[0]).unwrap();
    assert_eq!(now.phase, AirPhase::Raiding);
    let turned = now.heading[0] * straight[0] + now.heading[1] * straight[1];
    assert!(turned > 0.9999, "straight on: {turned}");

    // Straight there at its own pace.
    let there = shared::distance(town.0, town.1, place.0, place.1);
    let ticks = (there / def.speed * RATE as f32) as u32;
    step(&mut runtime, ticks - TAKE_OFF_GAP * 2 - 3 - 4);
    assert_eq!(hp(&runtime, well), Some(900), "not there yet");
    until(&mut runtime, 12, |r| hp(r, well) < Some(900));
    // Three bombs of a hundred on an oil well with no armour.
    assert_eq!(hp(&runtime, well), Some(600));
    let back = air(&runtime, home[0]).unwrap();
    assert_eq!((back.phase, back.laden), (AirPhase::Returning, false));
    assert_eq!(back.place, None);
    // The snapshot tells what it bombed, for a moment.
    let struck = |r: &SimRuntime| entity(r, home[0]).unwrap().combat;
    let bombed = struck(&runtime).expect("shown as it lets go");
    assert_eq!((bombed.target, bombed.strikes), (well, 1));
    until(&mut runtime, 20, |r| entity(r, well).is_none());
    step(&mut runtime, 20);
    assert_eq!(struck(&runtime), None, "but not all the way home");
    // Exactly enough for the well: nothing was left for the castle.
    assert_eq!(hp(&runtime, castle), Some(4000));
    // Its loot is the raiders' owner's, as for any building brought down.
    assert!(snapshot(&runtime).players[0].looted.wood > 0);

    // Home a little faster without the bombs, and down to rearm.
    until(&mut runtime, ticks, |r| {
        phase(r, home[0]) == Some(AirPhase::Rearming)
    });
    let landed = entity(&runtime, home[0]).unwrap();
    assert_eq!(landed.inside, Some(base));
    assert_eq!(at(&runtime, home[0]), at(&runtime, base));
    let rearm = flight.rearm_seconds * RATE;
    assert_eq!(landed.air.unwrap().ticks_left, rearm);
    // Until then it goes nowhere.
    step(&mut runtime, 20);
    let paid = oil(&runtime, ME);
    order(&mut runtime, ME, raid(&[base], (place.0 + 7.0, place.1)));
    step(&mut runtime, 20);
    assert_eq!(oil(&runtime, ME), paid);
    until(&mut runtime, rearm, |r| {
        phase(r, home[0]) == Some(AirPhase::Ready)
    });
    order(&mut runtime, ME, raid(&[base], (place.0 + 7.0, place.1)));
    assert_eq!(phase(&runtime, home[0]), Some(AirPhase::Raiding));
}

#[test]
fn raids_go_only_where_their_owner_has_been_and_they_can_reach() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 80.0);
    let town = bases[0].start;
    let (base, home) = airfield(&mut runtime, ME, town, 3);
    let well = building(&mut runtime, BuildingType::OilWell, RIVAL, place);
    let stock = oil(&runtime, ME);
    let grounded = |runtime: &mut SimRuntime, command: GameCommand, why: &str| {
        order(runtime, ME, command);
        step(runtime, 10);
        assert_eq!(phase(runtime, home[0]), Some(AirPhase::Ready), "{why}");
        assert_eq!(oil(runtime, ME), stock, "{why}");
    };
    // A step past its reach, or not a place.
    let reach = def(1).flight.unwrap().reach;
    let far = afield(&mut runtime, &bases, reach + 1.0);
    building(&mut runtime, BuildingType::OilWell, RIVAL, far);
    grounded(&mut runtime, raid(&[base], far), "out of reach");
    grounded(&mut runtime, raid(&[base], (f32::NAN, 0.0)), "nowhere");
    // Somewhere never seen, whatever is there.
    let hidden = (place.0 + 60.0, place.1);
    building(&mut runtime, BuildingType::OilWell, RIVAL, hidden);
    assert!(!runtime
        .world_mut()
        .resource::<crate::systems::Exploration>()
        .has_seen(ME, hidden.0, hidden.1));
    grounded(&mut runtime, raid(&[base], hidden), "never seen");
    // A rival can't send them, nor through a base that isn't theirs.
    order(&mut runtime, RIVAL, raid(&[base], place));
    step(&mut runtime, 10);
    assert_eq!(phase(&runtime, home[0]), Some(AirPhase::Ready));

    // One squadron, when only one is asked for.
    order(
        &mut runtime,
        ME,
        GameCommand::Raid {
            bases: vec![base],
            target_x: place.0,
            target_z: place.1,
            squadrons: Some(1),
        },
    );
    step(&mut runtime, 20);
    let up = home
        .iter()
        .filter(|id| phase(&runtime, **id) == Some(AirPhase::Raiding))
        .count();
    assert_eq!(up, 1);
    let _ = well;
}

#[test]
fn several_bases_raid_together_the_nearest_first() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 80.0);
    let near = (
        (bases[0].start.0 + place.0) / 2.0,
        (bases[0].start.1 + place.1) / 2.0,
    );
    let (far, slow) = airfield(&mut runtime, ME, bases[0].start, 2);
    let (close, quick) = airfield(&mut runtime, ME, near, 2);
    building(&mut runtime, BuildingType::Castle, RIVAL, place);
    order(
        &mut runtime,
        ME,
        GameCommand::Raid {
            bases: vec![far, close, far],
            target_x: place.0,
            target_z: place.1,
            squadrons: Some(3),
        },
    );
    step(&mut runtime, 20);
    let up = |ids: &[EntityId]| {
        ids.iter()
            .filter(|id| phase(&runtime, **id) == Some(AirPhase::Raiding))
            .count()
    };
    assert_eq!((up(&quick), up(&slow)), (2, 1));
}

#[test]
fn squadrons_fly_only_while_there_is_oil() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 60.0);
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 3);
    let castle = building(&mut runtime, BuildingType::Castle, RIVAL, place);
    let one = def(1).flight.unwrap().oil;
    // Enough for two of the three.
    set_oil(&mut runtime, ME, 2 * one + one / 2);
    order(&mut runtime, ME, raid(&[base], place));
    step(&mut runtime, 20);
    let up = |runtime: &SimRuntime| {
        home.iter()
            .filter(|id| entity(runtime, **id).is_some_and(|e| e.airborne()))
            .count()
    };
    assert_eq!((up(&runtime), oil(&runtime, ME)), (2, one / 2));
    assert_eq!(phase(&runtime, home[2]), Some(AirPhase::Ready));
    until(&mut runtime, 20 * 30, |r| up(r) == 0);
    let bombed = hp(&runtime, castle).unwrap();
    assert_eq!(4000 - bombed, 2 * 3 * (100 - 4), "two squadrons' bombs");

    // Told to cover a place with none, they wait for some.
    order(&mut runtime, ME, cover(&[base], place));
    step(&mut runtime, 20 * 40);
    assert_eq!(up(&runtime), 0);
    assert_eq!(oil(&runtime, ME), one / 2);
    set_oil(&mut runtime, ME, one);
    step(&mut runtime, 5);
    assert_eq!((up(&runtime), oil(&runtime, ME)), (1, 0));
}

#[test]
fn cover_stands_until_it_is_moved_or_called_off() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 50.0);
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 1);
    let flight = def(1).flight.unwrap();
    order(&mut runtime, ME, cover(&[base], place));
    let state = |r: &SimRuntime| entity(r, base).unwrap().air_base.unwrap();
    assert_eq!(state(&runtime).cover, Some([place.0, place.1]));
    let flyer = home[0];
    assert_eq!(phase(&runtime, flyer), Some(AirPhase::Covering));
    assert!(!air(&runtime, flyer).unwrap().laden, "no bombs");
    until(&mut runtime, 20 * 10, |r| {
        let (x, z) = at(r, flyer);
        shared::distance(x, z, place.0, place.1) <= 6.0
    });
    // Round and round over it, never still, for as long as it carries.
    let mut last = at(&runtime, flyer);
    for _ in 0..200 {
        step(&mut runtime, 1);
        let now = at(&runtime, flyer);
        assert!(shared::distance(now.0, now.1, last.0, last.1) > 0.4);
        assert!(shared::distance(now.0, now.1, place.0, place.1) < 12.0);
        last = now;
    }
    until(&mut runtime, flight.cover_seconds * RATE, |r| {
        phase(r, flyer) == Some(AirPhase::Returning)
    });
    until(&mut runtime, 20 * 10, |r| {
        phase(r, flyer) == Some(AirPhase::Rearming)
    });
    // And out again, by itself.
    let paid = oil(&runtime, ME);
    until(&mut runtime, flight.rearm_seconds * RATE + 2, |r| {
        phase(r, flyer) == Some(AirPhase::Covering)
    });
    assert_eq!(oil(&runtime, ME), paid - flight.oil);

    // Somewhere else: whoever is up goes there at once.
    let next = (place.0 + 20.0, place.1);
    order(&mut runtime, ME, cover(&[base], next));
    assert_eq!(state(&runtime).cover, Some([next.0, next.1]));
    assert_eq!(air(&runtime, flyer).unwrap().place, Some([next.0, next.1]));
    // Too far to cover: refused, and it goes on as it was.
    order(&mut runtime, ME, cover(&[base], bases[1].start));
    assert_eq!(state(&runtime).cover, Some([next.0, next.1]));
    // Called off: home, and it stays there.
    order(
        &mut runtime,
        ME,
        GameCommand::Stop {
            entities: vec![base],
        },
    );
    assert_eq!(state(&runtime).cover, None);
    assert_eq!(phase(&runtime, flyer), Some(AirPhase::Returning));
    until(&mut runtime, 20 * 20, |r| {
        phase(r, flyer) == Some(AirPhase::Rearming)
    });
    step(&mut runtime, flight.rearm_seconds * RATE + 40);
    assert_eq!(phase(&runtime, flyer), Some(AirPhase::Ready));
}

#[test]
fn squadrons_over_a_place_spread_out_round_it() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 50.0);
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 3);
    order(&mut runtime, ME, cover(&[base], place));
    step(&mut runtime, 20 * 12);
    for _ in 0..60 {
        step(&mut runtime, 1);
        for (one, other) in [(0, 1), (1, 2), (2, 0)] {
            let (a, b) = (at(&runtime, home[one]), at(&runtime, home[other]));
            let apart = shared::distance(a.0, a.1, b.0, b.1);
            assert!(apart > 5.0, "{one} and {other} fly {apart} apart");
        }
    }
}

/// What a raid of three biplane squadrons does to a castle with `guns` round
/// it: hit points taken, and squadrons lost.
fn raid_on_guns(guns: usize) -> (u32, usize) {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 80.0);
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 3);
    let castle = building(&mut runtime, BuildingType::Castle, RIVAL, place);
    let spots = [(3.5, 0.0), (-3.5, 0.0), (0.0, 3.5), (0.0, -3.5)];
    for (dx, dz) in &spots[..guns] {
        building(
            &mut runtime,
            BuildingType::AntiAirGun,
            RIVAL,
            (place.0 + dx, place.1 + dz),
        );
    }
    order(&mut runtime, ME, raid(&[base], place));
    step(&mut runtime, 20);
    until(&mut runtime, 20 * 60, |r| {
        home.iter()
            .all(|id| entity(r, *id).is_none_or(|e| !e.airborne()))
    });
    let lost = home
        .iter()
        .filter(|id| entity(&runtime, **id).is_none())
        .count();
    (4000 - hp(&runtime, castle).unwrap(), lost)
}

#[test]
fn guns_shoot_raiders_down_and_enough_of_them_stop_a_raid() {
    let results: Vec<(u32, usize)> = std::thread::scope(|scope| {
        let runs: Vec<_> = [0, 1, 2, 4]
            .map(|guns| scope.spawn(move || raid_on_guns(guns)))
            .into();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    let full = 9 * (100 - 4);
    assert_eq!(results[0], (full, 0), "nothing stops an unopposed raid");
    // More guns, less damage and more squadrons lost.
    assert_eq!(results[1].0, full, "one gun alone stops nothing");
    assert!(results[2].1 >= 1, "{results:?}");
    assert!(results[3].0 < full, "{results:?}");
    assert_eq!(results[3].1, 3, "{results:?}");
    for pair in results.windows(2) {
        assert!(
            pair[1].0 <= pair[0].0 && pair[1].1 >= pair[0].1,
            "{results:?}"
        );
    }
}

#[test]
fn guns_hit_only_aircraft_and_better_with_the_modern_age() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 60.0);
    let gun = building(&mut runtime, BuildingType::AntiAirGun, RIVAL, place);
    let foot = spawn_unit_at(
        &mut runtime,
        UnitType::Infantry,
        ME,
        (place.0 + 4.0, place.1),
    );
    let whole = {
        runtime.capture_snapshot();
        hp(&runtime, foot).unwrap()
    };
    order(
        &mut runtime,
        ME,
        GameCommand::SetStance {
            entities: vec![foot],
            stance: Stance::HoldGround,
        },
    );
    step(&mut runtime, 60);
    assert_eq!(hp(&runtime, foot), Some(whole), "not a shot at a soldier");
    assert_eq!(entity(&runtime, gun).unwrap().combat, None);

    // One squadron circling over it, in reach all the while.
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 2);
    let hit = |runtime: &mut SimRuntime, flyer: EntityId| {
        until(runtime, 20 * 20, |r| hp(r, flyer) < Some(150));
        let (left, target) = (
            hp(runtime, flyer).unwrap(),
            entity(runtime, gun).unwrap().combat.unwrap().target,
        );
        assert_eq!(target, flyer);
        150 - left
    };
    order(
        &mut runtime,
        ME,
        GameCommand::Raid {
            bases: vec![base],
            target_x: place.0,
            target_z: place.1,
            squadrons: Some(1),
        },
    );
    assert_eq!(hit(&mut runtime, home[0]), 40);
    until(&mut runtime, 20 * 60, |r| {
        entity(r, home[0]).is_none_or(|e| !e.airborne())
    });
    runtime
        .sim_world_mut()
        .get_player_mut(RIVAL)
        .unwrap()
        .current_age = AgeId::new("modern_age");
    order(&mut runtime, ME, raid(&[base], place));
    assert_eq!(hit(&mut runtime, home[1]), 70);
}

#[test]
fn riflemen_shoot_at_aircraft_and_pikemen_and_castles_do_not() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 60.0);
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 1);
    at_tier(&mut runtime, RIVAL, UnitType::Archer, 3);
    building(&mut runtime, BuildingType::Castle, RIVAL, place);
    let foot: Vec<EntityId> = (0..4)
        .map(|i| {
            spawn_unit_at(
                &mut runtime,
                UnitType::Infantry,
                RIVAL,
                (place.0 - 4.0, place.1 + i as f32),
            )
        })
        .collect();
    // A castle and pikemen under it, and it comes home whole.
    order(&mut runtime, ME, raid(&[base], place));
    let flyer = home[0];
    until(&mut runtime, 20 * 60, |r| {
        phase(r, flyer) == Some(AirPhase::Rearming)
    });
    assert_eq!(hp(&runtime, flyer), Some(150));
    // Nor did they run after it.
    for id in &foot {
        let (x, z) = at(&runtime, *id);
        assert!(shared::distance(x, z, place.0 - 4.0, place.1 + 1.5) < 4.0);
    }

    // Riflemen on their way past shoot as they walk, and walk on.
    let rifles: Vec<EntityId> = (0..6)
        .map(|i| {
            spawn_unit_at(
                &mut runtime,
                UnitType::Archer,
                RIVAL,
                (place.0 + 4.0, place.1 - 8.0 + i as f32 * 0.7),
            )
        })
        .collect();
    until(&mut runtime, 20 * 40, |r| {
        phase(r, flyer) == Some(AirPhase::Ready)
    });
    order(&mut runtime, ME, raid(&[base], place));
    until(&mut runtime, 20 * 20, |r| {
        let (x, z) = at(r, flyer);
        shared::distance(x, z, place.0, place.1) < 14.0
    });
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Move {
            entities: rifles.clone(),
            target_x: place.0 + 4.0,
            target_z: place.1 + 14.0,
            facing: None,
        },
    );
    until(&mut runtime, 40, |r| hp(r, flyer) < Some(150));
    let shooter = rifles
        .iter()
        .filter_map(|id| entity(&runtime, *id))
        .find(|e| e.combat.is_some())
        .expect("one shows whom it shoots at");
    assert_eq!(shooter.combat.unwrap().target, flyer);
    let before = at(&runtime, rifles[0]);
    step(&mut runtime, 40);
    let after = at(&runtime, rifles[0]);
    assert!(
        after.1 - before.1 > 3.0,
        "it never broke step: {before:?} {after:?}"
    );
    // 8 at 75% is 6 a shot.
    let left = hp(&runtime, flyer).unwrap();
    assert!((150 - left) % 6 == 0 && left < 150, "{left}");
}

#[test]
fn a_soldier_busy_on_the_ground_leaves_aircraft_alone() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 60.0);
    at_tier(&mut runtime, RIVAL, UnitType::Archer, 3);
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 1);
    let rifle = spawn_unit_at(&mut runtime, UnitType::Archer, RIVAL, place);
    let wall = building(
        &mut runtime,
        BuildingType::Castle,
        ME,
        (place.0 + 5.0, place.1),
    );
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Attack {
            entities: vec![rifle],
            target: wall,
        },
    );
    until(&mut runtime, 200, |r| {
        entity(r, rifle).is_some_and(|e| e.combat.is_some_and(|c| c.in_range))
    });
    // Nor can it be ordered at one in flight.
    order(&mut runtime, ME, cover(&[base], place));
    until(&mut runtime, 20 * 20, |r| {
        let (x, z) = at(r, home[0]);
        shared::distance(x, z, place.0, place.1) < 5.5
    });
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Attack {
            entities: vec![rifle],
            target: home[0],
        },
    );
    step(&mut runtime, 40);
    let Some(state) = entity(&runtime, rifle) else {
        // The castle got it first: it never looked up.
        assert_eq!(hp(&runtime, home[0]), Some(150));
        return;
    };
    assert_eq!(state.combat.map(|c| c.target), Some(wall));
    assert_eq!(hp(&runtime, home[0]), Some(150));
}

/// Raiders against a castle guarded by `guard` of the rival's squadrons at
/// home beside it: damage done, raiders lost, defenders lost.
fn raid_on_squadrons(raiders: usize, guard: usize) -> (u32, usize, usize) {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 85.0);
    let (base, mine) = airfield(&mut runtime, ME, bases[0].start, raiders);
    let castle = building(&mut runtime, BuildingType::Castle, RIVAL, place);
    let (_, theirs) = airfield(&mut runtime, RIVAL, (place.0 + 9.0, place.1 + 4.0), guard);
    order(&mut runtime, ME, raid(&[base], place));
    let down = |r: &SimRuntime, ids: &[EntityId]| {
        ids.iter()
            .all(|id| entity(r, *id).is_none_or(|e| !e.airborne()))
    };
    step(&mut runtime, 20);
    until(&mut runtime, 20 * 120, |r| {
        down(r, &mine) && down(r, &theirs)
    });
    let lost = |ids: &[EntityId]| {
        ids.iter()
            .filter(|id| entity(&runtime, **id).is_none())
            .count()
    };
    (
        4000 - hp(&runtime, castle).unwrap(),
        lost(&mine),
        lost(&theirs),
    )
}

#[test]
fn squadrons_at_home_go_up_to_meet_a_raid() {
    let (unmet, met) = std::thread::scope(|scope| {
        let unmet = scope.spawn(|| raid_on_squadrons(3, 0));
        let met = scope.spawn(|| raid_on_squadrons(3, 3));
        (unmet.join().unwrap(), met.join().unwrap())
    });
    assert_eq!(unmet, (9 * 96, 0, 0));
    assert!(met.1 >= 1, "some raiders are shot down: {met:?}");
    assert!(met.0 <= unmet.0);
    // Loaded with bombs they can't shoot back, so the raiders lose more.
    assert!(met.1 >= met.2, "{met:?}");
}

#[test]
fn they_go_up_only_for_what_is_theirs_and_only_with_oil() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 85.0);
    let (base, _) = airfield(&mut runtime, ME, bases[0].start, 1);
    building(&mut runtime, BuildingType::Castle, RIVAL, place);
    let (_, guard) = airfield(&mut runtime, RIVAL, (place.0 + 9.0, place.1), 1);
    set_oil(&mut runtime, RIVAL, 3);
    order(&mut runtime, ME, raid(&[base], place));
    let mut highest = 0;
    for _ in 0..20 * 40 {
        step(&mut runtime, 1);
        highest += usize::from(phase(&runtime, guard[0]) == Some(AirPhase::Intercepting));
    }
    assert_eq!((highest, oil(&runtime, RIVAL)), (0, 3), "no oil, no flight");
    // With some, up it goes, and comes home when they are gone.
    set_oil(&mut runtime, RIVAL, 100);
    until(&mut runtime, 20 * 60, |r| {
        snapshot(r)
            .entities
            .iter()
            .filter(|e| e.owner == Some(ME))
            .all(|e| e.air.is_none_or(|air| air.phase == AirPhase::Ready))
    });
    order(&mut runtime, ME, raid(&[base], place));
    until(&mut runtime, 20 * 20, |r| {
        phase(r, guard[0]) == Some(AirPhase::Intercepting)
    });
    // Not before the raid was near.
    let raider = snapshot(&runtime)
        .entities
        .iter()
        .find(|e| e.airborne() && e.owner == Some(ME))
        .unwrap();
    let away = shared::distance(raider.position[0], raider.position[2], place.0, place.1);
    assert!(
        (RAID_WARNING - 2.0..=RAID_WARNING).contains(&away),
        "{away}"
    );
    until(&mut runtime, 20 * 60, |r| {
        phase(r, guard[0]).is_none_or(|p| p == AirPhase::Rearming)
    });
}

#[test]
fn cover_meets_raiders_and_shields_what_is_under_it() {
    let covered = |escort: usize| {
        let (mut runtime, bases) = air_match("industrial_age");
        let place = afield(&mut runtime, &bases, 85.0);
        let (base, mine) = airfield(&mut runtime, ME, bases[0].start, 3);
        building(&mut runtime, BuildingType::Castle, RIVAL, place);
        // Their airfield is too far off to meet the raid from home.
        let away = (place.0 + 50.0, place.1);
        let (theirs, _) = airfield(&mut runtime, RIVAL, away, escort);
        order(&mut runtime, RIVAL, cover(&[theirs], place));
        step(&mut runtime, 20 * 10);
        order(&mut runtime, ME, raid(&[base], place));
        step(&mut runtime, 20);
        until(&mut runtime, 20 * 60, |r| {
            mine.iter()
                .all(|id| entity(r, *id).is_none_or(|e| !e.airborne()))
        });
        mine.iter()
            .filter(|id| entity(&runtime, **id).is_none())
            .count()
    };
    let (none, three) = std::thread::scope(|scope| {
        let none = scope.spawn(|| covered(0));
        let three = scope.spawn(|| covered(3));
        (none.join().unwrap(), three.join().unwrap())
    });
    assert_eq!(none, 0);
    assert!(three >= 1, "cover brings raiders down: {three}");
}

#[test]
fn nobody_goes_up_against_a_raid_of_their_own_on_what_they_have_just_taken() {
    // An army and a raid go for the same city, and the army has it while the
    // raiders are still on their way. Squadrons of the same side live near it
    // and circle over it.
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 60.0);
    let city = building(&mut runtime, BuildingType::TownCenter, RIVAL, place);
    step(&mut runtime, 1);
    let mark = (place.0 + 8.0, place.1);
    let castle = building(&mut runtime, BuildingType::Castle, RIVAL, mark);
    let (base, raiders) = airfield(&mut runtime, ME, bases[0].start, 1);
    let (_, guard) = airfield(&mut runtime, ME, (place.0, place.1 - 30.0), 1);
    let (watch, patrol) = airfield(&mut runtime, ME, (place.0, place.1 + 45.0), 1);
    order(&mut runtime, ME, cover(&[watch], mark));
    step(&mut runtime, 20 * 8);
    order(&mut runtime, ME, raid(&[base], mark));
    until(&mut runtime, 20 * 10, |r| {
        let (x, z) = at(r, raiders[0]);
        shared::distance(x, z, mark.0, mark.1) < 40.0
    });
    assert_eq!(air(&runtime, raiders[0]).unwrap().target, Some(castle));
    fell(&mut runtime, city, ME);
    step(&mut runtime, 1);
    assert_eq!(entity(&runtime, castle).unwrap().owner, Some(ME));
    for tick in 1..=20 * 5 {
        step(&mut runtime, 1);
        assert_eq!(
            phase(&runtime, guard[0]),
            Some(AirPhase::Ready),
            "tick {tick}"
        );
        let after = air(&runtime, patrol[0]).unwrap().target;
        assert_eq!(after, None, "tick {tick}");
    }
}

#[test]
fn bombs_never_take_a_city_and_the_soldier_who_does_gets_it() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 60.0);
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 3);
    let city = building(&mut runtime, BuildingType::TownCenter, RIVAL, place);
    let farm = building(
        &mut runtime,
        BuildingType::Farm,
        RIVAL,
        (place.0 + 6.0, place.1),
    );
    step(&mut runtime, 1);
    let (_, max) = entity(&runtime, city).unwrap().health.unwrap();
    let floor = city_floor(max);
    assert_eq!(floor, max / 4);
    let mut lowest = max;
    // As many raids as would take it twice over.
    let raids = 2 * max / (9 * 98) + 1;
    for _ in 0..raids {
        order(&mut runtime, ME, raid(&[base], place));
        step(&mut runtime, 20);
        until(&mut runtime, 20 * 60, |r| {
            home.iter().all(|id| !entity(r, *id).unwrap().airborne())
        });
        // Rearmed at once, for the test.
        for id in &home {
            let entity = runtime.sim_world_mut().get_bevy_entity(*id).unwrap();
            runtime
                .world_mut()
                .get_mut::<Squadron>(entity)
                .unwrap()
                .rearm = 0;
        }
        lowest = lowest.min(hp(&runtime, city).unwrap());
    }
    assert_eq!(lowest, floor, "down to a quarter, and no lower");
    let state = entity(&runtime, city).unwrap();
    assert_eq!((state.owner, state.assimilating), (Some(RIVAL), None));
    // With the city as low as they can bring it, they bombed what else there
    // was to bomb nearby.
    assert!(entity(&runtime, farm).is_none());

    // The soldier who strikes the last blow takes it.
    let foot = spawn_unit_at(
        &mut runtime,
        UnitType::Infantry,
        ME,
        (place.0 - 4.0, place.1),
    );
    let town = runtime.sim_world_mut().get_bevy_entity(city).unwrap();
    runtime.world_mut().get_mut::<Health>(town).unwrap().current = 5;
    order(
        &mut runtime,
        ME,
        GameCommand::Attack {
            entities: vec![foot],
            target: city,
        },
    );
    until(&mut runtime, 200, |r| {
        entity(r, city).unwrap().owner == Some(ME)
    });
}

#[test]
fn a_foundation_and_an_engine_are_bombed_in_full_and_a_soldier_hardly() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 60.0);
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 3);
    let one = |x: f32, z: f32| GameCommand::Raid {
        bases: vec![base],
        target_x: x,
        target_z: z,
        squadrons: Some(1),
    };
    // Two soldiers beside a siege engine: the engine is what they hit.
    let engine = spawn_unit_at(&mut runtime, UnitType::Catapult, RIVAL, place);
    let foot = spawn_unit_at(
        &mut runtime,
        UnitType::Infantry,
        RIVAL,
        (place.0 + 1.0, place.1),
    );
    runtime.capture_snapshot();
    let whole = hp(&runtime, foot).unwrap();
    order(&mut runtime, ME, one(place.0 + 1.0, place.1));
    until(&mut runtime, 20 * 20, |r| entity(r, engine).is_none());
    assert_eq!(hp(&runtime, foot), Some(whole), "not a scratch");
    // With only the soldier there, him: three bombs at 15%, less his armour.
    order(&mut runtime, ME, one(place.0, place.1));
    until(&mut runtime, 20 * 20, |r| hp(r, foot) < Some(whole));
    let armor = GameData::embedded()
        .unit_defs
        .for_type(UnitType::Infantry)
        .unwrap()
        .armor;
    assert_eq!(hp(&runtime, foot), Some(whole - 3 * (15 - armor)));
    assert_eq!(phase(&runtime, home[1]), Some(AirPhase::Returning));
    // A town still going up is any other building.
    let def = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .clone();
    let site = spawn_site(&mut runtime, &def, RIVAL, (place.0 + 30.0, place.1));
    order(&mut runtime, ME, one(place.0 + 30.0, place.1));
    until(&mut runtime, 20 * 20, |r| entity(r, site).is_none());
}

#[test]
fn raiders_follow_what_moves_and_turn_to_what_is_left() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 80.0);
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 3);
    let engine = spawn_unit_at(&mut runtime, UnitType::Trebuchet, RIVAL, place);
    let farm = building(
        &mut runtime,
        BuildingType::Farm,
        RIVAL,
        (place.0, place.1 - 5.0),
    );
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Move {
            entities: vec![engine],
            target_x: place.0 + 20.0,
            target_z: place.1,
            facing: None,
        },
    );
    order(&mut runtime, ME, raid(&[base], place));
    until(&mut runtime, 20 * 20, |r| entity(r, engine).is_none());
    // The first did for the engine; the rest came round to the farm.
    until(&mut runtime, 20 * 20, |r| entity(r, farm).is_none());
    until(&mut runtime, 20 * 60, |r| {
        home.iter()
            .all(|id| phase(r, *id) == Some(AirPhase::Rearming))
    });
}

#[test]
fn a_raid_that_finds_nothing_there_brings_its_bombs_home() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 80.0);
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 1);
    let farm = building(&mut runtime, BuildingType::Farm, RIVAL, place);
    order(&mut runtime, ME, raid(&[base], place));
    step(&mut runtime, 60);
    fell(&mut runtime, farm, ME);
    step(&mut runtime, 3);
    // It goes on to the place all the same, and turns back over it: staying
    // at home, or turning at once, would tell what nobody there has seen.
    let state = air(&runtime, home[0]).unwrap();
    assert_eq!((state.phase, state.target), (AirPhase::Raiding, None));
    until(&mut runtime, 20 * 20, |r| {
        phase(r, home[0]) == Some(AirPhase::Returning)
    });
    let (x, z) = at(&runtime, home[0]);
    assert!(shared::distance(x, z, place.0, place.1) < 3.0);
    assert!(air(&runtime, home[0]).unwrap().laden);
    until(&mut runtime, 20 * 20, |r| {
        phase(r, home[0]) == Some(AirPhase::Rearming)
    });
    assert!(!air(&runtime, home[0]).unwrap().laden);
}

#[test]
fn a_base_lost_sends_its_squadrons_to_the_nearest_with_room() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 80.0);
    let town = bases[0].start;
    let (base, away) = airfield(&mut runtime, ME, town, 3);
    // Room for one at a field on their way, for two at another well off it,
    // and a rival's, which is no use to them.
    let along = |t: f32, off: f32| {
        let (dx, dz) = ((place.0 - town.0) / 80.0, (place.1 - town.1) / 80.0);
        (town.0 + dx * t - dz * off, town.1 + dz * t + dx * off)
    };
    let (near, _) = airfield(&mut runtime, ME, along(30.0, 8.0), 2);
    let (far, _) = airfield(&mut runtime, ME, along(30.0, 60.0), 1);
    airfield(&mut runtime, RIVAL, along(30.0, -12.0), 0);
    let castle = building(&mut runtime, BuildingType::Castle, RIVAL, place);
    order(&mut runtime, ME, raid(&[base], place));
    step(&mut runtime, 40);
    fell(&mut runtime, base, RIVAL);
    step(&mut runtime, 2);
    assert!(entity(&runtime, base).is_none());
    // Each has a berth kept from that moment, and flies on to its target.
    let homes: Vec<_> = away
        .iter()
        .map(|id| air(&runtime, *id).unwrap().base)
        .collect();
    assert_eq!(homes, [Some(near), Some(far), Some(far)]);
    assert!(away
        .iter()
        .all(|id| phase(&runtime, *id) == Some(AirPhase::Raiding)));
    until(&mut runtime, 20 * 60, |r| {
        away.iter()
            .all(|id| phase(r, *id) == Some(AirPhase::Rearming))
    });
    assert!(hp(&runtime, castle) < Some(4000));
    assert_eq!(entity(&runtime, away[0]).unwrap().inside, Some(near));
    assert_eq!(entity(&runtime, away[1]).unwrap().inside, Some(far));
    // Both are full now: neither trains another.
    let train = |building| GameCommand::QueueUnit {
        building,
        unit_type: UnitType::Squadron,
    };
    for field in [near, far] {
        order(&mut runtime, ME, train(field));
        assert!(entity(&runtime, field)
            .unwrap()
            .production_queue
            .as_ref()
            .unwrap()
            .items
            .is_empty());
    }
}

#[test]
fn with_nowhere_to_land_they_circle_and_are_lost_unless_a_berth_comes_free() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 50.0);
    let (base, away) = airfield(&mut runtime, ME, bases[0].start, 2);
    // The only other field is full.
    let (other, full) = airfield(&mut runtime, ME, (place.0, place.1 + 40.0), 3);
    building(&mut runtime, BuildingType::Castle, RIVAL, place);
    let population = |r: &SimRuntime| snapshot(r).players[0].population;
    let before = population(&runtime);
    order(&mut runtime, ME, raid(&[base], place));
    step(&mut runtime, 40);
    fell(&mut runtime, base, RIVAL);
    until(&mut runtime, 20 * 20, |r| {
        away.iter()
            .all(|id| phase(r, *id) == Some(AirPhase::Returning))
    });
    for id in &away {
        let state = air(&runtime, *id).unwrap();
        assert_eq!(state.base, None);
        assert!(state.ticks_left > 0 && state.ticks_left <= DITCH_SECONDS * RATE);
    }
    step(&mut runtime, 40);
    // A squadron of the full field's is lost: one of them takes its place.
    let gone = runtime.sim_world_mut().get_bevy_entity(full[0]).unwrap();
    runtime.world_mut().get_mut::<Health>(gone).unwrap().current = 0;
    step(&mut runtime, 2);
    assert_eq!(air(&runtime, away[0]).unwrap().base, Some(other));
    assert_eq!(air(&runtime, away[1]).unwrap().base, None);
    until(&mut runtime, DITCH_SECONDS * RATE, |r| {
        entity(r, away[1]).is_none()
    });
    until(&mut runtime, 20 * 20, |r| {
        phase(r, away[0]) == Some(AirPhase::Rearming)
    });
    assert_eq!(population(&runtime), before - 6, "two squadrons fewer");
}

#[test]
fn squadrons_on_the_ground_are_lost_with_their_base() {
    // Destroyed, they go with it.
    let (mut runtime, bases) = air_match("industrial_age");
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 2);
    fell(&mut runtime, base, RIVAL);
    step(&mut runtime, 2);
    assert!(home.iter().all(|id| entity(&runtime, *id).is_none()));

    // Taken with its city, they are lost just the same: the captor gets an
    // empty field. Those in the air are not.
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 60.0);
    let city = building(&mut runtime, BuildingType::TownCenter, ME, place);
    step(&mut runtime, 1);
    let field = (place.0 + 7.0, place.1);
    let (base, home) = airfield(&mut runtime, ME, field, 3);
    let (other, _) = airfield(&mut runtime, ME, bases[0].start, 0);
    let castle = (place.0, place.1 + 30.0);
    building(&mut runtime, BuildingType::Castle, RIVAL, castle);
    order(
        &mut runtime,
        ME,
        GameCommand::Raid {
            bases: vec![base],
            target_x: castle.0,
            target_z: castle.1,
            squadrons: Some(1),
        },
    );
    step(&mut runtime, 10);
    assert!(entity(&runtime, home[0]).unwrap().airborne());
    // Told to cover somewhere, with no oil to go there on.
    set_oil(&mut runtime, ME, 0);
    order(&mut runtime, ME, cover(&[base], place));
    let covers = |r: &SimRuntime| entity(r, base).unwrap().air_base.unwrap().cover;
    assert!(covers(&runtime).is_some());
    let people = |r: &SimRuntime| [0, 1].map(|player| snapshot(r).players[player].population);
    let before = people(&runtime);
    fell(&mut runtime, city, RIVAL);
    step(&mut runtime, 1);
    assert_eq!(entity(&runtime, base).unwrap().owner, Some(RIVAL));
    for id in &home[1..] {
        assert!(entity(&runtime, *id).is_none(), "one on the ground");
    }
    let room = def(1).population;
    assert_eq!(people(&runtime), [before[0] - 2 * room, before[1]]);
    step(&mut runtime, 1);
    assert_eq!(entity(&runtime, home[0]).unwrap().owner, Some(ME));
    assert_eq!(air(&runtime, home[0]).unwrap().base, Some(other));

    // Nobody flies from it while it settles, whatever it was told before.
    let theirs = squadrons(&mut runtime, RIVAL, base, 1)[0];
    runtime.capture_snapshot();
    assert_eq!(covers(&runtime), None);
    order(&mut runtime, RIVAL, cover(&[base], place));
    step(&mut runtime, 20);
    assert_eq!(phase(&runtime, theirs), Some(AirPhase::Ready));
    until(&mut runtime, 20 * 70, |r| {
        entity(r, base).unwrap().assimilating.is_none()
    });
    order(&mut runtime, RIVAL, cover(&[base], place));
    step(&mut runtime, 2);
    assert_eq!(phase(&runtime, theirs), Some(AirPhase::Covering));
}

#[test]
fn squadrons_fly_home_to_a_base_that_moves() {
    // A ship standing in for the carrier to come: anything can be a base.
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 60.0);
    let ship = spawn_unit_at(
        &mut runtime,
        UnitType::Cavalry,
        ME,
        (bases[0].start.0 + 8.0, bases[0].start.1),
    );
    let deck = runtime.sim_world_mut().get_bevy_entity(ship).unwrap();
    runtime
        .world_mut()
        .entity_mut(deck)
        .insert(AirBase::default());
    runtime.capture_snapshot();
    let home = squadrons(&mut runtime, ME, ship, 2);
    building(&mut runtime, BuildingType::Castle, RIVAL, place);
    // It moves off with one of them aboard, which goes with it.
    order(
        &mut runtime,
        ME,
        GameCommand::Raid {
            bases: vec![ship],
            target_x: place.0,
            target_z: place.1,
            squadrons: Some(1),
        },
    );
    let left = at(&runtime, ship);
    order(
        &mut runtime,
        ME,
        GameCommand::Move {
            entities: vec![ship],
            target_x: left.0 + 20.0,
            target_z: left.1 + 6.0,
            facing: None,
        },
    );
    until(&mut runtime, 20 * 60, |r| {
        phase(r, home[0]) == Some(AirPhase::Rearming)
    });
    let now = at(&runtime, ship);
    assert!(shared::distance(now.0, now.1, left.0, left.1) > 10.0);
    assert_eq!(at(&runtime, home[0]), now);
    assert_eq!(at(&runtime, home[1]), now);
    // Sunk with both aboard, both are gone; it is told by the next tick.
    runtime.world_mut().get_mut::<Health>(deck).unwrap().current = 0;
    step(&mut runtime, 2);
    assert!(home.iter().all(|id| entity(&runtime, *id).is_none()));
}

#[test]
fn aircraft_take_no_attrition_push_nobody_and_see_where_they_fly() {
    let (mut runtime, bases) = air_match("industrial_age");
    let there = bases[1].start;
    // Right over the rival's town: their land, and their people on it.
    let near = (there.0 - 70.0, there.1);
    let (base, home) = airfield(&mut runtime, ME, near, 1);
    let citizen = bases[1].citizens[0];
    step(&mut runtime, 20);
    let stood = at(&runtime, citizen);
    let unseen = (stood.0 + 6.0, stood.1 + 6.0);
    let seen = |r: &mut SimRuntime| {
        r.world_mut()
            .resource::<crate::systems::Exploration>()
            .has_seen(ME, unseen.0, unseen.1)
    };
    assert!(!seen(&mut runtime));
    order(&mut runtime, ME, cover(&[base], stood));
    let flyer = home[0];
    until(&mut runtime, 20 * 20, |r| {
        let (x, z) = at(r, flyer);
        shared::distance(x, z, stood.0, stood.1) < 5.5
    });
    let entity_of = runtime.sim_world_mut().get_bevy_entity(flyer).unwrap();
    // Wounded, so that healing would show as much as attrition.
    runtime
        .world_mut()
        .get_mut::<Health>(entity_of)
        .unwrap()
        .current = 100;
    // Right over somebody's head, again and again.
    for _ in 0..100 {
        let mut place = runtime.world_mut().entity_mut(entity_of);
        assert!(place.contains::<Airborne>());
        *place.get_mut::<SimPosition>().unwrap() = SimPosition::new(stood.0, stood.1);
        step(&mut runtime, 1);
        assert_eq!(at(&runtime, citizen), stood, "nobody is pushed aside");
    }
    assert_eq!(hp(&runtime, flyer), Some(100), "no attrition, no healing");
    assert!(seen(&mut runtime), "it saw what it flew over");
    // Fog hides nothing in the sim, but its owner's map grows as it flies.
}

#[test]
fn research_makes_fighter_bombers_of_them_even_in_the_air() {
    let (mut runtime, bases) = air_match("industrial_age");
    let place = afield(&mut runtime, &bases, 80.0);
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 1);
    let research = GameCommand::ResearchTech {
        building: base,
        tech_id: TechId::new("squadron_2"),
    };
    order(&mut runtime, ME, research.clone());
    let queued = |r: &SimRuntime| {
        !entity(r, base)
            .unwrap()
            .production_queue
            .as_ref()
            .unwrap()
            .items
            .is_empty()
    };
    assert!(!queued(&runtime), "not before the Modern Age");
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .current_age = AgeId::new("modern_age");
    step(&mut runtime, 1);
    order(&mut runtime, ME, research);
    assert!(queued(&runtime));
    order(&mut runtime, ME, cover(&[base], place));
    let flyer = home[0];
    step(&mut runtime, 20);
    assert_eq!(entity(&runtime, flyer).unwrap().health, Some((150, 150)));
    until(&mut runtime, 20 * 60, |r| !queued(r));
    step(&mut runtime, 1);
    assert_eq!(entity(&runtime, flyer).unwrap().health, Some((240, 240)));
    assert_eq!(berths(&GameData::embedded(), None), 0);
}

/// A ship of the rival's under a squadron of player 1's that covers the
/// place, in the ship's reach: the match, the squadron and the ship. If
/// `busy`, it is shooting at a university of player 1's meanwhile.
fn under_cover(ship: UnitType, tier: u8, busy: bool) -> (SimRuntime, EntityId, EntityId) {
    let (mut runtime, bases) = air_match("modern_age");
    let place = afield(&mut runtime, &bases, 60.0);
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 1);
    at_tier(&mut runtime, RIVAL, ship, tier);
    let ship = spawn_unit_at(&mut runtime, ship, RIVAL, place);
    if busy {
        let shore = (place.0 + 5.0, place.1);
        let target = building(&mut runtime, BuildingType::University, ME, shore);
        let entities = vec![ship];
        order(
            &mut runtime,
            RIVAL,
            GameCommand::Attack { entities, target },
        );
    }
    order(&mut runtime, ME, cover(&[base], place));
    until(&mut runtime, 20 * 20, |r| {
        let (x, z) = at(r, home[0]);
        shared::distance(x, z, place.0, place.1) < 5.0
    });
    (runtime, home[0], ship)
}

#[test]
fn a_destroyers_guns_keep_firing_at_aircraft_whatever_else_it_does() {
    let guns = GameData::embedded().unit_defs;
    let guns = guns.for_tier(UnitType::Warship, 4).unwrap().flak.unwrap();
    for busy in [false, true] {
        let (mut runtime, flyer, ship) = under_cover(UnitType::Warship, 4, busy);
        let flying = runtime.sim_world_mut().get_bevy_entity(flyer).unwrap();
        // Told over and over to stand where it is, which doesn't load them
        // any faster. Only the order to stop is one it can carry out.
        let mut hits = Vec::new();
        for tick in 0..4 * guns.cooldown_ticks {
            let mut health = runtime.world_mut().get_mut::<Health>(flying).unwrap();
            health.current = health.max;
            if !busy {
                let entities = vec![ship];
                order(&mut runtime, RIVAL, GameCommand::Stop { entities });
            } else {
                step(&mut runtime, 1);
            }
            let hurt = 150 - hp(&runtime, flyer).unwrap();
            if hurt > 0 {
                assert_eq!(hurt, guns.attack);
                hits.push(tick);
            }
        }
        assert_eq!(hits.len(), 4, "busy {busy}: {hits:?}");
        let gaps = hits.windows(2).map(|pair| pair[1] - pair[0]);
        assert!(gaps.eq([guns.cooldown_ticks; 3]), "{hits:?}");
        // It shows whom they are shooting at.
        let fighting = entity(&runtime, ship).unwrap().combat.unwrap();
        assert_eq!((fighting.target, fighting.in_range), (flyer, true));
    }
    // The big ones go on at the enemy on the shore all the while, as often as
    // with nobody in the air.
    let (mut runtime, _, ship) = under_cover(UnitType::Warship, 4, true);
    let university = EntityType::Building(BuildingType::University);
    let shore = |r: &SimRuntime| {
        let there = snapshot(r)
            .entities
            .iter()
            .find(|e| e.entity_type == university);
        there.unwrap().health.unwrap().0
    };
    let data = GameData::embedded();
    let def = data.unit_defs.for_tier(UnitType::Warship, 4).unwrap();
    let armor = data
        .building_defs
        .for_type(BuildingType::University)
        .unwrap()
        .armor;
    let before = shore(&runtime);
    step(&mut runtime, 2 * def.attack_cooldown_ticks);
    assert_eq!(
        before - shore(&runtime),
        2 * def.damage_to_building(armor, 0)
    );
    assert!(entity(&runtime, ship).is_some());
}

#[test]
fn destroyer_reports_only_the_guns_that_fired_even_when_both_hit() {
    let (mut runtime, flyer, ship) = under_cover(UnitType::Warship, 4, true);
    let shore = snapshot(&runtime)
        .entities
        .iter()
        .find(|e| e.entity_type == EntityType::Building(BuildingType::University))
        .unwrap()
        .id;
    let shell = NavalShot {
        ship,
        target: shore,
        flak: false,
    };
    let burst = NavalShot {
        ship,
        target: flyer,
        flak: true,
    };
    let hull = runtime.sim_world_mut().get_bevy_entity(ship).unwrap();
    let flying = runtime.sim_world_mut().get_bevy_entity(flyer).unwrap();

    // Both ready together. After that, the ship reloads on its two real
    // clocks. Keep the squadron alive for a full surface reload.
    runtime
        .world_mut()
        .get_mut::<CombatStats>(hull)
        .unwrap()
        .cooldown_remaining = 0;
    runtime
        .world_mut()
        .get_mut::<Combatant>(hull)
        .unwrap()
        .flak_cooldown = 0;
    let data = GameData::embedded();
    let def = data.unit_defs.for_tier(UnitType::Warship, 4).unwrap();
    let guns = def.flak.unwrap();
    for tick in 0..=def.attack_cooldown_ticks {
        let mut health = runtime.world_mut().get_mut::<Health>(flying).unwrap();
        let full = health.max;
        health.current = full;
        let before = hp(&runtime, shore).unwrap();
        runtime.step();
        let mut expected = Vec::new();
        if tick.is_multiple_of(def.attack_cooldown_ticks) {
            expected.push(shell);
        }
        if tick.is_multiple_of(guns.cooldown_ticks) {
            expected.push(burst);
        }
        let world = snapshot(&runtime);
        assert_eq!(world.naval_fire, expected, "tick {tick}");
        assert_eq!(
            hp(&runtime, shore).unwrap() < before,
            expected.contains(&shell)
        );
        assert_eq!(
            hp(&runtime, flyer).unwrap() < full,
            expected.contains(&burst)
        );
        if tick == 0 {
            // A save made on a double discharge restores the same picture.
            let hash = world.compute_hash();
            let save = ron::to_string(&runtime.save().unwrap()).unwrap();
            let mut restored = SimRuntime::restore(&ron::from_str(&save).unwrap()).unwrap();
            assert_eq!(snapshot(&restored).compute_hash(), hash);
            restored.step();
            assert!(snapshot(&restored).naval_fire.is_empty());
        }
    }
}

#[test]
fn guns_for_aircraft_have_a_reach_of_their_own() {
    let (mut runtime, flyer, ship) = under_cover(UnitType::Warship, 4, false);
    let mut data = runtime.world_mut().resource_mut::<GameData>();
    let mut defs = data.unit_defs.units.iter_mut();
    let guns = defs.find_map(|def| def.flak.as_mut()).unwrap();
    guns.range = 0.5;
    let hold = at(&runtime, ship);
    let mut left = hp(&runtime, flyer);
    for _ in 0..80 {
        step(&mut runtime, 1);
        let (x, z) = at(&runtime, flyer);
        let away = shared::distance(x, z, hold.0, hold.1);
        let now = hp(&runtime, flyer);
        // Well within the reach of the big ones all the time.
        assert!(away < 6.0, "{away}");
        assert!(now == left || away < 1.6, "hit at {away}");
        left = now;
    }
    assert!(left.is_some());
}

#[test]
fn no_other_ship_can_do_anything_about_aircraft() {
    for (ship, tier) in [
        (UnitType::Warship, 3),
        (UnitType::HeavyWarship, 3),
        (UnitType::HeavyWarship, 4),
    ] {
        let (mut runtime, flyer, _) = under_cover(ship, tier, false);
        step(&mut runtime, 100);
        assert_eq!(hp(&runtime, flyer), Some(150), "{ship:?} of tier {tier}");
    }
}

/// Everything at once: raids out and home, cover, a guard going up, guns,
/// riflemen and a Destroyer shooting, a base lost with its squadrons out.
fn a_busy_sky() -> SimRuntime {
    let (mut runtime, bases) = air_match("modern_age");
    let place = afield(&mut runtime, &bases, 80.0);
    at_tier(&mut runtime, RIVAL, UnitType::Archer, 4);
    at_tier(&mut runtime, ME, UnitType::Squadron, 2);
    let (base, _) = airfield(&mut runtime, ME, bases[0].start, 3);
    let (forward, _) = airfield(
        &mut runtime,
        ME,
        (bases[0].start.0 + 12.0, bases[0].start.1 + 12.0),
        2,
    );
    building(&mut runtime, BuildingType::Castle, RIVAL, place);
    building(
        &mut runtime,
        BuildingType::AntiAirGun,
        RIVAL,
        (place.0 + 4.0, place.1),
    );
    let (theirs, _) = airfield(&mut runtime, RIVAL, (place.0 + 12.0, place.1 + 6.0), 3);
    for i in 0..6 {
        spawn_unit_at(
            &mut runtime,
            UnitType::Archer,
            RIVAL,
            (place.0 - 4.0, place.1 + i as f32),
        );
    }
    at_tier(&mut runtime, RIVAL, UnitType::Warship, 4);
    let berth = (place.0, place.1 - 6.0);
    spawn_unit_at(&mut runtime, UnitType::Warship, RIVAL, berth);
    let stamped =
        |tick, sequence, player, command| StampedCommand::new(tick, player, sequence, command);
    runtime.enqueue_commands(vec![
        stamped(2, 0, ME, raid(&[base], place)),
        stamped(30, 1, ME, cover(&[forward], (place.0 - 10.0, place.1))),
        stamped(400, 2, RIVAL, cover(&[theirs], place)),
        stamped(1100, 3, ME, raid(&[base, forward], place)),
    ]);
    runtime
}

#[test]
fn flights_are_the_same_every_time_and_carry_over_in_every_phase() {
    let mut one = a_busy_sky();
    let mut two = a_busy_sky();
    let hash = |r: &SimRuntime| snapshot(r).compute_hash();
    let mut phases = std::collections::BTreeSet::new();
    let mut homeless = false;
    for tick in 1..=1_700u32 {
        if tick == 1_150 {
            // Both bases go while their squadrons are out.
            for runtime in [&mut one, &mut two] {
                let fields: Vec<EntityId> = snapshot(runtime)
                    .entities
                    .iter()
                    .filter(|e| e.air_base.is_some() && e.owner == Some(ME))
                    .map(|e| e.id)
                    .collect();
                for field in fields {
                    fell(runtime, field, RIVAL);
                }
            }
        }
        step(&mut one, 1);
        step(&mut two, 1);
        assert_eq!(hash(&one), hash(&two), "tick {tick}");
        for entity in &snapshot(&one).entities {
            if let Some(air) = entity.air {
                phases.insert(format!("{:?} {}", air.phase, air.laden));
                homeless |= air.base.is_none();
            }
        }
        // Saved at any moment of it, it goes on the same.
        if tick % 85 == 0 {
            let saved = one.save().expect("a match that was set up");
            let text = ron::ser::to_string(&saved).expect("written");
            let saved: SavedMatch = ron::from_str(&text).expect("read back");
            let mut restored = SimRuntime::restore(&saved).expect("restores");
            assert_eq!(hash(&one), hash(&restored), "as saved at {tick}");
            let mut original = SimRuntime::restore(&saved).expect("restores");
            for later in 1..=60 {
                step(&mut restored, 1);
                step(&mut original, 1);
                assert_eq!(hash(&original), hash(&restored), "{tick} + {later}");
            }
        }
    }
    for wanted in [
        "Ready false",
        "Rearming false",
        "Raiding true",
        "Covering false",
        "Intercepting false",
        "Returning false",
    ] {
        assert!(phases.contains(wanted), "{wanted}: {phases:?}");
    }
    assert!(homeless, "someone was left with nowhere to go");
}

#[test]
fn the_hash_sees_every_part_of_a_flight() {
    let (mut runtime, bases) = air_match("industrial_age");
    let (base, home) = airfield(&mut runtime, ME, bases[0].start, 1);
    let entity = runtime.sim_world_mut().get_bevy_entity(home[0]).unwrap();
    let field = runtime.sim_world_mut().get_bevy_entity(base).unwrap();
    let digest = |r: &mut SimRuntime| {
        r.capture_snapshot();
        (snapshot(r).sim_digest, snapshot(r).compute_hash())
    };
    let plain = digest(&mut runtime);
    type Edit = fn(&mut Squadron);
    let edits: [(&str, Edit); 10] = [
        ("base", |s| s.base = None),
        ("mission", |s| s.mission = Mission::Return),
        ("place", |s| {
            s.mission = Mission::Raid {
                place: (1.0, 2.0),
                target: None,
            }
        }),
        ("rearm", |s| s.rearm = 9),
        ("hold", |s| s.hold = 9),
        ("heading", |s| s.heading = (0.0, 1.0)),
        ("bombs", |s| s.laden = true),
        ("foe", |s| s.foe = Some(EntityId(3))),
        ("fuel", |s| s.fuel = 9),
        ("strikes", |s| {
            s.strikes = 1;
            s.struck = Some(EntityId(3));
        }),
    ];
    for (what, edit) in edits {
        let before = *runtime.world_mut().get::<Squadron>(entity).unwrap();
        edit(&mut runtime.world_mut().get_mut::<Squadron>(entity).unwrap());
        assert_ne!(digest(&mut runtime).0, plain.0, "the hash misses {what}");
        *runtime.world_mut().get_mut::<Squadron>(entity).unwrap() = before;
    }
    assert_eq!(digest(&mut runtime), plain);
    runtime.world_mut().get_mut::<AirBase>(field).unwrap().cover = Some((1.0, 2.0));
    let covered = digest(&mut runtime);
    assert!(covered.0 != plain.0 && covered.1 != plain.1);
    // Nor does it miss whom a ship shoots at up there, or when it can again.
    let ship = spawn_unit_at(&mut runtime, UnitType::Warship, ME, bases[0].start);
    let ship = runtime.sim_world_mut().get_bevy_entity(ship).unwrap();
    let quiet = digest(&mut runtime);
    let edits: [fn(&mut Combatant); 2] = [|c| c.flak = Some(EntityId(3)), |c| c.flak_cooldown = 3];
    for (i, edit) in edits.into_iter().enumerate() {
        let before = runtime.world_mut().get::<Combatant>(ship).cloned().unwrap();
        edit(&mut runtime.world_mut().get_mut::<Combatant>(ship).unwrap());
        assert_ne!(digest(&mut runtime).0, quiet.0, "edit {i}");
        *runtime.world_mut().get_mut::<Combatant>(ship).unwrap() = before;
    }
    // A foundation is no base, in the snapshot either.
    runtime
        .world_mut()
        .entity_mut(field)
        .insert(UnderConstruction::new(10));
    runtime.capture_snapshot();
    assert_eq!(
        super::combat::entity(&runtime, base).unwrap().air_base,
        None
    );
}
