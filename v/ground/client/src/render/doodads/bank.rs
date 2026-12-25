//! Rush beds on the inside of bends and low shingle shelves on exposed points.
//! Clumps use the same sheet, material and chunk meshes as the open coast.

use super::{roll, shore, smoothstep, CoastField, Placement};
use bevy::prelude::*;
use shared::GameMap;

/// Only on dry tiles touching flowing water. Mix back into the ordinary
/// shore treatment as the current fades into the bay.
pub(super) fn freshwater(map: &GameMap, x: i32, z: i32) -> bool {
    let downstream = (z + map.half()) as f32 / (2 * map.half()).max(1) as f32;
    roll(x, z, 201) >= smoothstep(0.69, 0.78, downstream)
        && downstream < 0.78
        && [(1, 0), (0, 1), (-1, 0), (0, -1)]
            .into_iter()
            .any(|(dx, dz)| map.river(x + dx, z + dz).flow != [0, 0])
}

/// Taper the bed along the bank, never across the channel. The taller
/// clump's foot is already on the filtered waterline. Check each smaller
/// neighbour against the same field to handle twists and narrow spits.
pub(super) fn fringe(
    coast: &CoastField,
    x: i32,
    z: i32,
    main: Placement,
    mut add: impl FnMut(Placement),
) {
    let normal = shore::gradient(coast, x, z).normalize_or_zero();
    let tangent = normal.perp();
    let reeds = main.item % shore::COLUMNS >= 5;
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let seed = 202 + 4 * i as u32;
        if roll(x, z, seed) < 0.26 {
            continue;
        }
        let grid = main.grid
            + tangent * (side * (0.45 + 0.29 * roll(x, z, seed + 1)))
            + normal * (0.31 * roll(x, z, seed + 2) - 0.16);
        if !(0.46..=0.67).contains(&coverage(coast, grid)) {
            continue;
        }
        // Sparse single stalks at either end of the bed, with some
        // gaps filled by light shingle. No tall boulders in the stream.
        let column = if reeds && roll(x, z, seed + 3) < 0.76 {
            5
        } else {
            3 + i
        };
        add(Placement {
            grid,
            item: main.biome as usize * shore::COLUMNS + column,
            scale: main.scale * (0.53 + 0.28 * roll(x, z, 212 + i as u32)),
            ..main
        });
    }
}

fn coverage(coast: &CoastField, grid: Vec2) -> f32 {
    let IVec2 { x, y } = grid.floor().as_ivec2();
    let t = grid - grid.floor();
    let row = |z| coast.tile(x, z) * (1.0 - t.x) + coast.tile(x + 1, z) * t.x;
    row(y) * (1.0 - t.y) + row(y + 1) * t.y
}

/// Keep dark roots, pick out the straw tips and lower the stone profiles.
pub(super) fn profile(column: usize, tint: Vec3) -> (f32, Vec3, Vec3) {
    if column >= 5 {
        (
            1.32,
            tint * Vec3::new(0.48, 0.67, 0.66),
            tint * Vec3::new(1.75, 1.52, 2.04),
        )
    } else {
        (
            0.72,
            tint * Vec3::new(0.55, 0.63, 0.69),
            tint * Vec3::new(1.40, 1.30, 1.10),
        )
    }
}
