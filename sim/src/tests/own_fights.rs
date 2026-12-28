//! Whom soldiers turn on in the fights they take on by themselves: at a
//! building, by a wall, and behind one.

use super::combat::{at, bring_down, entity, hp, order, two_player_match, until, RIVAL};
use super::economy::{rich_runtime, snapshot, spawn_citizen, step, ME};
use super::naval::by_the_water;
use super::{spawn_finished, spawn_unit_at};
use crate::components::{CitizenTask, Task};
use crate::*;
use shared::*;

type Spot = (f32, f32);

/// A match, and the west end of a stretch of open land in it, forty tiles
/// long and twelve to either side, that nobody owns.
fn open_ground() -> (SimRuntime, Spot) {
    let (runtime, _) = two_player_match(VictoryCondition::Capital);
    let map = runtime.map();
    let nodes = runtime.nodes();
    let open = |x: f32, z: f32| {
        map.is_land(x, z)
            && runtime.territory().owner_at(x, z).is_none()
            && !nodes.iter().any(|node| {
                let [nx, _, nz] = node.position;
                (nx - x).abs() < 2.5 && (nz - z).abs() < 2.5
            })
    };
    let half = WORLD_HALF_EXTENT as i32;
    let west = (-half..half)
        .step_by(4)
        .flat_map(|z| (-half..half).step_by(4).map(move |x| (x as f32, z as f32)))
        .find(|&(x, z)| {
            (0..=20).all(|i| (-6..=6).all(|j| open(x + 2.0 * i as f32, z + 2.0 * j as f32)))
        })
        .expect("open land");
    (runtime, west)
}

fn put(runtime: &mut SimRuntime, unit: UnitType, player: PlayerId, at: Spot) -> EntityId {
    spawn_unit_at(runtime, unit, player, at)
}

fn build(runtime: &mut SimRuntime, kind: BuildingType, player: PlayerId, at: Spot) -> EntityId {
    let def = runtime.building_def(kind).expect("a definition").clone();
    spawn_finished(runtime, &def, player, at)
}

/// Pieces of `player`'s wall on every tile of the edge of the square `half`
/// tiles to each side of `middle`.
fn wall_round(
    runtime: &mut SimRuntime,
    player: PlayerId,
    middle: Spot,
    half: i32,
) -> Vec<EntityId> {
    (-half..=half)
        .flat_map(|dz| (-half..=half).map(move |dx| (dx, dz)))
        .filter(|(dx, dz)| dx.abs().max(dz.abs()) == half)
        .map(|(dx, dz)| {
            let tile = (middle.0 + dx as f32, middle.1 + dz as f32);
            build(runtime, BuildingType::Wall, player, tile)
        })
        .collect()
}

fn march(runtime: &mut SimRuntime, units: &[EntityId], (x, z): Spot) {
    let march = GameCommand::AttackMove {
        entities: units.to_vec(),
        target_x: x,
        target_z: z,
    };
    order(runtime, ME, march);
}

fn stand(runtime: &mut SimRuntime, player: PlayerId, unit: EntityId, stance: Stance) {
    let stance = GameCommand::SetStance {
        entities: vec![unit],
        stance,
    };
    order(runtime, player, stance);
}

/// Whom `unit` is after.
fn after(runtime: &SimRuntime, unit: EntityId) -> Option<EntityId> {
    entity(runtime, unit)
        .and_then(|e| e.combat)
        .map(|combat| combat.target)
}

fn whole(runtime: &SimRuntime, id: EntityId) -> bool {
    entity(runtime, id).is_some_and(|e| e.health.is_some_and(|(left, most)| left == most))
}

fn apart(a: Spot, b: Spot) -> f32 {
    distance(a.0, a.1, b.0, b.1)
}

/// `unit` of player 1's on an attack-move past a rival barracks, at the tick
/// it first strikes that: the match, it, the barracks, where it stands and
/// where it is going.
fn at_a_barracks(unit: UnitType) -> (SimRuntime, EntityId, EntityId, Spot, Spot) {
    let (mut runtime, (x, z)) = open_ground();
    let barracks = build(&mut runtime, BuildingType::Barracks, RIVAL, (x + 20.0, z));
    let mine = put(&mut runtime, unit, ME, (x + 12.0, z + 4.0));
    let far = (x + 38.0, z + 4.0);
    march(&mut runtime, &[mine], far);
    until(&mut runtime, 20 * 20, |r| !whole(r, barracks));
    assert_eq!(after(&runtime, mine), Some(barracks));
    let stands = at(&runtime, mine);
    (runtime, mine, barracks, stands, far)
}

/// Whom player 1's `mine` is after, `ticks` ticks after `unit` of the
/// rival's took its place at `spot`, where it stays and strikes only what is
/// within its reach.
fn with_a_rival_by(
    runtime: &mut SimRuntime,
    mine: EntityId,
    unit: UnitType,
    spot: Spot,
    ticks: u32,
) -> (EntityId, Option<EntityId>) {
    let rival = put(runtime, unit, RIVAL, spot);
    if unit.is_military() {
        stand(runtime, RIVAL, rival, Stance::HoldGround);
    }
    step(runtime, ticks);
    (rival, after(runtime, mine))
}

#[test]
fn an_attack_order_slows_only_the_final_approach() {
    let (mut game, (x, z)) = open_ground();
    let mine = put(&mut game, UnitType::Infantry, ME, (x, z));
    let enemy = put(&mut game, UnitType::Infantry, RIVAL, (x + 15.0, z));
    stand(&mut game, RIVAL, enemy, Stance::HoldGround);
    order(
        &mut game,
        ME,
        GameCommand::Attack {
            entities: vec![mine],
            target: enemy,
        },
    );
    let advance = |game: &mut SimRuntime| {
        let start = at(game, mine);
        step(game, 5);
        apart(start, at(game, mine))
    };
    step(&mut game, 2);
    let march = advance(&mut game);
    until(&mut game, 200, |r| apart(at(r, mine), at(r, enemy)) < 2.5);
    let approach = advance(&mut game);
    assert!(
        (approach / march - 0.8).abs() < 0.001,
        "{approach} vs {march}"
    );
}

#[test]
fn contact_survives_a_small_bump_without_extending_first_strike_range() {
    let (mut game, (x, z)) = open_ground();
    let mine = put(&mut game, UnitType::Infantry, ME, (x, z));
    let enemy = put(&mut game, UnitType::Infantry, RIVAL, (x + 1.2, z));
    stand(&mut game, ME, mine, Stance::HoldGround);
    stand(&mut game, RIVAL, enemy, Stance::HoldGround);
    step(&mut game, 8);
    assert_eq!(after(&game, mine), None);

    let mark = game.sim_world_mut().get_bevy_entity(enemy).unwrap();
    let nudge = |game: &mut SimRuntime, gap| {
        game.world_mut().get_mut::<SimPosition>(mark).unwrap().x = x + gap;
    };
    nudge(&mut game, 1.05);
    until(&mut game, 8, |r| after(r, mine) == Some(enemy));
    nudge(&mut game, 1.2);
    step(&mut game, 5);
    assert_eq!(after(&game, mine), Some(enemy));
    assert_eq!(at(&game, mine), (x, z));
    nudge(&mut game, 1.3);
    step(&mut game, 1);
    assert_eq!(after(&game, mine), None);
    nudge(&mut game, 1.2);
    step(&mut game, 8);
    assert_eq!(after(&game, mine), None);
}

#[test]
fn a_melee_line_can_reach_a_city_from_one_tile_off_its_edge() {
    for kind in [
        BuildingType::TownCenter,
        BuildingType::Barracks,
        BuildingType::Wall,
    ] {
        let (mut runtime, (x, z)) = open_ground();
        let centre = x + 20.;
        let mark = build(&mut runtime, kind, RIVAL, (centre, z));
        let half = runtime.building_def(kind).unwrap().footprint as f32 * 0.5;
        let spot = (centre - half - 1., z);
        let unit = put(&mut runtime, UnitType::Infantry, ME, spot);
        stand(&mut runtime, ME, unit, Stance::HoldGround);
        step(&mut runtime, 20);
        assert_eq!(at(&runtime, unit), spot, "{kind:?}");
        assert_eq!(
            !whole(&runtime, mark),
            kind == BuildingType::TownCenter,
            "{kind:?}"
        );
    }
}

#[test]
fn soldiers_at_a_building_turn_on_an_engine_that_strikes_them_and_then_go_on() {
    let (mut runtime, (x, z)) = open_ground();
    let barracks = build(&mut runtime, BuildingType::Barracks, RIVAL, (x + 20.0, z));
    let squad: Vec<EntityId> = (0..5)
        .map(|i| {
            let place = (x + 14.0, z - 2.0 + i as f32);
            put(&mut runtime, UnitType::Infantry, ME, place)
        })
        .collect();
    let far = (x + 38.0, z);
    march(&mut runtime, &squad, far);
    until(&mut runtime, 20 * 20, |r| !whole(r, barracks));
    // It stands too far off for anyone to turn on it before it strikes.
    let last = squad
        .iter()
        .map(|&id| at(&runtime, id))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .expect("a squad");
    let spot = (last.0 - 7.0, last.1);
    let engine = put(&mut runtime, UnitType::Catapult, RIVAL, spot);
    until(&mut runtime, 20 * 30, |r| entity(r, engine).is_none());
    assert!(
        hp(&runtime, barracks).is_some_and(|left| left > 700),
        "the engine fell long before the barracks"
    );
    // Then they bring the barracks down, and go on to where they were sent.
    until(&mut runtime, 20 * 120, |r| entity(r, barracks).is_none());
    until(&mut runtime, 20 * 30, |r| {
        squad
            .iter()
            .filter_map(|&id| entity(r, id))
            .all(|e| apart((e.position[0], e.position[2]), far) < 4.0)
    });
}

#[test]
fn a_soldier_at_a_building_turns_on_soldiers_who_come_near_and_on_nobody_else() {
    let (mut runtime, mine, barracks, stands, _) = at_a_barracks(UnitType::Infantry);
    let by = |dx: f32, dz: f32| (stands.0 + dx, stands.1 + dz);
    // Not on one it sees, but further off.
    let (_, after) = with_a_rival_by(&mut runtime, mine, UnitType::Infantry, by(-7.2, 0.0), 40);
    assert_eq!(after, Some(barracks));
    // Not on a citizen, nor on a scout.
    let (_, after) = with_a_rival_by(&mut runtime, mine, UnitType::Citizen, by(-2.0, 2.0), 40);
    assert_eq!(after, Some(barracks));
    let (_, after) = with_a_rival_by(&mut runtime, mine, UnitType::Scout, by(-2.0, 1.0), 40);
    assert_eq!(after, Some(barracks));
    // On a soldier who has come near, though the whole barracks is between
    // them and nobody has struck it.
    let middle = at(&runtime, barracks);
    let behind = (2.0 * middle.0 - stands.0, 2.0 * middle.1 - stands.1);
    let (rival, after) = with_a_rival_by(&mut runtime, mine, UnitType::Archer, behind, 5);
    assert_eq!(after, Some(rival));
    until(&mut runtime, 20 * 10, |r| !whole(r, rival));
    assert!(entity(&runtime, barracks).is_some());
}

#[test]
fn an_order_to_attack_a_building_is_carried_out_whoever_comes() {
    let (mut runtime, mine, barracks, stands, _) = at_a_barracks(UnitType::Infantry);
    let attack = GameCommand::Attack {
        entities: vec![mine],
        target: barracks,
    };
    order(&mut runtime, ME, attack);
    let whole_health = hp(&runtime, mine);
    put(
        &mut runtime,
        UnitType::Archer,
        RIVAL,
        (stands.0 - 3.0, stands.1),
    );
    for _ in 0..60 {
        step(&mut runtime, 1);
        assert_eq!(after(&runtime, mine), Some(barracks));
    }
    assert!(hp(&runtime, mine) < whole_health, "the archer strikes it");
}

#[test]
fn siege_engines_stay_at_a_building() {
    let (mut runtime, mine, barracks, stands, _) = at_a_barracks(UnitType::Catapult);
    let whole_health = hp(&runtime, mine);
    let spot = (stands.0 - 3.0, stands.1);
    let (_, after) = with_a_rival_by(&mut runtime, mine, UnitType::Archer, spot, 60);
    assert!(hp(&runtime, mine) < whole_health, "the archer strikes it");
    assert_eq!(after, Some(barracks));
}

#[test]
fn a_soldier_holding_its_ground_turns_only_on_whom_it_can_reach() {
    let (mut runtime, mine, barracks, stands, _) = at_a_barracks(UnitType::Archer);
    stand(&mut runtime, ME, mine, Stance::HoldGround);
    // Five tiles is as far as it shoots, from its edge to theirs.
    let spot = (stands.0 - 5.8, stands.1);
    let (_, after) = with_a_rival_by(&mut runtime, mine, UnitType::Infantry, spot, 40);
    assert_eq!(after, Some(barracks));
    // Not even on an engine that strikes it from there.
    let whole_health = hp(&runtime, mine);
    let spot = (stands.0 - 6.5, stands.1 + 1.0);
    let (_, after) = with_a_rival_by(&mut runtime, mine, UnitType::Catapult, spot, 40);
    assert!(hp(&runtime, mine) < whole_health, "the engine strikes it");
    assert_eq!(after, Some(barracks));
    let spot = (stands.0 - 5.4, stands.1);
    let (rival, after) = with_a_rival_by(&mut runtime, mine, UnitType::Infantry, spot, 10);
    assert_eq!(after, Some(rival));
    assert_eq!(at(&runtime, mine), stands);
}

#[test]
fn a_soldier_at_a_building_leaves_alone_who_is_behind_a_wall() {
    let (mut runtime, mine, barracks, stands, _) = at_a_barracks(UnitType::Infantry);
    let (tx, tz) = (stands.0.round() - 2.0, stands.1.round());
    let wall: Vec<EntityId> = (-6..=6)
        .map(|dz| {
            build(
                &mut runtime,
                BuildingType::Wall,
                RIVAL,
                (tx, tz + dz as f32),
            )
        })
        .collect();
    // Right across the middle piece from it.
    let across = 4.5 / (stands.0 - tx);
    let spot = (stands.0 - 4.5, stands.1 + (tz - stands.1) * across);
    let whole_health = hp(&runtime, mine);
    let (rival, after_it) = with_a_rival_by(&mut runtime, mine, UnitType::Archer, spot, 60);
    assert!(hp(&runtime, mine) < whole_health, "the archer strikes it");
    assert_eq!(after_it, Some(barracks));
    // A gate of its own in place of that piece lets it through.
    bring_down(&mut runtime, wall[6], None);
    build(&mut runtime, BuildingType::Gate, ME, (tx, tz));
    step(&mut runtime, 10);
    assert_eq!(after(&runtime, mine), Some(rival));
}

#[test]
fn an_attack_move_passes_a_wall_it_can_walk_round_though_its_gate_shoots() {
    let (mut runtime, (x, z)) = open_ground();
    runtime
        .sim_world_mut()
        .get_player_mut(RIVAL)
        .unwrap()
        .gate_upgrades = vec![GateUpgrade::Arrows];
    let wall: Vec<EntityId> = (-4..=4)
        .map(|dz| {
            let piece = if dz == 0 {
                BuildingType::Gate
            } else {
                BuildingType::Wall
            };
            build(&mut runtime, piece, RIVAL, (x + 15.0, z + dz as f32))
        })
        .collect();
    let mine = put(&mut runtime, UnitType::Infantry, ME, (x + 5.0, z));
    let far = (x + 30.0, z);
    march(&mut runtime, &[mine], far);
    until(&mut runtime, 20 * 20, |r| apart(at(r, mine), far) < 0.5);
    assert!(!whole(&runtime, mine), "the gate shot at it");
    assert!(wall.iter().all(|&piece| whole(&runtime, piece)));
}

#[test]
fn an_attack_move_breaks_a_wall_that_closes_the_way_and_goes_on() {
    let (mut runtime, (x, z)) = open_ground();
    let middle = (x + 20.0, z);
    let wall = wall_round(&mut runtime, RIVAL, middle, 3);
    // Somebody it sees, and can't get at.
    let rival = put(&mut runtime, UnitType::Citizen, RIVAL, middle);
    let squad: Vec<EntityId> = (0..8)
        .map(|i| {
            let place = (x + 6.0, z - 4.0 + i as f32);
            put(&mut runtime, UnitType::Infantry, ME, place)
        })
        .collect();
    march(&mut runtime, &squad, middle);
    until(&mut runtime, 20 * 240, |r| {
        wall.iter().any(|&piece| entity(r, piece).is_none())
    });
    // A way in, and one after the other they are through and at it.
    until(&mut runtime, 20 * 30, |r| entity(r, rival).is_none());
}

#[test]
fn an_attack_move_with_no_way_round_takes_on_the_first_wall_it_sees() {
    let (mut runtime, (x, z)) = open_ground();
    let middle = (x + 20.0, z);
    let wall = wall_round(&mut runtime, RIVAL, middle, 7);
    let mine = put(&mut runtime, UnitType::Infantry, ME, (x + 2.0, z));
    // To the far side of the yard: from outside, the nearest it could get is
    // round on that side.
    march(&mut runtime, &[mine], (middle.0 + 5.0, z));
    until(&mut runtime, 20 * 20, |r| {
        wall.iter().any(|&piece| !whole(r, piece))
    });
    let struck = after(&runtime, mine).expect("at the wall");
    assert_eq!(at(&runtime, struck).0, middle.0 - 7.0);
}

#[test]
fn a_soldier_who_sees_somebody_behind_a_closed_wall_takes_on_the_wall() {
    let (mut runtime, (x, z)) = open_ground();
    let middle = (x + 20.0, z);
    let wall = wall_round(&mut runtime, RIVAL, middle, 3);
    put(&mut runtime, UnitType::Citizen, RIVAL, middle);
    let mine = put(&mut runtime, UnitType::Infantry, ME, (middle.0 - 5.5, z));
    until(&mut runtime, 20 * 10, |r| {
        wall.iter().any(|&piece| !whole(r, piece))
    });
    // And stays at it.
    let struck = after(&runtime, mine).expect("at the wall");
    for _ in 0..100 {
        step(&mut runtime, 1);
        assert_eq!(after(&runtime, mine), Some(struck));
    }
}

/// A rival's oil well in the middle of open land, and a citizen at work in the
/// middle of it, where no sword reaches (in a match they stand in between a
/// mine and the rocks round it), who comes from `out` of there, if anywhere.
fn at_work(out: Option<Spot>) -> (SimRuntime, EntityId, EntityId, Spot) {
    let (mut runtime, (x, z)) = open_ground();
    let middle = (x + 20.0, z);
    let well = build(&mut runtime, BuildingType::OilWell, RIVAL, middle);
    let from = out.map_or(middle, |(dx, dz)| (middle.0 + dx, middle.1 + dz));
    let citizen = spawn_citizen(&mut runtime, RIVAL, from);
    let entity = runtime.sim_world_mut().get_bevy_entity(citizen).unwrap();
    runtime.world_mut().entity_mut(entity).insert(CitizenTask {
        task: Task::Work {
            building: well,
            slot: 0,
        },
        goal: middle,
        facing: middle,
        arrived: out.is_none(),
    });
    (runtime, well, citizen, middle)
}

#[test]
fn riders_who_cannot_reach_a_citizen_at_work_take_on_the_building() {
    let (mut runtime, well, citizen, (x, z)) = at_work(None);
    let riders: Vec<EntityId> = [-1.0, 0.0, 1.0]
        .into_iter()
        .map(|dz| put(&mut runtime, UnitType::Cavalry, ME, (x - 9.0, z + dz)))
        .collect();
    march(&mut runtime, &riders, (x + 9.0, z));
    until(&mut runtime, 20 * 8, |r| {
        riders.iter().all(|&rider| after(r, rider) == Some(well))
    });
    until(&mut runtime, 20 * 2, |r| !whole(r, well));
    // And stay at it.
    for _ in 0..100 {
        step(&mut runtime, 1);
        assert!(riders.iter().all(|&r| after(&runtime, r) == Some(well)));
    }
    assert!(whole(&runtime, citizen));
}

#[test]
fn riders_who_cannot_reach_a_citizen_at_work_turn_on_whom_they_can() {
    let (mut runtime, well, citizen, (x, z)) = at_work(None);
    let rider = put(&mut runtime, UnitType::Cavalry, ME, (x - 7.0, z));
    // Further off than the citizen, and in plain sight.
    let archer = put(&mut runtime, UnitType::Archer, RIVAL, (x - 1.0, z - 7.0));
    stand(&mut runtime, RIVAL, archer, Stance::HoldGround);
    march(&mut runtime, &[rider], (x + 9.0, z));
    until(&mut runtime, 20 * 20, |r| entity(r, archer).is_none());
    assert!(whole(&runtime, well) && whole(&runtime, citizen));
}

#[test]
fn a_soldier_gives_up_on_a_citizen_who_got_away_inside() {
    let (mut runtime, well, citizen, (x, z)) = at_work(Some((0.0, -3.5)));
    let soldier = put(&mut runtime, UnitType::Infantry, ME, (x - 7.0, z - 3.5));
    march(&mut runtime, &[soldier], (x + 9.0, z - 3.5));
    assert_eq!(after(&runtime, soldier), Some(citizen));
    until(&mut runtime, 20 * 12, |r| !whole(r, well));
    assert!(whole(&runtime, citizen));
}

#[test]
fn a_rider_sent_at_a_citizen_waits_for_them_to_come_out() {
    let (mut runtime, well, citizen, (x, z)) = at_work(None);
    let rider = put(&mut runtime, UnitType::Cavalry, ME, (x - 8.0, z));
    let attack = GameCommand::Attack {
        entities: vec![rider],
        target: citizen,
    };
    order(&mut runtime, ME, attack);
    step(&mut runtime, 20 * 10);
    assert_eq!(after(&runtime, rider), Some(citizen));
    assert!(apart(at(&runtime, rider), (x, z)) < 2.5);
    assert!(whole(&runtime, well) && whole(&runtime, citizen));
    let out = GameCommand::Move {
        entities: vec![citizen],
        target_x: x,
        target_z: z + 6.0,
        facing: None,
    };
    order(&mut runtime, RIVAL, out);
    until(&mut runtime, 20 * 5, |r| !whole(r, citizen));
}

/// A citizen of the rival's in the middle of open land, with trees all round
/// them: less than two tiles from open ground, and out of a sword's reach.
fn among_trees() -> (SimRuntime, EntityId, Spot) {
    let (mut runtime, (x, z)) = open_ground();
    let (x, z) = (x + 20.0, z);
    for (dx, dz) in [-1, 0, 1].map(|dz| [-1, 0, 1].map(|dx| (dx, dz))).concat() {
        if (dx, dz) != (0, 0) {
            let tree = (x + 0.75 * dx as f32, z + 0.75 * dz as f32);
            crate::scenario::spawn_resource(
                runtime.world_mut(),
                ResourceType::Wood,
                tree.0,
                tree.1,
            );
        }
    }
    let citizen = put(&mut runtime, UnitType::Citizen, RIVAL, (x, z));
    (runtime, citizen, (x, z))
}

#[test]
fn a_soldier_goes_on_to_a_building_past_a_citizen_trees_keep_from_it() {
    let (mut runtime, citizen, (x, z)) = among_trees();
    let barracks = build(&mut runtime, BuildingType::Barracks, RIVAL, (x + 5.0, z));
    let soldier = put(&mut runtime, UnitType::Infantry, ME, (x - 5.0, z));
    march(&mut runtime, &[soldier], (x + 15.0, z));
    assert_eq!(after(&runtime, soldier), Some(citizen));
    until(&mut runtime, 20 * 12, |r| !whole(r, barracks));
    assert!(whole(&runtime, citizen));
}

#[test]
fn a_soldier_with_nobody_else_to_turn_on_waits_for_whom_it_cannot_reach() {
    let (mut runtime, citizen, (x, z)) = among_trees();
    let soldier = put(&mut runtime, UnitType::Infantry, ME, (x - 5.0, z));
    march(&mut runtime, &[soldier], (x + 15.0, z));
    for _ in 0..20 * 12 {
        step(&mut runtime, 1);
        assert_eq!(after(&runtime, soldier), Some(citizen));
    }
    let gap = apart(at(&runtime, soldier), (x, z));
    assert!((1.1..1.5).contains(&gap), "{gap} tiles");
}

#[test]
fn ships_at_a_building_keep_their_place_unless_told_to_go_after_what_they_see() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (water, _) = by_the_water(&mut runtime, &layout, 3);
    let yard = snapshot(&runtime)
        .entities
        .iter()
        .find(|e| e.entity_type == EntityType::Building(BuildingType::Dockyard))
        .expect("a dockyard")
        .id;
    let ship = put(&mut runtime, UnitType::Warship, RIVAL, water);
    until(&mut runtime, 40, |r| after(r, ship) == Some(yard));
    // Another past its reach, though near enough to turn on.
    let middle = at(&runtime, yard);
    let out = apart(water, middle);
    let by = |tiles: f32| {
        let (dx, dz) = ((water.0 - middle.0) / out, (water.1 - middle.1) / out);
        (water.0 + dx * tiles, water.1 + dz * tiles)
    };
    assert!(!runtime.map().is_land(by(6.2).0, by(6.2).1));
    let other = put(&mut runtime, UnitType::Warship, ME, by(6.2));
    stand(&mut runtime, ME, other, Stance::HoldGround);
    step(&mut runtime, 40);
    assert_eq!(after(&runtime, ship), Some(yard));
    assert_eq!(at(&runtime, ship), water);
    stand(&mut runtime, RIVAL, ship, Stance::Aggressive);
    step(&mut runtime, 40);
    assert_eq!(after(&runtime, ship), Some(other));
}

#[test]
fn a_citizen_goes_only_after_who_struck_it() {
    let (mut runtime, (x, z)) = open_ground();
    runtime
        .sim_world_mut()
        .get_player_mut(RIVAL)
        .unwrap()
        .gate_upgrades = vec![GateUpgrade::Arrows];
    let gate = build(&mut runtime, BuildingType::Gate, RIVAL, (x + 15.0, z));
    let mine = put(&mut runtime, UnitType::Citizen, ME, (x + 12.0, z));
    until(&mut runtime, 20, |r| after(r, mine) == Some(gate));
    let spot = (x + 11.0, z + 2.0);
    let (_, after) = with_a_rival_by(&mut runtime, mine, UnitType::Infantry, spot, 20);
    assert_eq!(after, Some(gate));
}
