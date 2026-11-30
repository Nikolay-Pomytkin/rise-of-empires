//! Draw-order constants.
//!
//! Higher Z renders in front. Terrain sits at 0. Buildings, resource nodes
//! and units share the `OBJECTS` layer, offset by grid depth so that whatever
//! is closer to the camera (lower on screen) draws in front.

/// Z-layer constants for consistent ordering.
pub mod layers {
    pub const GROUND: f32 = 0.0;
    /// Selection rings lie on the ground, under every object.
    pub const GROUND_DECAL: f32 = 1.0;
    pub const OBJECTS: f32 = 5.0;
    /// Health bars float above everything in the world.
    pub const OVERLAY: f32 = 9.0;
    pub const PLACEMENT_GHOST: f32 = 10.0;

    /// Depth bias per grid step toward the back of the map.
    pub const DEPTH_PER_TILE: f32 = 0.01;
}
