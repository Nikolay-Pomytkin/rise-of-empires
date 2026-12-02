//! Minimap: the square map drawn as a diamond at the bottom centre.
//!
//! The map is square in grid space. The isometric camera shows it rotated
//! 45°, so the minimap draws it the same way: grid +x runs to the upper right
//! and grid +z to the upper left, matching the world view.
//!
//! Left click or drag moves the camera. Right click orders the selection to
//! move there. Everything is read from the latest snapshot.

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{pos2, vec2, Color32, Mesh, Pos2, Rect, Shape, Stroke};
use shared::{EntityType, GameCommand, GameMap, ResourceType};

use super::hud_bar::BAR_TOP_COLOR;
use super::theme::{self, palette};
use crate::camera::{CameraState, MainCamera};
use crate::fog::FogOfWar;
use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::iso::{grid_to_screen, screen_to_grid, MAP_HALF};
use crate::render::{border_segments, layer_of, value_noise, DepthField, TerrainLayer};
use crate::session::SimSession;

/// Width and height of the minimap diamond at its normal size, in logical
/// pixels.
const BASE_SIZE: f32 = 264.0;

/// Width and height of the minimap diamond, in logical pixels, at `scale`
/// times its normal size ([`crate::settings::Settings::minimap_size`]).
pub fn minimap_size(scale: f32) -> f32 {
    BASE_SIZE * scale
}
/// Frame around the diamond.
const FRAME: f32 = 7.0;
/// Raised housing around the frame.
const CREST: f32 = 12.0;
/// Gap between the diamond's bottom point and the bottom of the screen.
const BOTTOM_GAP: f32 = 8.0;

/// Distance from the minimap centre to the outer corners of its crest, at
/// `scale` times its normal size.
pub fn minimap_outer_radius(scale: f32) -> f32 {
    minimap_size(scale) * 0.5 + FRAME + CREST
}

/// Height from the bottom of the screen to the top of the crest, so other
/// bottom-centre panels can sit above it, at `scale` times its normal size.
pub fn minimap_footprint(scale: f32) -> f32 {
    BOTTOM_GAP + minimap_size(scale) * 0.5 + minimap_outer_radius(scale)
}

const TREE: Color32 = Color32::from_rgb(22, 48, 20);

/// Half the map's side in grid units, including the outer half tile.
fn map_half_side() -> f32 {
    MAP_HALF as f32 + 0.5
}

/// The map's diamond as drawn this frame: where its centre is on screen, and
/// its width and height.
#[derive(Clone, Copy)]
struct Diamond {
    center: Pos2,
    size: f32,
}

impl Diamond {
    /// Screen pixels per grid unit along each of the diamond's axes.
    fn scale(self) -> f32 {
        self.size * 0.5 / (2.0 * map_half_side())
    }

    /// Grid (x, z) to a point on the minimap.
    fn to_minimap(self, grid: Vec2) -> Pos2 {
        let scale = self.scale();
        self.center
            + vec2(
                (grid.x - grid.y) * scale,
                // Screen y grows downwards; grid x + z grows up the map.
                -(grid.x + grid.y) * scale,
            )
    }

    /// Inverse of [`Self::to_minimap`].
    fn to_grid(self, point: Pos2) -> Vec2 {
        let scale = self.scale();
        let across = (point.x - self.center.x) / scale; // x - z
        let up = -(point.y - self.center.y) / scale; // x + z
        Vec2::new((across + up) * 0.5, (up - across) * 0.5)
    }

    /// Whether a point lies on the diamond (with a little slack for its edge).
    fn contains(self, point: Pos2) -> bool {
        let d = point - self.center;
        d.x.abs() + d.y.abs() <= self.size * 0.5 + 1.0
    }

    /// The four corners, outset by `pad`: bottom, right, top, left.
    fn corners(self, pad: f32) -> [Pos2; 4] {
        let r = self.size * 0.5 + pad;
        [
            self.center + vec2(0.0, r),
            self.center + vec2(r, 0.0),
            self.center + vec2(0.0, -r),
            self.center + vec2(-r, 0.0),
        ]
    }
}

pub fn ui_minimap(
    mut contexts: EguiContexts,
    // Rebuilt when the map changes (keyed by its digest).
    mut terrain: Local<Option<(u64, egui::TextureHandle)>>,
    fog: Option<Res<FogOfWar>>,
    state: Res<State<GameState>>,
    selection: Res<SelectionState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut camera: Query<(&mut Transform, &CameraState), With<MainCamera>>,
    mut session: NonSendMut<SimSession>,
    settings: Res<crate::settings::Settings>,
) {
    // The fog overlay is the world's own fog texture. Building a second
    // texture for egui and replacing it every few frames made the browser
    // draw a frame without fog (on the minimap and the map) each time.
    let fog_overlay = fog
        .as_deref()
        .map(|fog| contexts.add_image(EguiTextureHandle::Weak(fog.image().id())));
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let Some(map) = session.runtime.as_ref().map(|runtime| runtime.map()) else {
        return;
    };
    if terrain.as_ref().map(|(digest, _)| *digest) != Some(map.digest()) {
        let image = terrain_image(map);
        *terrain = Some((
            map.digest(),
            ctx.load_texture("minimap_terrain", image, egui::TextureOptions::LINEAR),
        ));
    }
    let texture = terrain.as_ref().map(|(_, handle)| handle.id()).unwrap();

    let interactive = *state.get() == GameState::InGame;
    let size = minimap_size(settings.minimap_size);
    let outer = 2.0 * minimap_outer_radius(settings.minimap_size);
    // The crest's lower corner hangs below the bottom of the screen.
    let below = outer * 0.5 - size * 0.5 - BOTTOM_GAP;
    egui::Area::new(egui::Id::new("minimap"))
        .anchor(egui::Align2::CENTER_BOTTOM, [0.0, below])
        .constrain(false)
        .show(ctx, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(vec2(outer, outer), egui::Sense::click_and_drag());
            let d = Diamond {
                center: rect.center(),
                size,
            };
            let painter = ui.painter_at(rect);

            paint_crest(&painter, d);
            paint_frame(&painter, d);
            paint_map_layer(&painter, d, texture);
            if let Some(overlay) = fog_overlay {
                paint_map_layer(&painter, d, overlay);
            }
            if let Some(runtime) = session.runtime.as_ref() {
                paint_borders(
                    &painter,
                    d,
                    runtime.territory(),
                    selection.active_player,
                    fog.as_deref(),
                );
            }
            if let Some(snapshot) = session.current.as_ref() {
                paint_entities(&painter, d, snapshot, &selection, fog.as_deref());
            }
            painter.add(Shape::closed_line(
                d.corners(0.0).to_vec(),
                Stroke::new(1.0, palette::GOLD),
            ));
            if let (Ok(window), Ok((transform, camera_state))) = (windows.single(), camera.single())
            {
                paint_view(&painter, d, window, transform, camera_state.zoom);
            }

            if !interactive {
                return;
            }
            let Some(pointer) = response.interact_pointer_pos() else {
                return;
            };
            let held_primary = ui.input(|input| input.pointer.primary_down());
            if held_primary && (response.dragged() || d.contains(pointer)) {
                // Dragging may leave the diamond; keep the view on the map.
                let grid = d
                    .to_grid(pointer)
                    .clamp(Vec2::splat(-MAP_HALF as f32), Vec2::splat(MAP_HALF as f32));
                if let Ok((mut transform, _)) = camera.single_mut() {
                    let world = grid_to_screen(grid.x, grid.y);
                    transform.translation.x = world.x;
                    transform.translation.y = world.y;
                }
            }
            if response.secondary_clicked() && d.contains(pointer) && !selection.is_empty() {
                let grid = d.to_grid(pointer);
                session.enqueue(GameCommand::Move {
                    entities: selection.selected.clone(),
                    target_x: grid.x,
                    target_z: grid.y,
                });
            }
        });
}

/// The housing round the minimap: a diamond of the panels' ink, with their
/// gilded double rule round it and a gem at the top.
fn paint_crest(painter: &egui::Painter, d: Diamond) {
    painter.add(Shape::convex_polygon(
        d.corners(FRAME + CREST).to_vec(),
        BAR_TOP_COLOR,
        Stroke::NONE,
    ));
    painter.add(Shape::closed_line(
        d.corners(FRAME + CREST).to_vec(),
        Stroke::new(1.5, palette::GOLD),
    ));
    painter.add(Shape::closed_line(
        d.corners(FRAME + CREST - 4.5).to_vec(),
        Stroke::new(1.0, palette::GOLD_DIM),
    ));
    theme::paint_diamond(
        painter,
        d.center + vec2(0.0, -(d.size * 0.5 + FRAME + CREST - 0.5)),
        4.0,
        palette::GOLD,
    );
}

fn paint_frame(painter: &egui::Painter, d: Diamond) {
    painter.add(Shape::convex_polygon(
        d.corners(FRAME).to_vec(),
        palette::HUD,
        Stroke::new(1.0, palette::GOLD_DIM),
    ));
    for corner in d.corners(FRAME - 1.0) {
        theme::paint_diamond(painter, corner, 3.5, palette::GOLD);
    }
}

/// A map-sized texture (terrain, or the fog over it) laid on the diamond.
fn paint_map_layer(painter: &egui::Painter, d: Diamond, texture: egui::TextureId) {
    // Texture u runs along grid x, v along grid z. The corners, in the order
    // `Diamond::corners` returns them, are grid (-,-), (+,-), (+,+), (-,+).
    let corners = d.corners(0.0);
    let uvs = [
        pos2(0.0, 0.0),
        pos2(1.0, 0.0),
        pos2(1.0, 1.0),
        pos2(0.0, 1.0),
    ];
    let mut mesh = Mesh::with_texture(texture);
    for (pos, uv) in corners.into_iter().zip(uvs) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv,
            color: Color32::WHITE,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

fn paint_entities(
    painter: &egui::Painter,
    d: Diamond,
    snapshot: &shared::WorldSnapshot,
    selection: &SelectionState,
    fog: Option<&FogOfWar>,
) {
    // Resources first so units and buildings draw on top of them. Only what
    // the fog of war lets this player see.
    let mut ordered: Vec<&shared::EntitySnapshot> = snapshot
        .entities
        .iter()
        .filter(|entity| {
            fog.is_none_or(|fog| {
                fog.shows(
                    selection.active_player,
                    entity.owner,
                    entity.position[0],
                    entity.position[2],
                )
            })
        })
        .collect();
    ordered.sort_by_key(|entity| match entity.entity_type {
        EntityType::ResourceNode(_) => 0,
        EntityType::Building(_) => 1,
        EntityType::Unit(_) => 2,
    });

    for entity in ordered {
        let at = d.to_minimap(Vec2::new(entity.position[0], entity.position[2]));
        let team = theme::team_color(entity.owner);
        let selected = selection.selected.contains(&entity.id);
        match entity.entity_type {
            EntityType::ResourceNode(kind) => {
                let color = match kind {
                    // Fish sites, out on the water.
                    ResourceType::Food => egui::Color32::from_rgb(196, 232, 240),
                    ResourceType::Wood => TREE,
                    ResourceType::Stone => palette::STONE,
                    ResourceType::Gold => palette::GOLD_COIN,
                    ResourceType::Knowledge => palette::KNOWLEDGE,
                };
                let radius = if kind == ResourceType::Wood { 1.6 } else { 2.4 };
                painter.circle_filled(at, radius, color);
            }
            EntityType::Building(_) => {
                theme::paint_diamond(painter, at, 6.0, palette::INK_DEEP);
                theme::paint_diamond(painter, at, 4.5, team);
                if selected {
                    outline_diamond(painter, at, 6.5);
                }
            }
            EntityType::Unit(_) => {
                let dot = Rect::from_center_size(at, vec2(3.0, 3.0));
                painter.rect_filled(dot.expand(0.75), 0.0, palette::INK_DEEP);
                painter.rect_filled(dot, 0.0, team);
                if selected {
                    painter.rect_stroke(
                        dot.expand(1.5),
                        0.0,
                        Stroke::new(1.0, Color32::WHITE),
                        egui::StrokeKind::Outside,
                    );
                }
            }
        }
    }
}

/// Borders as thin team-coloured lines. They are drawn over the fog, so
/// other players' borders are left out where the map is still unexplored:
/// a rival across the sea is not given away before it is found.
fn paint_borders(
    painter: &egui::Painter,
    d: Diamond,
    territory: &shared::Territory,
    viewer: shared::PlayerId,
    fog: Option<&FogOfWar>,
) {
    for (player, segments) in border_segments(territory) {
        let color = theme::team_color(Some(player));
        let stroke = Stroke::new(1.25, color);
        for [a, b] in segments {
            let mid = (a + b) * 0.5;
            if fog.is_some_and(|fog| !fog.shows_border(viewer, player, mid.x, mid.y)) {
                continue;
            }
            painter.line_segment([d.to_minimap(a), d.to_minimap(b)], stroke);
        }
    }
}

fn outline_diamond(painter: &egui::Painter, at: Pos2, radius: f32) {
    painter.add(Shape::closed_line(
        vec![
            at + vec2(0.0, -radius),
            at + vec2(radius, 0.0),
            at + vec2(0.0, radius),
            at + vec2(-radius, 0.0),
        ],
        Stroke::new(1.0, Color32::WHITE),
    ));
}

/// Outline of what the camera currently shows.
fn paint_view(painter: &egui::Painter, d: Diamond, window: &Window, camera: &Transform, zoom: f32) {
    let half = Vec2::new(window.width(), window.height()) * 0.5 * zoom;
    let middle = camera.translation.truncate();
    // The projection is linear and the minimap axes line up with screen
    // axes, so the view stays an axis-aligned rectangle.
    let a = d.to_minimap(screen_to_grid(middle - half));
    let b = d.to_minimap(screen_to_grid(middle + half));
    let view = Rect::from_two_pos(a, b);
    let clip = Rect::from_center_size(d.center, vec2(d.size, d.size));
    painter.with_clip_rect(clip).rect_stroke(
        view,
        0.0,
        Stroke::new(1.25, palette::PARCHMENT),
        egui::StrokeKind::Middle,
    );
}

/// The map at one texel per tile: painted grass, sand along the coasts, and
/// water that darkens away from land.
fn terrain_image(map: &GameMap) -> egui::ColorImage {
    let half = map.half();
    let side = (half * 2 + 1) as usize;
    let stops: [(f32, [f32; 3]); 5] = [
        (0.0, [0.19, 0.33, 0.15]),
        (0.35, [0.27, 0.45, 0.19]),
        (0.6, [0.38, 0.56, 0.23]),
        (0.8, [0.5, 0.62, 0.28]),
        (1.0, [0.63, 0.66, 0.36]),
    ];
    let shallow = [0.42, 0.7, 0.74];
    let deep = [0.1, 0.2, 0.36];
    let depth = DepthField::new(map);
    let mut pixels = Vec::with_capacity(side * side);
    // Row v is grid z, column u is grid x.
    for row in 0..side {
        for col in 0..side {
            let (x, z) = (col as i32 - half, row as i32 - half);
            let rgb = match layer_of(map, x, z) {
                TerrainLayer::Grass => {
                    let (fx, fz) = (col as f32, row as f32);
                    let v = 0.6 * value_noise(fx / 14.0, fz / 14.0, 1)
                        + 0.4 * value_noise(fx / 5.0, fz / 5.0, 2);
                    palette_at(&stops, 0.15 + v * 0.65)
                }
                TerrainLayer::Sand => [0.8, 0.71, 0.5],
                TerrainLayer::Water => {
                    let t = depth.tile(x, z).sqrt();
                    [0, 1, 2].map(|i| shallow[i] + (deep[i] - shallow[i]) * t)
                }
            };
            pixels.push(Color32::from_rgb(
                (rgb[0] * 255.0) as u8,
                (rgb[1] * 255.0) as u8,
                (rgb[2] * 255.0) as u8,
            ));
        }
    }
    egui::ColorImage::new([side, side], pixels)
}

fn palette_at(stops: &[(f32, [f32; 3])], v: f32) -> [f32; 3] {
    let v = v.clamp(0.0, 1.0);
    for pair in stops.windows(2) {
        let ((p0, c0), (p1, c1)) = (pair[0], pair[1]);
        if v <= p1 {
            let t = (v - p0) / (p1 - p0);
            return [0, 1, 2].map(|i| c0[i] + (c1[i] - c0[i]) * t);
        }
    }
    stops[stops.len() - 1].1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diamond_at(center: Pos2) -> Diamond {
        Diamond {
            center,
            size: minimap_size(1.0),
        }
    }

    #[test]
    fn map_corners_land_on_diamond_points() {
        let c = pos2(300.0, 200.0);
        let d = diamond_at(c);
        let l = map_half_side();
        let r = d.size * 0.5;
        let near = |a: Pos2, b: Pos2| (a - b).length() < 1e-3;
        // Grid +x runs to the upper right, +z to the upper left, as on screen.
        assert!(near(d.to_minimap(Vec2::new(-l, -l)), c + vec2(0.0, r)));
        assert!(near(d.to_minimap(Vec2::new(l, -l)), c + vec2(r, 0.0)));
        assert!(near(d.to_minimap(Vec2::new(l, l)), c + vec2(0.0, -r)));
        assert!(near(d.to_minimap(Vec2::new(-l, l)), c + vec2(-r, 0.0)));
    }

    #[test]
    fn minimap_matches_world_orientation() {
        // Moving along +x on the map moves right and up both on screen and on the minimap.
        let screen = grid_to_screen(1.0, 0.0);
        let mini = diamond_at(pos2(0.0, 0.0)).to_minimap(Vec2::new(1.0, 0.0));
        assert!(screen.x > 0.0 && screen.y > 0.0);
        assert!(mini.x > 0.0 && mini.y < 0.0);
    }

    #[test]
    fn minimap_roundtrips() {
        let d = diamond_at(pos2(120.0, 80.0));
        for grid in [Vec2::ZERO, Vec2::new(10.0, -20.0), Vec2::new(-63.0, 40.5)] {
            let back = d.to_grid(d.to_minimap(grid));
            assert!((back - grid).length() < 1e-3, "{grid:?} -> {back:?}");
        }
    }

    #[test]
    fn diamond_hit_test() {
        let c = pos2(0.0, 0.0);
        let d = diamond_at(c);
        assert!(d.contains(c));
        assert!(d.contains(c + vec2(d.size * 0.25, d.size * 0.25)));
        assert!(!d.contains(c + vec2(d.size * 0.4, d.size * 0.4)));
    }

    #[test]
    fn the_size_setting_scales_the_diamond() {
        assert_eq!(minimap_size(0.5), minimap_size(1.0) * 0.5);
        assert!(minimap_footprint(1.5) > minimap_footprint(1.0));
    }
}
