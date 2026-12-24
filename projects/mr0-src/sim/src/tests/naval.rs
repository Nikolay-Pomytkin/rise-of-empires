//! Water and learning: dockyards, land units rowing across the sea, fishing,
//! and scholars at a university.

use super::combat::{hp, order, until, RIVAL};
use super::economy::{
    command, finish_at_nearest_site, me, rich_runtime, set_stock, snapshot, step, ME,
};
use crate::*;
use shared::*;

pub(super) fn entity(runtime: &SimRuntime, id: EntityId) -> &EntitySnapshot {
    snapshot(runtime)
        .entities
        .iter()
        .find(|e| e.id == id)
        .expect("entity in the snapshot")
}

fn units_of(runtime: &SimRuntime, unit_type: UnitType) -> Vec<&EntitySnapshot> {
    snapshot(runtime)
        .entities
        .iter()
        .filter(|e| e.owner == Some(ME) && e.entity_type == EntityType::Unit(unit_type))
        .collect()
}

fn queue(runtime: &mut SimRuntime, sequence: u64, building: EntityId, unit_type: UnitType) {
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        sequence,
        GameCommand::QueueUnit {
            building,
            unit_type,
        },
    )]);
    step(runtime, 1);
}

/// A finished dockyard on the shore near the start, and a point out on the
/// water five tiles beyond its waterside.
fn dockyard(runtime: &mut SimRuntime, layout: &SkirmishLayout) -> (EntityId, (f32, f32)) {
    let (site, id) = finish_at_nearest_site(runtime, layout, BuildingType::Dockyard);
    let side = coast_side(runtime.map(), 3, site.0 as f32, site.1 as f32).expect("on the coast");
    let (dx, dz) = side.step();
    let sea = ((site.0 + dx * 5) as f32, (site.1 + dz * 5) as f32);
    assert!(!runtime.map().is_land(sea.0, sea.1), "{sea:?} is water");
    (id, sea)
}

fn move_to(runtime: &mut SimRuntime, sequence: u64, units: Vec<EntityId>, (x, z): (f32, f32)) {
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        sequence,
        GameCommand::Move {
            entities: units,
            target_x: x,
            target_z: z,
            facing: None,
        },
    )]);
}

#[test]
fn citizens_row_across_water_once_their_owner_has_a_dockyard() {
    let (mut runtime, layout) = rich_runtime(12345);
    let citizen = layout.citizens[0];
    // Find where a dockyard would go, and the water beyond it, first.
    let (_, sea) = {
        let (mut scratch, scratch_layout) = rich_runtime(12345);
        dockyard(&mut scratch, &scratch_layout)
    };

    // No dockyard: the citizen stops at the shore.
    move_to(&mut runtime, 0, vec![citizen], sea);
    step(&mut runtime, 400);
    let [x, _, z] = entity(&runtime, citizen).position;
    assert!(runtime.map().is_land(x, z), "stayed ashore at ({x}, {z})");

    // With a dockyard, it rows out.
    dockyard(&mut runtime, &layout);
    move_to(&mut runtime, 1, vec![citizen], sea);
    step(&mut runtime, 400);
    let [x, _, z] = entity(&runtime, citizen).position;
    assert!(!runtime.map().is_land(x, z), "on the water at ({x}, {z})");
    assert!(distance(x, z, sea.0, sea.1) < 1.0, "at {sea:?}: ({x}, {z})");
}

#[test]
fn soldiers_and_siege_engines_cross_water_only_with_a_finished_dockyard() {
    let sea_of = || {
        let (mut scratch, scratch_layout) = rich_runtime(12345);
        dockyard(&mut scratch, &scratch_layout).1
    };

    // No dockyard: they stop at the shore.
    let (mut runtime, layout) = rich_runtime(12345);
    let sea = sea_of();
    let [x, _, z] = entity(&runtime, layout.citizens[0]).position;
    let ashore = |runtime: &mut SimRuntime| {
        let catapult = super::spawn_unit_at(runtime, UnitType::Catapult, ME, (x, z));
        let spearman = super::spawn_unit_at(runtime, UnitType::Infantry, ME, (x, z));
        step(runtime, 2);
        (catapult, spearman)
    };
    let (catapult, spearman) = ashore(&mut runtime);
    move_to(&mut runtime, 0, vec![catapult, spearman], sea);
    step(&mut runtime, 800);
    for unit in [catapult, spearman] {
        let [ux, _, uz] = entity(&runtime, unit).position;
        assert!(
            runtime.map().is_land(ux, uz),
            "stayed ashore at ({ux}, {uz})"
        );
    }

    // With a dockyard already finished, the same order rows them out.
    // The catapult is the slower of the two.
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, sea) = dockyard(&mut runtime, &layout);
    let [x, _, z] = entity(&runtime, layout.citizens[0]).position;
    let catapult = super::spawn_unit_at(&mut runtime, UnitType::Catapult, ME, (x, z));
    let spearman = super::spawn_unit_at(&mut runtime, UnitType::Infantry, ME, (x, z));
    step(&mut runtime, 2);
    move_to(&mut runtime, 0, vec![catapult, spearman], sea);
    step(&mut runtime, 2000);
    for unit in [catapult, spearman] {
        let [ux, _, uz] = entity(&runtime, unit).position;
        assert!(
            !runtime.map().is_land(ux, uz),
            "on the water at ({ux}, {uz})"
        );
        assert!(
            distance(ux, uz, sea.0, sea.1) < 1.5,
            "{unit:?} at ({ux}, {uz}), sent to {sea:?}"
        );
    }
}

#[test]
fn losing_the_last_dockyard_stops_a_unit_afloat_where_it_is() {
    // A citizen and a soldier, already rowing: the dockyard falls. Both
    // are put back on land domain and stop, still on the water, and an
    // order further out does not carry them on.
    let (mut runtime, layout) = rich_runtime(12345);
    let (yard, sea) = dockyard(&mut runtime, &layout);
    let [x, _, z] = entity(&runtime, layout.citizens[0]).position;
    let home = (x, z);
    let spearman = super::spawn_unit_at(&mut runtime, UnitType::Infantry, ME, home);
    let citizen = layout.citizens[0];
    step(&mut runtime, 2);
    move_to(&mut runtime, 0, vec![citizen, spearman], sea);
    step(&mut runtime, 400);
    for unit in [citizen, spearman] {
        let [ux, _, uz] = entity(&runtime, unit).position;
        assert!(!runtime.map().is_land(ux, uz), "{unit:?} should be rowing");
    }

    {
        let world = runtime.world_mut();
        let mut healths = world.query::<(&SimEntity, &mut Health)>();
        for (sim, mut health) in healths.iter_mut(world) {
            if sim.id == yard {
                health.current = 0;
            }
        }
    }
    step(&mut runtime, 2);
    assert!(
        snapshot(&runtime).entities.iter().all(|e| e.id != yard),
        "the dockyard fell"
    );

    let stopped: Vec<(f32, f32)> = [citizen, spearman]
        .into_iter()
        .map(|unit| {
            let [ux, _, uz] = entity(&runtime, unit).position;
            assert!(!runtime.map().is_land(ux, uz), "{unit:?} left the water");
            (ux, uz)
        })
        .collect();
    // Six tiles further out than the point they rowed to.
    let (dx, dz) = (sea.0 - home.0, sea.1 - home.1);
    let len = (dx * dx + dz * dz).sqrt().max(0.01);
    let further = (sea.0 + dx / len * 6.0, sea.1 + dz / len * 6.0);
    move_to(&mut runtime, 1, vec![citizen, spearman], further);
    step(&mut runtime, 200);
    for (unit, at) in [citizen, spearman].into_iter().zip(stopped) {
        let [ux, _, uz] = entity(&runtime, unit).position;
        assert!(
            distance(ux, uz, at.0, at.1) < 1.5,
            "{unit:?} rowed on from {at:?} to ({ux}, {uz})"
        );
    }
}

fn place(runtime: &SimRuntime, id: EntityId) -> (f32, f32) {
    let [x, _, z] = entity(runtime, id).position;
    (x, z)
}

fn sink(runtime: &mut SimRuntime, id: EntityId) {
    let world = runtime.world_mut();
    let mut healths = world.query::<(&SimEntity, &mut Health)>();
    for (sim, mut health) in healths.iter_mut(world) {
        if sim.id == id {
            health.current = 0;
        }
    }
}

/// A soldier already on the water when the last dockyard falls. An order
/// to the nearest shore, an order to a far shore, and no order at all
/// leave it where it is. A new dockyard does not start it moving; an order
/// given after that dockyard stands does bring it ashore.
#[test]
fn a_soldier_stranded_on_the_water_is_not_ordered_ashore() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (yard, sea) = dockyard(&mut runtime, &layout);
    let [x, _, z] = entity(&runtime, layout.citizens[0]).position;
    let soldiers: Vec<EntityId> = (0..3)
        .map(|_| super::spawn_unit_at(&mut runtime, UnitType::Infantry, ME, (x, z)))
        .collect();
    step(&mut runtime, 2);
    move_to(&mut runtime, 0, soldiers.clone(), sea);
    step(&mut runtime, 500);
    for &id in &soldiers {
        assert!(
            !runtime
                .map()
                .is_land(place(&runtime, id).0, place(&runtime, id).1),
            "{id:?} should be rowing"
        );
    }
    sink(&mut runtime, yard);
    step(&mut runtime, 2);
    assert!(
        snapshot(&runtime).entities.iter().all(|e| e.id != yard),
        "the dockyard fell"
    );

    let (near, far, still) = (soldiers[0], soldiers[1], soldiers[2]);
    let at_near = place(&runtime, near);
    let shore = runtime
        .map()
        .nearest_land(at_near.0, at_near.1, 24)
        .expect("a shore");
    let half = runtime.map().half();
    let mut far_shore = shore;
    let mut far_d = 0.0_f32;
    for z in (-half..=half).step_by(8) {
        for x in (-half..=half).step_by(8) {
            let (x, z) = (x as f32, z as f32);
            if !runtime.map().is_land(x, z) {
                continue;
            }
            let d = distance(at_near.0, at_near.1, x, z);
            if d > far_d {
                far_d = d;
                far_shore = (x, z);
            }
        }
    }
    assert!(far_d > 20.0, "a far shore is only {far_d} tiles off");

    let before = [
        place(&runtime, near),
        place(&runtime, far),
        place(&runtime, still),
    ];
    move_to(&mut runtime, 1, vec![near], shore);
    move_to(&mut runtime, 2, vec![far], far_shore);
    step(&mut runtime, 400);
    let after_orders = [
        place(&runtime, near),
        place(&runtime, far),
        place(&runtime, still),
    ];
    for (who, was, now) in ["nearest shore", "far shore", "left alone"]
        .into_iter()
        .zip(before)
        .zip(after_orders)
        .map(|((who, was), now)| (who, was, now))
    {
        let moved = distance(was.0, was.1, now.0, now.1);
        assert!(
            moved < 0.3,
            "{who}: moved {moved:.2} tiles from {was:?} to {now:?}"
        );
        assert!(!runtime.map().is_land(now.0, now.1), "{who} reached land");
    }

    // A new dockyard, and no fresh order: the one left alone stays put.
    let _ = dockyard(&mut runtime, &layout);
    let parked = place(&runtime, still);
    step(&mut runtime, 200);
    let parked_after = place(&runtime, still);
    let drifted = distance(parked.0, parked.1, parked_after.0, parked_after.1);
    assert!(drifted < 0.3, "a new dockyard moved it {drifted:.2} tiles");

    // The same order, now that it can row, brings it ashore.
    move_to(&mut runtime, 3, vec![still], shore);
    step(&mut runtime, 800);
    let landed = place(&runtime, still);
    assert!(
        runtime.map().is_land(landed.0, landed.1),
        "still afloat at {landed:?}, shore was {shore:?}"
    );
}

#[test]
fn fishing_boats_spread_over_the_fish_and_net_food_and_gold() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (yard, _) = dockyard(&mut runtime, &layout);
    queue(&mut runtime, 0, yard, UnitType::FishingBoat);
    queue(&mut runtime, 1, yard, UnitType::FishingBoat);
    step(&mut runtime, 2 * 60 + 5);
    let boats: Vec<EntityId> = units_of(&runtime, UnitType::FishingBoat)
        .iter()
        .map(|b| b.id)
        .collect();
    assert_eq!(boats.len(), 2);
    for &boat in &boats {
        let [x, _, z] = entity(&runtime, boat).position;
        assert!(!runtime.map().is_land(x, z), "boats start on the water");
    }

    // Both sent to the fish site nearest the first boat.
    let [bx, _, bz] = entity(&runtime, boats[0]).position;
    let node = runtime
        .nodes()
        .iter()
        .filter(|node| node.resource == ResourceType::Food)
        .min_by(|a, b| {
            let d = |node: &MapNode| distance(node.position[0], node.position[2], bx, bz);
            d(a).total_cmp(&d(b))
        })
        .expect("fish near the dockyard")
        .id;
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        10,
        GameCommand::Fish {
            boats: boats.clone(),
            node,
        },
    )]);
    step(&mut runtime, 1200);
    let catches: Vec<FishingState> = boats
        .iter()
        .map(|&b| entity(&runtime, b).fishing.expect("fishing"))
        .collect();
    assert!(catches.iter().all(|c| c.casting), "{catches:?}");
    assert_eq!(catches[0].node, node);
    assert_ne!(catches[0].node, catches[1].node, "one boat per fish site");

    // Each boat nets 24 food and 12 gold a minute.
    let income = me(&runtime).income;
    assert_eq!((income.food, income.gold), (48, 24));
    set_stock(&mut runtime, ResourceType::Gold, 0);
    step(&mut runtime, 1200);
    let gold = me(&runtime).resources.gold;
    assert!((22..=24).contains(&gold), "gold {gold}");

    // Sent to the same site again, each carries on where it is.
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        12,
        GameCommand::Fish {
            boats: boats.clone(),
            node,
        },
    )]);
    step(&mut runtime, 3);
    let again: Vec<FishingState> = boats
        .iter()
        .map(|&b| entity(&runtime, b).fishing.expect("still fishing"))
        .collect();
    assert_eq!(again[0].node, catches[0].node);
    assert_eq!(again[1].node, catches[1].node);
    assert!(again.iter().all(|c| c.casting), "{again:?}");

    // A new order takes a boat off its site.
    let [x, _, z] = entity(&runtime, boats[0]).position;
    move_to(&mut runtime, 11, vec![boats[0]], (x, z));
    step(&mut runtime, 2);
    assert_eq!(entity(&runtime, boats[0]).fishing, None);
}

#[test]
fn better_tools_make_fishing_boats_catch_more() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (yard, _) = dockyard(&mut runtime, &layout);
    queue(&mut runtime, 0, yard, UnitType::FishingBoat);
    step(&mut runtime, 60 + 5);
    let boat = units_of(&runtime, UnitType::FishingBoat)[0].id;
    let [bx, _, bz] = entity(&runtime, boat).position;
    let node = runtime
        .nodes()
        .iter()
        .filter(|node| node.resource == ResourceType::Food)
        .min_by(|a, b| {
            let d = |node: &MapNode| distance(node.position[0], node.position[2], bx, bz);
            d(a).total_cmp(&d(b))
        })
        .expect("fish near the dockyard")
        .id;
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        1,
        GameCommand::Fish {
            boats: vec![boat],
            node,
        },
    )]);
    step(&mut runtime, 600);
    assert_eq!(me(&runtime).income.food, 24);

    let (_, library) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Library);
    // Three tracks and the advance at the Library, then Better Tools at the city.
    for (sequence, building, id) in [
        (2, library, "military_1"),
        (3, library, "science_1"),
        (4, library, "civic_1"),
        (5, library, "classical_age"),
        (6, layout.town_center, "tools"),
    ] {
        let tick = runtime.current_tick();
        runtime.enqueue_commands(vec![command(
            tick + 1,
            sequence,
            GameCommand::ResearchTech {
                building,
                tech_id: TechId::new(id),
            },
        )]);
        step(&mut runtime, 402);
    }
    assert!(me(&runtime).researched_techs.contains(&"tools".to_string()));
    // 10% more: 26.4 food a minute.
    assert_eq!(me(&runtime).income.food, 26);
}

#[test]
fn scholars_work_inside_their_university_for_knowledge() {
    let (mut runtime, layout) = rich_runtime(12345);
    set_stock(&mut runtime, ResourceType::Gold, 500);
    let (_, university) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::University);

    // Citizens can't work there.
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        0,
        GameCommand::Work {
            entities: layout.citizens.clone(),
            building: university,
        },
    )]);
    step(&mut runtime, 2);
    for &citizen in &layout.citizens {
        let task = entity(&runtime, citizen).citizen.as_ref().unwrap();
        assert_eq!(task.building, None);
    }

    // Six places: the seventh scholar is refused.
    for i in 0..7 {
        queue(&mut runtime, 10 + i, university, UnitType::Scholar);
    }
    let queue = entity(&runtime, university)
        .production_queue
        .as_ref()
        .unwrap();
    assert_eq!(queue.items.len(), 6);
    step(&mut runtime, 6 * 80 + 5);
    let scholars = units_of(&runtime, UnitType::Scholar);
    assert_eq!(scholars.len(), 6);
    assert!(scholars.iter().all(|s| s.inside == Some(university)));
    let workplace = entity(&runtime, university).workplace.clone().unwrap();
    assert_eq!((workplace.workers, workplace.slots), (6, 6));
    assert_eq!(me(&runtime).income.knowledge, 6 * 12);

    // They take no orders: inside is where they stay.
    let first = scholars[0].id;
    let before = entity(&runtime, first).position;
    move_to(&mut runtime, 30, vec![first], (before[0] + 6.0, before[2]));
    step(&mut runtime, 100);
    assert_eq!(entity(&runtime, first).position, before);
    assert_eq!(entity(&runtime, first).inside, Some(university));

    // Nothing comes out, so there is nowhere to rally to.
    let [ux, _, uz] = entity(&runtime, university).position;
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        25,
        GameCommand::SetRally {
            building: university,
            rally: Some(RallyPoint::Ground { x: ux + 5.0, z: uz }),
        },
    )]);
    step(&mut runtime, 2);
    let rally = entity(&runtime, university)
        .production_queue
        .as_ref()
        .and_then(|queue| queue.rally);
    assert_eq!(rally, None);
}

#[test]
fn scholars_let_out_of_their_university_become_citizens() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, university) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::University);
    for i in 0..2 {
        queue(&mut runtime, 10 + i, university, UnitType::Scholar);
    }
    step(&mut runtime, 2 * 80 + 5);
    let scholars: Vec<EntityId> = units_of(&runtime, UnitType::Scholar)
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(scholars.len(), 2);
    assert_eq!(me(&runtime).income.knowledge, 2 * 12);
    let population = me(&runtime).population;

    order(
        &mut runtime,
        ME,
        GameCommand::Ungarrison {
            building: university,
        },
    );
    // The same people, now citizens, standing round its walls.
    assert!(units_of(&runtime, UnitType::Scholar).is_empty());
    let citizen = runtime.unit_def(UnitType::Citizen).unwrap().clone();
    let [ux, _, uz] = entity(&runtime, university).position;
    let half = runtime
        .building_def(BuildingType::University)
        .unwrap()
        .footprint as f32
        / 2.0;
    for &id in &scholars {
        let one = entity(&runtime, id);
        assert_eq!(one.entity_type, EntityType::Unit(UnitType::Citizen));
        assert_eq!(one.inside, None);
        assert_eq!(one.health, Some((citizen.hp, citizen.hp)));
        assert!(one.citizen.is_some());
        let [x, _, z] = one.position;
        assert!((x - ux).abs().max((z - uz).abs()) > half, "{x}, {z}");
    }
    assert_eq!(me(&runtime).population, population);
    assert_eq!(
        entity(&runtime, university)
            .workplace
            .as_ref()
            .map(|w| w.workers),
        Some(0)
    );
    step(&mut runtime, 20);
    assert_eq!(me(&runtime).income.knowledge, 0);

    // They work like any other citizen.
    let (_, farm) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);
    order(
        &mut runtime,
        ME,
        GameCommand::Work {
            entities: scholars.clone(),
            building: farm,
        },
    );
    for &id in &scholars {
        let task = entity(&runtime, id).citizen.as_ref().unwrap();
        assert_eq!(task.building, Some(farm));
    }

    // A rival can't empty someone else's university, and nobody empties a
    // building with nobody inside.
    queue(&mut runtime, 40, university, UnitType::Scholar);
    step(&mut runtime, 85);
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Ungarrison {
            building: university,
        },
    );
    assert_eq!(units_of(&runtime, UnitType::Scholar).len(), 1);
}

/// A finished university with `count` scholars trained into it.
fn university_with_scholars(
    runtime: &mut SimRuntime,
    layout: &SkirmishLayout,
    count: u64,
) -> (EntityId, Vec<EntityId>) {
    let (_, university) = finish_at_nearest_site(runtime, layout, BuildingType::University);
    for i in 0..count {
        queue(runtime, 10 + i, university, UnitType::Scholar);
    }
    step(runtime, count as u32 * 80 + 5);
    let scholars: Vec<EntityId> = units_of(runtime, UnitType::Scholar)
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(scholars.len() as u64, count);
    (university, scholars)
}

fn send_in(runtime: &mut SimRuntime, entities: Vec<EntityId>, building: EntityId) {
    order(runtime, ME, GameCommand::Garrison { entities, building });
}

#[test]
fn scholars_let_out_can_be_sent_back_into_a_university() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (university, scholars) = university_with_scholars(&mut runtime, &layout, 2);
    let population = me(&runtime).population;
    order(
        &mut runtime,
        ME,
        GameCommand::Ungarrison {
            building: university,
        },
    );
    // Citizens, who are still known for what they were. Nobody else is.
    for &id in &scholars {
        let one = entity(&runtime, id);
        assert_eq!(one.entity_type, EntityType::Unit(UnitType::Citizen));
        assert_eq!(one.vocation, Some(UnitType::Scholar));
    }
    let plain = layout.citizens[0];
    assert_eq!(entity(&runtime, plain).vocation, None);
    assert!(snapshot(&runtime)
        .entities
        .iter()
        .filter(|e| !scholars.contains(&e.id))
        .all(|e| e.vocation.is_none()));

    // Work somewhere else first: that changes nothing about them.
    let (_, farm) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);
    order(
        &mut runtime,
        ME,
        GameCommand::Work {
            entities: scholars.clone(),
            building: farm,
        },
    );
    step(&mut runtime, 40);
    assert!(scholars
        .iter()
        .all(|&id| entity(&runtime, id).vocation == Some(UnitType::Scholar)));

    // Sent back with an ordinary citizen: they walk in and are scholars
    // again, the same people, at work. The citizen is not let in.
    let mut sent = scholars.clone();
    sent.push(plain);
    send_in(&mut runtime, sent, university);
    until(&mut runtime, 600, |runtime| {
        scholars
            .iter()
            .all(|&id| entity(runtime, id).inside == Some(university))
    });
    let scholar = runtime.unit_def(UnitType::Scholar).unwrap().clone();
    for &id in &scholars {
        let one = entity(&runtime, id);
        assert_eq!(one.entity_type, EntityType::Unit(UnitType::Scholar));
        assert_eq!(one.vocation, None);
        assert_eq!(one.citizen, None);
        assert_eq!(one.health, Some((scholar.hp, scholar.hp)));
    }
    let other = entity(&runtime, plain);
    assert_eq!(other.entity_type, EntityType::Unit(UnitType::Citizen));
    assert_eq!(other.inside, None);
    assert_eq!(me(&runtime).population, population);
    let workplace = entity(&runtime, university).workplace.clone().unwrap();
    assert_eq!(workplace.workers, 2);
    step(&mut runtime, 20);
    assert_eq!(me(&runtime).income.knowledge, 2 * 12);
    // No farmer is left behind on the field's books.
    assert_eq!(
        entity(&runtime, farm).workplace.as_ref().map(|w| w.workers),
        Some(0)
    );

    // And out again, as often as the player likes.
    order(
        &mut runtime,
        ME,
        GameCommand::Ungarrison {
            building: university,
        },
    );
    for &id in &scholars {
        let one = entity(&runtime, id);
        assert_eq!(one.entity_type, EntityType::Unit(UnitType::Citizen));
        assert_eq!(one.vocation, Some(UnitType::Scholar));
    }
}

#[test]
fn a_returning_scholar_takes_no_place_someone_is_being_trained_for() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (university, mut scholars) = university_with_scholars(&mut runtime, &layout, 6);
    scholars.sort();
    order(
        &mut runtime,
        ME,
        GameCommand::Ungarrison {
            building: university,
        },
    );
    // One place is paid for in the queue, so five of the six get back in:
    // those with the lowest ids.
    queue(&mut runtime, 50, university, UnitType::Scholar);
    send_in(&mut runtime, scholars.clone(), university);
    let inside = |runtime: &SimRuntime| {
        scholars
            .iter()
            .filter(|&&id| entity(runtime, id).inside == Some(university))
            .count()
    };
    until(&mut runtime, 60, |runtime| inside(runtime) == 5);
    step(&mut runtime, 60);
    assert_eq!(inside(&runtime), 5);
    let left_out = scholars[5];
    let outside = entity(&runtime, left_out);
    assert_eq!(outside.entity_type, EntityType::Unit(UnitType::Citizen));
    assert_eq!(outside.vocation, Some(UnitType::Scholar));
    assert_eq!(outside.inside, None);

    // The one in training takes the last place, and then it is full.
    step(&mut runtime, 80);
    assert_eq!(units_of(&runtime, UnitType::Scholar).len(), 6);
    send_in(&mut runtime, vec![left_out], university);
    step(&mut runtime, 100);
    let outside = entity(&runtime, left_out);
    assert_eq!(outside.entity_type, EntityType::Unit(UnitType::Citizen));
    assert_eq!(outside.inside, None);
    let workplace = entity(&runtime, university).workplace.clone().unwrap();
    assert_eq!((workplace.workers, workplace.slots), (6, 6));
}

#[test]
fn only_its_owner_sends_a_scholar_back_and_any_other_order_calls_it_off() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (university, scholars) = university_with_scholars(&mut runtime, &layout, 1);
    let one = scholars[0];
    order(
        &mut runtime,
        ME,
        GameCommand::Ungarrison {
            building: university,
        },
    );
    // Walk well away first.
    let [ux, _, uz] = entity(&runtime, university).position;
    let (sx, sz) = layout.start;
    let away = (sx + (sx - ux).signum() * 9.0, sz + (sz - uz).signum() * 9.0);
    move_to(&mut runtime, 60, vec![one], away);
    step(&mut runtime, 200);

    // A rival's order moves nobody.
    let before = entity(&runtime, one).position;
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Garrison {
            entities: vec![one],
            building: university,
        },
    );
    step(&mut runtime, 20);
    assert_eq!(entity(&runtime, one).position, before);

    // Its owner's sets it walking; a stop on the way keeps it outside.
    send_in(&mut runtime, vec![one], university);
    step(&mut runtime, 10);
    assert_ne!(entity(&runtime, one).position, before);
    order(
        &mut runtime,
        ME,
        GameCommand::Stop {
            entities: vec![one],
        },
    );
    step(&mut runtime, 300);
    let stopped = entity(&runtime, one);
    assert_eq!(stopped.inside, None);
    assert_eq!(stopped.vocation, Some(UnitType::Scholar));
}

#[test]
fn later_research_costs_knowledge() {
    let tree = GameData::embedded().tech_tree;
    let price = |id: &str| tree.research_price(id, 0).unwrap().0;
    // Knowledge from the Medieval Age's advance, gold from the Gunpowder Age's.
    assert!(price("classical_age").knowledge == 0);
    assert!(price("medieval_age").knowledge > 0 && price("medieval_age").gold == 0);
    assert!(price("gunpowder_age").gold > 0);
    // The Library's lines: knowledge from level II, gold from level IV, and
    // every level dearer in knowledge than the one before.
    for line in ["military", "civic", "commerce", "science"] {
        let levels: Vec<ResourceBundle> = (1..=8).map(|n| price(&format!("{line}_{n}"))).collect();
        assert_eq!(levels[0].knowledge, 0, "{line}");
        assert!(levels[1].knowledge > 0 && levels[2].gold == 0, "{line}");
        assert!(levels[3].gold > 0, "{line}");
        for pair in levels[1..].windows(2) {
            assert!(pair[1].knowledge > pair[0].knowledge, "{line}");
        }
    }
    // The city buildings' lines: knowledge from level II, gold from III.
    for line in ["granary", "lumber_mill", "smelter"] {
        let levels: Vec<ResourceBundle> = (1..=4).map(|n| price(&format!("{line}_{n}"))).collect();
        assert_eq!(levels[0].knowledge, 0, "{line}");
        assert!(levels[1].knowledge > 0 && levels[1].gold == 0, "{line}");
        assert!(
            levels[2].gold > 0 && levels[3].gold > levels[2].gold,
            "{line}"
        );
    }
}

// Fighting by the water: only ships fight on it.

/// A dockyard near the start (so player 1's citizens row), with a point on
/// the water `out` tiles beyond its waterside and the shore beside it: land
/// a tile in from the water, three tiles along the coast from the dockyard
/// so it isn't inside it.
pub(super) fn by_the_water(
    runtime: &mut SimRuntime,
    layout: &SkirmishLayout,
    out: i32,
) -> ((f32, f32), (f32, f32)) {
    let (site, _) = finish_at_nearest_site(runtime, layout, BuildingType::Dockyard);
    let side = coast_side(runtime.map(), 3, site.0 as f32, site.1 as f32).expect("on the coast");
    let (dx, dz) = side.step();
    // Along the coast: across the way to the water.
    let (ax, az) = (dz, dx);
    let water = (
        (site.0 + dx * (1 + out)) as f32,
        (site.1 + dz * (1 + out)) as f32,
    );
    assert!(
        !runtime.map().is_land(water.0, water.1),
        "{water:?} is water"
    );
    let shore = [3, -3, 4, -4]
        .into_iter()
        .map(|along| ((site.0 + ax * along) as f32, (site.1 + az * along) as f32))
        .find(|&(x, z)| {
            runtime.map().is_land(x, z)
                && !runtime
                    .map()
                    .is_land(x + dx as f32 * 2.0, z + dz as f32 * 2.0)
        })
        .expect("shore beside the dockyard");
    (water, shore)
}

/// How many blows `id` has struck in its current fight (0 with none).
fn strikes(runtime: &SimRuntime, id: EntityId) -> u32 {
    entity(runtime, id).combat.map_or(0, |c| c.strikes)
}

/// Step `ticks` ticks, checking after each that `id` struck nothing.
#[track_caller]
fn never_strikes(runtime: &mut SimRuntime, id: EntityId, ticks: u32) {
    for _ in 0..ticks {
        step(runtime, 1);
        assert_eq!(strikes(runtime, id), 0, "it struck");
    }
}

#[test]
fn rowers_come_ashore_before_they_strike() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (water, shore) = by_the_water(&mut runtime, &layout, 2);
    // A citizen rowing. A soldier with a dockyard would come ashore the same way.
    let rower = super::spawn_unit_at(&mut runtime, UnitType::Citizen, ME, water);
    // A scout can't fight back, and it stands still.
    let scout = super::spawn_unit_at(&mut runtime, UnitType::Scout, RIVAL, shore);
    step(&mut runtime, 2);
    order(
        &mut runtime,
        ME,
        GameCommand::Attack {
            entities: vec![rower],
            target: scout,
        },
    );
    for _ in 0..400 {
        if strikes(&runtime, rower) > 0 {
            break;
        }
        step(&mut runtime, 1);
    }
    assert!(strikes(&runtime, rower) > 0, "it struck in the end");
    // It struck that first blow standing on land, not from the boat.
    let [x, _, z] = entity(&runtime, rower).position;
    assert!(runtime.map().is_land(x, z), "struck from ({x}, {z})");
}

#[test]
fn soldiers_leave_what_is_out_on_the_water_alone() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (water, shore) = by_the_water(&mut runtime, &layout, 2);
    // A rival's fishing boat out on the water, a few tiles off the beach.
    let boat = super::spawn_unit_at(&mut runtime, UnitType::FishingBoat, RIVAL, water);
    let spearman = super::spawn_unit_at(&mut runtime, UnitType::Infantry, ME, shore);
    // Idle on the beach, with the boat in sight: it stays ashore.
    never_strikes(&mut runtime, spearman, 200);
    // Ordered to attack it, it lets the order go rather than row out.
    order(
        &mut runtime,
        ME,
        GameCommand::Attack {
            entities: vec![spearman],
            target: boat,
        },
    );
    never_strikes(&mut runtime, spearman, 200);
    let [x, _, z] = entity(&runtime, spearman).position;
    assert!(runtime.map().is_land(x, z), "stayed ashore at ({x}, {z})");

    // An archer on the beach with the boat in reach shoots it, all the same.
    let archer = super::spawn_unit_at(&mut runtime, UnitType::Archer, ME, shore);
    let range = runtime.unit_def(UnitType::Archer).unwrap().attack_range;
    let [bx, _, bz] = entity(&runtime, boat).position;
    assert!(distance(shore.0, shore.1, bx, bz) < range);
    order(
        &mut runtime,
        ME,
        GameCommand::Attack {
            entities: vec![archer],
            target: boat,
        },
    );
    step(&mut runtime, 100);
    assert!(strikes(&runtime, archer) > 0, "shot from the beach");
}

#[test]
fn warships_fight_on_the_water_and_rowers_cannot_strike_back() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (water, _) = by_the_water(&mut runtime, &layout, 3);
    let warship = super::spawn_unit_at(&mut runtime, UnitType::Warship, ME, water);
    // A rival spearman afloat beside it, which would strike back on land.
    let beside = (water.0 + 0.5, water.1 + 0.5);
    assert!(!runtime.map().is_land(beside.0, beside.1));
    let rower = super::spawn_unit_at(&mut runtime, UnitType::Infantry, RIVAL, beside);
    step(&mut runtime, 2);
    let full = hp(&runtime, warship).unwrap();
    order(
        &mut runtime,
        ME,
        GameCommand::Attack {
            entities: vec![warship],
            target: rower,
        },
    );
    for _ in 0..200 {
        step(&mut runtime, 1);
        if hp(&runtime, rower).is_some() {
            assert_eq!(strikes(&runtime, rower), 0, "the rower struck back");
        }
    }
    assert!(
        strikes(&runtime, warship) > 0 || hp(&runtime, rower).is_none(),
        "the warship struck"
    );
    assert_eq!(hp(&runtime, warship), Some(full));
}

#[test]
fn a_dockyard_trains_a_heavy_warship_from_the_start() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (yard, _) = dockyard(&mut runtime, &layout);
    let heavy = UnitType::HeavyWarship;
    set_stock(&mut runtime, ResourceType::Wood, 240);
    set_stock(&mut runtime, ResourceType::Gold, 110);
    let population = me(&runtime).population;
    assert_eq!(me(&runtime).current_age.0, "ancient_age");
    queue(&mut runtime, 0, layout.town_center, heavy);
    assert_eq!(me(&runtime).ordered(heavy), 0);
    queue(&mut runtime, 1, yard, heavy);
    assert_eq!(me(&runtime).ordered(heavy), 1);
    assert_eq!(me(&runtime).resources.wood, 0);
    assert_eq!(me(&runtime).resources.gold, 0);
    let ticks = runtime.unit_def(heavy).unwrap().train_time_ticks;
    step(&mut runtime, ticks);
    let ships = units_of(&runtime, heavy);
    assert_eq!(ships.len(), 1);
    let [x, _, z] = ships[0].position;
    assert!(!runtime.map().is_land(x, z));
    assert_eq!(me(&runtime).population, population + 4);
}

#[test]
fn the_dockyards_two_warship_lines_upgrade_independently() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (yard, water) = dockyard(&mut runtime, &layout);
    let heavy = UnitType::HeavyWarship;
    let regular = UnitType::Warship;
    let trireme = super::spawn_unit_at(&mut runtime, regular, ME, water);
    let galley = super::spawn_unit_at(&mut runtime, heavy, ME, water);
    set_stock(&mut runtime, ResourceType::Gold, 2000);
    set_stock(&mut runtime, ResourceType::Knowledge, 2000);
    set_stock(&mut runtime, ResourceType::Oil, 500);
    let data = GameData::embedded();
    let tree = &data.tech_tree;
    let regular_only = Modifiers::from_techs(&["galley_2".to_owned()], tree);
    assert_eq!(regular_only.tier(regular), 2);
    assert_eq!(regular_only.tier(heavy), 1);
    for tier in 2..=4 {
        let id = format!("heavy_warship_{tier}");
        let upgrade = tree.get_tech(&id).unwrap();
        let standard = tree.get_tech(&format!("galley_{tier}")).unwrap();
        assert_eq!(upgrade.required_age, standard.required_age);
        let age = upgrade.required_age.as_deref().unwrap();
        let done = &me(&runtime).researched_techs;
        let offered = tree.offered_at(BuildingType::Dockyard, done);
        assert!(offered.iter().any(|tech| tech.id == "galley_2"));
        assert!(offered.iter().any(|tech| tech.id == id));
        assert!(!tree.can_research(&id, &me(&runtime).current_age.0, done));
        if tier > 2 {
            assert!(!tree.can_research(&id, age, &[]));
        }

        runtime
            .sim_world_mut()
            .get_player_mut(ME)
            .unwrap()
            .current_age = AgeId::new(age);
        order(
            &mut runtime,
            ME,
            GameCommand::ResearchTech {
                building: yard,
                tech_id: TechId::new(&id),
            },
        );
        step(&mut runtime, upgrade.research_time_ticks);
        let promoted = data.unit_defs.for_tier(heavy, tier).unwrap();
        assert_eq!(hp(&runtime, galley), Some(promoted.hp));
        assert_eq!(
            hp(&runtime, trireme),
            Some(runtime.unit_def(regular).unwrap().hp)
        );
    }
    let battleship = data.unit_defs.for_tier(heavy, 4).unwrap();
    queue(&mut runtime, 1, yard, heavy);
    step(&mut runtime, battleship.train_time_ticks);
    let ships = units_of(&runtime, heavy);
    assert_eq!(ships.len(), 2);
    assert!(ships
        .iter()
        .all(|ship| ship.health == Some((battleship.hp, battleship.hp))));
}

#[test]
fn every_heavy_warship_trades_speed_and_ship_damage_for_reach_and_building_damage() {
    let data = GameData::embedded();
    for tier in 1..=4 {
        let heavy = data
            .unit_defs
            .for_tier(UnitType::HeavyWarship, tier)
            .unwrap();
        let regular = data.unit_defs.for_tier(UnitType::Warship, tier).unwrap();
        assert!(heavy.unit_type.is_military());
        assert_eq!(heavy.domain, Domain::Sea);
        assert_eq!(heavy.population, 4);
        assert_eq!(heavy.population, 2 * regular.population);
        assert!(heavy.hp > regular.hp && heavy.speed < regular.speed);
        assert!(heavy.attack_range > regular.attack_range);
        assert!(heavy.attack_cooldown_ticks > regular.attack_cooldown_ticks);
        // Compare damage over the same interval at equal population.
        let interval = heavy.attack_cooldown_ticks * regular.attack_cooldown_ticks;
        let heavy_hits = interval / heavy.attack_cooldown_ticks;
        let pair_hits = 2 * (interval / regular.attack_cooldown_ticks);
        assert!(
            heavy_hits * heavy.damage_to_building(0, 0)
                > pair_hits * regular.damage_to_building(0, 0)
        );
        let against_ship =
            |ship: &UnitDef| ship.damage_to_unit(regular.unit_type, regular.armor, 0);
        assert!(heavy_hits * against_ship(heavy) < pair_hits * against_ship(regular));
    }
}

#[test]
fn a_heavy_warship_hits_a_dockyard_beyond_a_triremes_reach() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (yard, sea) = dockyard(&mut runtime, &layout);
    let (x, z) = place(&runtime, yard);
    // Eight tiles from the centre, six and a half from the dockyard's edge.
    let water = (x + (sea.0 - x) * 8.0 / 5.0, z + (sea.1 - z) * 8.0 / 5.0);
    assert!(!runtime.map().is_land(water.0, water.1));
    let ship = super::spawn_unit_at(&mut runtime, UnitType::HeavyWarship, RIVAL, water);
    let before = hp(&runtime, yard).unwrap();
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Attack {
            entities: vec![ship],
            target: yard,
        },
    );
    let def = runtime.unit_def(UnitType::HeavyWarship).unwrap();
    let armor = runtime.building_def(BuildingType::Dockyard).unwrap().armor;
    assert_eq!(
        hp(&runtime, yard),
        Some(before - def.damage_to_building(armor, 0))
    );
    assert_eq!(place(&runtime, ship), water);
}

#[test]
fn a_siege_engines_stone_does_half_as_much_again_to_a_ship() {
    let defs = GameData::embedded().unit_defs;
    for tier in 1..=4 {
        for engine in [UnitType::Catapult, UnitType::Trebuchet] {
            let engine = defs.for_tier(engine, tier).unwrap();
            for ship in [UnitType::Warship, UnitType::HeavyWarship] {
                let blow = engine.damage_to_unit(ship, 0, 0);
                assert_eq!(blow, engine.attack * 3 / 2, "{}", engine.name);
            }
            // Against people it stays a poor shot.
            let person = engine.damage_to_unit(UnitType::Infantry, 0, 0);
            assert!(person < engine.attack, "{}", engine.name);
        }
    }
}

#[test]
fn an_onager_on_the_shore_sinks_a_war_galley_that_comes_for_it() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (water, shore) = by_the_water(&mut runtime, &layout, 9);
    let onager = super::spawn_unit_at(&mut runtime, UnitType::Trebuchet, ME, shore);
    // Told to go after a ship it would row out, and nobody strikes from a
    // boat. It waits for the galley, as an engine that guards a shore does.
    let hold = GameCommand::SetStance {
        entities: vec![onager],
        stance: Stance::HoldGround,
    };
    order(&mut runtime, ME, hold);
    let galley = super::spawn_unit_at(&mut runtime, UnitType::HeavyWarship, RIVAL, water);
    let attack = GameCommand::Attack {
        entities: vec![galley],
        target: onager,
    };
    order(&mut runtime, RIVAL, attack);
    until(&mut runtime, 4000, |r| {
        [galley, onager].iter().any(|&id| hp(r, id).is_none())
    });
    assert!(hp(&runtime, onager).is_some(), "the galley sank it");
    assert_eq!(hp(&runtime, galley), None);
}

#[test]
fn two_triremes_beat_one_war_galley_at_equal_population() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (water, _) = by_the_water(&mut runtime, &layout, 5);
    let heavy = super::spawn_unit_at(&mut runtime, UnitType::HeavyWarship, ME, water);
    let pair = [-1.0, 1.0].map(|dx| {
        let spot = (water.0 + dx, water.1);
        assert!(!runtime.map().is_land(spot.0, spot.1));
        super::spawn_unit_at(&mut runtime, UnitType::Warship, RIVAL, spot)
    });
    until(&mut runtime, 2000, |r| hp(r, heavy).is_none());
    assert!(pair.iter().all(|&id| strikes(&runtime, id) > 0));
    let full = runtime.unit_def(UnitType::Warship).unwrap().hp;
    assert!(pair.iter().any(|&id| hp(&runtime, id).unwrap() < full));
}
