use super::air::{air_match, building};
use super::combat::{entity, hp, order, RIVAL};
use super::economy::{snapshot, step, ME};
use super::{spawn_site, spawn_unit_at};
use crate::{SimRuntime, SkirmishLayout};
use shared::*;

fn match_with_silo() -> (SimRuntime, SkirmishLayout, EntityId) {
    let (mut game, mut bases) = air_match("modern_age");
    let base = bases.remove(0);
    // Open land puts the first town at (0, 0). Leave it outside a
    // strike on the silo, and the silo outside a strike on the town.
    let silo = building(&mut game, BuildingType::MissileSilo, ME, (12., 0.));
    game.sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .researched_techs
        .push("military_7".into());
    game.step();
    (game, base, silo)
}

fn launch(silo: EntityId, target: (i32, i32), confirm_final: bool) -> GameCommand {
    GameCommand::LaunchMissile {
        silo,
        target,
        confirm_final,
    }
}

#[track_caller]
fn restore(game: &mut SimRuntime) -> SimRuntime {
    let text = ron::to_string(&game.save().unwrap()).unwrap();
    let copy = SimRuntime::restore(&ron::from_str(&text).unwrap()).unwrap();
    assert_eq!(
        snapshot(&copy).compute_hash(),
        snapshot(game).compute_hash()
    );
    copy
}

fn load(game: &mut SimRuntime, silo: EntityId) {
    // Tests that start at launch skip the wait.
    game.sim_world_mut().missiles.silos.push(Silo {
        id: silo,
        owner: ME,
        state: SiloState::Preparing { ready_at: 0 },
    });
}

#[test]
fn peace_allows_preparation_but_rejects_launches_through_the_last_tick() {
    let setup = SkirmishSetup {
        rules: MatchRules {
            start_age: 8,
            peace: Peace::FiveMinutes,
            ..Default::default()
        },
        map: MapKind::Open,
        extra_humans: 1,
        victory: VictoryCondition::Classic,
        ..Default::default()
    };
    let (mut game, bases) = SimRuntime::start_match(20, 42, &setup);
    let silo = building(&mut game, BuildingType::MissileSilo, ME, (12., 0.));
    game.sim_world_mut().get_player_mut(ME).unwrap().resources = ResourceBundle::splat(5000);
    order(&mut game, ME, GameCommand::PrepareMissile { silo });
    let (x, z) = bases[0].start;
    let city = bases[0].town_center;
    let sheltered = bases[0].citizens[0];
    order(&mut game, ME, GameCommand::TownBell { city });
    super::combat::until(&mut game, 100, |game| {
        entity(game, sheltered).unwrap().inside == Some(city)
    });
    let shot = launch(silo, (x as i32, z as i32), false);
    let last = setup.rules.peace.ticks(20);
    game.world_mut()
        .resource_mut::<crate::TickScheduler>()
        .current_tick = last - 1;
    order(&mut game, ME, shot.clone());
    assert_eq!(game.current_tick(), last);
    assert_eq!(snapshot(&game).missiles.fired, 0);
    assert!(snapshot(&game).missiles.ready(silo, last));
    assert!(snapshot(&game).missiles.strikes.is_empty());
    order(&mut game, ME, shot);
    assert_eq!(snapshot(&game).missiles.fired, 1);
    assert_eq!(snapshot(&game).missiles.strikes.len(), 1);

    // The bell works throughout peace. After it ends the city's ordinary
    // armour bonus does not soften a missile, but those inside are safe.
    let exposed = spawn_unit_at(&mut game, UnitType::Citizen, ME, (x + 4., z));
    let before = hp(&game, city).unwrap();
    let inside_hp = hp(&game, sheltered);
    step(&mut game, (WARNING_SECONDS * 20) as u32);
    assert_eq!(
        hp(&game, city),
        Some(before.saturating_sub(BLAST_DAMAGE).max(city_floor(before)))
    );
    assert_eq!(hp(&game, exposed), None);
    assert_eq!(hp(&game, sheltered), inside_hp);
    order(&mut game, ME, GameCommand::AllClear { city });
    assert_eq!(entity(&game, sheltered).unwrap().inside, None);
}

#[test]
fn one_payment_one_missile_and_no_blind_or_early_shots() {
    let (mut game, base, silo) = match_with_silo();
    let def = game
        .building_def(BuildingType::MissileSilo)
        .unwrap()
        .clone();
    assert_eq!((def.footprint, def.per_city), (3, Some(1)));
    assert_eq!(def.required_age.as_deref(), Some("modern_age"));
    let site = spawn_site(&mut game, &def, ME, (6., 0.));
    let pay = GameCommand::PrepareMissile { silo };
    assert!(matches!(
        pay.clone().queued(),
        GameCommand::PrepareMissile { .. }
    ));
    assert!(matches!(
        launch(silo, (0, 0), false).queued(),
        GameCommand::LaunchMissile { .. }
    ));
    order(&mut game, RIVAL, pay.clone());
    order(&mut game, ME, GameCommand::PrepareMissile { silo: site });
    order(
        &mut game,
        ME,
        GameCommand::PrepareMissile {
            silo: base.town_center,
        },
    );
    game.sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .researched_techs
        .clear();
    order(&mut game, ME, pay.clone());
    {
        let mut sim = game.sim_world_mut();
        let p = sim.get_player_mut(ME).unwrap();
        p.researched_techs.push("military_7".into());
        p.resources = ResourceBundle::ZERO;
    }
    order(&mut game, ME, pay.clone());
    assert!(snapshot(&game).missiles.silos.is_empty());
    game.sim_world_mut().get_player_mut(ME).unwrap().resources = ResourceBundle::splat(5000);
    game.enqueue_for_next_tick(ME, 1, vec![pay.clone(), pay, launch(silo, (0, 0), false)]);
    game.step();
    assert!(snapshot(&game).missiles.silos.is_empty());
    let mut game = restore(&mut game);
    game.step();
    let mut cost = ResourceBundle::splat(5000);
    assert!(cost.subtract(&MISSILE_COST));
    assert_eq!(snapshot(&game).players[0].resources, cost);
    let delay = PREPARE_SECONDS * 20;
    assert_eq!(
        snapshot(&game).missiles.state(silo),
        Some(SiloState::Preparing {
            ready_at: game.current_tick() + delay
        })
    );
    let mut game = restore(&mut game);
    step(&mut game, delay as u32 - 2);
    order(&mut game, ME, launch(silo, (0, 0), false));
    order(&mut game, ME, launch(silo, (i32::MIN, 0), false));
    assert!(!game.has_seen(ME, 240, 240));
    order(&mut game, ME, launch(silo, (240, 240), false));
    order(&mut game, RIVAL, launch(silo, (0, 0), false));
    order(&mut game, ME, launch(silo, (0, 0), true));
    assert_eq!(snapshot(&game).launches_left(), 5);
    let target = (base.start.0 as i32, base.start.1 as i32);
    game.enqueue_for_next_tick(ME, 0, vec![launch(silo, target, false); 2]);
    game.step();
    assert_eq!(snapshot(&game).launches_left(), 4);
    assert_eq!(snapshot(&game).missiles.strikes.len(), 1);
    assert_eq!(
        snapshot(&game).missiles.state(silo),
        Some(SiloState::Reloading {
            empty_at: game.current_tick() + RELOAD_SECONDS * 20
        })
    );
    order(&mut game, ME, GameCommand::PrepareMissile { silo });
    assert_eq!(snapshot(&game).players[0].resources, cost);
    // Reload takes a full two minutes. Start again with a new payment.
    let mut game = restore(&mut game);
    step(&mut game, (RELOAD_SECONDS * 20 - 2) as u32);
    assert!(snapshot(&game).missiles.state(silo).is_some());
    game.step();
    assert!(snapshot(&game).missiles.state(silo).is_none());
    assert!(snapshot(&game).missiles.strikes.is_empty());
    order(&mut game, ME, GameCommand::PrepareMissile { silo });
    assert!(cost.subtract(&MISSILE_COST));
    assert_eq!(snapshot(&game).players[0].resources, cost);
    assert_eq!(snapshot(&game).launches_left(), 4);
}

#[test]
fn impacts_follow_the_saved_clock_after_the_silo_falls() {
    let (mut game, base, silo) = match_with_silo();
    let (x, z) = base.start;
    let target = (x as i32, z as i32);
    let town = base.town_center;
    let max = hp(&game, town).unwrap();
    let friend = building(&mut game, BuildingType::Farm, ME, (x + BLAST_RADIUS, z));
    let safe = building(
        &mut game,
        BuildingType::Farm,
        ME,
        (x + BLAST_RADIUS + 0.5, z),
    );
    let wonder = building(&mut game, BuildingType::GreatWall, RIVAL, (x - 5., z));
    let enemy = spawn_unit_at(&mut game, UnitType::Citizen, RIVAL, (x + 4., z));
    load(&mut game, silo);
    order(&mut game, ME, launch(silo, target, false));
    let impact = game.current_tick() + WARNING_SECONDS * 20;
    assert_eq!(snapshot(&game).missiles.strikes[0].impact, impact);
    let entity_id = game.sim_world_mut().get_bevy_entity(silo).unwrap();
    game.world_mut()
        .get_mut::<crate::components::Health>(entity_id)
        .unwrap()
        .current = 0;
    step(&mut game, 10);
    assert!(entity(&game, silo).is_none());
    assert!(snapshot(&game).missiles.silos.is_empty());
    let mut copy = restore(&mut game);
    for _ in game.current_tick()..impact - 1 {
        game.step();
        copy.step();
        assert_eq!(
            snapshot(&game).compute_hash(),
            snapshot(&copy).compute_hash()
        );
    }
    assert!(hp(&game, friend).is_some());
    assert_eq!(hp(&game, town), Some(max));
    game.step();
    copy.step();
    assert_eq!(
        snapshot(&game).compute_hash(),
        snapshot(&copy).compute_hash()
    );
    assert_eq!(
        hp(&game, town),
        Some(max.saturating_sub(BLAST_DAMAGE).max(city_floor(max)))
    );
    assert_eq!(entity(&game, town).unwrap().owner, Some(ME));
    assert!(hp(&game, wonder).is_some() && hp(&game, safe).is_some());
    assert!(hp(&game, friend).is_none() && hp(&game, enemy).is_none());
}

#[test]
fn final_launch_needs_fresh_consent_and_draws_only_after_the_blast() {
    let (mut game, _, silo) = match_with_silo();
    assert_eq!((launch_limit(2), launch_limit(8)), (5, 10));
    let other = building(&mut game, BuildingType::MissileSilo, ME, (4., 0.));
    for id in [silo, other] {
        load(&mut game, id);
    }
    game.sim_world_mut().missiles.fired = 3;
    game.enqueue_for_next_tick(
        ME,
        0,
        vec![launch(silo, (0, 0), false), launch(other, (0, 0), false)],
    );
    game.step();
    assert_eq!(snapshot(&game).launches_left(), 1);
    assert!(snapshot(&game).missiles.ready(other, game.current_tick()));
    order(&mut game, ME, launch(other, (0, 0), true));
    let impact = game.current_tick() + WARNING_SECONDS * 20;
    assert_eq!(snapshot(&game).launches_left(), 0);
    let mut game = restore(&mut game);
    order(&mut game, RIVAL, GameCommand::Resign);
    // Resignation removes a city after roads are computed. A restore
    // recomputes them at once. Compare the full hashes on the next tick.
    let mut copy = SimRuntime::restore(&game.save().unwrap()).unwrap();
    game.step();
    copy.step();
    assert_eq!(
        snapshot(&game).compute_hash(),
        snapshot(&copy).compute_hash()
    );
    let extra = building(&mut game, BuildingType::MissileSilo, ME, (15., 0.));
    load(&mut game, extra);
    order(&mut game, ME, launch(extra, (0, 0), true));
    assert_eq!(snapshot(&game).missiles.fired, 5);
    step(&mut game, (WARNING_SECONDS * 20 - 4) as u32);
    assert_eq!(game.current_tick(), impact - 1);
    assert_eq!(snapshot(&game).players[0].status, PlayerStatus::Playing);
    game.enqueue_for_next_tick(ME, 2, vec![GameCommand::Resign]);
    let last = building(&mut game, BuildingType::Farm, ME, (0., 0.));
    game.step();
    assert!(hp(&game, last).is_none());
    let end = snapshot(&game);
    assert!(end.drawn());
    assert_eq!(end.players[0].status, PlayerStatus::Draw);
    assert_eq!(end.players[1].status, PlayerStatus::Defeated);
    assert!(end.players[1].resigned);
    let mut game = restore(&mut game);
    let hash = snapshot(&game).compute_hash();
    order(&mut game, ME, launch(extra, (0, 0), true));
    assert_eq!(game.current_tick(), impact);
    assert_eq!(snapshot(&game).compute_hash(), hash);
    assert!(game.save().unwrap().commands.is_empty());
}

#[test]
fn a_final_missile_stops_the_clock_even_if_both_players_resigned() {
    let (mut game, _, silo) = match_with_silo();
    load(&mut game, silo);
    game.sim_world_mut().missiles.fired = 4;
    order(&mut game, ME, launch(silo, (0, 0), true));
    let impact = snapshot(&game).missiles.strikes[0].impact;
    order(&mut game, ME, GameCommand::Resign);
    order(&mut game, RIVAL, GameCommand::Resign);
    assert!(!snapshot(&game).drawn());
    step(&mut game, (WARNING_SECONDS * 20) as u32);
    assert_eq!(game.current_tick(), impact);
    assert!(snapshot(&game).drawn());
    assert!(snapshot(&game)
        .players
        .iter()
        .all(|p| p.resigned && p.status == PlayerStatus::Defeated));
    let mut copy = restore(&mut game);
    copy.step();
    assert_eq!(copy.current_tick(), impact);
}

#[test]
fn a_regular_victory_cancels_pending_strikes_and_an_enemy_cannot_inherit_a_load() {
    let (mut game, _, silo) = match_with_silo();
    load(&mut game, silo);
    let e = game.sim_world_mut().get_bevy_entity(silo).unwrap();
    game.world_mut()
        .get_mut::<crate::components::Owner>(e)
        .unwrap()
        .player_id = RIVAL;
    game.step();
    assert!(snapshot(&game).missiles.silos.is_empty());
    let other = building(&mut game, BuildingType::MissileSilo, ME, (4., 0.));
    load(&mut game, other);
    order(&mut game, ME, launch(other, (0, 0), false));
    assert_eq!(snapshot(&game).missiles.strikes.len(), 1);
    order(&mut game, RIVAL, GameCommand::Resign);
    assert_eq!(snapshot(&game).players[0].status, PlayerStatus::Won);
    assert!(snapshot(&game).missiles.strikes.is_empty());
    order(&mut game, ME, GameCommand::PrepareMissile { silo: other });
    assert!(snapshot(&game).missiles.silos.is_empty());
}

#[test]
fn a_silo_needs_its_age_and_research_and_one_city_can_only_build_one() {
    use super::economy::{build, building_at, find_site};
    let (mut game, bases) = air_match("industrial_age");
    game.step();
    let base = &bases[0];
    let kind = BuildingType::MissileSilo;
    let first = find_site(&game, base, kind, |_, _| true);
    let other = find_site(&game, base, kind, |x, z| {
        (x - first.0).abs() >= 4 || (z - first.1).abs() >= 4
    });
    let order_site = build(&base.citizens, kind, first);
    game.sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .researched_techs
        .push("military_7".into());
    order(&mut game, ME, order_site.clone());
    assert!(building_at(&game, first).is_none());
    {
        let mut sim = game.sim_world_mut();
        let p = sim.get_player_mut(ME).unwrap();
        p.current_age = AgeId::new("modern_age");
        p.researched_techs.clear();
    }
    order(&mut game, ME, order_site.clone());
    assert!(building_at(&game, first).is_none());
    game.sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .researched_techs
        .push("military_7".into());
    order(&mut game, ME, order_site);
    assert_eq!(
        building_at(&game, first).unwrap().entity_type,
        EntityType::Building(kind)
    );
    // The foundation already occupies the city's only place.
    order(&mut game, ME, build(&base.citizens, kind, other));
    assert_eq!(
        snapshot(&game)
            .entities
            .iter()
            .filter(|e| e.entity_type == EntityType::Building(kind))
            .count(),
        1
    );
}
