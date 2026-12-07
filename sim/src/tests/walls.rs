//! Walls: laid along a player's border with gates in them, built a piece
//! after another, and shut to everyone but their owner.

use super::combat::{order, RIVAL};
use super::economy::{rich_runtime, step, ME};
use crate::*;
use shared::*;

/// Every piece of wall and gate in the latest snapshot, by owner.
fn pieces(runtime: &SimRuntime, owner: PlayerId) -> Vec<EntitySnapshot> {
    runtime
        .get_snapshot()
        .unwrap()
        .entities
        .iter()
        .filter(|e| e.owner == Some(owner))
        .filter(|e| matches!(e.entity_type, EntityType::Building(b) if b.is_wall()))
        .cloned()
        .collect()
}

fn tile_of(entity: &EntitySnapshot) -> (i32, i32) {
    (
        entity.position[0].round() as i32,
        entity.position[2].round() as i32,
    )
}

/// A rich player 1 in the Classical Age, and their citizens.
fn walled_town() -> (SimRuntime, Vec<EntityId>) {
    let (mut runtime, layout) = rich_runtime(12345);
    order(
        &mut runtime,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    (runtime, layout.citizens)
}

/// Two ends a quarter of the way round player 1's border, as tiles.
fn quarter_round(runtime: &SimRuntime) -> ([i32; 2], [i32; 2]) {
    let (sx, sz) = runtime.map().starts()[0];
    let reach = BORDER_RADIUS;
    let end = |dx: f32, dz: f32| {
        let (x, z) = (sx + dx * reach, sz + dz * reach);
        let tile = walls::snap_to_border(runtime.map(), runtime.territory(), ME, x, z)
            .expect("the border there");
        [tile.0, tile.1]
    };
    (end(0.0, 1.0), end(1.0, 0.0))
}

#[test]
fn a_wall_follows_the_border_with_gates_and_is_built_piece_by_piece() {
    let (mut runtime, citizens) = walled_town();
    let (from, to) = quarter_round(&runtime);
    let stone_before = super::economy::me(&runtime).resources.stone;
    order(
        &mut runtime,
        ME,
        GameCommand::BuildWall {
            builders: citizens.clone(),
            from,
            to,
        },
    );
    step(&mut runtime, 1);
    let laid = pieces(&runtime, ME);
    assert!(laid.len() > 10, "{}", laid.len());
    // Every piece on the border, paid for.
    for piece in &laid {
        let (x, z) = tile_of(piece);
        assert!(walls::on_border(
            runtime.map(),
            runtime.territory(),
            ME,
            x,
            z
        ));
        assert!(piece.construction.is_some());
    }
    let paid = stone_before - super::economy::me(&runtime).resources.stone;
    assert_eq!(paid, 6 * laid.len() as u32);
    // Gates among them, by themselves.
    let gates = laid
        .iter()
        .filter(|e| e.entity_type == EntityType::Building(BuildingType::Gate))
        .count();
    assert!(
        gates >= 1 && gates < laid.len() / 3,
        "{gates} of {}",
        laid.len()
    );

    // The builders go from one piece to the next.
    step(&mut runtime, 20 * 90);
    let built = pieces(&runtime, ME)
        .iter()
        .filter(|e| e.construction.is_none())
        .count();
    assert!(built >= 4, "{built}");
}

#[test]
fn walls_are_laid_only_by_the_wall_order_and_not_too_soon() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (from, to) = quarter_round(&runtime);
    // Not in the first age.
    order(
        &mut runtime,
        ME,
        GameCommand::BuildWall {
            builders: layout.citizens.clone(),
            from,
            to,
        },
    );
    step(&mut runtime, 1);
    assert!(pieces(&runtime, ME).is_empty());
    // Nor one piece at a time.
    order(
        &mut runtime,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    order(
        &mut runtime,
        ME,
        GameCommand::Build {
            builders: layout.citizens.clone(),
            building_type: BuildingType::Gate,
            grid_x: tile_grid_step(from[0]),
            grid_z: tile_grid_step(from[1]),
        },
    );
    step(&mut runtime, 1);
    assert!(pieces(&runtime, ME).is_empty());
    // Nor along someone else's border.
    order(
        &mut runtime,
        RIVAL,
        GameCommand::BuildWall {
            builders: Vec::new(),
            from,
            to,
        },
    );
    step(&mut runtime, 1);
    assert!(pieces(&runtime, RIVAL).is_empty());
}
