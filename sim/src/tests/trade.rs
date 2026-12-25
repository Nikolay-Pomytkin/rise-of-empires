//! The market and caravans: trade routes between a player's cities.

use super::combat::{entity, order, until, RIVAL};
use super::economy::{finish_at_nearest_site, me, set_stock, snapshot, step, ME};
use super::{spawn_finished, spawn_site, spawn_unit_at, with_usual_rivals};
use crate::components::{Assimilating, Owner, Trader};
use crate::*;
use shared::*;

/// An open map (all land), player 1 rich, and a finished market in the
/// capital.
fn trading_runtime() -> (SimRuntime, SkirmishLayout, EntityId) {
    let mut runtime = SimRuntime::init_with_map(20, 77, MapKind::Open);
    let layout = runtime.bootstrap_skirmish();
    super::without_goals(&mut runtime);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .expect("player 1")
        .resources = ResourceBundle::splat(5000);
    runtime.capture_snapshot();
    let (_, market) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Market);
    (runtime, layout, market)
}

/// Land near `(x, z)` with room for a building `size` tiles across and a
/// margin round it: no water, resource node or building.
fn clear_spot(runtime: &SimRuntime, (x, z): (f32, f32), size: u32) -> (f32, f32) {
    let reach = size as f32 / 2.0 + 2.0;
    let things: Vec<(f32, f32)> = super::everything(runtime)
        .iter()
        .filter(|e| !matches!(e.entity_type, EntityType::Unit(_)))
        .map(|e| (e.position[0], e.position[2]))
        .collect();
    for ring in 0i32..20 {
        for dz in -ring..=ring {
            for dx in -ring..=ring {
                if dx.abs().max(dz.abs()) != ring {
                    continue;
                }
                let (cx, cz) = ((x + dx as f32).round(), (z + dz as f32).round());
                let land = (-3..=3).all(|tz| {
                    (-3..=3).all(|tx| runtime.map().is_land(cx + tx as f32, cz + tz as f32))
                });
                let free = things.iter().all(|&(ox, oz)| {
                    (ox - cx).abs() > reach + 1.0 || (oz - cz).abs() > reach + 1.0
                });
                if land && free {
                    return (cx, cz);
                }
            }
        }
    }
    panic!("no clear land near ({x}, {z})");
}

/// A finished town center of player 1's, about `dx` tiles east of the
/// capital (west if negative): another city.
fn city(runtime: &mut SimRuntime, layout: &SkirmishLayout, dx: f32) -> EntityId {
    let town = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .clone();
    let (sx, sz) = layout.start;
    let spot = clear_spot(runtime, (sx + dx, sz), town.footprint);
    let id = spawn_finished(runtime, &town, ME, spot);
    // Its borders, before anyone trades with it.
    step(runtime, 1);
    id
}

/// A caravan of player 1's at `post`, as if it had just been trained
/// there: of its owner's trade posts, that one is the nearest.
fn caravan_by(runtime: &mut SimRuntime, post: EntityId) -> EntityId {
    let [x, _, z] = entity(runtime, post).expect("the post").position;
    let id = spawn_unit_at(runtime, UnitType::Caravan, ME, (x, z));
    runtime.capture_snapshot();
    id
}

fn trade(caravans: &[EntityId], to: EntityId) -> GameCommand {
    GameCommand::Trade {
        caravans: caravans.to_vec(),
        to,
    }
}

fn route(runtime: &SimRuntime, id: EntityId) -> Option<TradeState> {
    entity(runtime, id).and_then(|e| e.trade)
}

fn gold(runtime: &SimRuntime) -> u32 {
    me(runtime).resources.gold
}

/// How long the route between two buildings is, in tiles.
fn tiles_between(runtime: &SimRuntime, a: EntityId, b: EntityId) -> u32 {
    let at = |id| {
        let [x, _, z] = entity(runtime, id).expect("still there").position;
        (x, z)
    };
    route_tiles(at(a), at(b))
}

/// Hand a building to player 2, as a capture would.
fn give_away(runtime: &mut SimRuntime, id: EntityId) {
    let world = runtime.world_mut();
    let entity = world.resource::<SimWorld>().get_bevy_entity(id).unwrap();
    world.get_mut::<Owner>(entity).unwrap().player_id = RIVAL;
}

/// The gold a caravan sent from the market to a city `dx` tiles away is
/// paid on arriving there, and the route's length.
fn first_pay(dx: f32) -> (u32, u32) {
    let (mut runtime, layout, market) = trading_runtime();
    let far = city(&mut runtime, &layout, dx);
    let caravan = caravan_by(&mut runtime, market);
    set_stock(&mut runtime, ResourceType::Gold, 0);
    order(&mut runtime, ME, trade(&[caravan], far));
    let tiles = tiles_between(&runtime, route(&runtime, caravan).unwrap().home, far);
    until(&mut runtime, 20 * 60, |r| {
        route(r, caravan).is_some_and(|t| !t.heading_away)
    });
    (gold(&runtime), tiles)
}

#[test]
fn a_caravan_is_paid_at_each_end_of_its_route_and_counted_in_income() {
    let (mut runtime, layout, market) = trading_runtime();
    let far = city(&mut runtime, &layout, 40.0);
    let caravan = caravan_by(&mut runtime, market);
    set_stock(&mut runtime, ResourceType::Gold, 0);
    order(&mut runtime, ME, trade(&[caravan], far));
    let state = route(&runtime, caravan).expect("trading");
    // Off to the city it was sent to, from the post nearest it at home.
    assert_eq!(state.away, far);
    assert!(state.heading_away);
    assert_eq!(state.home, market);
    let tiles = tiles_between(&runtime, market, far);
    let pay = gold_per_trip(tiles);
    assert!(pay > 0, "{tiles} tiles pay nothing");
    // The resource bar counts it.
    let speed = runtime.unit_def(UnitType::Caravan).unwrap().speed;
    assert_eq!(
        me(&runtime).income.gold,
        gold_per_minute(tiles, (speed * 100.0).round() as u32, 0)
    );
    assert!(me(&runtime).income.gold > 0);

    // Paid there…
    until(&mut runtime, 20 * 60, |r| {
        route(r, caravan).is_some_and(|t| !t.heading_away)
    });
    assert_eq!(gold(&runtime), pay);
    // …and paid again back home.
    until(&mut runtime, 20 * 60, |r| {
        route(r, caravan).is_some_and(|t| t.heading_away)
    });
    assert_eq!(gold(&runtime), 2 * pay);
    assert_eq!(route(&runtime, caravan).unwrap().away, far);
}

#[test]
fn the_first_trip_between_two_cities_opens_a_road_the_caravans_then_walk() {
    let (mut runtime, layout, market) = trading_runtime();
    let far = city(&mut runtime, &layout, 40.0);
    let caravan = caravan_by(&mut runtime, market);
    order(&mut runtime, ME, trade(&[caravan], far));
    let road_tiles = |r: &SimRuntime| r.roads().len();
    let before = road_tiles(&runtime);
    assert!(me(&runtime).trade_roads.is_empty());

    // The first trip: no road yet, until it arrives.
    until(&mut runtime, 20 * 60, |r| {
        route(r, caravan).is_some_and(|t| !t.heading_away)
    });
    let opened = (market.min(far), market.max(far));
    assert_eq!(me(&runtime).trade_roads, vec![opened]);
    step(&mut runtime, 2);
    let after = road_tiles(&runtime);
    assert!(after > before + 20, "{before} road tiles, then {after}");

    // On the way back it keeps to the road.
    let (mut on_road, mut steps) = (0, 0);
    let mut last = entity(&runtime, caravan).unwrap().position;
    for _ in 0..20 * 60 {
        step(&mut runtime, 1);
        let at = entity(&runtime, caravan).unwrap().position;
        if at != last {
            steps += 1;
            if runtime.roads().road_at(at[0], at[2]) {
                on_road += 1;
            }
        }
        last = at;
        if route(&runtime, caravan).is_some_and(|t| t.heading_away) {
            break;
        }
    }
    assert!(
        route(&runtime, caravan).is_some_and(|t| t.heading_away),
        "not home"
    );
    let share = on_road * 100 / steps.max(1);
    assert!(share >= 95, "{share}% of {steps} steps on the road");

    // The road goes when an end does.
    let world = runtime.world_mut();
    let gone = world.resource::<SimWorld>().get_bevy_entity(far).unwrap();
    world.resource_mut::<SimWorld>().unregister_entity(far);
    world.despawn(gone);
    step(&mut runtime, 3);
    assert!(me(&runtime).trade_roads.is_empty());
    assert!(road_tiles(&runtime) < after);
}

#[test]
fn sending_a_caravan_to_the_post_it_stands_at_pays_nothing() {
    let (mut runtime, layout, market) = trading_runtime();
    let far = city(&mut runtime, &layout, 40.0);
    let caravan = caravan_by(&mut runtime, market);
    order(&mut runtime, ME, trade(&[caravan], far));
    // Paid on arriving there…
    until(&mut runtime, 20 * 60, |r| {
        route(r, caravan).is_some_and(|t| !t.heading_away)
    });
    set_stock(&mut runtime, ResourceType::Gold, 0);
    // …and sent to it again and again while it stands there: nothing.
    for _ in 0..20 {
        order(&mut runtime, ME, trade(&[caravan], far));
    }
    assert_eq!(gold(&runtime), 0);
    // Nor does a step aside (which ends its trading) and sending it again.
    let [x, _, z] = entity(&runtime, caravan).unwrap().position;
    order(
        &mut runtime,
        ME,
        GameCommand::Move {
            entities: vec![caravan],
            target_x: x + 1.0,
            target_z: z,
            facing: None,
        },
    );
    step(&mut runtime, 10);
    order(&mut runtime, ME, trade(&[caravan], far));
    step(&mut runtime, 20);
    assert_eq!(gold(&runtime), 0);
    // It sets out for the other end instead (a post in the capital), and is
    // paid there.
    let state = route(&runtime, caravan).expect("trading");
    assert_eq!(state.away, far);
    assert!(!state.heading_away);
    let home = state.home;
    until(&mut runtime, 20 * 60, |r| gold(r) > 0);
    assert_eq!(
        gold(&runtime),
        gold_per_trip(tiles_between(&runtime, home, far))
    );
    assert!(route(&runtime, caravan).unwrap().heading_away);
}

#[test]
fn a_new_caravan_sent_to_its_own_market_is_not_paid_there() {
    let (mut runtime, layout, market) = trading_runtime();
    let far = city(&mut runtime, &layout, 40.0);
    let caravan = train_caravan(&mut runtime, market);
    set_stock(&mut runtime, ResourceType::Gold, 0);
    // Turned straight back to the market it was trained at: no trip yet,
    // so no pay and no road.
    for _ in 0..5 {
        order(&mut runtime, ME, trade(&[caravan], market));
    }
    step(&mut runtime, 20);
    assert_eq!(gold(&runtime), 0);
    assert!(me(&runtime).trade_roads.is_empty());
    // It goes to the other city, and is paid there.
    let state = route(&runtime, caravan).expect("trading");
    assert_eq!(state.home, far);
    until(&mut runtime, 20 * 60, |r| gold(r) > 0);
    assert_eq!(me(&runtime).trade_roads.len(), 1);
}

#[test]
fn the_market_and_town_center_of_one_city_are_not_a_trip() {
    let (mut runtime, layout, market) = trading_runtime();
    let capital = me(&runtime).capital.expect("a capital");
    let far = city(&mut runtime, &layout, 40.0);
    let caravan = caravan_by(&mut runtime, market);
    order(&mut runtime, ME, trade(&[caravan], far));
    // There and back: paid at a post in the capital.
    until(&mut runtime, 20 * 120, |r| {
        route(r, caravan).is_some_and(|t| !t.heading_away)
    });
    until(&mut runtime, 20 * 120, |r| {
        route(r, caravan).is_some_and(|t| t.heading_away)
    });
    let home = route(&runtime, caravan).unwrap().home;
    let other = if home == market { capital } else { market };
    set_stock(&mut runtime, ResourceType::Gold, 0);
    // Back and forth between the capital's two trade posts: nothing.
    for to in [other, home, other, home] {
        order(&mut runtime, ME, trade(&[caravan], to));
        step(&mut runtime, 20 * 4);
    }
    assert_eq!(gold(&runtime), 0);
}

#[test]
fn a_longer_route_pays_more_a_trip() {
    let (near_pay, near_tiles) = first_pay(26.0);
    let (far_pay, far_tiles) = first_pay(55.0);
    assert_eq!(near_pay, gold_per_trip(near_tiles));
    assert_eq!(far_pay, gold_per_trip(far_tiles));
    assert!(
        far_pay > near_pay,
        "{far_pay} for {far_tiles}, {near_pay} for {near_tiles}"
    );
}

#[test]
fn storage_caps_what_trade_brings_in() {
    let (mut runtime, layout, market) = trading_runtime();
    let far = city(&mut runtime, &layout, 45.0);
    let caravan = caravan_by(&mut runtime, market);
    let limit = me(&runtime).storage.gold;
    assert!(limit > 0);
    set_stock(&mut runtime, ResourceType::Gold, limit - 1);
    order(&mut runtime, ME, trade(&[caravan], far));
    until(&mut runtime, 20 * 60, |r| {
        route(r, caravan).is_some_and(|t| !t.heading_away)
    });
    assert_eq!(gold(&runtime), limit);
}

/// Queue a caravan at `market` and wait until it steps out.
fn train_caravan(runtime: &mut SimRuntime, market: EntityId) -> EntityId {
    let before: Vec<EntityId> = caravans(runtime);
    order(
        runtime,
        ME,
        GameCommand::QueueUnit {
            building: market,
            unit_type: UnitType::Caravan,
        },
    );
    until(runtime, 20 * 30, |r| caravans(r).len() > before.len());
    caravans(runtime)
        .into_iter()
        .find(|id| !before.contains(id))
        .unwrap()
}

fn caravans(runtime: &SimRuntime) -> Vec<EntityId> {
    snapshot(runtime)
        .entities
        .iter()
        .filter(|e| e.entity_type == EntityType::Unit(UnitType::Caravan) && e.owner == Some(ME))
        .map(|e| e.id)
        .collect()
}

fn queue_caravan(building: EntityId) -> GameCommand {
    GameCommand::QueueUnit {
        building,
        unit_type: UnitType::Caravan,
    }
}

fn orders_at(runtime: &SimRuntime, market: EntityId) -> &[QueueItem] {
    &entity(runtime, market)
        .unwrap()
        .production_queue
        .as_ref()
        .unwrap()
        .items
}

fn second_market(runtime: &mut SimRuntime, near: EntityId) -> EntityId {
    let def = runtime.building_def(BuildingType::Market).unwrap().clone();
    let [x, _, z] = entity(runtime, near).unwrap().position;
    let spot = clear_spot(runtime, (x, z + 6.0), def.footprint);
    spawn_finished(runtime, &def, ME, spot)
}

#[test]
fn markets_share_the_last_place_even_in_one_tick_and_cancelling_returns_it() {
    use super::economy::command;
    let (mut runtime, layout, market) = trading_runtime();
    let town = city(&mut runtime, &layout, 35.0);
    let other = second_market(&mut runtime, town);
    caravan_by(&mut runtime, market);
    let before = me(&runtime).resources;
    let cost = runtime.unit_def(UnitType::Caravan).unwrap().cost;
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![
        command(tick, 0, queue_caravan(other)),
        command(tick, 1, queue_caravan(market)),
        command(tick, 2, queue_caravan(other)),
    ]);
    step(&mut runtime, 1);
    assert_eq!(orders_at(&runtime, other).len(), 1);
    assert!(orders_at(&runtime, market).is_empty());
    assert_eq!(me(&runtime).resources.food, before.food - cost.food);
    assert_eq!(me(&runtime).resources.wood, before.wood - cost.wood);
    assert_eq!(me(&runtime).ordered(UnitType::Caravan), 1);
    runtime.enqueue_commands(vec![
        command(
            tick + 1,
            3,
            GameCommand::CancelProduction {
                building: other,
                queue_index: 0,
            },
        ),
        command(tick + 1, 4, queue_caravan(market)),
        command(
            tick + 1,
            5,
            GameCommand::QueueUnit {
                building: other,
                unit_type: UnitType::Merchant,
            },
        ),
    ]);
    step(&mut runtime, 1);
    assert_eq!(
        orders_at(&runtime, market)[0].kind,
        QueueKind::Unit(UnitType::Caravan)
    );
    assert_eq!(
        orders_at(&runtime, other)[0].kind,
        QueueKind::Unit(UnitType::Merchant)
    );
}

#[test]
fn city_loss_leaves_one_of_two_simultaneous_completions_waiting_until_expansion() {
    use super::economy::command;
    let (mut runtime, layout, market) = trading_runtime();
    let town = city(&mut runtime, &layout, 35.0);
    let other = second_market(&mut runtime, town);
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![
        command(tick, 0, queue_caravan(other)),
        command(tick, 1, queue_caravan(market)),
    ]);
    step(&mut runtime, 1);
    assert_eq!(orders_at(&runtime, market).len(), 1);
    assert_eq!(orders_at(&runtime, other).len(), 1);
    give_away(&mut runtime, town);
    step(&mut runtime, 20 * 10);
    assert_eq!(caravans(&runtime).len(), 1);
    assert!(orders_at(&runtime, market).is_empty());
    assert_eq!(orders_at(&runtime, other)[0].ticks_remaining, 0);
    city(&mut runtime, &layout, -35.0);
    step(&mut runtime, 2);
    assert_eq!(caravans(&runtime).len(), 2);
    assert!(orders_at(&runtime, other).is_empty());
}

#[test]
fn a_foundation_adds_no_room_and_only_a_live_caravan_holds_its_place() {
    let (mut runtime, layout, market) = trading_runtime();
    let def = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .clone();
    let spot = clear_spot(
        &runtime,
        (layout.start.0 + 35.0, layout.start.1),
        def.footprint,
    );
    spawn_site(&mut runtime, &def, ME, spot);
    let idle = caravan_by(&mut runtime, market);
    order(&mut runtime, ME, queue_caravan(market));
    assert!(orders_at(&runtime, market).is_empty());
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![
        super::economy::command(
            tick,
            0,
            GameCommand::Delete {
                entities: vec![idle],
            },
        ),
        super::economy::command(tick, 1, queue_caravan(market)),
    ]);
    step(&mut runtime, 1);
    assert!(caravans(&runtime).is_empty());
    assert_eq!(orders_at(&runtime, market).len(), 1);
}

#[test]
fn a_new_caravan_sets_out_for_the_farthest_city() {
    let (mut runtime, layout, market) = trading_runtime();
    let near = city(&mut runtime, &layout, 28.0);
    let far = city(&mut runtime, &layout, -50.0);
    assert!(tiles_between(&runtime, market, far) > tiles_between(&runtime, market, near));
    let caravan = train_caravan(&mut runtime, market);
    until(&mut runtime, 5, |r| route(r, caravan).is_some());
    let state = route(&runtime, caravan).unwrap();
    assert_eq!((state.home, state.away), (market, far));
    assert!(state.heading_away);
}

#[test]
fn with_one_city_a_new_caravan_waits_at_its_market_until_there_is_another() {
    let (mut runtime, layout, market) = trading_runtime();
    let caravan = train_caravan(&mut runtime, market);
    let start = entity(&runtime, caravan).unwrap().position;
    step(&mut runtime, 40);
    assert_eq!(route(&runtime, caravan), None);
    assert_eq!(entity(&runtime, caravan).unwrap().position, start);
    // A second city: it sets out for it.
    let other = city(&mut runtime, &layout, 35.0);
    until(&mut runtime, 5, |r| route(r, caravan).is_some());
    assert_eq!(route(&runtime, caravan).unwrap().away, other);
}

#[test]
fn a_captured_city_trades_once_it_has_assimilated() {
    let (mut runtime, layout, market) = trading_runtime();
    let taken = city(&mut runtime, &layout, 40.0);
    // Just captured: settling in.
    let world = runtime.world_mut();
    let entity = world.resource::<SimWorld>().get_bevy_entity(taken).unwrap();
    world.entity_mut(entity).insert(Assimilating {
        ticks_left: 10_000,
        from: RIVAL,
    });
    let caravan = train_caravan(&mut runtime, market);
    step(&mut runtime, 20);
    assert_eq!(route(&runtime, caravan), None, "no route to it yet");
    order(&mut runtime, ME, queue_caravan(market));
    assert!(orders_at(&runtime, market).is_empty());
    order(&mut runtime, ME, trade(&[caravan], taken));
    assert_eq!(route(&runtime, caravan), None, "nor sent there");
    // Settled: the waiting caravan sets out for it.
    let world = runtime.world_mut();
    world.entity_mut(entity).remove::<Assimilating>();
    until(&mut runtime, 5, |r| route(r, caravan).is_some());
    assert_eq!(route(&runtime, caravan).unwrap().away, taken);
    order(&mut runtime, ME, queue_caravan(market));
    assert_eq!(orders_at(&runtime, market).len(), 1);
}

#[test]
fn trade_needs_an_own_finished_trade_post_in_another_city() {
    let (mut runtime, layout, market) = trading_runtime();
    let caravan = caravan_by(&mut runtime, market);
    // One city: nothing to trade with.
    order(&mut runtime, ME, trade(&[caravan], layout.town_center));
    assert_eq!(route(&runtime, caravan), None);
    let far = city(&mut runtime, &layout, 40.0);
    // Not a trade post.
    let (_, library) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Library);
    order(&mut runtime, ME, trade(&[caravan], library));
    assert_eq!(route(&runtime, caravan), None);
    // A market still going up, in the far city.
    let def = runtime.building_def(BuildingType::Market).unwrap().clone();
    let [fx, _, fz] = entity(&runtime, far).unwrap().position;
    let spot = clear_spot(&runtime, (fx, fz + 6.0), def.footprint);
    let site = spawn_site(&mut runtime, &def, ME, spot);
    order(&mut runtime, ME, trade(&[caravan], site));
    assert_eq!(route(&runtime, caravan), None);
    // A rival's town center.
    let town = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .clone();
    let (sx, sz) = layout.start;
    let spot = clear_spot(&runtime, (sx - 60.0, sz), town.footprint);
    let theirs = spawn_finished(&mut runtime, &town, RIVAL, spot);
    step(&mut runtime, 1);
    order(&mut runtime, ME, trade(&[caravan], theirs));
    assert_eq!(route(&runtime, caravan), None);
    // Another unit than a caravan ignores it.
    let citizen = layout.citizens[0];
    order(&mut runtime, ME, trade(&[citizen], far));
    assert_eq!(route(&runtime, citizen), None);
    // Its own finished town center in another city: off it goes.
    order(&mut runtime, ME, trade(&[caravan], far));
    assert_eq!(route(&runtime, caravan).map(|t| t.away), Some(far));
}

#[test]
fn any_other_order_ends_trading() {
    let (mut runtime, layout, market) = trading_runtime();
    let far = city(&mut runtime, &layout, 40.0);
    let caravan = caravan_by(&mut runtime, market);
    let [x, _, z] = entity(&runtime, caravan).unwrap().position;
    let orders = [
        GameCommand::Move {
            entities: vec![caravan],
            target_x: x + 2.0,
            target_z: z,
            facing: None,
        },
        GameCommand::Stop {
            entities: vec![caravan],
        },
        GameCommand::AttackMove {
            entities: vec![caravan],
            target_x: x,
            target_z: z + 2.0,
        },
        GameCommand::Explore {
            scouts: vec![caravan],
        },
        GameCommand::Work {
            entities: vec![caravan],
            building: market,
        },
    ];
    for other in orders {
        order(&mut runtime, ME, trade(&[caravan], far));
        assert!(route(&runtime, caravan).is_some());
        order(&mut runtime, ME, other.clone());
        assert_eq!(route(&runtime, caravan), None, "{other:?}");
        // And it doesn't set out again by itself.
        step(&mut runtime, 5);
        assert_eq!(route(&runtime, caravan), None, "{other:?}");
    }
}

#[test]
fn a_lost_end_is_replaced_by_the_nearest_city_or_the_caravan_stops() {
    let (mut runtime, layout, market) = trading_runtime();
    let east = city(&mut runtime, &layout, 35.0);
    let west = city(&mut runtime, &layout, -45.0);
    let caravan = caravan_by(&mut runtime, market);
    order(&mut runtime, ME, trade(&[caravan], east));
    assert_eq!(route(&runtime, caravan).unwrap().home, market);

    // The market is taken: the post nearest the east city in another city,
    // the capital's town center, takes its place.
    give_away(&mut runtime, market);
    step(&mut runtime, 1);
    let state = route(&runtime, caravan).unwrap();
    assert_eq!((state.home, state.away), (layout.town_center, east));
    // Then the capital: the west city.
    give_away(&mut runtime, layout.town_center);
    step(&mut runtime, 1);
    let state = route(&runtime, caravan).unwrap();
    assert_eq!((state.home, state.away), (west, east));
    let tiles = tiles_between(&runtime, west, east);
    let world = runtime.world_mut();
    let mut traders = world.query::<&Trader>();
    let route_tiles = traders
        .iter(world)
        .find(|t| t.home == Some(west))
        .map(|t| t.route_tiles);
    assert_eq!(route_tiles, Some(tiles));
    // And the west city: nowhere left to trade with.
    give_away(&mut runtime, west);
    step(&mut runtime, 1);
    assert_eq!(route(&runtime, caravan), None);
    // For good: it doesn't set out again by itself.
    step(&mut runtime, 10);
    assert_eq!(route(&runtime, caravan), None);
}

#[test]
fn caravans_row_to_a_city_across_the_water_once_there_is_a_dockyard() {
    // An islands map, player 1 rich with a market in the capital, and a
    // town center of player 1's at the next start, on another island: a
    // city across the water.
    let mut runtime = SimRuntime::init_with_map(20, 12345, MapKind::Islands);
    let layout = runtime.bootstrap_skirmish();
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .expect("player 1")
        .resources = ResourceBundle::splat(5000);
    runtime.capture_snapshot();
    let (_, market) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Market);
    let town = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .clone();
    let start = runtime.map().starts()[1];
    let across = spawn_finished(&mut runtime, &town, ME, start);
    step(&mut runtime, 1);
    let at = |runtime: &SimRuntime, id: EntityId| {
        let [x, _, z] = entity(runtime, id).expect("still there").position;
        (x, z)
    };
    let regions = runtime.map().land_regions();
    let ((mx, mz), (ax, az)) = (at(&runtime, market), at(&runtime, across));
    assert_ne!(regions.at(mx, mz), regions.at(ax, az), "on another island");

    // No dockyard: a new caravan waits at its market, and isn't sent there.
    let caravan = train_caravan(&mut runtime, market);
    step(&mut runtime, 40);
    assert_eq!(route(&runtime, caravan), None);
    order(&mut runtime, ME, trade(&[caravan], across));
    step(&mut runtime, 5);
    assert_eq!(route(&runtime, caravan), None);

    // With one, it sets out by itself, rows across and is paid there.
    finish_at_nearest_site(&mut runtime, &layout, BuildingType::Dockyard);
    until(&mut runtime, 5, |r| route(r, caravan).is_some());
    let state = route(&runtime, caravan).expect("trading");
    assert_eq!((state.home, state.away), (market, across));
    set_stock(&mut runtime, ResourceType::Gold, 0);
    let mut rowed = false;
    for _ in 0..20 * 300 {
        step(&mut runtime, 1);
        let (x, z) = at(&runtime, caravan);
        rowed |= !runtime.map().is_land(x, z);
        if route(&runtime, caravan).is_some_and(|t| !t.heading_away) {
            break;
        }
    }
    assert!(rowed, "it crossed the water");
    assert!(
        route(&runtime, caravan).is_some_and(|t| !t.heading_away),
        "it arrived"
    );
    assert_eq!(
        gold(&runtime),
        gold_per_trip(tiles_between(&runtime, market, across))
    );
    // A road is laid only over land, so none is opened across the sea
    // (nor searched for again whenever the roads are laid).
    assert!(me(&runtime).trade_roads.is_empty());
}

#[test]
fn a_medium_opponent_with_no_sea_trades_for_gold() {
    // Open land: no fish, so caravans are its only gold. Against a player
    // who does nothing, within forty minutes it has a second city (its own,
    // or one it took), a market and caravans on the road.
    let setup = SkirmishSetup {
        map: MapKind::Open,
        ..SkirmishSetup::against_ai(1, AiDifficulty::Medium)
    };
    let mut runtime = SimRuntime::start_skirmish(20, 12345, &with_usual_rivals(setup)).0;
    let ai = PlayerId(2);
    for _ in 0..40 {
        step(&mut runtime, 1200);
        let snapshot = snapshot(&runtime);
        let trading = snapshot
            .entities
            .iter()
            .any(|e| e.owner == Some(ai) && e.trade.is_some());
        let income = snapshot
            .players
            .iter()
            .find(|p| p.id == ai)
            .unwrap()
            .income
            .gold;
        if trading && income > 0 {
            return;
        }
    }
    panic!("no trade in forty minutes");
}

#[test]
fn the_grand_bazaar_pays_caravans_half_as_much_again_up_to_storage() {
    let (mut runtime, layout, market) = trading_runtime();
    let far = city(&mut runtime, &layout, 40.0);
    let bazaar = runtime
        .building_def(BuildingType::GrandBazaar)
        .unwrap()
        .clone();
    let (sx, sz) = layout.start;
    let spot = clear_spot(&runtime, (sx - 14.0, sz + 6.0), bazaar.footprint);
    spawn_finished(&mut runtime, &bazaar, ME, spot);
    let caravan = caravan_by(&mut runtime, market);
    set_stock(&mut runtime, ResourceType::Gold, 0);
    order(&mut runtime, ME, trade(&[caravan], far));
    step(&mut runtime, 1);
    let tiles = tiles_between(&runtime, market, far);
    let plain = gold_per_trip(tiles);
    let pay = paid_per_trip(tiles, 50);
    assert_eq!(pay, plain * 3 / 2);
    assert!(pay > plain);
    // The resource bar counts the larger pay.
    let speed = (runtime.unit_def(UnitType::Caravan).unwrap().speed * 100.0).round() as u32;
    assert_eq!(me(&runtime).income.gold, gold_per_minute(tiles, speed, 50));
    assert!(gold_per_minute(tiles, speed, 50) > gold_per_minute(tiles, speed, 0));
    until(&mut runtime, 20 * 60, |r| {
        route(r, caravan).is_some_and(|t| !t.heading_away)
    });
    assert_eq!(gold(&runtime), pay);
    // Storage still caps it.
    let room = me(&runtime).storage.gold;
    set_stock(&mut runtime, ResourceType::Gold, room - 1);
    until(&mut runtime, 20 * 60, |r| {
        route(r, caravan).is_some_and(|t| t.heading_away)
    });
    assert_eq!(gold(&runtime), room);
}
