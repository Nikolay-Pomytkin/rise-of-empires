//! What the meshes are bound by, kept from one frame to the next.
//!
//! Before each frame the engine binds the meshes' instance data anew, with the
//! metadata of every mesh there is (`prepare_mesh2d_bind_group`), though the
//! buffers behind them are nearly always the ones of the last frame. A browser
//! pays for that several times over: WebGL2 keeps each mesh's metadata in a
//! buffer of its own, so late in a match that is hundreds of bindings to make,
//! to tell from the last frame's as each thing is drawn, and to throw away.
//! [`keep_bindings`] takes that system's place there and makes only those
//! whose buffers changed.
//!
//! To go back to the engine's, take out [`BindingsPlugin`].

use std::collections::{HashMap, HashSet};
use std::ops::Deref;

use bevy::ecs::schedule::ScheduleCleanupPolicy;
use bevy::prelude::*;
use bevy::render::batching::no_gpu_preprocessing::BatchedInstanceBuffer;
use bevy::render::mesh::allocator::{MeshAllocator, MeshSlabId};
use bevy::render::mesh::MeshMetadataFallbackBuffer;
use bevy::render::render_resource::{
    BindGroupEntries, BindingResource, Buffer, BufferId, PipelineCache,
};
use bevy::render::renderer::RenderDevice;
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::sprite_render::{
    prepare_mesh2d_bind_group, Mesh2dBindGroup, Mesh2dPipeline, Mesh2dUniform,
};

pub(super) struct BindingsPlugin;

impl Plugin for BindingsPlugin {
    fn build(&self, app: &mut App) {
        if !cfg!(target_arch = "wasm32") {
            return;
        }
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        let taken_out = render_app.remove_systems_in_set(
            Render,
            prepare_mesh2d_bind_group,
            ScheduleCleanupPolicy::RemoveSystemsOnly,
        );
        // Without the engine's there is nothing to stand in for. With both,
        // the engine's would undo this one's work, and all is as it was.
        if !matches!(taken_out, Ok(1)) {
            warn!("The engine's mesh bindings are not where they were: {taken_out:?}");
            return;
        }
        render_app.init_resource::<BoundTo>().add_systems(
            Render,
            keep_bindings.in_set(RenderSystems::PrepareBindGroups),
        );
    }
}

/// The graphics library's own buffer, which the instance data is bound by.
type RawBuffer = <Buffer as Deref>::Target;

/// The buffers that the bindings there are were made from.
#[derive(Resource, Default)]
struct BoundTo {
    instances: Option<RawBuffer>,
    metadata: HashMap<MeshSlabId, BufferId>,
}

/// The engine's `prepare_mesh2d_bind_group`, for what changed only.
#[allow(clippy::too_many_arguments)]
fn keep_bindings(
    pipeline: Res<Mesh2dPipeline>,
    device: Res<RenderDevice>,
    layouts: Res<PipelineCache>,
    instances: Res<BatchedInstanceBuffer<Mesh2dUniform>>,
    meshes: Res<MeshAllocator>,
    fallback: Res<MeshMetadataFallbackBuffer>,
    mut bindings: ResMut<Mesh2dBindGroup>,
    mut bound: ResMut<BoundTo>,
) {
    let Some(instances) = instances.instance_data_binding() else {
        return;
    };
    let raw = match &instances {
        BindingResource::Buffer(binding) => Some(binding.buffer),
        _ => None,
    };
    // It grew, and is another buffer now.
    if raw.is_none() || bound.instances.as_ref() != raw {
        bindings.value.clear();
        bound.metadata.clear();
        bound.instances = raw.cloned();
    }
    let mut slabs = 0;
    for slab in meshes.metadata_slabs() {
        slabs += 1;
        let metadata = meshes.buffer_for_slab(slab).unwrap_or(&fallback.buffer);
        if bound.metadata.get(&slab) == Some(&metadata.id()) {
            continue;
        }
        bound.metadata.insert(slab, metadata.id());
        let binding = device.create_bind_group(
            "mesh2d_bind_group",
            &layouts.get_bind_group_layout(&pipeline.mesh_layout),
            &BindGroupEntries::with_indices((
                (0, instances.clone()),
                (1, metadata.as_entire_binding()),
            )),
        );
        bindings.value.insert(slab, binding);
    }
    // Let go of the meshes that are gone, with their buffers.
    if bindings.value.len() > slabs {
        let there: HashSet<_> = meshes.metadata_slabs().collect();
        bindings.value.retain(|slab, _| there.contains(slab));
        bound.metadata.retain(|slab, _| there.contains(slab));
    }
}
