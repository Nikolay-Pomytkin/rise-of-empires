//! Ripe and cut fields share an exact crop. Replace the grain in swaths on
//! the existing sprite, with the same cut on its owner's paint.
use bevy::ecs::system::SystemParam;
use bevy::mesh::{MeshTag, MeshVertexBufferLayoutRef};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{Material2dKey, Material2dPipeline};

use super::{sunlight, ArtSprite};

#[derive(Asset, Reflect, AsBindGroup, Clone)]
#[bind_group_data(Pass)]
pub(crate) struct Harvest {
    #[texture(100)]
    #[sampler(101)]
    cut: Option<Handle<Image>>,
    #[uniform(102)]
    field: Vec4,
    team: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) struct Pass(bool);

impl From<&Harvest> for Pass {
    fn from(material: &Harvest) -> Self {
        Self(material.team)
    }
}

impl MaterialExtension2d for Harvest {
    fn fragment_shader() -> Option<ShaderRef> {
        Some("shaders/harvest.wesl".into())
    }

    fn specialize(
        _: &Material2dPipeline,
        desc: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.0 {
            sunlight::preserve_color(desc);
        }
        Ok(())
    }
}

#[derive(SystemParam)]
pub(crate) struct Reaping<'w, 's> {
    materials: ResMut<'w, Assets<Harvest>>,
    tags: Query<'w, 's, (&'static mut MeshTag, &'static SpriteMaterial<Harvest>)>,
}

impl Reaping<'_, '_> {
    // Install both materials when the field spawns. Changing the material
    // type of a visible sprite can draw another mesh for a frame. Outside
    // harvest a zero tag draws just the regular crop, even on a slow load.
    pub(crate) fn show<'a>(
        &mut self,
        commands: &mut Commands,
        root: Entity,
        team: Option<Entity>,
        progress: Option<f32>,
        harvested: impl FnOnce() -> Option<&'a ArtSprite>,
    ) -> bool {
        let layers = std::iter::once(root).chain(team);
        let bound = self
            .tags
            .get(root)
            .ok()
            .and_then(|(_, handle)| self.materials.get(&handle.0))
            .is_some_and(|material| material.cut.is_some());
        let look = if bound { None } else { harvested() };
        let changing = progress.is_some() && look.is_some() && self.tags.contains(root);
        let value = if bound || look.is_some() {
            (progress.unwrap_or_default().clamp(0., 1.) * 65535.).round() as u32
        } else {
            0
        };
        for layer in layers {
            let existing = self.tags.get_mut(layer);
            if let Ok((mut tag, _)) = existing {
                if tag.value != value {
                    tag.value = value;
                }
                if look.is_none() {
                    continue;
                }
            }
            let team = layer != root;
            let cut = look.and_then(|art| {
                if team {
                    art.layers.team.clone()
                } else {
                    Some(art.layers.base.clone())
                }
            });
            let field = look.map_or(Vec4::ZERO, |art| {
                let origin = Vec2::splat(0.5) + art.anchor.0 * Vec2::new(1., -1.);
                let size = art.size / art.footprint;
                Vec4::new(origin.x, origin.y, size.x, size.y)
            });
            let material = self.materials.add(Harvest { cut, field, team });
            commands
                .entity(layer)
                .insert((MeshTag::new(value), SpriteMaterial(material)));
        }
        changing
    }
}
