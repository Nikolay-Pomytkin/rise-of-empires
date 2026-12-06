//! The market exchange: resources bought and sold for gold at prices every
//! player shares.

use super::combat::{order, two_player_match, RIVAL};
use super::economy::{step, ME};
use super::{spawn_finished, spawn_site};
use crate::*;
use shared::*;

/// Set `player`'s stock of each resource.
fn stock(runtime: &mut SimRuntime, player: PlayerId, set: &[(ResourceType, u32)]) {
    let mut world = runtime.sim_world_mut();
    let state = world.get_player_mut(player).unwrap();
    for &(resource, amount) in set {
        state.resources.set(resource, amount);
    }
}

fn player(runtime: &SimRuntime, player: PlayerId) -> &PlayerSnapshot {
    let snapshot = runtime.get_snapshot().expect("a snapshot");
    snapshot.players.iter().find(|p| p.id == player).unwrap()
}

fn have(runtime: &SimRuntime, who: PlayerId) -> ResourceBundle {
    player(runtime, who).resources
}

fn price(runtime: &SimRuntime, resource: ResourceType) -> u32 {
    let snapshot = runtime.get_snapshot().expect("a snapshot");
    snapshot.market.price(resource).expect("traded")
}

fn trade(
    runtime: &mut SimRuntime,
    player: PlayerId,
    market: EntityId,
    resource: ResourceType,
    deal: Deal,
) {
    order(
        runtime,
        player,
        GameCommand::Exchange {
            market,
            resource,
            deal,
        },
    );
}

/// A two-player match, each player with a finished market near their town
/// center, and the markets' ids.
fn two_markets() -> (SimRuntime, EntityId, EntityId) {
    let (mut runtime, bases) = two_player_match(VictoryCondition::default());
    let def = runtime.building_def(BuildingType::Market).unwrap().clone();
    let near = |base: &SkirmishLayout| (base.start.0 as f32 + 6.0, base.start.1 as f32 + 6.0);
    let mine = spawn_finished(&mut runtime, &def, ME, near(&bases[0]));
    let theirs = spawn_finished(&mut runtime, &def, RIVAL, near(&bases[1]));
    // A first tick works out how much each player can store.
    step(&mut runtime, 1);
    (runtime, mine, theirs)
}

#[test]
fn buying_and_selling_moves_the_price_everyone_pays() {
    let (mut runtime, mine, theirs) = two_markets();
    let wood = ResourceType::Wood;
    for player in [ME, RIVAL] {
        stock(
            &mut runtime,
            player,
            &[(ResourceType::Gold, 400), (wood, 0)],
        );
    }
    let start = price(&runtime, wood);
    assert_eq!(start, base_price(wood));

    // I buy wood: I pay the price and the market's cut, and wood is dearer.
    let cost = runtime
        .get_snapshot()
        .unwrap()
        .market
        .gold_for(wood, Deal::Buy)
        .unwrap();
    trade(&mut runtime, ME, mine, wood, Deal::Buy);
    assert_eq!(have(&runtime, ME).wood, LOT);
    assert_eq!(have(&runtime, ME).gold, 400 - cost);
    let after_one = price(&runtime, wood);
    assert!(after_one > start);

    // So my rival, buying next, pays more than I did.
    let their_cost = runtime
        .get_snapshot()
        .unwrap()
        .market
        .gold_for(wood, Deal::Buy)
        .unwrap();
    assert!(their_cost > cost);
    trade(&mut runtime, RIVAL, theirs, wood, Deal::Buy);
    assert_eq!(have(&runtime, RIVAL).gold, 400 - their_cost);
    assert!(price(&runtime, wood) > after_one);

    // Selling it back pays less than either paid, and the price falls.
    let before = price(&runtime, wood);
    let paid = runtime
        .get_snapshot()
        .unwrap()
        .market
        .gold_for(wood, Deal::Sell)
        .unwrap();
    assert!(paid < cost);
    trade(&mut runtime, ME, mine, wood, Deal::Sell);
    assert_eq!(have(&runtime, ME).wood, 0);
    assert_eq!(have(&runtime, ME).gold, 400 - cost + paid);
    assert!(price(&runtime, wood) < before);
    // Food was never traded: its price hasn't moved.
    assert_eq!(
        price(&runtime, ResourceType::Food),
        base_price(ResourceType::Food)
    );
}

#[test]
fn prices_settle_back_once_trading_stops() {
    let (mut runtime, mine, _) = two_markets();
    let stone = ResourceType::Stone;
    stock(&mut runtime, ME, &[(stone, 500), (ResourceType::Gold, 0)]);
    for _ in 0..5 {
        trade(&mut runtime, ME, mine, stone, Deal::Sell);
    }
    let low = price(&runtime, stone);
    assert!(low < base_price(stone));
    let gap = base_price(stone) - low;
    // A gold back every few seconds: all the way after enough of them.
    let ticks = (gap + 1) * SETTLE_SECONDS * runtime.tick_rate();
    step(&mut runtime, ticks);
    assert_eq!(price(&runtime, stone), base_price(stone));
}

#[test]
fn a_trade_is_refused_without_the_means_the_room_or_a_market() {
    let (mut runtime, mine, theirs) = two_markets();
    let food = ResourceType::Food;
    let storage = player(&runtime, ME).storage;
    let untouched = |runtime: &SimRuntime| price(runtime, food) == base_price(food);

    // Too little gold to buy, too little food to sell.
    stock(&mut runtime, ME, &[(ResourceType::Gold, 50), (food, 50)]);
    trade(&mut runtime, ME, mine, food, Deal::Buy);
    trade(&mut runtime, ME, mine, food, Deal::Sell);
    assert_eq!((have(&runtime, ME).gold, have(&runtime, ME).food), (50, 50));
    assert!(untouched(&runtime));

    // No room for the lot bought.
    let full = storage.food - LOT / 2;
    stock(&mut runtime, ME, &[(ResourceType::Gold, 400), (food, full)]);
    trade(&mut runtime, ME, mine, food, Deal::Buy);
    assert_eq!(have(&runtime, ME).food, full);
    assert!(untouched(&runtime));

    // Not at a rival's market, nor one still being built.
    stock(&mut runtime, ME, &[(food, 0)]);
    trade(&mut runtime, ME, theirs, food, Deal::Buy);
    let def = runtime.building_def(BuildingType::Market).unwrap().clone();
    let site = runtime
        .get_snapshot()
        .unwrap()
        .entities
        .iter()
        .find(|e| e.id == mine)
        .unwrap()
        .position;
    let unfinished = spawn_site(&mut runtime, &def, ME, (site[0] + 8.0, site[2]));
    trade(&mut runtime, ME, unfinished, food, Deal::Buy);
    // Nor gold or knowledge, which aren't traded.
    trade(&mut runtime, ME, mine, ResourceType::Gold, Deal::Buy);
    trade(&mut runtime, ME, mine, ResourceType::Knowledge, Deal::Sell);
    assert_eq!(have(&runtime, ME).food, 0);
    assert_eq!(have(&runtime, ME).gold, 400);
    assert!(untouched(&runtime));
}

#[test]
fn oil_is_traded_from_the_age_of_oil_wells() {
    let (mut runtime, mine, _) = two_markets();
    let oil = ResourceType::Oil;
    stock(&mut runtime, ME, &[(ResourceType::Gold, 400)]);
    trade(&mut runtime, ME, mine, oil, Deal::Buy);
    assert_eq!(have(&runtime, ME).oil, 0);

    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .current_age = AgeId::new("industrial_age");
    // Storage for oil comes with the age.
    step(&mut runtime, 1);
    trade(&mut runtime, ME, mine, oil, Deal::Buy);
    assert_eq!(have(&runtime, ME).oil, LOT);
    assert!(price(&runtime, oil) > base_price(oil));
}
