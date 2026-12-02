//! Moving water: the material the terrain's water meshes are drawn with
//! (`assets/shaders/water.wgsl`). Two copies of the ripple texture drift
//! across each other, so the sea rolls and glints; the terrain's vertex
//! colours still give it its depth and biome tint.

use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<WaterMaterial>::default());
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct WaterMaterial {
    /// The near-white ripple texture (`water.png`), repeating.
    #[texture(0)]
    #[sampler(1)]
    pub ripples: Handle<Image>,
}

impl Material2d for WaterMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/water.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}
