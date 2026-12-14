//! Camera controller
//!
//! 2D orthographic camera with pan and zoom controls.
//! Top-down view where X/Y are the ground plane.
//! Z is used purely for sprite layering (higher Z = on top).

use bevy::ecs::message::MessageReader;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;

use bevy::ecs::system::NonSend;
use bevy_egui::{EguiContexts, PrimaryEguiContext};

use crate::game_state::GameState;
use crate::presentation::MapExtents;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(CameraSettings::default())
            .init_resource::<CameraHome>()
            .add_systems(Startup, setup_camera)
            // A new match starts with the camera over the home town centre.
            .add_systems(OnEnter(GameState::MainMenu), reset_camera)
            .add_systems(OnEnter(GameState::PlayMenu), reset_camera)
            .add_systems(OnEnter(GameState::Multiplayer), reset_camera)
            .add_systems(OnEnter(GameState::GameSetup), reset_camera)
            .add_systems(
                OnEnter(GameState::InGame),
                go_home.after(crate::session::begin_match),
            )
            .add_systems(
                Update,
                (
                    // Asked for during a match too: a replay seen through
                    // another player's eyes (`CameraHome::go_home_again`).
                    go_home,
                    camera_pan,
                    camera_zoom,
                    camera_edge_pan,
                    clamp_camera_to_bounds,
                )
                    .run_if(
                        in_state(GameState::InGame).and_then(crate::dev_capture::not_capturing),
                    ),
            );
    }
}

/// Camera configuration
#[derive(Resource)]
pub struct CameraSettings {
    /// Pan speed (units per second)
    pub pan_speed: f32,
    /// Zoom speed
    pub zoom_speed: f32,
    /// Minimum zoom (closest - larger scale)
    pub min_zoom: f32,
    /// Maximum zoom (furthest - smaller scale)
    pub max_zoom: f32,
    /// Width of the band along the left, right and top of the screen that
    /// pans the camera, in pixels. Panning is slow at the band's inner edge
    /// and full speed at the screen edge.
    pub edge_pan_margin: f32,
    /// Band used while the cursor is over a HUD panel, so panels near the
    /// screen edge stay clickable.
    pub edge_pan_margin_over_ui: f32,
    /// Height of the band that pans the camera down, in pixels. It lies
    /// along the top of the bottom bar, over the last of the map to be seen,
    /// since the bar covers the screen's own bottom edge.
    pub edge_pan_bottom_band: f32,
    /// How long the cursor must stay in the bottom band before it pans, in
    /// seconds: the cursor crosses that band every time it goes to the bar.
    pub edge_pan_bottom_delay: f32,
    /// Enable edge panning
    pub edge_pan_enabled: bool,
}

impl Default for CameraSettings {
    fn default() -> Self {
        Self {
            pan_speed: 900.0,
            zoom_speed: 0.1,
            min_zoom: 0.5, // Zoomed in
            max_zoom: 3.0, // Zoomed out
            edge_pan_margin: 72.0,
            edge_pan_margin_over_ui: 6.0,
            edge_pan_bottom_band: 48.0,
            edge_pan_bottom_delay: 0.25,
            edge_pan_enabled: true,
        }
    }
}

/// Marker for the main game camera
#[derive(Component)]
pub struct MainCamera;

/// Camera state
#[derive(Component)]
pub struct CameraState {
    pub zoom: f32,
}

impl Default for CameraState {
    fn default() -> Self {
        Self { zoom: 1.0 }
    }
}

fn setup_camera(mut commands: Commands) {
    let camera_state = CameraState::default();

    // Spawn 2D camera at origin
    // Camera2d uses OrthographicProjection with default near=-1000, far=1000
    // This means sprites at Z from -1000 to 1000 are visible
    // Camera position.z doesn't affect what's visible in orthographic!
    // Only the near/far clipping planes matter.
    // We keep camera at Z=0 for simplicity.
    //
    // No multisampling (a camera's default is four samples a pixel, which
    // costs a multisampled target and a resolve every frame): sprites and
    // terrain have no hard edges for it to smooth, and what has cuts its own
    // per pixel (`road.wesl`, `land.wesl`, `line.wesl`).
    commands.spawn((
        Camera2d,
        Msaa::Off,
        Transform::from_xyz(0.0, 0.0, 0.0),
        MainCamera,
        camera_state,
        // The map camera, added later, draws into a picture. Egui stays on
        // this window camera.
        PrimaryEguiContext,
    ));

    bevy::log::info!("Camera spawned at (0, 0, 0)");
}

/// Handle keyboard camera panning (WASD / Arrow keys)
fn camera_pan(
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    settings: Res<CameraSettings>,
    mut contexts: EguiContexts,
    mut camera: Query<(&mut Transform, &CameraState), With<MainCamera>>,
) {
    // Keys typed into a text field (the console) are not for the camera.
    if contexts
        .ctx_mut()
        .is_ok_and(|ctx| ctx.egui_wants_keyboard_input())
    {
        return;
    }
    let Ok((mut transform, state)) = camera.single_mut() else {
        return;
    };

    let mut direction = Vec2::ZERO;

    // WASD / Arrow keys - in 2D, X is left/right, Y is up/down
    if keyboard.pressed(KeyCode::KeyW) || keyboard.pressed(KeyCode::ArrowUp) {
        direction.y += 1.0;
    }
    if keyboard.pressed(KeyCode::KeyS) || keyboard.pressed(KeyCode::ArrowDown) {
        direction.y -= 1.0;
    }
    if keyboard.pressed(KeyCode::KeyA) || keyboard.pressed(KeyCode::ArrowLeft) {
        direction.x -= 1.0;
    }
    if keyboard.pressed(KeyCode::KeyD) || keyboard.pressed(KeyCode::ArrowRight) {
        direction.x += 1.0;
    }

    if direction != Vec2::ZERO {
        direction = direction.normalize();
        // Scale pan speed by zoom level so it feels consistent
        let adjusted_speed = settings.pan_speed * state.zoom;
        transform.translation.x += direction.x * adjusted_speed * time.delta_secs();
        transform.translation.y += direction.y * adjusted_speed * time.delta_secs();
    }
}

/// Handle mouse scroll zoom
pub fn camera_zoom(
    mut scroll_events: MessageReader<MouseWheel>,
    settings: Res<CameraSettings>,
    mut camera: Query<(&mut Projection, &mut CameraState), With<MainCamera>>,
) {
    let Ok((mut projection, mut state)) = camera.single_mut() else {
        return;
    };

    for event in scroll_events.read() {
        let scroll_amount = match event.unit {
            MouseScrollUnit::Line => event.y,
            MouseScrollUnit::Pixel => event.y / 100.0,
        };

        // Zoom in/out (scroll up = zoom in = smaller scale)
        state.zoom -= scroll_amount * settings.zoom_speed * state.zoom;
        state.zoom = state.zoom.clamp(settings.min_zoom, settings.max_zoom);

        // Update the projection scale
        if let Projection::Orthographic(ref mut ortho) = *projection {
            ortho.scale = state.zoom;
        }
    }
}

/// Handle edge-of-screen panning: the left, right and top of the screen, and
/// the strip of map just above the bottom bar.
fn camera_edge_pan(
    windows: Query<&Window>,
    settings: Res<CameraSettings>,
    game_settings: Option<Res<crate::settings::Settings>>,
    time: Res<Time>,
    mut contexts: EguiContexts,
    mut rest: Local<BottomRest>,
    mut camera: Query<(&mut Transform, &CameraState), With<MainCamera>>,
) {
    if !settings.edge_pan_enabled {
        *rest = BottomRest::default();
        return;
    }

    let Ok(window) = windows.single() else {
        return;
    };

    // A cursor that has left the window is in no band.
    let Some(cursor_pos) = window.cursor_position() else {
        *rest = BottomRest::default();
        return;
    };

    let Ok((mut transform, state)) = camera.single_mut() else {
        return;
    };

    let over_ui = contexts
        .ctx_mut()
        .is_ok_and(|ctx| crate::ui::pointer_over_ui(ctx) || ctx.egui_is_using_pointer());
    let margin = if over_ui {
        settings.edge_pan_margin_over_ui
    } else {
        settings.edge_pan_margin
    };
    // The bottom band is map: a panel there (the clock's tab, the minimap's
    // housing) pans nothing down, and neither does the bar itself.
    let bottom_band = if over_ui {
        0.0
    } else {
        settings.edge_pan_bottom_band
    };
    // The bar's top, in the window's pixels: the interface is drawn at
    // `ui_scale` times its size in points.
    let bar = game_settings
        .as_deref()
        .map_or(196.0, |s| crate::ui::hud_height(s) * s.ui_scale);
    let window_size = Vec2::new(window.width(), window.height());

    let down = bottom_pan(cursor_pos.y, window_size.y - bar, bottom_band);
    let down = rest.settle(down, time.delta_secs(), settings.edge_pan_bottom_delay);
    let pan = edge_pan_vector(cursor_pos, window_size, margin, down);
    if pan != Vec2::ZERO {
        let adjusted_speed = settings.pan_speed * state.zoom;
        transform.translation.x += pan.x * adjusted_speed * time.delta_secs();
        transform.translation.y += pan.y * adjusted_speed * time.delta_secs();
    }
}

/// How far into the bottom band a cursor at height `y` is: 0 above the band
/// and at its upper edge, 1 just above `floor`, the top of the bottom bar,
/// and 0 again from there down, where the cursor is on the bar.
fn bottom_pan(y: f32, floor: f32, band: f32) -> f32 {
    if band <= 0.0 || y >= floor {
        return 0.0;
    }
    ((band - (floor - y)) / band).clamp(0.0, 1.0)
}

/// How long the cursor has stayed in the bottom band. The band lies between
/// the map and the bar, so the cursor crosses it on its way to every button
/// there: it pans only once the cursor has rested in it.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct BottomRest(f32);

impl BottomRest {
    /// `down` (from [`bottom_pan`]) once the cursor has been in the band for
    /// `delay` seconds running, and 0 until then. A frame out of the band
    /// starts the wait over.
    fn settle(&mut self, down: f32, dt: f32, delay: f32) -> f32 {
        if down <= 0.0 {
            self.0 = 0.0;
            return 0.0;
        }
        let rested = self.0 >= delay;
        self.0 += dt;
        if rested {
            down
        } else {
            0.0
        }
    }
}

/// Pan direction and strength (length 0..=1) for a cursor in an edge band.
///
/// The left, right and top bands lie along the window's edges, `margin`
/// wide. `down` is how far the cursor is into the bottom band (0..=1), which
/// lies elsewhere ([`bottom_pan`]) and waits ([`BottomRest`]); the window's
/// own bottom edge pans nothing.
///
/// Strength ramps from 30% at a band's inner edge to 100% at its outer one,
/// so a wide band does not lurch the moment the cursor enters it.
fn edge_pan_vector(cursor: Vec2, window: Vec2, margin: f32, down: f32) -> Vec2 {
    // Depth into a band: 0 at the inner edge, 1 at the screen edge.
    let depth = |distance: f32| {
        if margin <= 0.0 {
            0.0
        } else {
            ((margin - distance) / margin).clamp(0.0, 1.0)
        }
    };
    let left = depth(cursor.x);
    let right = depth(window.x - cursor.x);
    let top = depth(cursor.y);

    // Screen Y grows downwards; world Y grows upwards.
    let raw = Vec2::new(right - left, top - down.clamp(0.0, 1.0));
    let strength = raw.x.abs().max(raw.y.abs());
    if strength <= 0.0 {
        return Vec2::ZERO;
    }
    raw.normalize() * (0.3 + 0.7 * strength)
}

/// Set when a match is torn down: the next match starts with the camera over
/// the player's home, or, carried on from a save, where it was.
#[derive(Resource, Default)]
pub struct CameraHome {
    pending: bool,
    /// Where the camera was in the save being carried on.
    pub resume: Option<crate::save_load::SavedCamera>,
}

impl CameraHome {
    /// Centre the camera on the local player's start again (a replay seen
    /// through another player's eyes).
    pub fn go_home_again(&mut self) {
        self.pending = true;
    }
}

/// Centre the camera on the player's start when a new match begins (not when
/// resuming from pause, which also enters `InGame`), or when a replay is
/// seen through another player's eyes.
fn go_home(
    mut home: ResMut<CameraHome>,
    settings: Res<CameraSettings>,
    session: NonSend<crate::session::SimSession>,
    mut camera: Query<(&mut Transform, &mut Projection, &mut CameraState), With<MainCamera>>,
) {
    let resume = home.resume.take();
    if !home.pending {
        return;
    }
    let Some(info) = session.info.as_ref() else {
        return;
    };
    let Ok((mut transform, mut projection, mut state)) = camera.single_mut() else {
        return;
    };
    // A saved match opens where the player was looking (the bounds are
    // kept by `clamp_camera_to_bounds`, as ever).
    if let Some(saved) = resume.filter(|saved| saved.x.is_finite() && saved.y.is_finite()) {
        transform.translation.x = saved.x;
        transform.translation.y = saved.y;
        if saved.zoom.is_finite() {
            state.zoom = saved.zoom.clamp(settings.min_zoom, settings.max_zoom);
            if let Projection::Orthographic(ref mut ortho) = *projection {
                ortho.scale = state.zoom;
            }
        }
        home.pending = false;
        return;
    }
    // Players start at the map's start positions, in player order.
    let (x, z) = info
        .map()
        .starts()
        .get(usize::from(session.player.0).saturating_sub(1))
        .copied()
        .unwrap_or((0.0, 0.0));
    let world = crate::iso::grid_to_screen(x, z);
    transform.translation.x = world.x;
    transform.translation.y = world.y;
    home.pending = false;
}

/// Put the camera back over the map centre at the default zoom.
fn reset_camera(
    mut home: ResMut<CameraHome>,
    mut camera: Query<(&mut Transform, &mut Projection, &mut CameraState), With<MainCamera>>,
) {
    home.pending = true;
    let Ok((mut transform, mut projection, mut state)) = camera.single_mut() else {
        return;
    };
    transform.translation.x = 0.0;
    transform.translation.y = 0.0;
    state.zoom = 1.0;
    if let Projection::Orthographic(ref mut ortho) = *projection {
        ortho.scale = 1.0;
    }
}

/// Clamp camera position to map boundaries
fn clamp_camera_to_bounds(
    extents: Option<Res<MapExtents>>,
    mut camera: Query<(&mut Transform, &CameraState), With<MainCamera>>,
    windows: Query<&Window>,
    settings: Option<Res<crate::settings::Settings>>,
) {
    let ui_scale = settings.as_ref().map_or(1.0, |s| s.ui_scale);
    let hud = settings.as_deref().map_or(196.0, crate::ui::hud_height);
    let Some(extents) = extents else {
        return;
    };

    let Ok((mut transform, state)) = camera.single_mut() else {
        return;
    };

    let Ok(window) = windows.single() else {
        return;
    };

    let visible_width = window.width() * state.zoom / 2.0;
    let visible_height = window.height() * state.zoom / 2.0;

    let min_x = -extents.half_x + visible_width;
    let max_x = extents.half_x - visible_width;
    // The bottom panels cover the bottom of the screen; let the camera go
    // far enough down that the map's bottom edge clears them.
    let bar = hud * ui_scale;
    let min_y = -extents.half_y + visible_height - bar * state.zoom;
    let max_y = extents.half_y - visible_height;

    // Only clamp if the map is larger than the visible area
    if max_x > min_x {
        transform.translation.x = transform.translation.x.clamp(min_x, max_x);
    }
    if max_y > min_y {
        transform.translation.y = transform.translation.y.clamp(min_y, max_y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Vec2 = Vec2::new(1000.0, 800.0);
    /// The top of the bottom bar in these tests.
    const FLOOR: f32 = 616.0;

    #[test]
    fn edge_pan_is_zero_away_from_edges() {
        assert_eq!(
            edge_pan_vector(Vec2::new(500.0, 400.0), WINDOW, 72.0, 0.0),
            Vec2::ZERO
        );
        assert_eq!(
            edge_pan_vector(Vec2::new(73.0, 400.0), WINDOW, 72.0, 0.0),
            Vec2::ZERO
        );
    }

    #[test]
    fn edge_pan_ramps_towards_the_edge() {
        let inner = edge_pan_vector(Vec2::new(70.0, 400.0), WINDOW, 72.0, 0.0);
        let outer = edge_pan_vector(Vec2::new(0.0, 400.0), WINDOW, 72.0, 0.0);
        assert!(inner.x < 0.0 && outer.x < 0.0);
        assert!(outer.length() > inner.length());
        assert!((outer.length() - 1.0).abs() < 1e-5);
        assert!(inner.length() >= 0.3);
    }

    #[test]
    fn edge_pan_directions_match_the_world() {
        // Top of the screen pans up the map (world +Y); right pans +X.
        let top_right = edge_pan_vector(Vec2::new(999.0, 1.0), WINDOW, 72.0, 0.0);
        assert!(top_right.x > 0.0 && top_right.y > 0.0);
        let down = bottom_pan(FLOOR - 1.0, FLOOR, 48.0);
        let bottom = edge_pan_vector(Vec2::new(500.0, FLOOR - 1.0), WINDOW, 72.0, down);
        assert!(bottom.y < 0.0 && bottom.x == 0.0);
    }

    #[test]
    fn the_bottom_of_the_screen_pans_nothing() {
        // On the bar, down to the window's last pixel, with the narrow band
        // a cursor over a panel gets and with the wide one.
        for y in [FLOOR, FLOOR + 90.0, 794.0, 799.5] {
            assert_eq!(bottom_pan(y, FLOOR, 48.0), 0.0, "{y}");
            for margin in [6.0, 72.0] {
                let pan = edge_pan_vector(Vec2::new(500.0, y), WINDOW, margin, 0.0);
                assert_eq!(pan, Vec2::ZERO, "{y} {margin}");
            }
        }
        // The sides still pan beside the bar.
        let left = edge_pan_vector(Vec2::new(2.0, 700.0), WINDOW, 6.0, 0.0);
        assert!(left.x < 0.0 && left.y == 0.0);
    }

    #[test]
    fn the_band_above_the_bar_pans_down() {
        // Nothing above the band or at its upper edge.
        assert_eq!(bottom_pan(400.0, FLOOR, 48.0), 0.0);
        assert_eq!(bottom_pan(FLOOR - 48.0, FLOOR, 48.0), 0.0);
        // More the nearer the bar, and all of it right above the bar.
        let high = bottom_pan(FLOOR - 40.0, FLOOR, 48.0);
        let low = bottom_pan(FLOOR - 4.0, FLOOR, 48.0);
        assert!(0.0 < high && high < low && low < 1.0, "{high} {low}");
        assert!(bottom_pan(FLOOR - 0.01, FLOOR, 48.0) > 0.99);
        // No band over a panel, and none on a window with no room for one.
        assert_eq!(bottom_pan(FLOOR - 4.0, FLOOR, 0.0), 0.0);
        assert_eq!(bottom_pan(10.0, -40.0, 48.0), 0.0);
        // With the left band, it pans down and left.
        let corner = edge_pan_vector(Vec2::new(3.0, FLOOR - 4.0), WINDOW, 72.0, low);
        assert!(corner.x < 0.0 && corner.y < 0.0);
        assert!(corner.length() <= 1.0 + 1e-5);
    }

    #[test]
    fn the_bottom_band_waits_for_the_cursor_to_rest() {
        const DELAY: f32 = 0.25;
        const FRAME: f32 = 1.0 / 60.0;
        // A cursor on its way to the bar is in the band for a few frames.
        let mut rest = BottomRest::default();
        for _ in 0..8 {
            assert_eq!(rest.settle(0.6, FRAME, DELAY), 0.0);
        }
        // On the bar it is out of the band, and the wait starts over.
        assert_eq!(rest.settle(0.0, FRAME, DELAY), 0.0);
        assert_eq!(rest, BottomRest::default());
        // One that stays pans once the delay has passed, and goes on.
        let mut waited = 0.0;
        while rest.settle(0.6, FRAME, DELAY) == 0.0 {
            waited += FRAME;
            assert!(waited < 1.0);
        }
        assert!((DELAY..DELAY + 2.0 * FRAME).contains(&waited), "{waited}");
        assert_eq!(rest.settle(0.9, FRAME, DELAY), 0.9);
        // Leaving the band for a frame means waiting again.
        assert_eq!(rest.settle(0.0, FRAME, DELAY), 0.0);
        assert_eq!(rest.settle(0.9, FRAME, DELAY), 0.0);
        // One long frame is not a rest: the delay is time seen in the band.
        let mut rest = BottomRest::default();
        assert_eq!(rest.settle(0.6, 2.0, DELAY), 0.0);
        assert_eq!(rest.settle(0.6, FRAME, DELAY), 0.6);
    }
}
