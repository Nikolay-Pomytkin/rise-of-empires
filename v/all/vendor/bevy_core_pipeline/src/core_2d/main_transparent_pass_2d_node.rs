use crate::core_2d::Transparent2d;
use bevy_ecs::prelude::*;
use bevy_log::error;
#[cfg(feature = "trace")]
use bevy_log::info_span;
use bevy_render::{
    camera::ExtractedCamera,
    diagnostic::RecordDiagnostics,
    render_phase::ViewSortedRenderPhases,
    render_resource::{RenderPassDescriptor, StoreOp},
    renderer::{RenderContext, ViewQuery},
    view::{ExtractedView, ViewDepthStencilTexture, ViewTarget},
};

pub fn main_transparent_pass_2d(
    world: &World,
    view: ViewQuery<(
        &ExtractedCamera,
        &ExtractedView,
        &ViewTarget,
        &ViewDepthStencilTexture,
    )>,
    transparent_phases: Res<ViewSortedRenderPhases<Transparent2d>>,
    mut ctx: RenderContext,
) {
    let view_entity = view.entity();
    let (camera, extracted_view, target, depth) = view.into_inner();

    let Some(transparent_phase) = transparent_phases.get(&extracted_view.retained_view_entity)
    else {
        return;
    };

    if transparent_phase.items.is_empty() {
        return;
    }

    #[cfg(feature = "trace")]
    let _span = info_span!("main_transparent_pass_2d").entered();

    if split_by_kind(world, view_entity, camera, target, depth, transparent_phase, &mut ctx) {
        return;
    }

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();

    let color_attachments = [Some(target.get_color_attachment())];
    // NOTE: For the transparent pass we load the depth buffer. There should be no
    // need to write to it, but store is set to `true` as a workaround for issue #3776,
    // https://github.com/bevyengine/bevy/issues/3776
    // so that wgpu does not clear the depth buffer.
    // As the opaque and alpha mask passes run first, opaque meshes can occlude
    // transparent ones.
    let depth_stencil_attachment = Some(depth.get_attachment(StoreOp::Store));

    {
        let mut render_pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("main_transparent_pass_2d"),
            color_attachments: &color_attachments,
            depth_stencil_attachment,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let pass_span = diagnostics.pass_span(&mut render_pass, "main_transparent_pass_2d");

        if let Some(viewport) = camera.viewport.as_ref() {
            render_pass.set_camera_viewport(viewport);
        }

        #[cfg(feature = "trace")]
        let _transparent_span = info_span!("transparent_main_pass_2d").entered();
        if let Err(err) = transparent_phase.render(&mut render_pass, world, view_entity) {
            error!("Error encountered while rendering the transparent 2D phase {err:?}");
        }

        pass_span.end(&mut render_pass);
    }

    // WebGL2 quirk: if ending with a render pass with a custom viewport, the viewport isn't
    // reset for the next render pass so add an empty render pass without a custom viewport
    #[cfg(all(feature = "webgl", target_arch = "wasm32", not(feature = "webgpu")))]
    if camera.viewport.is_some() {
        #[cfg(feature = "trace")]
        let _reset_viewport_pass_2d = info_span!("reset_viewport_pass_2d").entered();

        let _reset_pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("reset_viewport_pass_2d"),
            color_attachments: &[Some(target.get_color_attachment())],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    }
}

/// Measuring only: each run of things of one kind in a pass of its own, or
/// some kinds left out.
#[allow(clippy::too_many_arguments)]
fn split_by_kind(
    world: &World,
    view_entity: Entity,
    camera: &ExtractedCamera,
    target: &ViewTarget,
    depth: &ViewDepthStencilTexture,
    phase: &bevy_render::render_phase::SortedRenderPhase<Transparent2d>,
    ctx: &mut RenderContext,
) -> bool {
    use bevy_render::render_phase::PhaseItem;
    use bevy_render::{render_resource::PipelineCache, stamps};
    use core::sync::atomic::Ordering::Relaxed;
    if !stamps::ON.load(Relaxed) {
        return false;
    }
    let split = stamps::SPLIT.load(Relaxed);
    let skip = stamps::SKIP.load(Relaxed);
    let cache = world.resource::<PipelineCache>();
    let mut known = bevy_platform::collections::HashMap::<usize, usize>::default();
    // The kind of every item: its shader, and for the ground which layer.
    let kinds: Vec<usize> = phase
        .items
        .values()
        .map(|item| {
            let pipeline = cache.get_render_pipeline_descriptor(item.pipeline);
            let shader = pipeline.fragment.as_ref().map(|f| &f.shader);
            let name = shader
                .and_then(|s| s.path())
                .map(|p| p.path().file_stem().unwrap().to_string_lossy().into_owned())
                .unwrap_or_else(|| "plain".into());
            let z = item.sort_key.0;
            let name = match (&*name, z) {
                ("land", z) if z < -0.004 => "land-sand".to_owned(),
                ("land", _) => "land-grass".to_owned(),
                ("sunlight", z) if z < 0.05 => "sunlight-low".to_owned(),
                _ => name,
            };
            let _ = &mut known;
            stamps::kind(&name)
        })
        .collect();
    {
        let mut counts = std::collections::BTreeMap::<usize, (u32, u32)>::new();
        for (item, kind) in phase.items.values().zip(&kinds) {
            let count = counts.entry(*kind).or_default();
            count.0 += 1;
            count.1 += u32::from(!item.batch_range().is_empty());
        }
        let names = stamps::KINDS.lock().unwrap();
        *stamps::COUNTS.lock().unwrap() =
            counts.into_iter().map(|(k, (n, d))| (names[k].clone(), n, d)).collect();
    }
    if !split && skip == 0 {
        return false;
    }
    let left_out = |kind: usize| skip & (1 << kind.min(63)) != 0;
    // Runs of one kind, and everything between the ground and the fog as one.
    let names = stamps::KINDS.lock().unwrap().clone();
    let group = |kind: usize| match &*names[kind] {
        n @ ("water" | "land-sand" | "land-grass" | "road" | "fog" | "sunlight-low") => n.to_owned(),
        _ if left_out(kind) => "".to_owned(),
        _ => "things".to_owned(),
    };
    let mut runs: Vec<(String, core::ops::Range<usize>)> = Vec::new();
    for (i, &kind) in kinds.iter().enumerate() {
        let name = if left_out(kind) { String::new() } else { group(kind) };
        match runs.last_mut() {
            Some((last, range)) if *last == name => range.end = i + 1,
            _ => runs.push((name, i..i + 1)),
        }
    }
    // Without the split, one pass draws all that isn't left out.
    let passes: Vec<(String, Vec<core::ops::Range<usize>>)> = if split {
        // A few things lie between the layers of the ground: not worth a pass.
        let mut out: Vec<(String, Vec<core::ops::Range<usize>>)> = Vec::new();
        for (name, range) in runs {
            if name.is_empty() {
                continue;
            }
            match out.last_mut() {
                Some((last, ranges)) if *last == name => ranges.push(range),
                _ => out.push((name, vec![range])),
            }
        }
        out
    } else {
        vec![(
            "main_transparent_pass_2d".to_owned(),
            runs.into_iter().filter(|(name, _)| !name.is_empty()).map(|(_, r)| r).collect(),
        )]
    };
    let device = world.resource::<bevy_render::renderer::RenderDevice>().wgpu_device().clone();
    for (name, ranges) in passes {
        let color_attachments = [Some(target.get_color_attachment())];
        let mut render_pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some(&name),
            color_attachments: &color_attachments,
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if let Some(viewport) = camera.viewport.as_ref() {
            render_pass.set_camera_viewport(viewport);
        }
        let counts = stamps::count(&device, render_pass.wgpu_pass(), &name);
        for range in ranges {
            if let Err(err) = phase.render_range(&mut render_pass, world, view_entity, range) {
                error!("Error encountered while rendering the transparent 2D phase {err:?}");
            }
        }
        if counts {
            render_pass.wgpu_pass().end_pipeline_statistics_query();
        }
    }
    true
}
