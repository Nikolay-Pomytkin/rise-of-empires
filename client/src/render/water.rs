//! The terrain's shader materials. Moving water (`assets/shaders/water.wgsl`):
//! two copies of the ripple texture drift across each other, so the sea
//! rolls and glints; the terrain's vertex colours still give it its depth
//! and biome tint; and lines of surf roll in toward the shore. And land
//! layers cut smoothly at the coast (`assets/shaders/land.wgsl`), the sand
//! darker where the waves wet it.
//!
//! With the scenery setting off ([`super::Scenery`]) the shaders skip the
//! surf, the wet sand and the second ground sample that hides a texture's
//! repeat: each material carries the setting in a uniform.

use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            Material2dPlugin::<WaterMaterial>::default(),
            Material2dPlugin::<LandMaterial>::default(),
        ));
    }
}

/// A land layer (sand or grass) cut against the coast field per pixel
/// (`assets/shaders/land.wgsl`), so coasts are smooth curves.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct LandMaterial {
    /// (texture repeat in tiles, map half side in tiles, coast-field value
    /// where the layer starts to show, value where it is fully shown).
    #[uniform(0)]
    pub params: Vec4,
    #[texture(1)]
    #[sampler(2)]
    pub ground: Handle<Image>,
    /// The coast field, one texel per tile ([`super::CoastField::image`]).
    #[texture(3)]
    #[sampler(4)]
    pub coast: Handle<Image>,
    /// How the cut-off wanders: (reach either way in coast-field units, the
    /// size of its broad wander in tiles, the reach of its fine raggedness,
    /// unused). Zero reach keeps it still.
    #[uniform(5)]
    pub wander: Vec4,
    /// (1 with the scenery setting on, else 0; how much the waves wet this
    /// layer: 1 for sand, 0 for grass; unused; unused).
    #[uniform(6)]
    pub look: Vec4,
}

impl Material2d for LandMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/land.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct WaterMaterial {
    /// The near-white ripple texture (`water.png`), repeating.
    #[texture(0)]
    #[sampler(1)]
    pub ripples: Handle<Image>,
    /// (texture repeat in tiles, map half side in tiles, 1 with the scenery
    /// setting on else 0, unused).
    #[uniform(2)]
    pub params: Vec4,
    /// The coast field, as for [`LandMaterial::coast`]: the surf runs
    /// along it.
    #[texture(3)]
    #[sampler(4)]
    pub coast: Handle<Image>,
}

impl Material2d for WaterMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/water.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}
