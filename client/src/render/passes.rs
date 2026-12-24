//! The passes a view is drawn in, without the trips to memory nobody needs.
//!
//! The engine draws a 2D camera in two passes: one for what has no
//! see-through parts, then one for everything else over it. The map has
//! only the second kind. So the first pass did no more than wipe the picture
//! and a depth for each of its pixels, and send both to memory, from where
//! the second fetched them again. At its end the depth went back to memory
//! once more, where nothing ever looks at it. On most graphics chips these
//! trips cost more than the wiping.
//!
//! Here a view with nothing for the first pass goes without it, since the
//! second wipes the picture itself if it comes first, and the depth is let go
//! when the last thing is drawn. Every pixel comes out as it did.

use bevy::core_pipeline::core_2d::{
    main_opaque_pass_2d, main_transparent_pass_2d, AlphaMask2d, Opaque2d, Transparent2d,
};
use bevy::core_pipeline::{Core2d, Core2dSystems};
use bevy::ecs::schedule::ScheduleCleanupPolicy;
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::render_phase::{ViewBinnedRenderPhases, ViewSortedRenderPhases};
use bevy::render::render_resource::{RenderPassDescriptor, StoreOp};
use bevy::render::renderer::{RenderContext, ViewQuery};
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture, ViewTarget};
use bevy::render::RenderApp;

pub struct PassesPlugin;

impl Plugin for PassesPlugin {
    fn build(&self, _: &mut App) {}

    /// Puts these passes in the place of the engine's, once it has added
    /// them.
    fn finish(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        let only_it = ScheduleCleanupPolicy::RemoveSystemsOnly;
        let first = render.remove_systems_in_set(Core2d, main_opaque_pass_2d, only_it);
        let second = render.remove_systems_in_set(Core2d, main_transparent_pass_2d, only_it);
        if !matches!((&first, &second), (Ok(1), Ok(1))) {
            warn!("The engine's 2D passes are not where they were: {first:?}, {second:?}");
        }
        render.add_systems(
            Core2d,
            (main_opaque_pass_2d.run_if(first_pass_is_due), second_pass)
                .chain()
                .in_set(Core2dSystems::MainPass),
        );
    }
}

/// Whether the view being drawn has anything for the first pass, or nothing
/// for the second, which then isn't there to wipe the picture.
fn first_pass_is_due(
    view: ViewQuery<&ExtractedView>,
    opaque: Res<ViewBinnedRenderPhases<Opaque2d>>,
    masked: Res<ViewBinnedRenderPhases<AlphaMask2d>>,
    rest: Res<ViewSortedRenderPhases<Transparent2d>>,
) -> bool {
    let view = view.into_inner().retained_view_entity;
    opaque.get(&view).is_some_and(|phase| !phase.is_empty())
        || masked.get(&view).is_some_and(|phase| !phase.is_empty())
        || rest.get(&view).is_none_or(|phase| phase.items.is_empty())
}

/// The engine's `main_transparent_pass_2d`, but for the depth: the pass needs
/// one while it lasts, and nothing does after it.
fn second_pass(
    world: &World,
    view: ViewQuery<(
        &ExtractedCamera,
        &ExtractedView,
        &ViewTarget,
        &ViewDepthStencilTexture,
    )>,
    phases: Res<ViewSortedRenderPhases<Transparent2d>>,
    mut context: RenderContext,
) {
    let entity = view.entity();
    let (camera, view, target, depth) = view.into_inner();
    let Some(phase) = phases
        .get(&view.retained_view_entity)
        .filter(|phase| !phase.items.is_empty())
    else {
        return;
    };
    let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("main_transparent_pass_2d"),
        color_attachments: &[Some(target.get_color_attachment())],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Discard)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    if let Some(viewport) = camera.viewport.as_ref() {
        pass.set_camera_viewport(viewport);
    }
    if let Err(err) = phase.render(&mut pass, world, entity) {
        error!("The map could not be drawn: {err:?}");
    }
}

#[cfg(test)]
mod tests {
    use bevy::app::SubApp;
    use bevy::core_pipeline::core_2d::{BatchSetKey2d, Opaque2dBinKey};
    use bevy::ecs::schedule::Schedules;
    use bevy::math::FloatOrd;
    use bevy::render::batching::gpu_preprocessing::GpuPreprocessingMode;
    use bevy::render::render_phase::{
        BinnedRenderPhaseType, Draw, DrawError, DrawFunctions, InputUniformIndex,
        PhaseItemExtraIndex, TrackedRenderPass,
    };
    use bevy::render::render_resource::{CachedRenderPipelineId, TextureFormat};
    use bevy::render::renderer::CurrentView;
    use bevy::render::sync_world::MainEntity;
    use bevy::render::view::RetainedViewEntity;

    use super::*;

    struct Nothing;

    impl Draw<Transparent2d> for Nothing {
        fn draw<'w>(
            &mut self,
            _: &'w World,
            _: &mut TrackedRenderPass<'w>,
            _: Entity,
            _: &Transparent2d,
        ) -> Result<(), DrawError> {
            Ok(())
        }
    }

    fn interface() {}

    /// The engine's schedule for a 2D camera, with what matters here.
    fn app() -> App {
        let mut render = SubApp::new();
        render
            .world_mut()
            .resource_mut::<Schedules>()
            .insert(Core2d::base_schedule());
        render.add_systems(
            Core2d,
            (
                (main_opaque_pass_2d, main_transparent_pass_2d)
                    .chain()
                    .in_set(Core2dSystems::MainPass),
                interface.after(Core2dSystems::MainPass),
            ),
        );
        let mut app = App::new();
        app.insert_sub_app(RenderApp, render);
        app
    }

    #[test]
    fn the_passes_take_the_place_of_the_engine_s() {
        let mut app = app();
        app.add_plugins(PassesPlugin);
        app.finish();
        let world = app.sub_app_mut(RenderApp).world_mut();
        let order = world.schedule_scope(Core2d, |world, schedule| {
            schedule.initialize(world).unwrap();
            let systems = schedule.systems().unwrap();
            systems
                .map(|(_, system)| system.system_type())
                .collect::<Vec<_>>()
        });
        let kinds = [
            IntoSystem::into_system(main_opaque_pass_2d).system_type(),
            IntoSystem::into_system(second_pass).system_type(),
            IntoSystem::into_system(interface).system_type(),
        ];
        assert_eq!(order, kinds);
    }

    #[test]
    fn the_first_pass_is_left_out_only_where_the_second_wipes_the_picture() {
        let mut world = World::new();
        let camera = world.spawn_empty().id();
        let view = RetainedViewEntity {
            main_entity: MainEntity::from(camera),
            auxiliary_entity: None,
            subview_index: 0,
        };
        world.entity_mut(camera).insert(ExtractedView {
            retained_view_entity: view,
            clip_from_view: Mat4::IDENTITY,
            world_from_view: GlobalTransform::IDENTITY,
            clip_from_world: None,
            target_format: TextureFormat::Rgba8UnormSrgb,
            viewport: UVec4::new(0, 0, 640, 360),
            color_grading: default(),
            invert_culling: false,
        });
        world.insert_resource(CurrentView(camera));
        world.init_resource::<ViewBinnedRenderPhases<Opaque2d>>();
        world.init_resource::<ViewBinnedRenderPhases<AlphaMask2d>>();
        world.init_resource::<ViewSortedRenderPhases<Transparent2d>>();
        let mut due = IntoSystem::into_system(first_pass_is_due);
        due.initialize(&mut world);

        // An empty view, as in the menus: something has to wipe it.
        assert!(due.run((), &mut world).unwrap());
        world
            .resource_mut::<ViewSortedRenderPhases<Transparent2d>>()
            .prepare_for_new_frame(view);
        assert!(due.run((), &mut world).unwrap());

        // The map.
        let draws = DrawFunctions::<Transparent2d>::default();
        let thing = Transparent2d {
            sort_key: FloatOrd(0.0),
            entity: (camera, MainEntity::from(camera)),
            pipeline: CachedRenderPipelineId::INVALID,
            draw_function: draws.write().add(Nothing),
            batch_range: 0..1,
            extracted_index: 0,
            extra_index: PhaseItemExtraIndex::None,
            indexed: true,
        };
        world
            .resource_mut::<ViewSortedRenderPhases<Transparent2d>>()
            .get_mut(&view)
            .unwrap()
            .add_retained(thing);
        assert!(!due.run((), &mut world).unwrap());

        // The map as a picture over the window is of the first kind.
        world
            .resource_mut::<ViewBinnedRenderPhases<Opaque2d>>()
            .prepare_for_new_frame(view, GpuPreprocessingMode::None);
        assert!(!due.run((), &mut world).unwrap());
        world
            .resource_mut::<ViewBinnedRenderPhases<Opaque2d>>()
            .get_mut(&view)
            .unwrap()
            .add(
                BatchSetKey2d { indexed: true },
                Opaque2dBinKey {
                    pipeline: CachedRenderPipelineId::INVALID,
                    draw_function: draws.write().add(Nothing),
                    asset_id: AssetId::<Mesh>::default().untyped(),
                    material_bind_group_index: None,
                },
                (camera, MainEntity::from(camera)),
                InputUniformIndex::default(),
                BinnedRenderPhaseType::UnbatchableMesh,
            );
        assert!(due.run((), &mut world).unwrap());
    }
}
