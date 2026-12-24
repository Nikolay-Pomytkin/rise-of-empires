//! Orders that wait their turn (`GameCommand::Queue`): how a unit goes from
//! one to the next, what makes it drop them, and which are passed over.

use super::combat::{at, entity, no_mans_land, order, two_player_match, until, RIVAL};
use super::economy::{
    build, building_at, command, find_site, finish_at_nearest_site, me, resources, rich_runtime,
    set_stock, snapshot, step, ME,
};
use super::{spawn_finished, spawn_unit_at};
use crate::*;
use shared::*;
use std::collections::{BTreeMap, BTreeSet};

fn go(units: &[EntityId], (x, z): (f32, f32)) -> GameCommand {
    GameCommand::Move {
        entities: units.to_vec(),
        target_x: x,
        target_z: z,
        facing: None,
    }
}

fn strike(units: &[EntityId], target: EntityId) -> GameCommand {
    GameCommand::Attack {
        entities: units.to_vec(),
        target,
    }
}

/// Give `orders` to wait their turn, all in one tick.
fn queue(runtime: &mut SimRuntime, player: PlayerId, orders: Vec<GameCommand>) {
    let tick = runtime.current_tick() + 1;
    let stamped = orders.into_iter().enumerate().map(|(index, order)| {
        StampedCommand::new(tick, player, tick * 100 + index as u64, order.queued())
    });
    runtime.enqueue_commands(stamped.collect());
    step(runtime, 1);
}

fn waiting(runtime: &SimRuntime, unit: EntityId) -> Vec<UnitOrder> {
    snapshot(runtime).waiting_for(unit).to_vec()
}

fn near(runtime: &SimRuntime, unit: EntityId, spot: (f32, f32), within: f32) -> bool {
    let (x, z) = at(runtime, unit);
    distance(x, z, spot.0, spot.1) < within
}

fn activity(runtime: &SimRuntime, citizen: EntityId) -> (CitizenActivity, Option<EntityId>) {
    let citizen = entity(runtime, citizen).unwrap().citizen.clone().unwrap();
    (citizen.activity, citizen.building)
}

#[test]
fn a_unit_walks_from_one_place_to_the_next_without_stopping() {
    let (mut runtime, layout) = rich_runtime(12345);
    let post = no_mans_land(&runtime, &layout, 0.0);
    let scout = spawn_unit_at(&mut runtime, UnitType::Scout, ME, post);
    let stops = [(6.0, 2.0), (10.0, -2.0), (14.0, 0.0)].map(|(along, aside)| {
        let (x, z) = no_mans_land(&runtime, &layout, along);
        let (nx, nz) = no_mans_land(&runtime, &layout, along + 1.0);
        // Aside of the way they lie along.
        (x + (nz - z) * aside, z + (nx - x) * aside)
    });
    let orders = stops.map(|stop| go(&[scout], stop)).to_vec();
    queue(&mut runtime, ME, orders);
    // Idle until now, it starts on the first at once.
    assert_eq!(waiting(&runtime, scout).len(), 3);
    step(&mut runtime, 1);
    assert_eq!(waiting(&runtime, scout).len(), 2);
    let mut last = at(&runtime, scout);
    for (index, stop) in stops.into_iter().enumerate() {
        let mut ticks = 0;
        while !near(&runtime, scout, stop, 0.11) {
            step(&mut runtime, 1);
            let now = at(&runtime, scout);
            assert_ne!(now, last, "it stood still before stop {index}");
            last = now;
            ticks += 1;
            assert!(ticks < 20 * 30, "stop {index}");
        }
    }
    step(&mut runtime, 5);
    assert!(waiting(&runtime, scout).is_empty());
    assert!(snapshot(&runtime).waiting.is_empty());
    assert!(near(&runtime, scout, stops[2], 0.11));
}

#[test]
fn an_order_that_does_not_wait_replaces_those_that_do() {
    let (mut runtime, layout) = rich_runtime(12345);
    let spot = |along| no_mans_land(&runtime, &layout, along);
    let (post, a, b, home) = (spot(0.0), spot(8.0), spot(16.0), spot(-0.5));
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, post);
    for stop in [
        go(&[soldier], home),
        GameCommand::Stop {
            entities: vec![soldier],
        },
    ] {
        order(&mut runtime, ME, go(&[soldier], a));
        queue(&mut runtime, ME, vec![go(&[soldier], b), go(&[soldier], a)]);
        // Under way to the first, both wait.
        step(&mut runtime, 10);
        assert_eq!(waiting(&runtime, soldier).len(), 2);
        order(&mut runtime, ME, stop);
        assert!(waiting(&runtime, soldier).is_empty());
        step(&mut runtime, 20 * 6);
        assert!(!near(&runtime, soldier, a, 3.0) && !near(&runtime, soldier, b, 3.0));
    }
    // How a soldier fights is no order to go anywhere.
    order(&mut runtime, ME, go(&[soldier], a));
    queue(&mut runtime, ME, vec![go(&[soldier], b)]);
    order(
        &mut runtime,
        ME,
        GameCommand::SetStance {
            entities: vec![soldier],
            stance: Stance::Aggressive,
        },
    );
    assert_eq!(waiting(&runtime, soldier).len(), 1);
}

#[test]
fn a_queue_holds_only_so_many_and_only_the_players_own_units() {
    let (mut runtime, layout) = rich_runtime(12345);
    let post = no_mans_land(&runtime, &layout, 0.0);
    let far = no_mans_land(&runtime, &layout, 20.0);
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, post);
    let theirs = spawn_unit_at(&mut runtime, UnitType::Citizen, RIVAL, far);
    order(&mut runtime, ME, go(&[soldier], far));
    // Given twice in one order, it has it once.
    let both = [soldier, theirs, soldier];
    queue(&mut runtime, ME, vec![go(&both, post); MOST_WAITING + 4]);
    assert_eq!(waiting(&runtime, soldier).len(), MOST_WAITING);
    assert!(waiting(&runtime, theirs).is_empty());
    // Nonsense changes nothing.
    order(
        &mut runtime,
        ME,
        GameCommand::Stop {
            entities: vec![soldier],
        },
    );
    queue(
        &mut runtime,
        ME,
        vec![
            go(&[soldier], (f32::NAN, 0.0)),
            go(&[soldier], (0.0, f32::INFINITY)),
        ],
    );
    assert!(waiting(&runtime, soldier).is_empty());
}

#[test]
fn a_group_spreads_out_at_every_stop() {
    let (mut runtime, layout) = rich_runtime(12345);
    let squad: Vec<EntityId> = (0..6)
        .map(|index| {
            let post = no_mans_land(&runtime, &layout, index as f32 * 0.8);
            spawn_unit_at(&mut runtime, UnitType::Infantry, ME, post)
        })
        .collect();
    let (a, b) = (
        no_mans_land(&runtime, &layout, 10.0),
        no_mans_land(&runtime, &layout, 18.0),
    );
    // A line across the way they come, as a player would draw it.
    let ahead = formation::unit_facing((b.0 - a.0, b.1 - a.1)).unwrap();
    let mut line = go(&squad, b);
    if let GameCommand::Move { facing, .. } = &mut line {
        *facing = Some([ahead.0, ahead.1]);
    }
    queue(&mut runtime, ME, vec![go(&squad, a), line]);
    // The snapshot has what the player clicked, the same for everyone.
    for &soldier in &squad {
        assert_eq!(waiting(&runtime, soldier)[0].place(), Some([a.0, a.1]));
    }
    // Where each of them turned for the second stop.
    let mut turned = BTreeMap::new();
    for _ in 0..20 * 30 {
        step(&mut runtime, 1);
        for &soldier in &squad {
            if waiting(&runtime, soldier).is_empty() {
                let here = at(&runtime, soldier);
                turned.entry(soldier).or_insert(here);
            }
        }
    }
    // One who is in another's way stops as far as this from its place, with
    // a queue as without.
    let reach = systems::UNIT_SPACING;
    let member = Member {
        position: a,
        rank: runtime.unit_def(UnitType::Infantry).unwrap().rank,
    };
    let around = systems::formation_spots(runtime.map(), Domain::Land, a, &vec![a; squad.len()]);
    let line = formation::layout(b, ahead, &vec![member; squad.len()]);
    let now: Vec<(f32, f32)> = squad.iter().map(|&s| at(&runtime, s)).collect();
    let turned: Vec<(f32, f32)> = turned.into_values().collect();
    for (places, stood) in [(around, turned), (line, now)] {
        assert_eq!(stood.len(), squad.len());
        // Every place has a soldier nearest to it, and no two the same.
        let mut taken = BTreeSet::new();
        for (x, z) in stood.iter().copied() {
            let away = |&place: &usize| distance(x, z, places[place].0, places[place].1);
            let nearest = (0..places.len()).min_by(|i, j| away(i).total_cmp(&away(j)));
            let place = nearest.unwrap();
            assert!(away(&place) <= reach, "{stood:?} for {places:?}");
            assert!(taken.insert(place), "{stood:?} for {places:?}");
        }
    }
    for &soldier in &squad {
        let [x, z] = entity(&runtime, soldier).unwrap().facing.expect("in line");
        assert!(distance(x, z, ahead.0, ahead.1) < 1e-3);
    }
}

#[test]
fn attacks_follow_one_another_and_one_on_the_dead_is_passed_over() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Capital);
    let spot = |along| no_mans_land(&runtime, &bases[0], along);
    let posts = [0.0, 6.0, 12.0, 18.0, 24.0].map(spot);
    let soldier = spawn_unit_at(&mut runtime, UnitType::Cavalry, ME, posts[0]);
    // Scouts don't strike back, and hold still.
    let prey = [1, 2, 3].map(|i| spawn_unit_at(&mut runtime, UnitType::Scout, RIVAL, posts[i]));
    let hold = GameCommand::SetStance {
        entities: vec![soldier],
        stance: Stance::HoldGround,
    };
    order(&mut runtime, ME, hold);
    let orders = prey
        .iter()
        .map(|&target| strike(&[soldier], target))
        .chain([go(&[soldier], posts[4])])
        .collect();
    queue(&mut runtime, ME, orders);
    // The second is gone before its turn comes.
    let gone = GameCommand::Delete {
        entities: vec![prey[1]],
    };
    order(&mut runtime, RIVAL, gone);
    until(&mut runtime, 20 * 60, |r| entity(r, prey[0]).is_none());
    step(&mut runtime, 2);
    let target = entity(&runtime, soldier).unwrap().combat.map(|c| c.target);
    assert_eq!(target, Some(prey[2]), "straight on to the third");
    until(&mut runtime, 20 * 90, |r| near(r, soldier, posts[4], 0.2));
    assert!(entity(&runtime, prey[2]).is_none());
}

#[test]
fn a_target_that_changes_hands_is_passed_over() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    let post = no_mans_land(&runtime, &bases[0], 0.0);
    let after = no_mans_land(&runtime, &bases[0], 8.0);
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, post);
    let def = runtime
        .building_def(BuildingType::Barracks)
        .unwrap()
        .clone();
    let theirs = no_mans_land(&runtime, &bases[0], 24.0);
    let barracks = spawn_finished(&mut runtime, &def, RIVAL, theirs);
    runtime.capture_snapshot();
    order(&mut runtime, ME, go(&[soldier], after));
    queue(
        &mut runtime,
        ME,
        vec![strike(&[soldier], barracks), go(&[soldier], post)],
    );
    assert_eq!(waiting(&runtime, soldier).len(), 2);
    let taken = runtime.sim_world_mut().get_bevy_entity(barracks).unwrap();
    runtime
        .world_mut()
        .get_mut::<Owner>(taken)
        .unwrap()
        .player_id = ME;
    // Back where it came from, and never a blow at what is now its own.
    until(&mut runtime, 20 * 60, |r| waiting(r, soldier).is_empty());
    until(&mut runtime, 20 * 60, |r| near(r, soldier, post, 0.2));
    let (hp, most) = entity(&runtime, barracks).unwrap().health.unwrap();
    assert_eq!(hp, most);
}

#[test]
fn builders_put_up_one_building_after_another() {
    let (mut runtime, layout) = rich_runtime(12345);
    super::without_goals(&mut runtime);
    let (crew, spare) = layout.citizens.split_at(2);
    // Left standing, it would lend a hand by itself after a while.
    let gone = GameCommand::Delete {
        entities: spare.to_vec(),
    };
    order(&mut runtime, ME, gone);
    let before = resources(&runtime);
    let mut sites = Vec::new();
    let mut price = 0;
    for kind in [
        BuildingType::Farm,
        BuildingType::Barracks,
        BuildingType::Farm,
    ] {
        let place = find_site(&runtime, &layout, kind, |_, _| true);
        queue(&mut runtime, ME, vec![build(crew, kind, place)]);
        // Laid and paid for as it is ordered.
        price += runtime.building_def(kind).unwrap().cost.wood;
        assert_eq!(resources(&runtime).wood, before.wood - price);
        sites.push(building_at(&runtime, place).expect("laid").id);
    }
    let built = |runtime: &SimRuntime, index: usize| {
        entity(runtime, sites[index]).is_some_and(|site| site.construction.is_none())
    };
    for index in 0..sites.len() {
        until(&mut runtime, 20 * 60, |r| built(r, index));
        // Nobody has touched the ones after it.
        for later in &sites[index + 1..] {
            let done = entity(&runtime, *later).unwrap().construction;
            assert_eq!(done, Some(0.0));
        }
        step(&mut runtime, 2);
        // On to the next, rather than staying as farmers of the first; the
        // last keeps them.
        let next = sites.get(index + 1).unwrap_or(&sites[index]);
        for &builder in crew {
            assert_eq!(activity(&runtime, builder).1, Some(*next));
        }
    }
    assert!(snapshot(&runtime).waiting.is_empty());
}

#[test]
fn nothing_is_laid_with_nobody_to_build_it() {
    let (mut runtime, layout) = rich_runtime(12345);
    let place = find_site(&runtime, &layout, BuildingType::Farm, |_, _| true);
    let builder = layout.citizens[0];
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, layout.start);
    let before = resources(&runtime);
    queue(
        &mut runtime,
        ME,
        vec![build(&[soldier], BuildingType::Farm, place)],
    );
    assert!(building_at(&runtime, place).is_none());
    // Nor by one who has as much to do as it can remember.
    let far = no_mans_land(&runtime, &layout, 20.0);
    order(&mut runtime, ME, go(&[builder], far));
    queue(
        &mut runtime,
        ME,
        vec![go(&[builder], layout.start); MOST_WAITING],
    );
    queue(
        &mut runtime,
        ME,
        vec![build(&[builder], BuildingType::Farm, place)],
    );
    assert!(building_at(&runtime, place).is_none());
    assert_eq!(resources(&runtime), before);
}

#[test]
fn work_that_never_ends_makes_way_at_once() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, farm) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);
    let farmer = layout.citizens[0];
    let work = GameCommand::Work {
        entities: vec![farmer],
        building: farm,
    };
    order(&mut runtime, ME, work.clone());
    until(&mut runtime, 20 * 30, |r| {
        activity(r, farmer).0 == CitizenActivity::Working
    });
    let away = no_mans_land(&runtime, &layout, 0.0);
    queue(&mut runtime, ME, vec![go(&[farmer], away), work]);
    step(&mut runtime, 1);
    assert_eq!(activity(&runtime, farmer).0, CitizenActivity::Idle);
    until(&mut runtime, 20 * 60, |r| near(r, farmer, away, 0.2));
    // And back to the field, for good.
    until(&mut runtime, 20 * 60, |r| {
        activity(r, farmer) == (CitizenActivity::Working, Some(farm))
    });

    // A patrol is passed on from too.
    let (post, end, after) = (
        no_mans_land(&runtime, &layout, 0.0),
        no_mans_land(&runtime, &layout, 9.0),
        no_mans_land(&runtime, &layout, 18.0),
    );
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, post);
    let patrol = GameCommand::Patrol {
        entities: vec![soldier],
        target_x: end.0,
        target_z: end.1,
    };
    order(&mut runtime, ME, patrol.clone());
    step(&mut runtime, 20);
    let on_patrol = |r: &SimRuntime| {
        let standing = entity(r, soldier).unwrap().standing;
        standing.is_some_and(|s| s.patrol.is_some())
    };
    assert!(on_patrol(&runtime));
    queue(&mut runtime, ME, vec![go(&[soldier], after), patrol]);
    step(&mut runtime, 1);
    assert!(!on_patrol(&runtime));
    until(&mut runtime, 20 * 60, |r| near(r, soldier, after, 0.2));
    step(&mut runtime, 2);
    // From there to the place it was told of.
    assert!(on_patrol(&runtime));
}

#[test]
fn a_wall_is_built_to_the_end_and_a_piece_that_is_gone_leads_to_the_next() {
    let (mut runtime, layout) = rich_runtime(12345);
    order(
        &mut runtime,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    let builder = layout.citizens[0];
    let (sx, sz) = layout.start;
    let end = |dx: f32, dz: f32| {
        let (x, z) = (sx + dx * BORDER_RADIUS, sz + dz * BORDER_RADIUS);
        let tile = walls::snap_to_border(runtime.map(), runtime.territory(), ME, x, z).unwrap();
        [tile.0, tile.1]
    };
    let (from, to) = (end(0.0, 1.0), end(0.45, 0.89));
    let first = find_site(&runtime, &layout, BuildingType::Farm, |_, _| true);
    order(
        &mut runtime,
        ME,
        build(&[builder], BuildingType::Farm, first),
    );
    let field = building_at(&runtime, first).unwrap().id;
    let wall = GameCommand::BuildWall {
        builders: vec![builder],
        from,
        to,
    };
    let back = go(&[builder], layout.start);
    queue(&mut runtime, ME, vec![wall, back]);
    let pieces = |runtime: &SimRuntime, unfinished: bool| -> Vec<EntityId> {
        snapshot(runtime)
            .entities
            .iter()
            .filter(|e| matches!(e.entity_type, EntityType::Building(b) if b.is_wall()))
            .filter(|e| e.construction.is_some() == unfinished)
            .map(|e| e.id)
            .collect()
    };
    let laid = pieces(&runtime, true);
    assert!(laid.len() >= 4, "{}", laid.len());
    let [UnitOrder::Work(piece), UnitOrder::Move { .. }] = waiting(&runtime, builder)[..] else {
        panic!("{:?}", waiting(&runtime, builder));
    };
    // Someone knocks the piece it was to begin with down.
    let gone = runtime.sim_world_mut().get_bevy_entity(piece).unwrap();
    runtime
        .world_mut()
        .get_mut::<crate::components::Health>(gone)
        .unwrap()
        .current = 0;
    until(&mut runtime, 20 * 60, |r| {
        entity(r, field).is_some_and(|e| e.construction.is_none())
    });
    step(&mut runtime, 2);
    let (doing, site) = activity(&runtime, builder);
    assert_eq!(doing, CitizenActivity::ToSite);
    assert!(site.is_some_and(|site| site != piece && laid.contains(&site)));
    // Every other piece, and only then home.
    until(&mut runtime, 20 * 60 * 4, |r| pieces(r, true).is_empty());
    assert_eq!(pieces(&runtime, false).len(), laid.len() - 1);
    until(&mut runtime, 20 * 60, |r| waiting(r, builder).is_empty());
}

#[test]
fn inside_a_castle_there_is_nothing_left_to_do() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, castle) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Castle);
    let far = no_mans_land(&runtime, &layout, 0.0);
    let (x, z) = at(&runtime, castle);
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, (x - 6.0, z - 6.0));
    let citizen = layout.citizens[0];
    let garrison = GameCommand::Garrison {
        entities: vec![soldier, citizen],
        building: castle,
    };
    queue(&mut runtime, ME, vec![garrison, go(&[soldier], far)]);
    // Only a soldier goes in.
    assert!(waiting(&runtime, citizen).is_empty());
    until(&mut runtime, 20 * 60, |r| {
        entity(r, soldier).is_some_and(|e| e.inside == Some(castle))
    });
    step(&mut runtime, 1);
    assert!(snapshot(&runtime).waiting.is_empty());
    order(
        &mut runtime,
        ME,
        GameCommand::Ungarrison { building: castle },
    );
    step(&mut runtime, 60);
    assert!(!near(&runtime, soldier, far, 8.0));
}

#[test]
fn a_target_that_makes_no_sense_is_refused_as_it_is_given() {
    let (mut runtime, layout) = rich_runtime(12345);
    let citizen = layout.citizens[0];
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, layout.start);
    let everyone = vec![citizen, soldier];
    let work = |building| GameCommand::Work {
        entities: everyone.clone(),
        building,
    };
    let far = no_mans_land(&runtime, &layout, 0.0);
    order(&mut runtime, ME, go(&everyone, far));
    queue(
        &mut runtime,
        ME,
        vec![
            strike(&everyone, layout.town_center),
            strike(&everyone, EntityId::new(999_999)),
            work(EntityId::new(999_999)),
            work(soldier),
        ],
    );
    assert!(snapshot(&runtime).waiting.is_empty());
    // Work is for the citizens among them.
    queue(&mut runtime, ME, vec![work(layout.town_center)]);
    assert_eq!(waiting(&runtime, citizen).len(), 1);
    assert!(waiting(&runtime, soldier).is_empty());
    assert_eq!(me(&runtime).status, PlayerStatus::Playing);
}

#[test]
fn buildings_queued_in_one_tick_do_not_overlap() {
    let (mut runtime, layout) = rich_runtime(12345);
    set_stock(&mut runtime, ResourceType::Wood, 100);
    let place = find_site(&runtime, &layout, BuildingType::Farm, |_, _| true);
    let builder = &layout.citizens[..1];
    let farm = build(builder, BuildingType::Farm, place);
    // The second lies over the first, and a third can't be paid for.
    queue(&mut runtime, ME, vec![farm.clone(), farm]);
    let next = find_site(&runtime, &layout, BuildingType::Farm, |_, _| true);
    queue(
        &mut runtime,
        ME,
        vec![build(builder, BuildingType::Farm, next)],
    );
    let farms = snapshot(&runtime)
        .entities
        .iter()
        .filter(|e| e.entity_type == EntityType::Building(BuildingType::Farm))
        .count();
    assert_eq!(farms, 1);
    assert_eq!(resources(&runtime).wood, 40);
    assert!(waiting(&runtime, builder[0]).is_empty());
}

#[test]
fn a_new_order_in_the_same_tick_has_the_last_word() {
    let (mut runtime, layout) = rich_runtime(12345);
    let spot = |along| no_mans_land(&runtime, &layout, along);
    let (post, a, b) = (spot(0.0), spot(8.0), spot(16.0));
    let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, post);
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![
        command(tick, 1, go(&[soldier], b).queued()),
        command(tick, 2, go(&[soldier], a)),
        command(tick, 3, go(&[soldier], post).queued()),
    ]);
    step(&mut runtime, 1);
    let left = waiting(&runtime, soldier);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].place(), Some([post.0, post.1]));
    until(&mut runtime, 20 * 60, |r| near(r, soldier, a, 0.2));
    until(&mut runtime, 20 * 60, |r| near(r, soldier, post, 0.2));
}
