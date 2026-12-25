//! The temple: the town center it arms, and its religion and taxation.

use super::combat::{entity, until, RIVAL};
use super::economy::{
    finish_at_nearest_site, rich_runtime, set_stock, snapshot, spawn_citizen, step, ME,
};
use crate::*;
use shared::*;

/// Player 1's capital: its town center's id and centre.
fn capital(runtime: &SimRuntime) -> (EntityId, (f32, f32)) {
    let claim = runtime.territory().claims()[0];
    assert_eq!(claim.owner, ME);
    (EntityId(claim.id), (claim.x, claim.z))
}

fn temple_def(runtime: &SimRuntime) -> BuildingDef {
    runtime.building_def(BuildingType::Temple).unwrap().clone()
}

/// A spot `gap` tiles out from the town center's west wall, on land.
fn off_the_wall(runtime: &SimRuntime, gap: f32) -> (f32, f32) {
    let (_, at) = capital(runtime);
    let half = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .footprint as f32
        / 2.0;
    let (x, z) = (at.0 - half - gap, at.1);
    assert!(runtime.map().is_land(x, z), "water at ({x}, {z})");
    (x, z)
}

fn strikes(runtime: &SimRuntime, id: EntityId) -> u32 {
    entity(runtime, id)
        .and_then(|e| e.combat)
        .map_or(0, |c| c.strikes)
}

/// Research `techs` for player 1 at once (the modifiers follow next tick).
fn researched(runtime: &mut SimRuntime, techs: &[&str]) {
    let mut world = runtime.sim_world_mut();
    let state = world.get_player_mut(ME).unwrap();
    state
        .researched_techs
        .extend(techs.iter().map(|id| id.to_string()));
}

#[test]
fn a_town_center_shoots_only_while_a_temple_stands_in_its_city() {
    let (mut runtime, layout) = rich_runtime(31);
    let (town, _) = capital(&runtime);
    let reach = temple_def(&runtime).arms_city.unwrap().range;
    // Citizens strike back but never seek a fight, so this one stays put.
    let spot = off_the_wall(&runtime, reach - 2.0);
    let near = spawn_citizen(&mut runtime, RIVAL, spot);
    step(&mut runtime, 60);
    assert_eq!(strikes(&runtime, town), 0);

    finish_at_nearest_site(&mut runtime, &layout, BuildingType::Temple);
    until(&mut runtime, 20 * 5, |r| strikes(r, town) > 0);
    let combat = entity(&runtime, town).unwrap().combat.unwrap();
    assert_eq!(combat.target, near);
    until(&mut runtime, 20 * 20, |r| entity(r, near).is_none());
}

#[test]
fn religion_reaches_further_and_toughens_town_centers() {
    let (mut runtime, layout) = rich_runtime(31);
    let (town, _) = capital(&runtime);
    let before = runtime.territory().claims()[0].radius;
    finish_at_nearest_site(&mut runtime, &layout, BuildingType::Temple);
    step(&mut runtime, 2);
    let push = temple_def(&runtime).border_push as f32;
    assert_eq!(runtime.territory().claims()[0].radius, before + push);
    let hp = runtime.building_def(BuildingType::TownCenter).unwrap().hp;
    assert_eq!(entity(&runtime, town).unwrap().health, Some((hp, hp)));

    researched(&mut runtime, &["religion_1"]);
    step(&mut runtime, 2);
    // Priesthood: a tile more of border, and a quarter more hit points,
    // at full health still.
    assert_eq!(runtime.territory().claims()[0].radius, before + push + 1.0);
    let more = hp * 5 / 4;
    assert_eq!(entity(&runtime, town).unwrap().health, Some((more, more)));

    // Its arrows reach a tile further: a citizen just past the old reach is
    // shot.
    let reach = temple_def(&runtime).arms_city.unwrap().range;
    let spot = off_the_wall(&runtime, reach + 0.5);
    let past = spawn_citizen(&mut runtime, RIVAL, spot);
    until(&mut runtime, 20 * 5, |r| {
        entity(r, town).and_then(|e| e.combat).map(|c| c.target) == Some(past)
    });
}

#[test]
fn taxes_pay_gold_for_the_land_held() {
    let (mut runtime, _) = rich_runtime(31);
    set_stock(&mut runtime, ResourceType::Gold, 0);
    researched(&mut runtime, &["taxation_1", "taxation_2"]);
    step(&mut runtime, 2);
    let land = runtime
        .territory()
        .tiles_held(|x, z| runtime.map().is_land(x as f32, z as f32))[&ME];
    let rate = tax_per_minute(land, 100);
    assert!(rate > 10, "{rate} gold a minute from {land} tiles");
    let player = |r: &SimRuntime| {
        snapshot(r)
            .players
            .iter()
            .find(|p| p.id == ME)
            .unwrap()
            .clone()
    };
    assert_eq!(player(&runtime).income.gold, rate);
    let gold = player(&runtime).resources.gold;
    step(&mut runtime, 20 * 60);
    assert_eq!(player(&runtime).resources.gold - gold, rate);
}

#[test]
fn commerce_raises_taxes_without_a_temple_from_its_second_level_on() {
    let (mut runtime, _) = rich_runtime(31);
    let income = |r: &SimRuntime| {
        let players = &snapshot(r).players;
        players.iter().find(|p| p.id == ME).unwrap().income.gold
    };
    researched(&mut runtime, &["commerce_1"]);
    step(&mut runtime, 2);
    assert_eq!(income(&runtime), 0);
    researched(&mut runtime, &["commerce_2", "commerce_3"]);
    step(&mut runtime, 2);
    let land = runtime
        .territory()
        .tiles_held(|x, z| runtime.map().is_land(x as f32, z as f32))[&ME];
    assert_eq!(income(&runtime), tax_per_minute(land, 30));
    assert!(income(&runtime) > 5, "from {land} tiles");
}
