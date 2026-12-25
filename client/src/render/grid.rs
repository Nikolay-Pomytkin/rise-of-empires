//! Draw-order constants.
//!
//! Higher Z renders in front. Terrain sits at 0. Buildings, resource nodes
//! and units share the `OBJECTS` layer, offset by grid depth so that whatever
//! is closer to the camera (lower on screen) draws in front.

/// Z-layer constants for consistent ordering.
pub mod layers {
    pub const GROUND: f32 = 0.0;
    /// Small details lying on the ground (`render::doodads`): over the
    /// terrain, under roads, fields and everything else.
    pub const DOODADS: f32 = 0.1;
    /// Roads lie on the terrain, under fields and everything else.
    pub const ROADS: f32 = 0.25;
    /// Farm fields lie flat on the ground: above the terrain, under borders,
    /// selection rings and everything standing up (so farmers in the back
    /// of a field still show).
    pub const FIELDS: f32 = 0.5;
    /// Selection rings lie on the ground, under every object.
    pub const GROUND_DECAL: f32 = 1.0;
    pub const OBJECTS: f32 = 5.0;
    /// Silhouettes of units behind buildings, trees and peaks: above every
    /// object, under the fog.
    pub const SILHOUETTE: f32 = 7.0;
    /// Aircraft fly over all of it (`crate::aircraft`).
    pub const AIRCRAFT: f32 = 7.5;
    /// Fog of war covers the ground and everything standing on it.
    pub const FOG: f32 = 8.0;
    /// A finished wonder's top, where the land behind it is fogged: every
    /// player sees a finished wonder, but only the ground right round it.
    pub const ABOVE_FOG: f32 = 8.5;
    /// Health bars float above everything in the world.
    pub const OVERLAY: f32 = 9.0;
    pub const PLACEMENT_GHOST: f32 = 10.0;

    /// Depth bias per grid step toward the back of the map. Small enough
    /// that objects anywhere on the map stay between the ground decals and
    /// the fog (see the test below).
    pub const DEPTH_PER_TILE: f32 = 0.003;
}

#[cfg(test)]
mod tests {
    use super::layers::*;

    #[test]
    fn objects_stay_between_ground_and_fog_across_the_whole_map() {
        // x + z runs from -2 * half to 2 * half, plus a tile of slack.
        let reach = 2.0 * sim::WORLD_HALF_EXTENT + 1.0;
        let nearest = OBJECTS - reach * DEPTH_PER_TILE;
        let farthest = OBJECTS + reach * DEPTH_PER_TILE;
        assert!(nearest > GROUND_DECAL, "{nearest}");
        assert!(farthest < FOG, "{farthest}");
    }
}
