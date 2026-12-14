//! The scenery setting (`Settings::scenery`): what the map draws beyond what
//! play needs, and what it costs.
//!
//! - Ground details scattered over the land ([`super::doodads`]).
//! - The ground textures sampled twice, so their repeat doesn't show, and
//!   the sand wet along the waterline (`land.wesl`).
//! - Surf rolling in along the coasts (`water.wesl`).
//! - A colour grade and darker corners for the whole map (`grade.wesl`): a
//!   touch more saturation and contrast, warmer highlights and cooler
//!   shadows. Bevy grades only exposure and saturation in a 2D camera's
//!   shaders, so the grade is drawn instead where the map is drawn into a
//!   picture and stretched over the window ([`super::resolution`]): with
//!   the setting on, the map always goes through that picture, which costs
//!   one more pass over the screen. Prototype lighting reuses that same
//!   pass; with lighting off the extra uniforms stay zero and the grade is
//!   unchanged.
//!
//! Terrain and details are made with the setting as it is when a match
//! starts; [`apply_scenery`] follows it when it changes during a match.

use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};

use super::doodads::Doodads;
use super::{LandMaterial, WaterMaterial};
use crate::settings::Settings;

pub struct SceneryPlugin;

impl Plugin for SceneryPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<GradeMaterial>::default())
            .add_systems(Update, apply_scenery);
    }
}

/// 1 for on, 0 for off, as the shaders take it.
pub fn scenery_flag(on: bool) -> f32 {
    if on {
        1.0
    } else {
        0.0
    }
}

/// How many lamps `grade.wesl` can hold. The street, crowd repeat included,
/// fits; anything past this is left unlit rather than growing the uniform.
pub(in crate::render) const GRADE_LAMPS: usize = 64;

/// The picture of the map, stretched over the window and graded
/// (`assets/shaders/grade.wesl`).
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct GradeMaterial {
    /// (1 to grade, else 0; unused; unused; unused).
    #[uniform(0)]
    pub params: Vec4,
    #[texture(1)]
    #[sampler(2)]
    pub picture: Handle<Image>,
    /// (mode 0 off / 1 dusk / 2 cycle, sun elevation sine, lamp gain, count).
    /// Zero while prototype lighting is off, so the shader skips that work.
    #[uniform(3)]
    pub light: Vec4,
    /// Lamp centers in world pixels: (x, y, height above the ground, 1).
    #[uniform(4)]
    pub lamps: [Vec4; GRADE_LAMPS],
}

impl GradeMaterial {
    pub(in crate::render) fn new(picture: Handle<Image>, grade: f32) -> Self {
        Self {
            params: Vec4::new(grade, 0.0, 0.0, 0.0),
            picture,
            light: Vec4::ZERO,
            lamps: [Vec4::ZERO; GRADE_LAMPS],
        }
    }
}

impl Material2d for GradeMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/grade.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Opaque
    }
}

/// Follow the scenery setting when it changes: the terrain's shaders, the
/// grade, and whether the ground details show. (Whether the map goes through
/// the graded picture is up to `apply_render_scale`.)
#[allow(clippy::too_many_arguments)]
pub fn apply_scenery(
    settings: Res<Settings>,
    mut shown: Local<Option<bool>>,
    mut land: ResMut<Assets<LandMaterial>>,
    mut water: ResMut<Assets<WaterMaterial>>,
    mut grades: ResMut<Assets<GradeMaterial>>,
    mut doodads: Query<&mut Visibility, With<Doodads>>,
) {
    let on = settings.scenery;
    if *shown == Some(on) {
        return;
    }
    *shown = Some(on);
    let flag = scenery_flag(on);
    // Only those that differ, so the rest aren't uploaded again.
    let ids: Vec<_> = land
        .iter()
        .filter(|(_, m)| m.look.x != flag)
        .map(|(id, _)| id)
        .collect();
    for id in ids {
        if let Some(mut material) = land.get_mut(id) {
            material.look.x = flag;
        }
    }
    let ids: Vec<_> = water
        .iter()
        .filter(|(_, m)| m.params.z != flag)
        .map(|(id, _)| id)
        .collect();
    for id in ids {
        if let Some(mut material) = water.get_mut(id) {
            material.params.z = flag;
        }
    }
    let ids: Vec<_> = grades
        .iter()
        .filter(|(_, m)| m.params.x != flag)
        .map(|(id, _)| id)
        .collect();
    for id in ids {
        if let Some(mut material) = grades.get_mut(id) {
            material.params.x = flag;
        }
    }
    let visibility = if on {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut shown in &mut doodads {
        if *shown != visibility {
            *shown = visibility;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_is_one_or_zero() {
        assert_eq!(scenery_flag(true), 1.0);
        assert_eq!(scenery_flag(false), 0.0);
    }
}
