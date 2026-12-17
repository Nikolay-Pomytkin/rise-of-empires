//! The game's own pointers, painted here at startup so they need no files:
//! a steel arrowhead in two facets, lit from the upper left, and a hammer
//! (a steel head on a wooden handle) for building and repair. Both have a
//! dark edge and a soft shadow. The other orders keep that arrow, and the
//! tip it points with, and carry a small emblem at the lower right
//! ([`badges`]). The window gets whichever [`show_cursor`] chooses; egui is
//! told not to swap it for the system's cursors (a pointing hand over
//! buttons, a text bar over text).

mod badges;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::{CursorIcon, CustomCursor, CustomCursorImage, PrimaryWindow};
use bevy_egui::EguiGlobalSettings;

use crate::game_state::GameState;

/// Side of the cursor image, in pixels.
const SIZE: usize = 32;
/// The pixel the pointer points with: the arrow's tip.
const HOTSPOT: (u16, u16) = (2, 2);
/// The hammer's: the middle of its striking face, where the building goes.
const HAMMER_HOTSPOT: (u16, u16) = (4, 17);

/// The hammer's head: its middle, half its length (along the face's
/// direction, [`HEAD_AXIS`]) and half its thickness, in pixels.
const HEAD_CENTRE: (f32, f32) = (11.0, 10.0);
const HEAD_HALF: (f32, f32) = (9.0, 4.2);
/// The head runs from the striking face (lower left) to the peen (upper
/// right), square to the handle.
const HEAD_AXIS: (f32, f32) = (-0.7071, 0.7071);
/// The handle: from inside the head down to the lower right, and half its
/// thickness.
const HANDLE: ((f32, f32), (f32, f32)) = ((11.0, 10.0), (28.0, 27.0));
const HANDLE_HALF: f32 = 1.9;

/// The arrow's outline, in pixels (x right, y down): the tip, down the left
/// edge, in to the tail, down and out to its end, back up, and out to the
/// right wing.
const ARROW: [(f32, f32); 7] = [
    (2.0, 2.0),
    (2.0, 24.5),
    (7.6, 19.4),
    (11.6, 28.2),
    (15.6, 26.4),
    (11.8, 17.9),
    (19.2, 17.9),
];
/// Where the two facets meet: from the tip to the middle of the tail.
const RIDGE: ((f32, f32), (f32, f32)) = ((2.0, 2.0), (13.6, 27.3));

/// Which pointer an order asks for. [`OrderCursor::Arrow`] is a move, or any
/// menu. The hammer is build and repair. The rest keep the arrow's tip and
/// add an emblem.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum OrderCursor {
    #[default]
    Arrow,
    Attack,
    Hammer,
    Wheat,
    Pickaxe,
    Axe,
    Shield,
    Fish,
    Trade,
    Work,
    Blocked,
}

impl OrderCursor {
    const COUNT: usize = 11;
    const ALL: [OrderCursor; Self::COUNT] = [
        OrderCursor::Arrow,
        OrderCursor::Attack,
        OrderCursor::Hammer,
        OrderCursor::Wheat,
        OrderCursor::Pickaxe,
        OrderCursor::Axe,
        OrderCursor::Shield,
        OrderCursor::Fish,
        OrderCursor::Trade,
        OrderCursor::Work,
        OrderCursor::Blocked,
    ];
}

pub struct CursorPlugin;

impl Plugin for CursorPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, set_cursor)
            // After input has settled `order_cursor` for this frame, and
            // before winit copies the icon in `Last`.
            .add_systems(PostUpdate, show_cursor);
    }
}

/// Every pointer, painted once at startup.
#[derive(Resource)]
struct Cursors {
    icons: [CursorIcon; OrderCursor::COUNT],
}

impl Cursors {
    fn of(&self, order: OrderCursor) -> &CursorIcon {
        &self.icons[order as usize]
    }
}

fn set_cursor(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut egui: ResMut<EguiGlobalSettings>,
    windows: Query<Entity, With<PrimaryWindow>>,
) {
    egui.enable_cursor_icon_updates = false;
    let mut cursor = |pixels: Vec<u8>, hotspot: (u16, u16)| {
        let image = Image::new(
            Extent3d {
                width: SIZE as u32,
                height: SIZE as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8UnormSrgb,
            // The window reads the pixels on the CPU.
            RenderAssetUsages::all(),
        );
        CursorIcon::Custom(CustomCursor::Image(CustomCursorImage {
            handle: images.add(image),
            hotspot,
            ..default()
        }))
    };
    let icons = std::array::from_fn(|index| {
        let order = OrderCursor::ALL[index];
        let hotspot = if order == OrderCursor::Hammer {
            HAMMER_HOTSPOT
        } else {
            HOTSPOT
        };
        cursor(badges::pixels(order), hotspot)
    });
    let cursors = Cursors { icons };
    for window in &windows {
        commands
            .entity(window)
            .insert(cursors.of(OrderCursor::Arrow).clone());
    }
    commands.insert_resource(cursors);
}

/// Whether the pointer is the hammer because a building is being placed in
/// a match that is going on. Over the pause menu (the building stays
/// chosen, for when the match goes on) it is the arrow, like on any menu.
fn hammer_shown(state: Option<&GameState>, placing: bool) -> bool {
    placing && state == Some(&GameState::InGame)
}

/// Placement wins over the order under the pointer. A menu, including the
/// pause menu, is always the plain arrow. In a match, the order decides,
/// and that includes the hammer for build and repair.
fn cursor_kind(state: Option<&GameState>, placing: bool, order: OrderCursor) -> OrderCursor {
    if hammer_shown(state, placing) {
        OrderCursor::Hammer
    } else if state == Some(&GameState::InGame) {
        order
    } else {
        OrderCursor::Arrow
    }
}

/// The pointer for this frame: the hammer while placing, the menu's arrow
/// outside a match, otherwise the order [`crate::input::InputState`] names.
fn show_cursor(
    cursors: Option<Res<Cursors>>,
    placement: Option<Res<crate::input::BuildingPlacementState>>,
    input: Option<Res<crate::input::InputState>>,
    state: Option<Res<State<GameState>>>,
    mut windows: Query<&mut CursorIcon, With<PrimaryWindow>>,
) {
    let Some(cursors) = cursors else {
        return;
    };
    let placing = placement.is_some_and(|placement| placement.placing.is_some());
    let order = input
        .as_ref()
        .map(|input| input.order_cursor)
        .unwrap_or_default();
    let wanted = cursors.of(cursor_kind(
        state.as_deref().map(|state| state.get()),
        placing,
        order,
    ));
    for mut icon in &mut windows {
        if *icon != *wanted {
            *icon = wanted.clone();
        }
    }
}

/// Signed distance from `p` to the arrow's outline: negative inside.
fn arrow_distance(p: Vec2) -> f32 {
    let mut inside = false;
    let mut nearest = f32::MAX;
    for i in 0..ARROW.len() {
        let a = Vec2::from(ARROW[i]);
        let b = Vec2::from(ARROW[(i + 1) % ARROW.len()]);
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
        nearest = nearest.min(p.distance(a + ab * t));
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    if inside {
        -nearest
    } else {
        nearest
    }
}

/// The steel at `p`: the left facet catches the light, the right is in
/// shade, both darkening toward the tail; brightest just inside the left
/// edge, where the bevel turns to the light.
fn steel(p: Vec2, depth: f32) -> [f32; 3] {
    let (r0, r1) = (Vec2::from(RIDGE.0), Vec2::from(RIDGE.1));
    let left = (r1 - r0).perp_dot(p - r0) > 0.0;
    let down = ((p.y - 2.0) / 26.0).clamp(0.0, 1.0);
    let (top, bottom) = if left {
        ([0.93, 0.94, 0.96], [0.7, 0.72, 0.76])
    } else {
        ([0.66, 0.68, 0.72], [0.42, 0.44, 0.49])
    };
    let mut colour: [f32; 3] = std::array::from_fn(|c| top[c] + (bottom[c] - top[c]) * down);
    if left && depth < 1.6 {
        colour = colour.map(|v| (v + 0.12).min(1.0));
    }
    colour
}

/// Signed distance from `p` to a box centred on `centre`, its half sides
/// `half` along `axis` and square to it: negative inside.
fn box_distance(p: Vec2, centre: Vec2, axis: Vec2, half: Vec2) -> f32 {
    let d = p - centre;
    let local = Vec2::new(d.dot(axis), d.dot(axis.perp())).abs() - half;
    local.max(Vec2::ZERO).length() + local.x.max(local.y).min(0.0)
}

/// The head tapers from its full thickness at the striking face to
/// [`PEEN_SHARE`] of it at the peen, so it reads as a hammer, not a mallet.
const PEEN_SHARE: f32 = 0.55;

fn head_distance(p: Vec2) -> f32 {
    let axis = Vec2::from(HEAD_AXIS).normalize();
    let (length, thickness) = HEAD_HALF;
    // How far along from the face (0) to the peen (1) `p` is.
    let along = (1.0 - (p - Vec2::from(HEAD_CENTRE)).dot(axis) / length) / 2.0;
    let half = thickness * (1.0 - (1.0 - PEEN_SHARE) * along.clamp(0.0, 1.0));
    box_distance(p, Vec2::from(HEAD_CENTRE), axis, Vec2::new(length, half))
}

fn handle_distance(p: Vec2) -> f32 {
    let (a, b) = (Vec2::from(HANDLE.0), Vec2::from(HANDLE.1));
    let axis = (b - a).normalize();
    box_distance(
        p,
        (a + b) / 2.0,
        axis,
        Vec2::new(a.distance(b) / 2.0, HANDLE_HALF),
    )
}

/// Signed distance from `p` to the hammer's outline: negative inside.
fn hammer_distance(p: Vec2) -> f32 {
    head_distance(p).min(handle_distance(p))
}

/// The hammer at `p`: steel on the head, lit on its upper left side and
/// brightest along that edge, and a wooden handle, lighter along its
/// upper edge and darker toward its end.
fn hammer_colour(p: Vec2, depth: f32) -> [f32; 3] {
    if head_distance(p) <= handle_distance(p) {
        let across = (p - Vec2::from(HEAD_CENTRE)).dot(Vec2::from(HEAD_AXIS).normalize().perp());
        let lit = across > 0.0;
        let mut colour = if lit {
            [0.86, 0.87, 0.9]
        } else {
            [0.5, 0.52, 0.57]
        };
        if lit && depth < 1.4 {
            colour = colour.map(|v: f32| (v + 0.1).min(1.0));
        }
        colour
    } else {
        let (a, b) = (Vec2::from(HANDLE.0), Vec2::from(HANDLE.1));
        let along = ((p - a).dot((b - a).normalize()) / a.distance(b)).clamp(0.0, 1.0);
        let upper = (p - a).perp_dot(b - a) > 0.0;
        let (light, dark) = ([0.72, 0.5, 0.3], [0.46, 0.3, 0.17]);
        let base = if upper { light } else { dark };
        base.map(|v| v * (1.0 - 0.25 * along))
    }
}

/// The arrow, `SIZE` pixels square, as sRGB RGBA bytes.
pub fn cursor_pixels() -> Vec<u8> {
    paint(arrow_distance, steel)
}

/// The hammer, `SIZE` pixels square, as sRGB RGBA bytes.
pub fn hammer_pixels() -> Vec<u8> {
    paint(hammer_distance, hammer_colour)
}

/// A pointer from its shape (`distance`, negative inside) and the colour
/// at a point that far inside it, with a dark edge and a soft shadow, as
/// sRGB RGBA bytes.
fn paint(distance: impl Fn(Vec2) -> f32, colour_at: impl Fn(Vec2, f32) -> [f32; 3]) -> Vec<u8> {
    const EDGE: f32 = 1.15;
    let outline = [0.07, 0.06, 0.05];
    let shadow_offset = Vec2::new(1.4, 1.8);
    raster(|p| {
        let d = distance(p);
        if d < -0.55 {
            (colour_at(p, -d), 1.0)
        } else if d < EDGE {
            (outline, 1.0)
        } else if distance(p - shadow_offset) < 0.8 {
            ([0.0; 3], 0.32)
        } else {
            ([0.0; 3], 0.0)
        }
    })
}

/// `SIZE` pixels square, sRGB RGBA, from a sample at each subpixel:
/// straight colour and its coverage. Subpixel colours are averaged in
/// premultiplied form and stored straight.
fn raster(sample: impl Fn(Vec2) -> ([f32; 3], f32)) -> Vec<u8> {
    const SAMPLES: usize = 4;
    let mut pixels = Vec::with_capacity(SIZE * SIZE * 4);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut rgb = [0.0f32; 3];
            let mut alpha = 0.0f32;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let p = Vec2::new(
                        x as f32 + (sx as f32 + 0.5) / SAMPLES as f32,
                        y as f32 + (sy as f32 + 0.5) / SAMPLES as f32,
                    );
                    let (colour, a) = sample(p);
                    for c in 0..3 {
                        rgb[c] += colour[c] * a;
                    }
                    alpha += a;
                }
            }
            let n = (SAMPLES * SAMPLES) as f32;
            let a = alpha / n;
            for value in rgb {
                let straight = if alpha > 0.0 { value / alpha } else { 0.0 };
                pixels.push((straight.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            pixels.push((a.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
        let i = (y * SIZE + x) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    }

    #[test]
    fn placement_requests_the_hammer_only_in_a_running_match() {
        assert!(hammer_shown(Some(&GameState::InGame), true));
        assert!(!hammer_shown(Some(&GameState::InGame), false));
        // Paused with a building still chosen: the menu gets the arrow.
        assert!(!hammer_shown(Some(&GameState::Paused), true));
        assert!(!hammer_shown(Some(&GameState::MainMenu), true));
        assert!(!hammer_shown(None, true));
    }

    #[test]
    fn the_arrow_points_from_its_hotspot() {
        let pixels = cursor_pixels();
        assert_eq!(pixels.len(), SIZE * SIZE * 4);
        // The tip is drawn, right at the hotspot.
        let (hx, hy) = (HOTSPOT.0 as usize, HOTSPOT.1 as usize);
        assert!(pixel(&pixels, hx, hy)[3] > 100);
        // Inside, light steel on the left facet, darker on the right.
        let left = pixel(&pixels, 5, 12);
        let right = pixel(&pixels, 12, 15);
        assert_eq!(left[3], 255);
        assert_eq!(right[3], 255);
        assert!(left[0] > right[0] && left[0] > 150, "{left:?} {right:?}");
        // The edge is dark, and well away from the arrow it is clear.
        assert!(pixel(&pixels, 1, 10)[0] < 60);
        assert_eq!(pixel(&pixels, 28, 4)[3], 0);
        assert_eq!(pixel(&pixels, 2, 30)[3], 0);
    }

    #[test]
    fn the_hammer_strikes_at_its_hotspot() {
        let pixels = hammer_pixels();
        assert_eq!(pixels.len(), SIZE * SIZE * 4);
        // The hotspot is on the striking face, at the head's lower left end.
        let (hx, hy) = (HAMMER_HOTSPOT.0 as usize, HAMMER_HOTSPOT.1 as usize);
        assert!(pixel(&pixels, hx, hy)[3] > 100);
        let face = Vec2::from(HEAD_CENTRE) + Vec2::from(HEAD_AXIS).normalize() * HEAD_HALF.0;
        let hotspot = Vec2::new(hx as f32 + 0.5, hy as f32 + 0.5);
        assert!(hotspot.distance(face) < 1.5, "{hotspot} {face}");
        // Grey steel on the head, brown wood on the handle.
        let steel = pixel(&pixels, 11, 10);
        let wood = pixel(&pixels, 22, 21);
        assert_eq!(steel[3], 255);
        assert_eq!(wood[3], 255);
        assert!(steel[0].abs_diff(steel[2]) < 20, "{steel:?}");
        assert!(wood[0] > wood[2] + 30, "{wood:?}");
        // Clear well away from it.
        assert_eq!(pixel(&pixels, 2, 30)[3], 0);
        assert_eq!(pixel(&pixels, 30, 2)[3], 0);
    }

    #[test]
    fn order_cursors_are_indexed_in_declaration_order() {
        assert_eq!(OrderCursor::default(), OrderCursor::Arrow);
        for (index, order) in OrderCursor::ALL.into_iter().enumerate() {
            assert_eq!(order as usize, index, "{order:?}");
        }
    }

    #[test]
    fn placement_overrides_the_order_and_a_menu_stays_the_arrow() {
        let in_game = Some(&GameState::InGame);
        assert_eq!(
            cursor_kind(in_game, true, OrderCursor::Attack),
            OrderCursor::Hammer
        );
        assert_eq!(
            cursor_kind(in_game, false, OrderCursor::Shield),
            OrderCursor::Shield
        );
        assert_eq!(
            cursor_kind(in_game, false, OrderCursor::Hammer),
            OrderCursor::Hammer
        );
        assert_eq!(
            cursor_kind(in_game, false, OrderCursor::Arrow),
            OrderCursor::Arrow
        );
        for state in [Some(&GameState::Paused), Some(&GameState::MainMenu), None] {
            assert_eq!(
                cursor_kind(state, true, OrderCursor::Fish),
                OrderCursor::Arrow,
                "{state:?}"
            );
            assert_eq!(
                cursor_kind(state, false, OrderCursor::Blocked),
                OrderCursor::Arrow,
                "{state:?}"
            );
        }
    }

    #[test]
    fn an_order_keeps_the_arrow_tip_and_adds_its_own_emblem() {
        let arrow = cursor_pixels();
        let mut seen = Vec::new();
        for order in OrderCursor::ALL {
            let pixels = badges::pixels(order);
            assert_eq!(pixels.len(), SIZE * SIZE * 4, "{order:?}");
            if order == OrderCursor::Hammer {
                assert_eq!(pixels, hammer_pixels());
                continue;
            }
            // The tip, and the steel just inside it, are the arrow's.
            let (hx, hy) = (HOTSPOT.0 as usize, HOTSPOT.1 as usize);
            assert!(pixel(&pixels, hx, hy)[3] > 100, "{order:?}");
            assert_eq!(pixel(&pixels, 5, 12), pixel(&arrow, 5, 12), "{order:?}");
            assert_eq!(pixel(&pixels, 8, 8), pixel(&arrow, 8, 8), "{order:?}");
            if order == OrderCursor::Arrow {
                assert_eq!(pixels, arrow);
                continue;
            }
            assert_ne!(pixels, arrow, "{order:?}");
            let fill = badge_fill(&pixels);
            assert!(
                fill.len() > 40,
                "{order:?} emblem is too small ({})",
                fill.len()
            );
            // The corner above the emblem stays clear, as on the plain arrow.
            assert_eq!(pixel(&pixels, 28, 4)[3], 0, "{order:?}");
            seen.push((order, pixels));
        }
        for (i, (left_order, left)) in seen.iter().enumerate() {
            for (right_order, right) in seen.iter().skip(i + 1) {
                let different = left
                    .chunks_exact(4)
                    .zip(right.chunks_exact(4))
                    .filter(|(a, b)| a != b)
                    .count();
                assert!(
                    different > 24,
                    "{left_order:?} and {right_order:?} are too alike ({different})"
                );
            }
        }
    }

    #[test]
    fn emblem_colours_survive_at_pointer_size() {
        // Count actual coloured pixels in the emblem. Thin steel tools and
        // solid coins have different amounts of outline and shadow.
        for order in [
            OrderCursor::Blocked,
            OrderCursor::Wheat,
            OrderCursor::Trade,
            OrderCursor::Fish,
        ] {
            let pixels = badges::pixels(order);
            let coloured = badge_fill(&pixels)
                .into_iter()
                .filter(|&[r, g, b, _]| match order {
                    OrderCursor::Blocked => r > 155 && g < 105 && b < 105,
                    OrderCursor::Wheat | OrderCursor::Trade => r > 160 && g > 110 && b < 125,
                    OrderCursor::Fish => g > 105 && b > r.saturating_add(30),
                    _ => false,
                })
                .count();
            assert!(
                coloured >= 8,
                "{order:?} has only {coloured} distinct colour pixels"
            );
        }
    }

    fn badge_fill(pixels: &[u8]) -> Vec<[u8; 4]> {
        (18..SIZE)
            .flat_map(|y| (19..SIZE).map(move |x| pixel(pixels, x, y)))
            .filter(|&[r, g, b, a]| a >= 220 && r.max(g).max(b) >= 45)
            .collect()
    }
}
