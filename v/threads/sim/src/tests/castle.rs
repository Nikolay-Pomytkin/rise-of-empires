//! The castle: its arrows, its garrison, and the border it pushes out.

use super::combat::{entity, hp, order, two_player_match, until, RIVAL};
use super::economy::{
    build, building_at, find_site, finish_at_nearest_site, rich_runtime, snapshot, spawn_citizen,
    step, ME,
};
use super::{spawn_finished, spawn_site, spawn_unit_at};
use crate::components::{Health, LastHit, UnderConstruction};
use crate::*;
use shared::*;

/// A finished castle of player 1's in their capital: its centre and id.
fn castle(runtime: &mut SimRuntime, layout: &SkirmishLayout) -> ((f32, f32), EntityId) {
    let ((x, z), id) = finish_at_nearest_site(runtime, layout, BuildingType::Castle);
    step(runtime, 1);
    ((x as f32, z as f32), id)
}

fn castle_def(runtime: &SimRuntime) -> BuildingDef {
    runtime.building_def(BuildingType::Castle).unwrap().clone()
}

/// A spot `gap` tiles out from the castle's west wall, on land.
fn off_the_wall(runtime: &SimRuntime, at: (f32, f32), gap: f32) -> (f32, f32) {
    let half = castle_def(runtime).footprint as f32 / 2.0;
    let (x, z) = (at.0 - half - gap, at.1);
    assert!(runtime.map().is_land(x, z), "water at ({x}, {z})");
    (x, z)
}

fn strikes(runtime: &SimRuntime, castle: EntityId) -> u32 {
    entity(runtime, castle)
        .and_then(|e| e.combat)
        .map_or(0, |c| c.strikes)
}

fn inside(runtime: &SimRuntime, building: EntityId) -> Vec<EntityId> {
    snapshot(runtime)
        .entities
        .iter()
        .filter(|e| e.inside == Some(building))
        .map(|e| e.id)
        .collect()
}

/// `count` of `unit` for `player` near (x, z), a tile apart.
fn soldiers(
    runtime: &mut SimRuntime,
    unit: UnitType,
    player: PlayerId,
    (x, z): (f32, f32),
    count: usize,
) -> Vec<EntityId> {
    (0..count)
        .map(|i| {
            let spot = runtime
                .map()
                .nearest_land(x - (i % 4) as f32, z - (i / 4) as f32, 6)
                .expect("land");
            spawn_unit_at(runtime, unit, player, spot)
        })
        .collect()
}

/// Send `units` into `building` and wait until they are inside.
fn garrison(runtime: &mut SimRuntime, units: &[EntityId], building: EntityId, expect: usize) {
    order(
        runtime,
        ME,
        GameCommand::Garrison {
            entities: units.to_vec(),
            building,
        },
    );
    until(runtime, 20 * 30, |r| inside(r, building).len() == expect);
}

#[test]
fn a_castle_shoots_an_enemy_in_reach_and_not_one_beyond() {
    let (mut runtime, layout) = rich_runtime(31);
    let (at, castle) = castle(&mut runtime, &layout);
    let reach = castle_def(&runtime).attack.unwrap().range;
    // Citizens strike back but never seek a fight, so they stay put.
    let spot = off_the_wall(&runtime, at, reach + 2.0);
    let far = spawn_citizen(&mut runtime, RIVAL, spot);
    step(&mut runtime, 60);
    assert_eq!(strikes(&runtime, castle), 0);
    assert!(entity(&runtime, castle).unwrap().combat.is_none());

    let spot = off_the_wall(&runtime, at, reach - 2.0);
    let near = spawn_citizen(&mut runtime, RIVAL, spot);
    until(&mut runtime, 5, |r| {
        entity(r, castle).and_then(|e| e.combat).map(|c| c.target) == Some(near)
    });
    let combat = entity(&runtime, castle).unwrap().combat.unwrap();
    assert!(combat.in_range);
    // A volley of its arrows (2 with nobody inside), 6 each against a
    // citizen's 25 hit points (and perhaps a point of attrition).
    assert_eq!(combat.strikes, 2);
    let left = hp(&runtime, near).unwrap();
    assert!((12..=13).contains(&left), "{left}");
    // It shoots until the citizen falls, then has nothing to shoot at.
    until(&mut runtime, 20 * 10, |r| entity(r, near).is_none());
    step(&mut runtime, 2);
    assert!(entity(&runtime, castle).unwrap().combat.is_none());
    assert!(entity(&runtime, far).is_some());
}

#[test]
fn soldiers_garrisoned_inside_add_arrows() {
    let (mut runtime, layout) = rich_runtime(31);
    let (at, castle) = castle(&mut runtime, &layout);
    let army = soldiers(
        &mut runtime,
        UnitType::Archer,
        ME,
        (at.0 - 5.0, at.1 - 5.0),
        4,
    );
    garrison(&mut runtime, &army, castle, 4);
    let reach = castle_def(&runtime).attack.unwrap().range;
    let spot = off_the_wall(&runtime, at, reach - 1.0);
    let target = spawn_unit_at(&mut runtime, UnitType::Infantry, RIVAL, spot);
    until(&mut runtime, 5, |r| strikes(r, castle) > 0);
    // 2 arrows and one per archer inside.
    assert_eq!(strikes(&runtime, castle), 2 + 4);
    // Infantry have 60 hit points and an armour of 1 (and may have lost a
    // point to attrition).
    let left = hp(&runtime, target).unwrap();
    assert!((29..=30).contains(&left), "{left}");
}

#[test]
fn soldiers_walk_in_until_the_castle_is_full_and_others_are_refused() {
    let (mut runtime, layout) = rich_runtime(31);
    let (at, castle) = castle(&mut runtime, &layout);
    let capacity = castle_def(&runtime).garrison.unwrap().capacity as usize;
    let army = soldiers(
        &mut runtime,
        UnitType::Infantry,
        ME,
        (at.0 - 6.0, at.1 - 6.0),
        capacity + 2,
    );
    step(&mut runtime, 1);
    let population = snapshot(&runtime).players[0].population;
    garrison(&mut runtime, &army, castle, capacity);
    step(&mut runtime, 60);
    // Ten are inside, at its centre and out of sight; the rest gave up and
    // stand outside.
    let within = inside(&runtime, castle);
    assert_eq!(within.len(), capacity);
    let [x, _, z] = entity(&runtime, within[0]).unwrap().position;
    assert_eq!((x, z), at);
    let outside: Vec<EntityId> = army
        .iter()
        .copied()
        .filter(|id| !within.contains(id))
        .collect();
    assert_eq!(outside.len(), 2);
    assert_eq!(snapshot(&runtime).players[0].population, population);

    // Citizens are not let in, nor are soldiers into a rival's castle.
    let citizen = layout.citizens[0];
    order(
        &mut runtime,
        ME,
        GameCommand::Garrison {
            entities: vec![citizen],
            building: castle,
        },
    );
    step(&mut runtime, 20 * 10);
    assert_eq!(entity(&runtime, citizen).unwrap().inside, None);

    // A garrisoned soldier takes no orders until it is let out.
    order(
        &mut runtime,
        ME,
        GameCommand::Move {
            entities: vec![within[0]],
            target_x: at.0 - 10.0,
            target_z: at.1,
            facing: None,
        },
    );
    step(&mut runtime, 20);
    assert_eq!(entity(&runtime, within[0]).unwrap().inside, Some(castle));

    // Let out, they stand round it, outside its walls.
    order(
        &mut runtime,
        ME,
        GameCommand::Ungarrison { building: castle },
    );
    assert!(inside(&runtime, castle).is_empty());
    let half = castle_def(&runtime).footprint as f32 / 2.0;
    for &soldier in &within {
        let [x, _, z] = entity(&runtime, soldier).unwrap().position;
        assert!((x - at.0).abs().max((z - at.1).abs()) > half, "{x}, {z}");
    }
}

#[test]
fn another_order_calls_off_the_walk_to_the_castle() {
    let (mut runtime, layout) = rich_runtime(31);
    let (at, castle) = castle(&mut runtime, &layout);
    let army = soldiers(
        &mut runtime,
        UnitType::Infantry,
        ME,
        (at.0 - 8.0, at.1 - 8.0),
        2,
    );
    order(
        &mut runtime,
        ME,
        GameCommand::Garrison {
            entities: army.clone(),
            building: castle,
        },
    );
    order(
        &mut runtime,
        ME,
        GameCommand::Stop {
            entities: vec![army[0]],
        },
    );
    step(&mut runtime, 20 * 15);
    assert_eq!(inside(&runtime, castle), vec![army[1]]);
}

#[test]
fn a_fallen_castle_puts_its_garrison_outside_alive() {
    let (mut runtime, layout) = rich_runtime(31);
    let (at, castle) = castle(&mut runtime, &layout);
    let army = soldiers(
        &mut runtime,
        UnitType::Infantry,
        ME,
        (at.0 - 5.0, at.1 - 5.0),
        3,
    );
    garrison(&mut runtime, &army, castle, 3);
    let population = snapshot(&runtime).players[0].population;
    let entity_of = runtime.sim_world_mut().get_bevy_entity(castle).unwrap();
    runtime
        .world_mut()
        .get_mut::<Health>(entity_of)
        .unwrap()
        .current = 0;
    step(&mut runtime, 1);
    assert!(entity(&runtime, castle).is_none());
    for &soldier in &army {
        let e = entity(&runtime, soldier).expect("alive");
        assert_eq!(e.inside, None);
        assert_eq!(e.owner, Some(ME));
    }
    assert_eq!(snapshot(&runtime).players[0].population, population);
}

#[test]
fn a_castle_taken_with_its_city_puts_its_garrison_outside_still_its_owners() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    let ((x, z), castle) = finish_at_nearest_site(&mut runtime, &bases[0], BuildingType::Castle);
    let at = (x as f32, z as f32);
    let army = soldiers(
        &mut runtime,
        UnitType::Infantry,
        ME,
        (at.0 - 5.0, at.1 - 5.0),
        3,
    );
    garrison(&mut runtime, &army, castle, 3);
    let population = snapshot(&runtime).players[0].population;
    // The capital falls to player 2.
    let capital = runtime
        .sim_world_mut()
        .get_bevy_entity(bases[0].town_center)
        .unwrap();
    runtime
        .world_mut()
        .get_mut::<Health>(capital)
        .unwrap()
        .current = 0;
    runtime
        .world_mut()
        .entity_mut(capital)
        .insert(LastHit(RIVAL));
    step(&mut runtime, 1);
    assert_eq!(entity(&runtime, castle).unwrap().owner, Some(RIVAL));
    for &soldier in &army {
        let e = entity(&runtime, soldier).expect("alive");
        assert_eq!(e.inside, None);
        assert_eq!(e.owner, Some(ME));
    }
    assert_eq!(snapshot(&runtime).players[0].population, population);
}

#[test]
fn castles_can_defend_the_frontier_and_share_a_city() {
    let (mut runtime, layout) = rich_runtime(31);
    finish_at_nearest_site(&mut runtime, &layout, BuildingType::Barracks);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .current_age = AgeId::new("medieval_age");
    let kind = BuildingType::Castle;

    // One beyond the city circle and two in the same district.
    for in_city in [false, true, true] {
        let site = find_site(&runtime, &layout, kind, |x, z| {
            runtime
                .territory()
                .city_at(ME, x as f32, z as f32)
                .is_some()
                == in_city
        });
        order(&mut runtime, ME, build(&layout.citizens, kind, site));
        assert_eq!(
            building_at(&runtime, site).unwrap().entity_type,
            EntityType::Building(kind)
        );
    }
}

#[test]
fn the_whole_castle_must_fit_inside_the_border() {
    let (runtime, _) = rich_runtime(31);
    let map = GameMap::generate(MapKind::Open, 1, 40);
    let land = Territory::compute(map.half(), &[Claim::new(1, ME, 0.0, 0.0)]);
    let castle = castle_def(&runtime);
    let x = BORDER_RADIUS as i32 - 1;
    assert_eq!(land.owner(x, 0), Some(ME));
    assert_eq!(
        check_site(&map, &land, ME, &castle, tile_grid_step(x), 0, &[]),
        Err(SiteProblem::OutsideBorders)
    );
}

#[test]
fn frontier_land_lasts_only_while_the_castle_stands() {
    let (mut runtime, layout) = rich_runtime(31);
    let (x, z) = layout.start;
    let edge = x + BORDER_RADIUS;
    let def = castle_def(&runtime);
    let id = spawn_site(&mut runtime, &def, ME, (edge - 3.0, z));
    let building = runtime.sim_world_mut().get_bevy_entity(id).unwrap();
    let check = |runtime: &SimRuntime, owner| {
        let land = runtime.territory();
        assert_eq!(land.owner_at(edge + 3.0, z), owner);
        assert_eq!(land.owner_at(edge + 4.0, z), None);
        assert_eq!(land.owner_at(x - BORDER_RADIUS - 1.0, z), None);
        assert_eq!(land.city_at(ME, edge + 2.0, z), None);
        let snapshot = snapshot(runtime);
        let data = GameData::embedded();
        let claims = crate::systems::snapshot_claims(&snapshot.entities, &data, |player| {
            let state = snapshot.players.iter().find(|p| p.id == player).unwrap();
            Modifiers::of_snapshot(state, &snapshot.entities, &data).reach()
        });
        assert_eq!(land, &Territory::compute(runtime.map().half(), &claims));
    };

    step(&mut runtime, 1);
    check(&runtime, None);
    runtime
        .world_mut()
        .entity_mut(building)
        .remove::<UnderConstruction>();
    step(&mut runtime, 2);
    check(&runtime, Some(ME));
    runtime
        .world_mut()
        .get_mut::<Health>(building)
        .unwrap()
        .current = 0;
    step(&mut runtime, 2);
    check(&runtime, None);
}

#[test]
fn a_castle_pushes_its_citys_border_by_the_largest_push() {
    let (mut runtime, layout) = rich_runtime(31);
    let before = runtime.territory().claims()[0].radius;
    let (at, _) = castle(&mut runtime, &layout);
    let push = castle_def(&runtime).border_push as f32;
    step(&mut runtime, 1);
    assert_eq!(runtime.territory().claims()[0].radius, before + push);
    // A second castle in the same city adds nothing.
    let def = castle_def(&runtime);
    spawn_finished(&mut runtime, &def, ME, (at.0 + 6.0, at.1));
    step(&mut runtime, 2);
    assert_eq!(runtime.territory().claims()[0].radius, before + push);
    // The land a tile past the old border is now player 1's.
    let (sx, sz) = layout.start;
    let edge = (sx - before - 1.5, sz);
    if runtime.map().is_land(edge.0, edge.1) {
        assert_eq!(runtime.territory().owner_at(edge.0, edge.1), Some(ME));
    }
}

#[test]
fn the_client_works_out_the_same_borders_from_a_snapshot() {
    let (mut runtime, layout) = rich_runtime(31);
    castle(&mut runtime, &layout);
    // Pushed by a castle a rival raised in our city (by cheating): only
    // castles of the city's owner count.
    let def = castle_def(&runtime);
    let (sx, sz) = layout.start;
    spawn_finished(&mut runtime, &def, RIVAL, (sx + 6.0, sz + 6.0));
    step(&mut runtime, 2);
    let data = GameData::embedded();
    let snapshot = snapshot(&runtime).clone();
    let claims = crate::systems::snapshot_claims(&snapshot.entities, &data, |owner| {
        let player = snapshot.players.iter().find(|p| p.id == owner).unwrap();
        Modifiers::of_snapshot(player, &snapshot.entities, &data).reach()
    });
    assert_eq!(claims, runtime.territory().claims());
    assert!(claims[0].radius > BORDER_RADIUS);
}
