use super::{economy::ME, spawn_unit_at};
use crate::{systems::Exploration, Explorer, SimRuntime};
use shared::{AiDifficulty, GameCommand, MapKind, PlayerId, SkirmishSetup, UnitType};

fn setup() -> SkirmishSetup {
    SkirmishSetup {
        map: MapKind::Open,
        extra_humans: 1,
        ..Default::default()
    }
}

#[test]
fn ruins_follow_the_resources_and_keep_out_of_starting_sight() {
    let (mut game, bases) = SimRuntime::start_match(20, 17, &setup());
    game.step();
    let sites = &game.get_snapshot().unwrap().ruins;
    assert_eq!(sites.len(), 4);
    for (n, site) in sites.iter().enumerate() {
        let (x, z) = site.at();
        assert!(game.map().is_land(x, z));
        for base in &bases {
            assert!(!game.has_seen(base.player, site.tile.0, site.tile.1));
            if n >= bases.len() {
                assert!(shared::distance(x, z, base.start.0, base.start.1) >= 42.0);
            }
        }
        assert!(game.nodes().iter().all(|node| shared::distance(
            x,
            z,
            node.position[0],
            node.position[2]
        ) > 4.0));
        assert!(game.rares().iter().all(|rare| shared::distance(
            x,
            z,
            rare.position[0],
            rare.position[2]
        ) > 4.0));
    }
    let (mut same, _) = SimRuntime::start_match(20, 17, &setup());
    same.capture_snapshot();
    assert_eq!(sites, &same.get_snapshot().unwrap().ruins);
    let (mut peaceful, _) = SimRuntime::start_match(
        20,
        17,
        &SkirmishSetup {
            difficulty: AiDifficulty::Peaceful,
            ..setup()
        },
    );
    peaceful.capture_snapshot();
    assert!(peaceful.get_snapshot().unwrap().ruins.is_empty());
    assert_eq!(game.map().starts(), peaceful.map().starts());
    assert_eq!(game.nodes(), peaceful.nodes());
    assert_eq!(game.rares(), peaceful.rares());
}

#[test]
fn ruins_pay_once_by_id_up_to_storage_and_stay_taken_after_restore() {
    let (mut game, _) = SimRuntime::start_match(20, 13, &setup());
    game.step();
    let at = game.get_snapshot().unwrap().ruins[0].at();
    let wood = {
        let mut world = game.sim_world_mut();
        let state = world.get_player_mut(ME).unwrap();
        state.resources.food = state.storage.food - 3;
        state.resources.wood
    };
    // Both arrive on the same tick. The first id wins.
    spawn_unit_at(&mut game, UnitType::Citizen, ME, (at.0 - 0.5, at.1));
    spawn_unit_at(&mut game, UnitType::Scout, PlayerId(2), (at.0 + 0.5, at.1));
    game.step();
    let snapshot = game.get_snapshot().unwrap();
    let pickup = snapshot.ruins[0].pickup.unwrap();
    assert_eq!((pickup.player, pickup.food, pickup.wood), (ME, 3, 25));
    assert!(snapshot.ruins[0].known_empty(PlayerId(2)));
    let saved = ron::to_string(&game.save().unwrap()).unwrap();
    let mut resumed = SimRuntime::restore(&ron::from_str(&saved).unwrap()).unwrap();
    game.step();
    resumed.step();
    let after = resumed.get_snapshot().unwrap();
    assert_eq!(
        after.compute_hash(),
        game.get_snapshot().unwrap().compute_hash()
    );
    assert_eq!(after.players[0].resources.wood, wood + 25);
    assert_eq!(after.ruins[0].pickup, Some(pickup));
}

#[test]
fn ruins_are_not_given_away_by_a_rival_or_used_to_redirect_manual_orders() {
    let (mut game, _) = SimRuntime::start_match(20, 7, &setup());
    game.step();
    let ruin = game.get_snapshot().unwrap().ruins[0];
    let (x, z) = ruin.at();
    let scout = spawn_unit_at(&mut game, UnitType::Scout, ME, (x - 16.0, z));
    let entity = game.sim_world_mut().get_bevy_entity(scout).unwrap();
    let explore = GameCommand::Explore {
        scouts: vec![scout],
    };
    game.enqueue_for_next_tick(ME, 0, vec![explore.clone()]);
    game.step();
    assert!(!game.has_seen(ME, ruin.tile.0, ruin.tile.1));
    assert_ne!(
        game.world_mut().get::<Explorer>(entity).unwrap().goal,
        Some(ruin.tile)
    );
    game.world_mut()
        .resource_mut::<Exploration>()
        .see(ME, x, z, 1.0);
    spawn_unit_at(&mut game, UnitType::Citizen, PlayerId(2), (x, z));
    game.enqueue_for_next_tick(
        ME,
        0,
        vec![
            GameCommand::Stop {
                entities: vec![scout],
            },
            explore,
        ],
    );
    game.step();
    let site = game.get_snapshot().unwrap().ruins[0];
    assert!(site.pickup.is_some());
    assert!(!site.known_empty(ME));
    assert_eq!(
        game.world_mut().get::<Explorer>(entity).unwrap().goal,
        Some(ruin.tile)
    );
    game.enqueue_for_next_tick(
        ME,
        0,
        vec![GameCommand::Move {
            entities: vec![scout],
            target_x: x - 20.0,
            target_z: z,
            facing: None,
        }],
    );
    game.step();
    assert!(!game.world_mut().get::<Explorer>(entity).unwrap().exploring);
    spawn_unit_at(&mut game, UnitType::Citizen, ME, (x, z));
    game.step();
    assert!(game.get_snapshot().unwrap().ruins[0].known_empty(ME));
}

#[test]
fn ruins_need_a_visit_even_after_discovery() {
    let (mut game, _) = SimRuntime::start_match(20, 7, &setup());
    game.step();
    let (x, z) = game.get_snapshot().unwrap().ruins[0].at();
    let scout = spawn_unit_at(&mut game, UnitType::Scout, ME, (x - 3.0, z));
    game.enqueue_for_next_tick(
        ME,
        0,
        vec![GameCommand::Explore {
            scouts: vec![scout],
        }],
    );
    game.step();
    assert_eq!(game.get_snapshot().unwrap().ruins[0].pickup, None);
    for _ in 0..60 {
        game.step();
        if game.get_snapshot().unwrap().ruins[0].pickup.is_some() {
            break;
        }
    }
    assert_eq!(
        game.get_snapshot().unwrap().ruins[0].pickup.unwrap().player,
        ME
    );
}

#[test]
fn every_map_has_an_accessible_cache_for_each_start() {
    use crate::systems::{cell_of, find_path, Obstacles, Roads, Walker};
    for map in MapKind::CHOICES {
        let (mut game, bases) = SimRuntime::start_match(
            20,
            11,
            &SkirmishSetup {
                map,
                extra_humans: 3,
                ..Default::default()
            },
        );
        game.step();
        let sites = game.get_snapshot().unwrap().ruins.clone();
        assert!(
            (bases.len()..=bases.len() + 2).contains(&sites.len()),
            "{map:?}"
        );
        let world = game.world_mut();
        let terrain = &world.resource::<crate::WorldMap>().0;
        let obstacles = world.resource::<Obstacles>();
        let roads = world.resource::<Roads>();
        for (base, site) in bases.iter().zip(&sites) {
            let (x, z) = site.at();
            let to = cell_of(x, z);
            let reachable = base.citizens.iter().any(|&id| {
                let e = world
                    .resource::<crate::SimWorld>()
                    .get_bevy_entity(id)
                    .unwrap();
                let pos = world.get::<crate::SimPosition>(e).unwrap();
                let start = cell_of(pos.x, pos.z);
                let walker = Walker::new(obstacles, None, pos.x, pos.z);
                let path = find_path(terrain, obstacles, roads, &walker, start, to);
                path.is_some_and(|cells| cells.last() == Some(&to))
            });
            assert!(
                reachable,
                "{map:?} {:?} cannot reach {:?}",
                base.start, site.tile
            );
        }
    }
}

#[test]
fn ruins_ignore_passengers_ships_and_aircraft() {
    use crate::{Inside, Mobility};
    use bevy_ecs::system::RunSystemOnce;
    use shared::Domain;
    let (mut game, bases) = SimRuntime::start_match(20, 7, &setup());
    game.step();
    let at = game.get_snapshot().unwrap().ruins[0].at();
    // Run collection alone so terrain correction doesn't move the test units.
    for domain in [Domain::Sea, Domain::Air, Domain::Land] {
        let id = spawn_unit_at(&mut game, UnitType::Citizen, ME, at);
        let e = game.sim_world_mut().get_bevy_entity(id).unwrap();
        let mut entity = game.world_mut().entity_mut(e);
        entity.insert(Mobility(domain));
        if domain == Domain::Land {
            entity.insert(Inside(bases[0].town_center));
        }
    }
    game.world_mut()
        .run_system_once(crate::systems::visit_ruins)
        .unwrap();
    game.capture_snapshot();
    assert!(game.get_snapshot().unwrap().ruins[0].pickup.is_none());
}

#[test]
fn an_older_save_does_not_gain_ruins_under_existing_towns() {
    let setup = SkirmishSetup {
        map: MapKind::Islands,
        geography: shared::Geography::Original,
        ..setup()
    };
    let (mut game, _) = SimRuntime::start_match(20, 17, &setup);
    game.step();
    let saved = game.save().unwrap();
    let sites = ron::to_string(&saved.ruins).unwrap();
    let older = ron::to_string(&saved)
        .unwrap()
        .replace(&format!("ruins:{sites},"), "")
        .replace(",geography:Original", "")
        .replace(
            &format!("rules:{},", ron::to_string(&setup.rules).unwrap()),
            "",
        );
    assert!(
        !older.contains("ruins:") && !older.contains("geography:") && !older.contains("rules:")
    );
    let mut resumed = SimRuntime::restore(&ron::from_str(&older).unwrap()).unwrap();
    resumed.step();
    assert_eq!(resumed.map().geography(), shared::Geography::Original);
    assert_eq!(resumed.map().terrain_digest(), game.map().terrain_digest());
    assert_eq!(resumed.nodes(), game.nodes());
    assert!(resumed.get_snapshot().unwrap().ruins.is_empty());
}

#[test]
fn a_scout_visits_a_nearby_cache_but_will_not_cross_an_explored_map_for_one() {
    let (mut game, _) = SimRuntime::start_match(20, 7, &setup());
    game.step();
    game.world_mut().resource_mut::<Exploration>().see_all(ME);
    let first = game.get_snapshot().unwrap().ruins[0];
    let (x, z) = first.at();
    let scout = spawn_unit_at(&mut game, UnitType::Scout, ME, (x - 4.0, z));
    let entity = game.sim_world_mut().get_bevy_entity(scout).unwrap();
    game.enqueue_for_next_tick(
        ME,
        0,
        vec![GameCommand::Explore {
            scouts: vec![scout],
        }],
    );
    game.step();
    assert_eq!(
        game.world_mut().get::<Explorer>(entity).unwrap().goal,
        Some(first.tile)
    );
    super::combat::until(&mut game, 100, |g| {
        !super::combat::entity(g, scout).unwrap().exploring
    });
    let sites = &game.get_snapshot().unwrap().ruins;
    assert_eq!(sites[0].pickup.unwrap().player, ME);
    assert!(sites.len() > 1 && sites[1..].iter().all(|s| s.pickup.is_none()));
}
