//! Draw-order constants.
//!
//! Higher Z renders in front. Terrain sits at 0. Entities add a small bias
//! from their grid coordinate so units closer to the camera overlap correctly.

/// Z-layer constants for consistent ordering.
pub mod layers {
    pub const GROUND: f32 = 0.0;
    pub const GRID_LINES: f32 = 1.0;
    pub const RESOURCES: f32 = 2.0;
    pub const BUILDINGS: f32 = 4.0;
    pub const UNITS_BASE: f32 = 6.0;
    pub const UNITS_MAX: f32 = 8.0;
    pub const SELECTION: f32 = 9.0;
    pub const PLACEMENT_GHOST: f32 = 10.0;
}
