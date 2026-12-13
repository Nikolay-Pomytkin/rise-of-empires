//! A real Dockyard site on the starting island. The beach wall crosses its
//! water-facing edge, one tile south of the centre.

use super::combat::{entity, order, until, RIVAL};
use super::economy::{command, me, resources, rich_runtime, step, ME};
use super::{spawn_finished, spawn_site, without_goals};
use crate::systems::{cell_free, cell_of, Obstacles, Walker};
use crate::*;
use shared::*;

const X: i32 = -37;
const Z: i32 = -148;
const ROW: f32 = -149.0;
const FROM: [i32; 2] = [-20, -153];
const TO: [i32; 2] = [-54, -142];

fn beach() -> (SimRuntime, Vec<EntityId>) {
    let (mut runtime, layout) = rich_runtime(9_001_337);
    without_goals(&mut runtime);
    order(
        &mut runtime,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    (runtime, layout.citizens)
}

fn put(rt: &mut SimRuntime, kind: BuildingType, x: i32, built: bool, who: PlayerId) -> EntityId {
    let def = rt.building_def(kind).unwrap().clone();
    let pos = (x as f32, ROW);
    if built {
        spawn_finished(rt, &def, who, pos)
    } else {
        spawn_site(rt, &def, who, pos)
    }
}

fn dock(builders: Vec<EntityId>, offset: i32) -> GameCommand {
    GameCommand::Build {
        builders,
        building_type: BuildingType::Dockyard,
        grid_x: tile_grid_step(X) + offset,
        grid_z: tile_grid_step(Z),
    }
}

fn yard(rt: &SimRuntime) -> Option<&EntitySnapshot> {
    rt.get_snapshot().unwrap().entities.iter().find(|e| {
        e.owner == Some(ME) && e.entity_type == EntityType::Building(BuildingType::Dockyard)
    })
}

#[test]
fn the_dockyard_replaces_the_row_it_covers_and_is_built() {
    let (mut runtime, citizens) = beach();
    let gate = put(&mut runtime, BuildingType::Gate, X, true, ME);
    let foundation = put(&mut runtime, BuildingType::Wall, X - 1, false, ME);
    let wall = put(&mut runtime, BuildingType::Wall, X + 1, true, ME);
    let west = put(&mut runtime, BuildingType::Wall, X - 2, true, ME);
    let east = put(&mut runtime, BuildingType::Wall, X + 2, true, ME);
    let cost = runtime.building_def(BuildingType::Dockyard).unwrap().cost;
    let before = resources(&runtime);
    order(&mut runtime, ME, dock(citizens, 0));
    assert!(yard(&runtime).unwrap().construction.is_some());
    for id in [gate, foundation, wall] {
        assert!(entity(&runtime, id).is_none());
    }
    assert!(entity(&runtime, west).is_some() && entity(&runtime, east).is_some());
    let after = resources(&runtime);
    assert_eq!(
        (before.wood - after.wood, before.stone - after.stone),
        (cost.wood, cost.stone)
    );
    assert_eq!(me(&runtime).looted, ResourceBundle::ZERO);
    until(&mut runtime, 3000, |rt| {
        yard(rt).is_some_and(|d| d.construction.is_none())
    });
}

#[test]
fn a_refused_dockyard_leaves_every_piece() {
    let (mut runtime, citizens) = beach();
    let own = put(&mut runtime, BuildingType::Wall, X, true, ME);
    let foreign = put(&mut runtime, BuildingType::Wall, X - 1, true, RIVAL);
    let outside = put(&mut runtime, BuildingType::Wall, X + 5, true, ME);
    let before = resources(&runtime);
    order(&mut runtime, ME, dock(citizens, 0));
    assert!(yard(&runtime).is_none());
    for id in [own, foreign, outside] {
        assert!(entity(&runtime, id).is_some());
    }
    assert_eq!(resources(&runtime), before);

    let (mut runtime, citizens) = beach();
    let own = put(&mut runtime, BuildingType::Wall, X, true, ME);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .resources = ResourceBundle::ZERO;
    order(&mut runtime, ME, dock(citizens, 0));
    assert!(yard(&runtime).is_none());
    assert!(entity(&runtime, own).is_some());
    assert_eq!(resources(&runtime), ResourceBundle::ZERO);
}

#[test]
fn the_wall_and_the_dockyard_share_a_tick_without_stacking() {
    for dock_first in [false, true] {
        let (mut runtime, citizens) = beach();
        let tick = runtime.current_tick() + 1;
        let wall = GameCommand::BuildWall {
            builders: vec![],
            from: FROM,
            to: TO,
        };
        let mut orders = [wall, dock(citizens, 0)];
        if dock_first {
            orders.reverse();
        }
        let [first, second] = orders;
        runtime.enqueue_commands(vec![command(tick, 0, first), command(tick, 1, second)]);
        step(&mut runtime, 1);
        let [x, _, z] = yard(&runtime).unwrap().position;
        let mut pieces = 0;
        for e in &runtime.get_snapshot().unwrap().entities {
            if matches!(e.entity_type, EntityType::Building(k) if k.is_wall()) {
                pieces += 1;
                assert!(!squares_overlap(x, z, 3, e.position[0], e.position[2], 1));
            }
        }
        assert!(pieces > 10);
        assert_eq!(me(&runtime).looted, ResourceBundle::ZERO);
    }
}

#[test]
fn a_half_tile_dockyard_takes_the_pieces_it_covers() {
    let (mut runtime, citizens) = beach();
    let covered: Vec<_> = [X - 1, X, X + 1, X + 2]
        .into_iter()
        .map(|x| put(&mut runtime, BuildingType::Wall, x, x != X, ME))
        .collect();
    let west = put(&mut runtime, BuildingType::Wall, X - 2, true, ME);
    let east = put(&mut runtime, BuildingType::Wall, X + 3, true, ME);
    order(&mut runtime, ME, dock(citizens, 1));
    assert_eq!(yard(&runtime).unwrap().position[0], X as f32 + 0.5);
    assert!(covered.iter().all(|&id| entity(&runtime, id).is_none()));
    assert!(entity(&runtime, west).is_some() && entity(&runtime, east).is_some());

    // Check the joints as well as the foundation, even for a rival who can row.
    let map = runtime.map().clone();
    let obstacles = runtime.world_mut().resource::<Obstacles>();
    let rival = Walker::default().of(RIVAL).on(Domain::Amphibious);
    for step in -4..=6 {
        let cell = cell_of(X as f32 + step as f32 * 0.5, ROW);
        assert!(!cell_free(&map, obstacles, &rival, cell), "gap at {cell:?}");
    }
}
