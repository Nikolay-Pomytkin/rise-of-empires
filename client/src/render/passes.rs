//! One pass for everything a camera draws, and none to copy the map.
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
//! let go at its end. And the map's camera draws straight into the picture
//! that is its target ([`super::resolution`]), where the engine has it draw
//! into one of its own and copies that over. Every pixel comes out as it did.

use bevy::core_pipeline::core_2d::{
    main_opaque_pass_2d, main_transparent_pass_2d, AlphaMask2d, Opaque2d, Transparent2d,
};
use bevy::core_pipeline::upscaling::upscaling;
use bevy::core_pipeline::{Core2d, Core2dSystems};
use bevy::ecs::schedule::ScheduleCleanupPolicy;
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::render_phase::{ViewBinnedRenderPhases, ViewSortedRenderPhases};
use bevy::render::render_resource::{RenderPassDescriptor, StoreOp};
use bevy::render::renderer::{RenderContext, ViewQuery};
use bevy::render::sync_world::RenderEntity;
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture, ViewTarget};
use bevy::render::{Extract, ExtractSchedule, RenderApp};

use super::MapCamera;

pub struct PassesPlugin;

impl Plugin for PassesPlugin {
    fn build(&self, app: &mut App) {
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(ExtractSchedule, tell_which_camera_draws_the_map);
        }
    }

    /// Puts the one pass in the place of the engine's two, once it has added
    /// them, and leaves out its copy where there is nothing to copy.
    fn finish(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        let only_it = ScheduleCleanupPolicy::RemoveSystemsOnly;
        let first = render.remove_systems_in_set(Core2d, main_opaque_pass_2d, only_it);
        let second = render.remove_systems_in_set(Core2d, main_transparent_pass_2d, only_it);
        let copy = render.remove_systems_in_set(Core2d, upscaling, only_it);
        if !matches!((&first, &second, &copy), (Ok(1), Ok(1), Ok(1))) {
            warn!("The engine's 2D passes are not where they were: {first:?} {second:?} {copy:?}");
        }
        render.add_systems(
            Core2d,
            (
                main_pass_2d.in_set(Core2dSystems::MainPass),
                upscaling
                    .after(Core2dSystems::PostProcess)
                    .run_if(not(is_drawn_straight)),
            ),
        );
    }
}

fn tell_which_camera_draws_the_map(
    mut commands: Commands,
    cameras: Extract<Query<RenderEntity, With<MapCamera>>>,
) {
    for camera in &cameras {
        commands.entity(camera).insert(MapCamera);
    }
}

/// Whether the view draws straight into its target, so that there is nothing
/// to copy at the end. The map's does, since nothing else works on its picture
/// after the pass. Only while the picture takes on another size it may not fit
/// for a frame, and then the copy stretches one over the other.
fn is_drawn_straight(view: ViewQuery<(Has<MapCamera>, &ViewTarget)>) -> bool {
    let (is_map, target) = view.into_inner();
    is_map && fits(target)
}

/// Whether what the engine would draw into is just like the view's target.
fn fits(target: &ViewTarget) -> bool {
    let own = target.main_texture().size();
    target.sampled_main_texture().is_none()
        && target.out_texture_view_format() == Some(target.main_texture_format())
        && target.out_texture().map(|out| out.texture().size()) == Some(own)
}

/// The engine's `main_opaque_pass_2d` and `main_transparent_pass_2d` in one.
fn main_pass_2d(
    world: &World,
    view: ViewQuery<(
        &ExtractedCamera,
        &ExtractedView,
        &ViewTarget,
        &ViewDepthStencilTexture,
        Has<MapCamera>,
    )>,
    clear: Res<ClearColor>,
    solid: Res<ViewBinnedRenderPhases<Opaque2d>>,
    cut_out: Res<ViewBinnedRenderPhases<AlphaMask2d>>,
    see_through: Res<ViewSortedRenderPhases<Transparent2d>>,
    mut context: RenderContext,
) {
    let entity = view.entity();
    let (camera, view, target, depth, is_map) = view.into_inner();
    let view = &view.retained_view_entity;
    let color = if is_map && fits(target) {
        let color = match camera.clear_color {
            ClearColorConfig::Default => Some(clear.0),
            ClearColorConfig::Custom(color) => Some(color),
            ClearColorConfig::None => None,
        };
        target.out_texture_color_attachment(color.map(LinearRgba::from))
    } else {
        Some(target.get_color_attachment())
    };
    // Begun even with nothing to draw, since it also wipes the picture.
    let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("main_pass_2d"),
        color_attachments: &[color],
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
    use bevy::ecs::schedule::ScheduleLabel;
    use bevy::render::extract_plugin::ExtractPlugin;
    use bevy::render::sync_world::SyncToRenderWorld;
    use bevy::render::{Render, RenderSystems};

    use super::*;

    fn interface() {}

    fn effects() {}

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
                interface.after(Core2dSystems::MainPass).before(upscaling),
                effects.in_set(Core2dSystems::PostProcess),
                upscaling.after(Core2dSystems::PostProcess),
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
        let first = IntoSystem::into_system(main_pass_2d).system_type();
        let last = IntoSystem::into_system(upscaling).system_type();
        assert_eq!(order.len(), 4);
        assert_eq!((order[0], order[3]), (first, last));
    }

    #[test]
    fn the_engine_is_told_which_camera_draws_the_map() {
        let mut app = App::new();
        app.add_plugins(ExtractPlugin::<RenderApp>::new(
            |_, _| {},
            Render::base_schedule,
            Render.intern(),
            RenderSystems::ExtractCommands.intern(),
            RenderSystems::PostCleanup.intern(),
        ));
        app.sub_app_mut(RenderApp).update_schedule = Some(Render.intern());
        app.add_plugins(PassesPlugin);
        let camera = SyncToRenderWorld::default;
        let map = app.world_mut().spawn((MapCamera, camera())).id();
        let main = app.world_mut().spawn(camera()).id();
        app.update();
        let is_map = |camera| {
            let twin = app.world().get::<RenderEntity>(camera).unwrap().id();
            let render = app.sub_app(RenderApp).world();
            render.get::<MapCamera>(twin).is_some()
        };
        assert!(is_map(map) && !is_map(main));
    }
}
