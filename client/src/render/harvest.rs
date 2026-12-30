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
    cut: Handle<Image>,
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
    tags: Query<'w, 's, &'static mut MeshTag, With<SpriteMaterial<Harvest>>>,
}

impl Reaping<'_, '_> {
    // A material lives exactly as long as its ripe sprite. Only the per-instance
    // tag changes each frame, so the textures can stay bound through the cut.
    pub(crate) fn show<'a>(
        &mut self,
        commands: &mut Commands,
        root: Entity,
        team: Option<Entity>,
        progress: Option<f32>,
        harvested: impl FnOnce() -> Option<&'a ArtSprite>,
    ) {
        let layers = std::iter::once(root).chain(team);
        let Some(progress) = progress else {
            for layer in layers {
                if self.tags.contains(layer) {
                    commands
                        .entity(layer)
                        .remove::<(SpriteMaterial<Harvest>, MeshTag)>();
                }
            }
            return;
        };
        let value = (progress.clamp(0., 1.) * 65535.).round() as u32;
        if self.tags.contains(root) {
            for layer in layers {
                if let Ok(mut tag) = self.tags.get_mut(layer) {
                    if tag.value != value {
                        tag.value = value;
                    }
                }
            }
            return;
        }
        // Resolve culture and era only on entry or while the cut is loading.
        let Some(look) = harvested() else { return };
        let origin = Vec2::splat(0.5) + look.anchor.0 * Vec2::new(1., -1.);
        let size = look.size / look.footprint;
        let field = Vec4::new(origin.x, origin.y, size.x, size.y);
        let mut bind = |entity: Entity, cut: &Handle<Image>, team| {
            let material = self.materials.add(Harvest {
                cut: cut.clone(),
                field,
                team,
            });
            commands
                .entity(entity)
                .remove::<SpriteMaterial<sunlight::PreserveColor>>()
                .insert((MeshTag::new(value), SpriteMaterial(material)));
        };
        bind(root, &look.layers.base, false);
        if let (Some(team), Some(mask)) = (team, &look.layers.team) {
            bind(team, mask, true);
        }
    }
}
