use super::*;
use bevy::input::touch::TouchPhase;
use bevy::window::{PrimaryWindow, WindowCreated, WindowResized, WindowScaleFactorChanged};
use std::time::Duration;

/// A 1000 × 800 logical pixel window on a 2x display, using the same Bevy
/// camera projection as handle_pointer without starting the renderer.
pub(crate) fn camera_app() -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins(TransformPlugin)
        .insert_resource(State::new(GameState::InGame))
        .init_resource::<Time>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<CameraSettings>()
        .init_resource::<crate::settings::Settings>()
        .init_resource::<crate::ui::Tips>()
        .init_resource::<bevy_egui::EguiUserTextures>()
        .init_resource::<Assets<Image>>()
        .init_resource::<bevy_render::texture::ManualTextureViews>()
        .add_message::<AssetEvent<Image>>()
        .add_message::<WindowCreated>()
        .add_message::<WindowResized>()
        .add_message::<WindowScaleFactorChanged>()
        .add_message::<MouseWheel>()
        .add_systems(Update, move_camera)
        .add_systems(PostUpdate, bevy_render::camera::camera_system);
    let mut window = Window::default();
    window.resolution.set_physical_resolution(2000, 1600);
    window.resolution.set_scale_factor(2.0);
    let window = app.world_mut().spawn((window, PrimaryWindow)).id();
    let camera = app
        .world_mut()
        .spawn((MainCamera, Camera2d, CameraState::default()))
        .id();
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_millis(25));
    app.update();
    (app, window, camera)
}

#[test]
fn the_same_tile_is_picked_throughout_a_zoom_even_in_an_edge_band() {
    let (mut app, window, camera) = camera_app();
    let cursor = Vec2::new(972.0, 215.0);
    let pick = |app: &App| {
        let entity = app.world().entity(camera);
        entity
            .get::<Camera>()
            .unwrap()
            .viewport_to_world_2d(entity.get::<GlobalTransform>().unwrap(), cursor)
            .unwrap()
    };
    let before = pick(&app);
    assert!(before.abs_diff_eq(Vec2::new(472., 185.), 0.001));
    let world = app.world_mut();
    world
        .get_mut::<Window>(window)
        .unwrap()
        .set_cursor_position(Some(cursor));
    for (unit, y) in [(MouseScrollUnit::Line, 1.), (MouseScrollUnit::Pixel, 200.)] {
        world.write_message(MouseWheel {
            unit,
            x: 0.,
            y,
            window,
            phase: TouchPhase::Moved,
        });
    }
    let mut previous = 1.0;
    for _ in 0..6 {
        app.update();
        let scale = app.world().get::<CameraState>(camera).unwrap().zoom;
        assert!(scale < previous);
        assert!(pick(&app).abs_diff_eq(before, 0.001));
        previous = scale;
    }
    assert!((previous - 0.81).abs() < 1e-5);
}

#[test]
fn jumping_on_the_minimap_cancels_a_zoom_and_any_pan_momentum() {
    let (mut app, window, camera) = camera_app();
    let world = app.world_mut();
    world
        .get_mut::<Window>(window)
        .unwrap()
        .set_cursor_position(Some(Vec2::new(250., 300.)));
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowRight);
    world.write_message(MouseWheel {
        unit: MouseScrollUnit::Line,
        x: 0.,
        y: 1.,
        window,
        phase: TouchPhase::Moved,
    });
    app.update();
    let world = app.world_mut();
    let scale = world.get::<CameraState>(camera).unwrap().zoom;
    assert!(scale < 1. && scale > 0.9);
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::ArrowRight);
    let destination = Vec3::new(1234., -321., 0.);
    world.get_mut::<Transform>(camera).unwrap().translation = destination;
    app.update();
    assert_eq!(
        app.world().get::<Transform>(camera).unwrap().translation,
        destination
    );
    assert_eq!(app.world().get::<CameraState>(camera).unwrap().zoom, scale);
}

#[test]
fn zoom_out_stops_at_the_map_edge_and_leaves_room_for_the_hud() {
    let mut center = Vec2::new(1400., -950.);
    let bounds = MapExtents {
        half_x: 2000.,
        half_y: 1200.,
    };
    let size = Vec2::new(1000., 800.);
    clamp_camera_to_bounds(&mut center, 1., size, 80., 200., &bounds);
    assert_eq!(center, Vec2::new(1400., -950.));
    clamp_camera_to_bounds(&mut center, 2., size, 80., 200., &bounds);
    assert_eq!(center, Vec2::new(1000., -800.));
    center.y = 1200.;
    clamp_camera_to_bounds(&mut center, 2., size, 80., 200., &bounds);
    assert_eq!(center.y, 560.);
    // The tip is just below the banner in screen coordinates.
    assert_eq!(size.y * 0.5 - (bounds.half_y - center.y) / 2., 80.);
}

#[test]
fn wheel_retargets_from_the_displayed_view_and_respects_both_limits() {
    let settings = CameraSettings::default();
    let mut motion = CameraMotion::default();
    let mut scale = 1.0;
    motion.scroll(scale, 1., Vec2::X, &settings);
    motion.advance_zoom(&mut scale, 0.04);
    let mid = scale;
    assert!((0.9..1.).contains(&mid));
    motion.scroll(scale, -1., Vec2::Y, &settings);
    let shift = motion.advance_zoom(&mut scale, ZOOM_SECONDS);
    assert!((scale - 1.).abs() < 1e-5);
    assert!(shift.abs_diff_eq(Vec2::Y * (mid - 1.), 1e-5));
    assert!(motion.zoom.is_none());

    for (steps, limit) in [(200., settings.min_zoom), (-200., settings.max_zoom)] {
        motion.scroll(scale, steps, Vec2::ZERO, &settings);
        motion.advance_zoom(&mut scale, 0.3);
        assert_eq!(scale, limit);
        motion.scroll(scale, steps, Vec2::ZERO, &settings);
        assert!(motion.zoom.is_none());
    }
}

#[test]
fn acceleration_turns_and_stops_are_consistent_across_frame_rates() {
    let travel = |hz: u32| {
        let mut motion = CameraMotion::default();
        let dt = 1.0 / hz as f32;
        let mut pos = Vec2::ZERO;
        for direction in [Vec2::X, -Vec2::X, Vec2::Y] {
            for _ in 0..hz / 5 {
                pos += motion.pan(direction, dt) * 900.;
            }
        }
        let release = pos;
        for _ in 0..hz / 10 {
            pos += motion.pan(Vec2::ZERO, dt) * 900.;
        }
        assert_eq!(motion.velocity, Vec2::ZERO);
        assert!((release.distance(pos) - 9.0).abs() < 0.01);
        pos
    };
    for hz in [30, 60, 120, 240] {
        assert!(travel(hz).abs_diff_eq(travel(20), 0.01));
    }
}

#[test]
fn browsing_a_painted_tip_does_not_pan_the_map() {
    let (mut app, _, camera) = camera_app();
    let before = app.world().get::<Transform>(camera).unwrap().translation;
    app.world_mut().resource_mut::<crate::ui::Tips>().open = true;
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowRight);
    app.update();
    assert_eq!(
        app.world().get::<Transform>(camera).unwrap().translation,
        before
    );
    app.world_mut().resource_mut::<crate::ui::Tips>().open = false;
    app.update();
    assert!(app.world().get::<Transform>(camera).unwrap().translation.x > before.x);
}
