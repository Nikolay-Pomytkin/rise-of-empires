use shared::{SkirmishSetup, StampedCommand};

use super::*;
use crate::session::MatchInfo;

const ME: PlayerId = PlayerId::PLAYER_1;

fn info() -> MatchInfo {
    MatchInfo::new(7, &SkirmishSetup::default(), (Vec::new(), Vec::new()))
}

fn building(id: u64, kind: BuildingType, (x, z): (f32, f32), built: Option<f32>) -> EntitySnapshot {
    let mut entity = shared::MapNode {
        id: EntityId::new(id),
        resource: ResourceType::Wood,
        position: [x, 0.0, z],
    }
    .entity();
    entity.entity_type = EntityType::Building(kind);
    entity.owner = Some(ME);
    entity.construction = built;
    entity.health = Some((50, 500));
    entity
}

/// The card for all of `entities`, or for those named, with this in store
/// and room for 500 of everything.
fn card(entities: Vec<EntitySnapshot>, selected: &[u64], stock: ResourceBundle) -> Option<Site> {
    let mut runtime = sim::SimRuntime::init(20, 7);
    runtime.bootstrap_skirmish();
    runtime.capture_snapshot();
    let mut snapshot = runtime.get_snapshot().unwrap().clone();
    snapshot.entities = entities;
    let me = snapshot.players.iter_mut().find(|p| p.id == ME).unwrap();
    me.resources = stock;
    me.storage = ResourceBundle::splat(500);
    let mine: Vec<&EntitySnapshot> = snapshot
        .entities
        .iter()
        .filter(|e| selected.contains(&e.id.0))
        .collect();
    Site::of(&mine, &snapshot, &info(), ME)
}

#[test]
fn the_tile_promises_what_the_sim_pays() {
    let mut runtime = sim::SimRuntime::init(20, 12345);
    let layout = runtime.bootstrap_skirmish();
    runtime.capture_snapshot();
    let order = |runtime: &mut sim::SimRuntime, command| {
        let tick = runtime.current_tick() + 1;
        runtime.enqueue_commands(vec![StampedCommand::new(tick, ME, tick, command)]);
        runtime.step();
    };
    let sites = |runtime: &sim::SimRuntime| -> Vec<EntitySnapshot> {
        let entities = &runtime.get_snapshot().unwrap().entities;
        entities.iter().filter(|e| can_go(e)).cloned().collect()
    };
    let store = |runtime: &sim::SimRuntime| {
        let players = &runtime.get_snapshot().unwrap().players;
        players.iter().find(|p| p.id == ME).unwrap().resources
    };
    // Wherever there is room for one near the town.
    let (sx, sz) = (layout.start.0 as i32, layout.start.1 as i32);
    for (x, z) in (-14..=14).flat_map(|dx| (-14..=14).map(move |dz| (sx + dx, sz + dz))) {
        order(
            &mut runtime,
            GameCommand::Build {
                builders: layout.citizens.clone(),
                building_type: BuildingType::Farm,
                grid_x: shared::tile_grid_step(x),
                grid_z: shared::tile_grid_step(z),
            },
        );
        if !sites(&runtime).is_empty() {
            break;
        }
    }
    let info = info();
    let mut seen = Vec::new();
    // At every stage of the work, down to the last unit of wood.
    while let [site] = &sites(&runtime)[..] {
        let price = refund(&info, site).expect("a foundation").wood;
        if site.construction.is_some_and(|built| built > 0.0) && seen.len() < 3 {
            seen.push(price);
        }
        if seen.len() == 3 {
            let before = store(&runtime);
            // The sim is a tick further on when the order lands.
            let snapshot = runtime.get_snapshot().unwrap().clone();
            let stores = snapshot.players.iter().find(|p| p.id == ME).unwrap();
            let (back, lost) = proceeds(&snapshot, &info, stores, &[site.id]);
            assert_eq!(lost, ResourceBundle::ZERO);
            order(
                &mut runtime,
                GameCommand::CancelFoundation {
                    sites: vec![site.id],
                },
            );
            assert_eq!(store(&runtime).wood - before.wood, back.wood);
            assert!(back.wood > 0 && back.wood < 60, "{}", back.wood);
            return;
        }
        runtime.step();
    }
    panic!("nobody built it: {seen:?}");
}

#[test]
fn a_building_has_one_tile_and_delete_does_the_same() {
    let farm = building(4, BuildingType::Farm, (0.0, 0.0), Some(0.0));
    let site = card(
        vec![EntitySnapshot {
            health: Some((30, 300)),
            ..farm
        }],
        &[4],
        ResourceBundle::ZERO,
    )
    .expect("a card");
    let tiles = site.tiles(&Keys::default());
    assert_eq!(tiles.len(), 1);
    assert_eq!(tiles[0].title, "Cancel");
    assert_eq!(tiles[0].heading.as_deref(), Some("Cancel this farm"));
    assert_eq!(tiles[0].hotkey.as_deref(), Some("Del"));
    assert_eq!(tiles[0].refund.map(|back| back.wood), Some(60));
    assert!(matches!(
        site.order(0),
        Some(GameCommand::CancelFoundation { sites }) if sites == [EntityId::new(4)]
    ));
    assert!(site.order(1).is_none());
}

#[test]
fn full_stores_say_what_they_have_no_room_for() {
    let farm = || {
        let farm = building(4, BuildingType::Farm, (0.0, 0.0), Some(0.0));
        vec![EntitySnapshot {
            health: Some((30, 300)),
            ..farm
        }]
    };
    let with = |wood| {
        let stock = ResourceBundle {
            wood,
            ..ResourceBundle::ZERO
        };
        card(farm(), &[4], stock)
            .unwrap()
            .tiles(&Keys::default())
            .remove(0)
    };
    assert!(!with(440).tooltip.contains("no room"));
    let some = with(480);
    assert_eq!(some.refund.map(|back| back.wood), Some(20));
    assert!(
        some.tooltip
            .ends_with("Your stores have no room for 40 wood."),
        "{}",
        some.tooltip
    );
    // Over the limit already: it can still be taken back, for nothing.
    let none = with(620);
    assert!(none.enabled && none.refund.is_none());
    assert_eq!(none.subtitle, "Nothing back");
}

#[test]
fn a_piece_of_wall_can_go_alone_or_with_the_rest_of_its_wall() {
    let piece = |id, at, built| building(id, BuildingType::Wall, at, built);
    let wall = vec![
        piece(1, (0.0, 0.0), Some(0.0)),
        // A gate, on over a corner; then a finished piece, and one beyond.
        building(2, BuildingType::Gate, (1.0, 1.0), Some(0.2)),
        piece(3, (1.0, 2.0), None),
        piece(4, (1.0, 3.0), Some(0.0)),
        // Two tiles on: another wall.
        piece(5, (1.0, 5.0), Some(0.0)),
        // A rival's, and one in a city that is settling in.
        EntitySnapshot {
            owner: Some(PlayerId::PLAYER_2),
            ..piece(6, (0.0, 1.0), Some(0.0))
        },
        EntitySnapshot {
            assimilating: Some(40),
            ..piece(7, (-1.0, 0.0), Some(0.0))
        },
        building(8, BuildingType::Farm, (3.0, 0.0), Some(0.0)),
    ];
    let site = card(wall.clone(), &[4], ResourceBundle::ZERO).expect("a card");
    let sites = |index| match site.order(index) {
        Some(GameCommand::CancelFoundation { sites }) => sites.iter().map(|id| id.0).collect(),
        _ => Vec::new(),
    };
    assert_eq!(sites(0), [4]);
    assert_eq!(sites(1), [1, 2, 4]);
    let titles: Vec<String> = site
        .tiles(&Keys::default())
        .into_iter()
        .map(|tile| tile.title)
        .collect();
    assert_eq!(titles, ["This piece", "All 3"]);
    // The key does the least of the two.
    assert_eq!(site.tiles(&Keys::default())[1].hotkey, None);
    // On its own there is nothing more to offer.
    assert_eq!(
        card(wall, &[5], ResourceBundle::ZERO)
            .unwrap()
            .tiles(&Keys::default())
            .len(),
        1
    );
}

#[test]
fn only_foundations_have_it() {
    let farm = |id, built| building(id, BuildingType::Farm, (id as f32 * 4.0, 0.0), built);
    let all = || vec![farm(1, Some(0.1)), farm(2, Some(0.2)), farm(3, None)];
    let titles = |selected: &[u64]| {
        card(all(), selected, ResourceBundle::ZERO).map(|site| {
            site.tiles(&Keys::default())
                .into_iter()
                .map(|tile| tile.title)
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(titles(&[1, 2]), Some(vec!["Cancel all 2".to_owned()]));
    assert_eq!(titles(&[3]), None);
    assert_eq!(titles(&[1, 3]), None);
    assert_eq!(titles(&[]), None);
}
