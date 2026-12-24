//! Camera controller
//!
//! 2D orthographic camera with pan and zoom controls.
//! Top-down view where X/Y are the ground plane.
//! Z is used purely for sprite layering (higher Z = on top).

use bevy::ecs::message::MessageReader;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;

use bevy::ecs::system::NonSend;
use bevy_egui::{egui, EguiContexts, PrimaryEguiContext};

use crate::game_state::GameState;
use crate::keys::{Action, Keys};
use crate::presentation::MapExtents;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(CameraSettings::default())
            .init_resource::<CameraHome>()
            .add_systems(Startup, setup_camera)
            // A new match starts with the camera over the home town centre.
            .add_systems(OnEnter(GameState::MainMenu), reset_camera)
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
                    // The lower-resolution map camera needs this frame's scale.
                    move_camera.before(crate::render::apply_render_scale),
                )
                    .chain()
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
    /// Smallest projection scale (closest view)
    pub min_zoom: f32,
    /// Largest projection scale (widest view)
    pub max_zoom: f32,
    /// Width of the band along the left, right and top of the screen that
    /// pans the camera, in pixels. Panning is slow at the band's inner edge
    /// and full speed at the screen edge.
    pub edge_pan_margin: f32,
    /// Band used while the cursor is over a HUD panel, so panels near the
    /// screen edge stay clickable.
    pub edge_pan_margin_over_ui: f32,
    /// Height of the band that pans the camera down, in pixels. It lies
    /// above the floating panels, or along the exposed bottom edge.
    pub edge_pan_bottom_band: f32,
    /// How long the cursor must stay in the bottom band before it pans, in
    /// seconds: the cursor crosses that band every time it goes to a panel.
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

/// Time from the last wheel input to the final scale, in seconds.
const ZOOM_SECONDS: f32 = 0.15;

struct Zoom {
    from: f32,
    to: f32,
    elapsed: f32,
    /// Logical pixels from the window centre, with positive Y pointing up.
    anchor: Vec2,
}

#[derive(Default)]
struct CameraMotion {
    zoom: Option<Zoom>,
    velocity: Vec2,
    bottom: BottomRest,
    last_center: Option<Vec2>,
}

impl CameraMotion {
    fn scroll(&mut self, scale: f32, steps: f32, anchor: Vec2, settings: &CameraSettings) {
        // Accumulate wheel and trackpad input against the pending destination.
        // Equal opposite gestures undo one another, even mid-animation.
        let pending = self.zoom.as_ref().map_or(scale, |z| z.to);
        let target = (pending * (1.0 - settings.zoom_speed).powf(steps))
            .clamp(settings.min_zoom, settings.max_zoom);
        if target != pending {
            self.zoom = Some(Zoom {
                from: scale,
                to: target,
                elapsed: 0.0,
                anchor,
            });
        }
    }

    fn advance_zoom(&mut self, scale: &mut f32, dt: f32) -> Vec2 {
        let Some(zoom) = &mut self.zoom else {
            return Vec2::ZERO;
        };
        let previous = *scale;
        zoom.elapsed += dt;
        let remaining = (1.0 - zoom.elapsed / ZOOM_SECONDS).max(0.0);
        *scale = zoom.to + (zoom.from - zoom.to) * remaining * remaining;
        // The point under the cursor is centre + anchor * scale. Compensate
        // only for the scale change so deliberate keyboard movement still works.
        let shift = zoom.anchor * (previous - *scale);
        if remaining == 0.0 {
            self.zoom = None;
        }
        shift
    }

    /// Ease toward the new velocity, then brake more quickly on release.
    /// Use the integral of that curve so a turn covers the same distance
    /// on a 30 Hz display as on a 120 Hz one.
    fn pan(&mut self, target: Vec2, dt: f32) -> Vec2 {
        // 95% of full speed in 75 ms. At 900 px/s a release coasts 9 px.
        let tau = if target == Vec2::ZERO { 0.010 } else { 0.025 };
        let start = self.velocity;
        let residual = (start - target) * (-dt / tau).exp();
        self.velocity = if residual.length_squared() < 1e-6 {
            target
        } else {
            target + residual
        };
        target * dt + (start - self.velocity) * tau
    }
}

/// Handle movement in one place so bounds, input and the map camera all see
/// the same scale. Only the current view is saved, never a pending gesture.
#[allow(clippy::too_many_arguments)]
fn move_camera(
    mut scroll_events: MessageReader<MouseWheel>,
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    game: Res<State<GameState>>,
    settings: Res<CameraSettings>,
    game_settings: Res<crate::settings::Settings>,
    extents: Option<Res<MapExtents>>,
    windows: Query<&Window>,
    mut contexts: EguiContexts,
    mut motion: Local<CameraMotion>,
    tips: Res<crate::ui::Tips>,
    mut camera: Query<(&mut Transform, &mut Projection, &mut CameraState), With<MainCamera>>,
) {
    let (Ok(window), Ok((mut transform, mut projection, mut state))) =
        (windows.single(), camera.single_mut())
    else {
        return;
    };
    // The map stays still under painted tips and tutorial cards.
    let blocked = !window.focused || tips.holds();
    if game.is_changed() || blocked {
        // Never resume a glide or replay scroll input from a menu.
        *motion = CameraMotion::default();
        scroll_events.clear();
        if blocked {
            return;
        }
    }
    let mut center = transform.translation.truncate();
    if motion.last_center.is_some_and(|last| last != center) {
        // The minimap, a control group or a replay jump took over.
        *motion = CameraMotion::default();
    }
    let ctx = contexts.ctx_mut().ok();
    let (typing, over_ui) = ctx.as_ref().map_or((false, false), |ctx| {
        (
            ctx.egui_wants_keyboard_input(),
            crate::ui::pointer_over_ui(ctx) || ctx.egui_is_using_pointer(),
        )
    });
    let dt = time.delta_secs();
    let size = window.size();
    let scale = game_settings.ui_scale;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size.x, size.y) / scale);
    let hud = crate::ui::bar_layout(screen, &game_settings);
    let cursor = window.cursor_position();
    let steps: f32 = scroll_events
        .read()
        .map(|event| match event.unit {
            MouseScrollUnit::Line => event.y,
            // Winit reports physical pixels on both macOS and the web.
            MouseScrollUnit::Pixel => event.y / (100.0 * window.scale_factor()),
        })
        .sum();
    if let Some(pos) = cursor.filter(|_| !over_ui && steps != 0.0) {
        let anchor = (pos - size * 0.5) * Vec2::new(1.0, -1.0);
        motion.scroll(state.zoom, steps, anchor, &settings);
    }

    let keys = if typing {
        Vec2::ZERO
    } else {
        keyboard_pan(&keyboard, &game_settings.keys)
    };
    let mut direction = keys;
    if motion.zoom.is_some() {
        // Edge scrolling or residual drift would pull the anchor out from
        // under the pointer. A fresh wheel event can pick a new anchor.
        motion.bottom = BottomRest::default();
        if keys == Vec2::ZERO {
            motion.velocity = Vec2::ZERO;
        }
        center += motion.advance_zoom(&mut state.zoom, dt);
        if let Projection::Orthographic(ortho) = &mut *projection {
            ortho.scale = state.zoom;
        }
    } else if let Some(pos) = cursor.filter(|_| settings.edge_pan_enabled) {
        // A box smaller than its place, or no menu, leaves the edge free.
        let drawn = ctx.as_ref().map_or(hud, |ctx| hud.as_drawn(ctx));
        let pan_depth = drawn.pan_depth(pos.x / scale, screen.bottom()) * scale;
        direction += camera_edge_pan(
            pos,
            size,
            pan_depth,
            over_ui,
            &settings,
            &mut motion.bottom,
            dt,
        );
    } else {
        motion.bottom = BottomRest::default();
    }
    let pan = motion.pan(direction.clamp_length_max(1.0), dt);
    center += pan * (settings.pan_speed * state.zoom);
    if let Some(extents) = extents {
        let bar = (screen.bottom() - hud.panel_top()) * scale;
        let top = crate::ui::top_bar_depth(size.x / scale) * scale;
        clamp_camera_to_bounds(&mut center, state.zoom, size, top, bar, &extents);
    }
    transform.translation.x = center.x;
    transform.translation.y = center.y;
    motion.last_center = Some(center);
}

fn keyboard_pan(keyboard: &ButtonInput<KeyCode>, keys: &Keys) -> Vec2 {
    // The player's own keys (W, A, S and D unless changed) and the arrows,
    // which always do. In 2D, X is left/right, Y is up/down.
    [
        (Action::PanUp, KeyCode::ArrowUp, Vec2::Y),
        (Action::PanDown, KeyCode::ArrowDown, Vec2::NEG_Y),
        (Action::PanLeft, KeyCode::ArrowLeft, Vec2::NEG_X),
        (Action::PanRight, KeyCode::ArrowRight, Vec2::X),
    ]
    .into_iter()
    .filter(|&(action, arrow, _)| keys.pressed(action, keyboard) || keyboard.pressed(arrow))
    .map(|(.., way)| way)
    .sum::<Vec2>()
    .normalize_or_zero()
}

/// Handle the left, right and top of the screen, and the strip of map
/// above each panel or at the exposed bottom edge.
fn camera_edge_pan(
    cursor_pos: Vec2,
    window_size: Vec2,
    panel_depth: f32,
    over_ui: bool,
    settings: &CameraSettings,
    rest: &mut BottomRest,
    dt: f32,
) -> Vec2 {
    let margin = if over_ui {
        settings.edge_pan_margin_over_ui
    } else {
        settings.edge_pan_margin
    };
    // Group tabs, the minimap and other UI in the band suppress panning.
    let bottom_band = if over_ui {
        0.0
    } else {
        settings.edge_pan_bottom_band
    };
    let down = bottom_pan(cursor_pos.y, window_size.y - panel_depth, bottom_band);
    let down = rest.settle(down, dt, settings.edge_pan_bottom_delay);
    edge_pan_vector(cursor_pos, window_size, margin, down)
}

/// How far into the bottom band a cursor at height `y` is: 0 above the band
/// and at its upper edge, 1 just above `floor`, the local lower edge,
/// and 0 again from there down, where a panel covers the map.
fn bottom_pan(y: f32, floor: f32, band: f32) -> f32 {
    if band <= 0.0 || y >= floor {
        return 0.0;
    }
    ((band - (floor - y)) / band).clamp(0.0, 1.0)
}

/// Wait for the pointer to rest in the bottom band so crossing it on the
/// way to a button does not move the map.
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
/// follows the panels and waits for the cursor to rest ([`BottomRest`]).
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
    center: &mut Vec2,
    zoom: f32,
    size: Vec2,
    top: f32,
    panel_depth: f32,
    extents: &MapExtents,
) {
    let half_view = size * (0.5 * zoom);
    let min_x = -extents.half_x + half_view.x;
    let max_x = extents.half_x - half_view.x;
    // Let both tips of the map scroll clear of the HUD.
    let min_y = -extents.half_y + half_view.y - panel_depth * zoom;
    let max_y = extents.half_y - half_view.y + top * zoom;
    if max_x > min_x {
        center.x = center.x.clamp(min_x, max_x);
    }
    if max_y > min_y {
        center.y = center.y.clamp(min_y, max_y);
    }
}

#[cfg(test)]
pub(crate) mod motion_tests;

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Vec2 = Vec2::new(1000.0, 800.0);
    /// The top of the panel in these tests.
    const FLOOR: f32 = 616.0;

    #[test]
    fn the_camera_moves_by_the_players_keys_and_always_by_the_arrows() {
        let mut keys = Keys::default();
        let pan = |held: &[KeyCode], keys: &Keys| {
            let mut keyboard = ButtonInput::default();
            for &key in held {
                keyboard.press(key);
            }
            keyboard_pan(&keyboard, keys)
        };
        assert_eq!(pan(&[KeyCode::KeyW], &keys), Vec2::Y);
        // Both keys for one way are no faster than one, and opposite ways
        // cancel out.
        assert_eq!(pan(&[KeyCode::KeyA, KeyCode::ArrowLeft], &keys), -Vec2::X);
        assert_eq!(
            pan(&[KeyCode::KeyA, KeyCode::ArrowRight], &keys),
            Vec2::ZERO
        );
        assert!((pan(&[KeyCode::KeyS, KeyCode::KeyD], &keys).length() - 1.0).abs() < 1e-5);
        keys.choose(Action::PanUp, KeyCode::KeyI).unwrap();
        assert_eq!(pan(&[KeyCode::KeyW], &keys), Vec2::ZERO);
        assert_eq!(pan(&[KeyCode::KeyI], &keys), Vec2::Y);
        assert_eq!(pan(&[KeyCode::ArrowUp], &keys), Vec2::Y);
    }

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
    fn down_panning_stops_at_a_panel() {
        // On the panel, down to the window's last pixel, with the narrow band
        // a cursor over a panel gets and with the wide one.
        for y in [FLOOR, FLOOR + 90.0, 794.0, 799.5] {
            assert_eq!(bottom_pan(y, FLOOR, 48.0), 0.0, "{y}");
            for margin in [6.0, 72.0] {
                let pan = edge_pan_vector(Vec2::new(500.0, y), WINDOW, margin, 0.0);
                assert_eq!(pan, Vec2::ZERO, "{y} {margin}");
            }
        }
        // The sides still pan beside the panel.
        let left = edge_pan_vector(Vec2::new(2.0, 700.0), WINDOW, 6.0, 0.0);
        assert!(left.x < 0.0 && left.y == 0.0);
    }

    #[test]
    fn the_band_above_the_panel_pans_down() {
        // Nothing above the band or at its upper edge.
        assert_eq!(bottom_pan(400.0, FLOOR, 48.0), 0.0);
        assert_eq!(bottom_pan(FLOOR - 48.0, FLOOR, 48.0), 0.0);
        // More the nearer the panel, and all of it right above the panel.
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
    fn down_panning_uses_the_exposed_bottom_edge_between_cards_and_map() {
        let size = Vec2::new(1600., 900.);
        let screen = bevy_egui::egui::Rect::from_min_size(
            bevy_egui::egui::Pos2::ZERO,
            bevy_egui::egui::vec2(size.x, size.y),
        );
        let hud = crate::ui::bar_layout(screen, &Default::default());
        let settings = CameraSettings::default();
        let pan = |x, over_ui| {
            camera_edge_pan(
                Vec2::new(x, size.y - 1.),
                size,
                hud.pan_depth(x, size.y),
                over_ui,
                &settings,
                &mut BottomRest(1.),
                0.016,
            )
        };
        let gap = (hud.commands.right() + hud.minimap.left()) / 2.;
        assert!(pan(gap, false).y < 0.);
        assert_eq!(pan(gap, true), Vec2::ZERO);
        assert_eq!(pan(hud.commands.center().x, false), Vec2::ZERO);
        assert_eq!(pan(hud.minimap.center().x, false), Vec2::ZERO);
    }

    #[test]
    fn the_bottom_band_waits_for_the_cursor_to_rest() {
        const DELAY: f32 = 0.25;
        const FRAME: f32 = 1.0 / 60.0;
        // A cursor on its way to the panel is in the band for a few frames.
        let mut rest = BottomRest::default();
        for _ in 0..8 {
            assert_eq!(rest.settle(0.6, FRAME, DELAY), 0.0);
        }
        // On the panel it is out of the band, and the wait starts over.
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
