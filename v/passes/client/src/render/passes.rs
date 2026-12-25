//! One pass for everything a camera draws.
//!
//! The engine draws a 2D camera in two passes, first what has no see-through
//! parts and then the rest over it. A graphics chip works on a pass in its
//! own small, fast memory and carries the whole picture out to the slow one
//! at the end. So between the two the picture went out and came straight back
//! in, with a depth for every pixel beside it, and after the second that depth
//! went out once more, where nothing ever looks at it. Drawing the map, which
//! is all of the second kind, the first pass did nothing else.
//!
//! Here both kinds are drawn in one pass, in the same order, and the depth is
//! let go at its end. Every pixel comes out as it did.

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

    /// Puts the one pass in the place of the engine's two, once it has added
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
        render.add_systems(Core2d, main_pass_2d.in_set(Core2dSystems::MainPass));
    }
}

/// The engine's `main_opaque_pass_2d` and `main_transparent_pass_2d` in one.
fn main_pass_2d(
    world: &World,
    view: ViewQuery<(
        &ExtractedCamera,
        &ExtractedView,
        &ViewTarget,
        &ViewDepthStencilTexture,
    )>,
    solid: Res<ViewBinnedRenderPhases<Opaque2d>>,
    cut_out: Res<ViewBinnedRenderPhases<AlphaMask2d>>,
    see_through: Res<ViewSortedRenderPhases<Transparent2d>>,
    mut context: RenderContext,
) {
    let entity = view.entity();
    let (camera, view, target, depth) = view.into_inner();
    let view = &view.retained_view_entity;
    // Begun even with nothing to draw, since it also wipes the picture.
    let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("main_pass_2d"),
        color_attachments: &[Some(target.get_color_attachment())],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Discard)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    if let Some(viewport) = camera.viewport.as_ref() {
        pass.set_camera_viewport(viewport);
    }
    let drawn = [
        solid
            .get(view)
            .filter(|phase| !phase.is_empty())
            .map(|phase| phase.render(&mut pass, world, entity)),
        cut_out
            .get(view)
            .filter(|phase| !phase.is_empty())
            .map(|phase| phase.render(&mut pass, world, entity)),
        see_through
            .get(view)
            .filter(|phase| !phase.items.is_empty())
            .map(|phase| phase.render(&mut pass, world, entity)),
    ];
    for error in drawn.into_iter().flatten().filter_map(Result::err) {
        error!("Part of the picture could not be drawn: {error:?}");
    }
}

#[cfg(test)]
mod tests {
    use bevy::app::SubApp;
    use bevy::ecs::schedule::Schedules;

    use super::*;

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
    fn one_pass_takes_the_place_of_the_engine_s_two() {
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
        assert_eq!(
            order,
            [
                IntoSystem::into_system(main_pass_2d).system_type(),
                IntoSystem::into_system(interface).system_type(),
            ]
        );
    }
}
