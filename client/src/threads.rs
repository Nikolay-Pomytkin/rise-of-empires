//! How the desktop game spreads a frame's work over the processor's cores.
//!
//! Left to itself the engine hands every system to a pool of threads, one
//! for nearly every core there is. But a frame is hundreds of systems, most
//! of them done sooner than a thread wakes up for them, and while the
//! positions of things are worked out every thread of the pool turns in
//! circles until the last one has finished. So each half of a frame keeps to
//! one thread, and the two halves go on side by side as before: the main
//! thread plays the match and works out the next picture while the render
//! thread draws the last one. The systems then also run in one order, the
//! one they have always had in the browser.
//!
//! What takes its time keeps threads of its own, as many as before: files
//! are read and pictures unpacked in the engine's pool for files, shaders
//! compiled in the one for long sums.

use bevy::app::{SubApp, TaskPoolOptions, TaskPoolPlugin, TaskPoolThreadAssignmentPolicy};
use bevy::ecs::schedule::{ScheduleCleanupPolicy, Schedules, SingleThreadedExecutor};
use bevy::prelude::*;
use bevy::render::camera::extract_cameras;
use bevy::render::view::{create_surfaces, need_surface_configuration};
use bevy::render::{ExtractSchedule, Render, RenderApp};

/// The engine's pools, with one thread for the work of a frame in place of
/// one for every core left over. The little that is still handed out (what a
/// system splits up itself) needs none: with a single thread there, the
/// engine does it on the spot.
pub fn pools() -> TaskPoolPlugin {
    let usual = TaskPoolOptions::default();
    TaskPoolPlugin {
        task_pool_options: TaskPoolOptions {
            compute: TaskPoolThreadAssignmentPolicy {
                max_threads: 1,
                ..usual.compute.clone()
            },
            ..usual
        },
    }
}

/// Runs each of the engine's schedules on the thread that asks for it. Added
/// after every other plugin, so that all schedules are there.
pub struct ThreadsPlugin;

impl Plugin for ThreadsPlugin {
    fn build(&self, _: &mut App) {}

    fn finish(&self, app: &mut App) {
        keep_to_one_thread(app.main_mut());
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            if make_surfaces_on_the_main_thread(render) {
                keep_to_one_thread(render);
            }
        }
    }
}

fn keep_to_one_thread(app: &mut SubApp) {
    let mut schedules = app.world_mut().resource_mut::<Schedules>();
    for (_, schedule) in schedules.iter_mut() {
        schedule.set_executor(SingleThreadedExecutor::new());
    }
}

/// What the window shows is a surface that macOS lets only the main thread
/// make or resize. The engine does it as it begins to draw, and has its
/// executor send that one system over from the render thread. Here it is
/// done a moment sooner, while the render thread waits and the main thread
/// hands it the next picture. Returns whether it could be moved; if not, the
/// drawing has to stay with the engine's executor.
fn make_surfaces_on_the_main_thread(render: &mut SubApp) -> bool {
    let taken = render.remove_systems_in_set(
        Render,
        create_surfaces,
        ScheduleCleanupPolicy::RemoveSystemsOnly,
    );
    if !matches!(taken, Ok(1)) {
        warn!("Drawing stays on many threads: {taken:?} systems make surfaces");
        return false;
    }
    render.add_systems(
        ExtractSchedule,
        create_surfaces
            .run_if(need_surface_configuration)
            // The window's own size comes over before the cameras.
            .after(extract_cameras),
    );
    true
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};
    use std::thread::ThreadId;

    use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};

    use super::*;

    /// The threads that systems have run on.
    #[derive(Resource, Clone, Default)]
    struct Seen(Arc<Mutex<HashSet<ThreadId>>>);

    fn note(seen: Res<Seen>) {
        // Long enough for another thread of a pool to take the next one.
        std::thread::sleep(std::time::Duration::from_millis(1));
        let id = std::thread::current().id();
        seen.0.lock().unwrap().insert(id);
    }

    fn many(schedule: impl ScheduleLabel, app: &mut SubApp) {
        for _ in 0..4 {
            app.add_systems(schedule.intern(), (note, note, note, note));
        }
    }

    /// An app with a render world, as far as threads go: the systems that
    /// matter here, and others that note where they run.
    fn app() -> (App, Seen) {
        let seen = Seen::default();
        let mut app = App::new();
        app.add_plugins(bevy::app::TaskPoolPlugin::default());
        app.insert_resource(seen.clone());
        many(PreUpdate, app.main_mut());
        many(Update, app.main_mut());
        let mut render = SubApp::new();
        render.insert_resource(seen.clone());
        render.init_schedule(ExtractSchedule);
        render.add_systems(
            Render,
            (create_surfaces.run_if(need_surface_configuration), note).chain(),
        );
        many(Render, &mut render);
        render.update_schedule = Some(Render.intern());
        app.insert_sub_app(RenderApp, render);
        (app, seen)
    }

    /// How many systems of a schedule of the render world make surfaces.
    fn makers(app: &mut App, schedule: InternedScheduleLabel) -> usize {
        let world = app.sub_app_mut(RenderApp).world_mut();
        world.schedule_scope(schedule, |world, schedule| {
            schedule.initialize(world).unwrap();
            let systems = schedule.systems().unwrap();
            let maker = IntoSystem::into_system(create_surfaces).system_type();
            systems
                .filter(|(_, system)| system.system_type() == maker)
                .count()
        })
    }

    #[test]
    fn each_half_of_a_frame_keeps_to_the_thread_that_asks_for_it() {
        let here = HashSet::from([std::thread::current().id()]);
        let (mut app, seen) = app();
        app.finish();
        app.cleanup();
        app.update();
        // Left to itself, the engine goes elsewhere.
        assert_ne!(*seen.0.lock().unwrap(), here);

        let (mut app, seen) = self::app();
        app.add_plugins(ThreadsPlugin);
        app.finish();
        app.cleanup();
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(*seen.0.lock().unwrap(), here);
    }

    #[test]
    fn surfaces_are_made_while_the_next_picture_is_handed_over() {
        let (mut app, _) = app();
        assert_eq!(makers(&mut app, Render.intern()), 1);
        assert_eq!(makers(&mut app, ExtractSchedule.intern()), 0);
        app.add_plugins(ThreadsPlugin);
        app.finish();
        assert_eq!(makers(&mut app, Render.intern()), 0);
        assert_eq!(makers(&mut app, ExtractSchedule.intern()), 1);
        // Without a window there is nothing to make.
        app.sub_app_mut(RenderApp)
            .world_mut()
            .run_schedule(ExtractSchedule);
    }

    #[test]
    fn drawing_stays_as_it_is_if_surfaces_cannot_be_moved() {
        // As when another version of the engine makes them elsewhere.
        let mut render = SubApp::new();
        render.init_schedule(ExtractSchedule);
        render.add_systems(Render, || {});
        assert!(!make_surfaces_on_the_main_thread(&mut render));
    }

    #[test]
    fn only_the_pool_for_a_frame_s_work_shrinks() {
        let (ours, usual) = (pools().task_pool_options, TaskPoolOptions::default());
        assert_eq!((ours.compute.min_threads, ours.compute.max_threads), (1, 1));
        for (ours, usual) in [
            (&ours.io, &usual.io),
            (&ours.async_compute, &usual.async_compute),
        ] {
            assert_eq!(ours.min_threads, usual.min_threads);
            assert_eq!(ours.max_threads, usual.max_threads);
            assert_eq!(ours.percent, usual.percent);
        }
        assert_eq!(ours.max_total_threads, usual.max_total_threads);
    }
}
