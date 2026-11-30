//! Isometric projection.
//!
//! Simulation and commands stay in grid coordinates (x, z). These helpers only
//! convert to and from the 2D camera plane used by sprites.

use bevy::prelude::Vec2;

/// Width of one grid step on screen, in world pixels.
pub const TILE_W: f32 = 64.0;
/// Height of one grid step on screen, in world pixels.
pub const TILE_H: f32 = 32.0;

/// Half-extent of the rendered terrain, in grid tiles. Matches the sim's world bounds.
pub const MAP_HALF: i32 = sim::WORLD_HALF_EXTENT as i32;

/// Project sim grid coordinates onto the camera plane.
pub fn grid_to_screen(x: f32, z: f32) -> Vec2 {
    Vec2::new((x - z) * TILE_W * 0.5, (x + z) * TILE_H * 0.5)
}

/// Inverse of [`grid_to_screen`].
pub fn screen_to_grid(screen: Vec2) -> Vec2 {
    let a = screen.x / (TILE_W * 0.5);
    let b = screen.y / (TILE_H * 0.5);
    Vec2::new((a + b) * 0.5, (b - a) * 0.5)
}

/// Camera clamp extents that contain the terrain diamonds, in world pixels.
pub fn map_half_extents() -> Vec2 {
    Vec2::new(
        MAP_HALF as f32 * TILE_W + TILE_W,
        MAP_HALF as f32 * TILE_H + TILE_H,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_roundtrips() {
        for (x, z) in [(0.0, 0.0), (3.0, -2.0), (-8.5, 4.25), (12.0, 12.0)] {
            let grid = screen_to_grid(grid_to_screen(x, z));
            assert!((grid.x - x).abs() < 1e-4, "{grid:?} vs {x}");
            assert!((grid.y - z).abs() < 1e-4, "{grid:?} vs {z}");
        }
    }
}
