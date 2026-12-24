//! Soldiers who keep their distance: a mounted archer rides off from whoever
//! comes to strike it and is slower, turns and shoots again.

use super::combat::{at, entity, hp, order, two_player_match, until, RIVAL};
use super::economy::{step, ME};
use super::{spawn_finished, spawn_unit_at};
use crate::systems::LEASH;
use crate::*;
use shared::*;
use UnitType::{Archer, Cavalry, Citizen, Infantry, MountedArcher};

type Spot = (f32, f32);

fn apart(a: Spot, b: Spot) -> f32 {
    distance(a.0, a.1, b.0, b.1)
}

/// A match, and the middle of a stretch of open land nobody owns, eighteen
/// tiles to every side.
fn open_ground() -> (SimRuntime, Spot) {
    let (runtime, _) = two_player_match(VictoryCondition::Capital);
    let map = runtime.map();
    let open = |x: f32, z: f32| {
        map.is_land(x, z)
            && runtime.territory().owner_at(x, z).is_none()
            && !runtime.nodes().iter().any(|node| {
                let [nx, _, nz] = node.position;
                (nx - x).abs() < 2.5 && (nz - z).abs() < 2.5
            })
    };
    let half = map.half();
    let middle = (-half..half)
        .step_by(4)
        .flat_map(|z| (-half..half).step_by(4).map(move |x| (x as f32, z as f32)))
        .find(|&(x, z)| {
            (-9..=9).all(|i| (-9..=9).all(|j| open(x + 2.0 * i as f32, z + 2.0 * j as f32)))
        })
        .expect("open land");
    (runtime, middle)
}

fn put(runtime: &mut SimRuntime, unit: UnitType, player: PlayerId, at: Spot) -> EntityId {
    spawn_unit_at(runtime, unit, player, at)
}

fn stand(runtime: &mut SimRuntime, player: PlayerId, unit: EntityId, stance: Stance) {
    let stance = GameCommand::SetStance {
        entities: vec![unit],
        stance,
    };
    order(runtime, player, stance);
}

fn attack(runtime: &mut SimRuntime, player: PlayerId, unit: EntityId, target: EntityId) {
    let attack = GameCommand::Attack {
        entities: vec![unit],
        target,
    };
    order(runtime, player, attack);
}

/// How often `unit` has struck in its life.
fn strikes(runtime: &SimRuntime, unit: EntityId) -> u32 {
    entity(runtime, unit).map_or(0, |e| e.combat.map_or(0, |c| c.strikes))
}

fn full(runtime: &SimRuntime, unit: UnitType) -> u32 {
    runtime.unit_def(unit).unwrap().hp
}

/// What came of a fight: the match, the rider, who came for it, and how far
/// the rider ever was from its post.
struct Fight {
    runtime: SimRuntime,
    rider: EntityId,
    foe: EntityId,
    post: Spot,
    furthest: f32,
}

/// A mounted archer of player 1's at its post, and a rival `unit` six tiles
/// off that is told to strike it: until one of them is down.
fn set_upon(unit: UnitType, stance: Stance) -> Fight {
    let (mut runtime, post) = open_ground();
    let rider = put(&mut runtime, MountedArcher, ME, post);
    stand(&mut runtime, ME, rider, stance);
    let foe = put(&mut runtime, unit, RIVAL, (post.0 - 6.0, post.1));
    attack(&mut runtime, RIVAL, foe, rider);
    let mut furthest = 0.0_f32;
    for _ in 0..20 * 60 {
        step(&mut runtime, 1);
        if hp(&runtime, rider).is_none() || hp(&runtime, foe).is_none() {
            return Fight {
                runtime,
                rider,
                foe,
                post,
                furthest,
            };
        }
        furthest = furthest.max(apart(at(&runtime, rider), post));
    }
    panic!("a minute, and both still stand");
}

#[test]
fn only_mounted_archers_keep_their_distance_and_those_in_every_era() {
    let defs = GameData::embedded().unit_defs;
    for def in &defs.units {
        assert_eq!(def.skirmishes, def.unit_type == MountedArcher, "{}", def.id);
    }
    // Nobody who strikes hand to hand could, nor a ship.
    let text = include_str!("../../../assets/data/units.roe");
    let rider = "vs_buildings: 25,\n            skirmishes: true,";
    assert_eq!(text.matches(rider).count(), 4);
    for (reach, why) in [("attack_range: 4.0,", "attack_range: 0.5,")] {
        let wrong = text.replacen(reach, why, 1);
        assert!(crate::data::UnitDefs::from_ron(&wrong).is_err());
    }
}

#[test]
fn a_mounted_archer_rides_off_from_infantry_and_shoots_on() {
    let fight = set_upon(Infantry, Stance::Aggressive);
    // Nobody on foot catches it with all the land to ride on.
    assert_eq!(hp(&fight.runtime, fight.foe), None);
    let whole = full(&fight.runtime, MountedArcher);
    assert_eq!(hp(&fight.runtime, fight.rider), Some(whole));
    assert!(fight.furthest > LEASH, "{} tiles", fight.furthest);
}

#[test]
fn a_defensive_one_rides_round_its_post_and_goes_back_to_it() {
    let mut fight = set_upon(Infantry, Stance::Defensive);
    // Whoever has to ride in a ring is cut off now and then: struck, but it
    // wins.
    assert_eq!(hp(&fight.runtime, fight.foe), None);
    let left = hp(&fight.runtime, fight.rider).expect("it lives");
    assert!(left < full(&fight.runtime, MountedArcher));
    assert!(
        (3.0..=LEASH).contains(&fight.furthest),
        "{}",
        fight.furthest
    );
    let (rider, post) = (fight.rider, fight.post);
    let back = |r: &SimRuntime| apart(at(r, rider), post) < 1.0;
    until(&mut fight.runtime, 20 * 20, back);
    step(&mut fight.runtime, 60);
    assert!(back(&fight.runtime));
}

#[test]
fn told_to_hold_its_ground_it_stays_and_loses() {
    let fight = set_upon(Infantry, Stance::HoldGround);
    assert!(fight.furthest < 0.1, "it moved {} tiles", fight.furthest);
    assert_eq!(hp(&fight.runtime, fight.rider), None);
    assert!(hp(&fight.runtime, fight.foe).is_some());
}

#[test]
fn from_horsemen_and_archers_it_does_not_run() {
    // Horsemen would catch it, and an arrow doesn't care.
    for unit in [Cavalry, Archer] {
        let fight = set_upon(unit, Stance::Aggressive);
        assert!(fight.furthest < 3.0, "{unit:?}: {}", fight.furthest);
    }
}

#[test]
fn citizens_do_not_put_it_to_flight() {
    // Citizens at work are what it came for.
    let (mut runtime, post) = open_ground();
    let rider = put(&mut runtime, MountedArcher, ME, post);
    let citizen = put(&mut runtime, Citizen, RIVAL, (post.0 + 2.0, post.1));
    attack(&mut runtime, ME, rider, citizen);
    while hp(&runtime, citizen).is_some() {
        step(&mut runtime, 1);
        assert!(apart(at(&runtime, rider), post) < 0.1);
    }
}

#[test]
fn told_whom_to_attack_it_keeps_at_them() {
    // One to shoot at, who stays where he is, and one who comes for it.
    let (mut runtime, post) = open_ground();
    let rider = put(&mut runtime, MountedArcher, ME, post);
    let wanted = put(&mut runtime, Infantry, RIVAL, (post.0 + 3.5, post.1));
    stand(&mut runtime, RIVAL, wanted, Stance::HoldGround);
    let other = put(&mut runtime, Infantry, RIVAL, (post.0 - 4.0, post.1));
    attack(&mut runtime, ME, rider, wanted);
    attack(&mut runtime, RIVAL, other, rider);
    let mut furthest = 0.0_f32;
    for _ in 0..20 * 8 {
        if hp(&runtime, wanted).is_none() {
            break;
        }
        let combat = entity(&runtime, rider).expect("it lives").combat;
        assert_eq!(combat.map(|c| c.target), Some(wanted));
        furthest = furthest.max(apart(at(&runtime, rider), post));
        step(&mut runtime, 1);
    }
    // It rode off from the other all the while, and never shot at him.
    assert!(furthest > 2.0, "it stayed where it was: {furthest}");
    assert!(strikes(&runtime, rider) >= 2);
    assert_eq!(hp(&runtime, other), Some(full(&runtime, Infantry)));
}

#[test]
fn on_an_attack_move_it_goes_on_to_where_it_was_sent() {
    let (mut runtime, (x, z)) = open_ground();
    let rider = put(&mut runtime, MountedArcher, ME, (x - 14.0, z));
    let foe = put(&mut runtime, Infantry, RIVAL, (x, z));
    let march = GameCommand::AttackMove {
        entities: vec![rider],
        target_x: x + 14.0,
        target_z: z,
    };
    order(&mut runtime, ME, march);
    until(&mut runtime, 20 * 60, |r| hp(r, foe).is_none());
    until(&mut runtime, 20 * 20, |r| {
        apart(at(r, rider), (x + 14.0, z)) < 1.0
    });
}

#[test]
fn with_nowhere_to_ride_it_stands_and_shoots() {
    // In a yard with room for two, and the gap behind the one who came in.
    let (mut runtime, (x, z)) = open_ground();
    let wall = runtime.building_def(BuildingType::Wall).unwrap().clone();
    for dx in -2..=2 {
        for dz in -2..=2i32 {
            let gap = dx == -2 && dz == 0;
            if (dx == -2 || dx == 2 || dz.abs() == 2) && !gap {
                let tile = (x + dx as f32, z + dz as f32);
                spawn_finished(&mut runtime, &wall, ME, tile);
            }
        }
    }
    let rider = put(&mut runtime, MountedArcher, ME, (x + 0.8, z));
    let foe = put(&mut runtime, Infantry, RIVAL, (x - 5.0, z));
    attack(&mut runtime, RIVAL, foe, rider);
    until(&mut runtime, 20 * 30, |r| {
        hp(r, foe).is_none() || hp(r, rider).is_none()
    });
    assert!(hp(&runtime, foe).is_none_or(|left| left < full(&runtime, Infantry)));
}

#[test]
fn a_match_saved_as_it_rides_off_goes_on_the_same() {
    let (mut runtime, post) = open_ground();
    let rider = put(&mut runtime, MountedArcher, ME, post);
    let foe = put(&mut runtime, Infantry, RIVAL, (post.0 - 6.0, post.1));
    attack(&mut runtime, RIVAL, foe, rider);
    // Off its post and loading: on its way.
    until(&mut runtime, 200, |r| apart(at(r, rider), post) > 1.0);
    for _ in 0..40 {
        let saved = runtime.save().expect("a match that was set up");
        let text = ron::ser::to_string(&saved).expect("written");
        let mut restored = SimRuntime::restore(&ron::from_str(&text).expect("read")).unwrap();
        for later in 1..=20 {
            runtime.step();
            restored.step();
            let hash = |r: &SimRuntime| r.get_snapshot().expect("a snapshot").compute_hash();
            assert_eq!(hash(&runtime), hash(&restored), "apart {later} ticks later");
        }
        if hp(&runtime, foe).is_none() {
            break;
        }
    }
}
