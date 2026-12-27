//! The minimap floats at lower right or sits in the Classic bottom bar.
//!
//! The map is square in grid space. The isometric camera shows it rotated
//! 45° and squashed to half its height. The minimap keeps the same
//! orientation at both aspect ratios. Grid +x runs to the upper
//! right and grid +z to the upper left, matching the world view.
//!
//! Left click or drag moves the camera. Right click orders the selection to
//! move there. Everything is read from the latest snapshot. While the player
//! is told they are under attack, a red ring pulses where
//! ([`paint_alarm`]).

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{pos2, vec2, Color32, Mesh, Pos2, Rect, Shape, Stroke};
use shared::{Biome, EntityType, GameCommand, GameMap, ResourceType};

mod marks;

use super::hud_bar::{BarLayout, BAR_TOP_COLOR};
use super::theme::{self, palette};
use crate::camera::{CameraState, MainCamera};
use crate::fog::FogOfWar;
use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::iso::{grid_to_screen, screen_to_grid, MAP_HALF};
use crate::render::{layer_of, value_noise, BiomeField, DepthField, DrawnBorders, TerrainLayer};
use crate::session::SimSession;
use crate::settings::HudLayout;

/// Terrain size at the default setting, before adding the narrow frame.
/// Classic mirrors the isometric camera. Crown is closer to square to
/// make it easier to aim at distant sites in the corner of the window.
pub(super) fn map_size(mode: HudLayout) -> egui::Vec2 {
    match mode {
        HudLayout::Crown => vec2(232., 186.),
        HudLayout::Classic => vec2(252., 130.),
    }
}

const FRAME: f32 = 4.;
const CREST: f32 = 4.;

pub(super) fn minimap_extent(mode: HudLayout, scale: f32) -> egui::Vec2 {
    let size = map_size(mode);
    size * scale + corner_out(size.y / size.x) * (2. * (FRAME + CREST))
}

const TREE: Color32 = Color32::from_rgb(22, 48, 20);

/// The ring where the player is under attack: a red brighter than any
/// team's, so it is not taken for a rival's border.
const ALARM: Color32 = Color32::from_rgb(255, 52, 40);
/// The ring's radius on a minimap of normal size, in logical pixels.
const ALARM_RADIUS: f32 = 8.0;
/// The radius of the dot at its middle, likewise.
const ALARM_DOT: f32 = 2.0;
/// Seconds between two of the rings that spread out from it.
const ALARM_PULSE: f32 = 1.1;

/// Half the map's side in grid units, including the outer half tile.
fn map_half_side() -> f32 {
    MAP_HALF as f32 + 0.5
}

/// Shared by terrain, symbols, the view rectangle and pointer conversion.
/// The setup preview keeps its square projection in either HUD layout.
#[derive(Clone, Copy)]
pub(super) struct Diamond {
    pub center: Pos2,
    pub width: f32,
    pub aspect: f32,
}

/// The map as the minimap paints it: the ground, with nothing on it. Made
/// again when the map changes, which its digest tells.
#[derive(Resource, Default)]
pub struct MapPicture(Option<(u64, egui::TextureHandle)>);

impl MapPicture {
    pub(super) fn of(&mut self, ctx: &egui::Context, map: &GameMap) -> egui::TextureId {
        if let Some((digest, texture)) = &self.0 {
            if *digest == map.digest() {
                return texture.id();
            }
        }
        let image = terrain_image(map);
        let texture = ctx.load_texture("minimap_terrain", image, egui::TextureOptions::LINEAR);
        let id = texture.id();
        self.0 = Some((map.digest(), texture));
        id
    }
}

/// How much further out a corner of the diamond moves when its edges move
/// out by one pixel: across and up and down. (A diamond with half-axes 1
/// and `aspect`: its edge's normal tilts by sqrt(1 + aspect^2).)
fn corner_out(aspect: f32) -> egui::Vec2 {
    let tilt = (1.0 + aspect * aspect).sqrt();
    vec2(tilt / aspect, tilt)
}

impl Diamond {
    /// Half the diamond's width and height.
    fn half(self) -> egui::Vec2 {
        vec2(self.width * 0.5, self.width * 0.5 * self.aspect)
    }

    /// Screen pixels per grid unit along each of the diamond's axes, across
    /// and up.
    fn scale(self) -> egui::Vec2 {
        self.half() / (2.0 * map_half_side())
    }

    /// Grid (x, z) to a point on the minimap.
    pub fn to_minimap(self, grid: Vec2) -> Pos2 {
        let scale = self.scale();
        self.center
            + vec2(
                (grid.x - grid.y) * scale.x,
                // Screen y grows downwards; grid x + z grows up the map.
                -(grid.x + grid.y) * scale.y,
            )
    }

    /// Inverse of [`Self::to_minimap`].
    fn to_grid(self, point: Pos2) -> Vec2 {
        let scale = self.scale();
        let across = (point.x - self.center.x) / scale.x; // x - z
        let up = -(point.y - self.center.y) / scale.y; // x + z
        Vec2::new((across + up) * 0.5, (up - across) * 0.5)
    }

    /// Whether a point lies on the diamond (with a little slack for its edge).
    fn contains(self, point: Pos2) -> bool {
        let d = point - self.center;
        let half = self.half();
        d.x.abs() / half.x + d.y.abs() / half.y <= 1.0 + 1.0 / half.y
    }

    /// The four corners, with the edges moved out by `pad`: bottom, right,
    /// top, left.
    pub fn corners(self, pad: f32) -> [Pos2; 4] {
        let r = self.half() + corner_out(self.aspect) * pad;
        [
            self.center + vec2(0.0, r.y),
            self.center + vec2(r.x, 0.0),
            self.center + vec2(0.0, -r.y),
            self.center + vec2(-r.x, 0.0),
        ]
    }
}

fn diamond_in(layout: &BarLayout) -> Diamond {
    let size = map_size(if layout.map_slot.is_some() {
        HudLayout::Classic
    } else {
        HudLayout::Crown
    });
    Diamond {
        center: layout.minimap.center(),
        width: size.x * layout.minimap_scale,
        aspect: size.y / size.x,
    }
}

pub fn ui_minimap(
    mut contexts: EguiContexts,
    mut terrain: ResMut<MapPicture>,
    // Rebuilt when the roads change (keyed by their digest).
    mut roads: Local<Option<(u64, egui::TextureHandle)>>,
    fog: Option<Res<FogOfWar>>,
    borders: Res<DrawnBorders>,
    state: Res<State<GameState>>,
    mut selection: ResMut<SelectionState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut camera: Query<(&mut Transform, &CameraState), With<MainCamera>>,
    mut session: NonSendMut<SimSession>,
    settings: Res<crate::settings::Settings>,
    news: Res<super::battle::BattleNews>,
    mut input: ResMut<crate::input::InputState>,
    mut marks: Local<marks::Marks>,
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
    let Some(map) = session.info.as_ref().map(|info| info.map()) else {
        return;
    };
    let texture = terrain.of(ctx, map);
    let road_texture = session.info.as_ref().and_then(|info| {
        let network = info.roads();
        if network.is_empty() {
            return None;
        }
        if roads.as_ref().map(|(digest, _)| *digest) != Some(network.digest()) {
            let image = road_image(network, info.map().half());
            *roads = Some((
                network.digest(),
                ctx.load_texture("minimap_roads", image, egui::TextureOptions::LINEAR),
            ));
        }
        roads.as_ref().map(|(_, handle)| handle.id())
    });

    let interactive = *state.get() == GameState::InGame;
    let layout = super::hud_bar::bar_layout(ctx.viewport_rect(), &settings);
    let d = diamond_in(&layout);
    if d.width <= 0. {
        return;
    }
    // Where the camera looks, for the idle buttons' nearest unit.
    let looking_at = camera.single().map_or(Vec2::ZERO, |(transform, _)| {
        screen_to_grid(transform.translation.truncate())
    });
    let response = map_surface(ctx, &layout, d, |ui| {
        let painter = ui.painter_at(layout.minimap.expand(6.0));
        paint_crest(&painter, d);
        paint_frame(&painter, d);
        paint_map_layer(&painter, d, texture, Color32::WHITE);
        if let Some(roads) = road_texture {
            paint_map_layer(&painter, d, roads, Color32::WHITE);
        }
        if let Some(overlay) = fog_overlay {
            // Only alpha carries minimap fog. RGB is the world shader's data.
            paint_map_layer(&painter, d, overlay, Color32::BLACK);
        }
        let view = marks::View {
            place: (d.center, d.width, d.aspect),
            map: map.digest(),
            player: selection.active_player,
            selected: selection.selected.clone(),
        };
        marks.paint(&painter, view, |painter| {
            paint_borders(
                painter,
                d,
                &borders,
                selection.active_player,
                fog.as_deref(),
            );
            if let Some(snapshot) = session.current.as_ref() {
                // Resources first, so units and buildings draw on top of them.
                if let Some(info) = session.info.as_ref() {
                    paint_nodes(painter, d, info.nodes(), &selection, fog.as_deref());
                    paint_rares(painter, d, info.rares(), &selection, fog.as_deref());
                }
                paint_entities(painter, d, snapshot, &selection, fog.as_deref());
            }
        });
        painter.add(Shape::closed_line(
            d.corners(0.0).to_vec(),
            Stroke::new(1.0_f32, palette::GOLD),
        ));
        if let (Ok(window), Ok((transform, camera_state))) = (windows.single(), camera.single()) {
            paint_view(&painter, d, window, transform, camera_state.zoom);
        }
        // The warning is public, even where the underlying ground is dark.
        if let Some(world) = &session.current {
            for shot in &world.missiles.strikes {
                let center = d.to_minimap(Vec2::new(shot.target.0 as f32, shot.target.1 as f32));
                let incoming = world.tick < shot.impact;
                let ink = if incoming {
                    Color32::from_rgb(255, 91, 59)
                } else {
                    palette::GOLD_BRIGHT
                };
                let r = if incoming {
                    8. + (world.tick % 20) as f32 * 0.22
                } else {
                    15.
                };
                painter.circle_filled(center, 3., ink);
                painter.circle_stroke(center, r, Stroke::new(3., palette::INK_DEEP));
                painter.circle_stroke(center, r, Stroke::new(1.8, ink));
            }
        }
        // Where the player is under attack, over everything on the map.
        if let Some((sites, age, fade)) = news.alarm() {
            for site in sites {
                paint_alarm(
                    &painter,
                    d.to_minimap(*site),
                    layout.minimap_scale,
                    age,
                    fade,
                );
            }
        }
        super::idle_buttons::show(
            ui,
            &layout,
            &session,
            &mut selection,
            looking_at,
            interactive,
        );
    });
    if !interactive {
        return;
    }
    if let Some((response, pointer)) = response {
        let panning = ctx.input(|input| {
            input.pointer.primary_down()
                && input.pointer.press_origin().is_some_and(|p| d.contains(p))
        });
        if panning {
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
        let grid = d.to_grid(pointer);
        let shift = ctx.input(|input| input.modifiers.shift);
        if response.secondary_clicked()
            && d.contains(pointer)
            && crate::input::sorties::raid_from_afar(
                &mut session,
                &selection,
                &mut input.armed,
                (grid, shift),
                fog.as_deref(),
            )
        {
            // Air bases don't walk: their squadrons went.
        } else if response.secondary_clicked() && d.contains(pointer) && !selection.is_empty() {
            crate::input::travel_hint(&mut session, &selection.selected, grid, fog.as_deref());
            let order = GameCommand::Move {
                entities: selection.selected.clone(),
                target_x: grid.x,
                target_z: grid.y,
                facing: None,
            };
            crate::input::give(&mut session, order, shift);
        }
    }
}

/// Classic consumes input across the bar. Crown leaves the ground around
/// the diamond and the two separate idle buttons open to world orders.
fn map_surface(
    ctx: &egui::Context,
    layout: &BarLayout,
    d: Diamond,
    paint: impl FnOnce(&mut egui::Ui),
) -> Option<(egui::Response, Pos2)> {
    let response = egui::Area::new(egui::Id::new(("minimap", layout.map_slot.is_some())))
        .fixed_pos(layout.map_slot.unwrap_or(layout.minimap).min)
        .constrain(false)
        .interactable(layout.map_slot.is_some())
        .show(ctx, |ui| {
            let slot_response = layout.map_slot.map(|slot| {
                let (rect, response) =
                    ui.allocate_exact_size(slot.size(), egui::Sense::click_and_drag());
                super::hud_bar::paint_strip(ui.painter(), rect);
                for x in [rect.left() + 2., rect.right() - 2.] {
                    ui.painter().vline(
                        x,
                        rect.top() + 5. ..=rect.bottom() - 6.,
                        Stroke::new(1., palette::GOLD_DIM),
                    );
                    theme::paint_diamond(ui.painter(), pos2(x, rect.top() + 5.), 3., palette::GOLD);
                }
                response
            });
            paint(ui);
            slot_response
        })
        .inner;
    match response {
        Some(r) => r.interact_pointer_pos().map(|p| (r, p)),
        None => map_response(ctx, d),
    }
}

/// A drag still belongs to its original band when it crosses the diamond.
fn map_response(ctx: &egui::Context, d: Diamond) -> Option<(egui::Response, Pos2)> {
    let mut active = None;
    for (k, strip) in housing_strips(d.corners(FRAME + CREST), STRIP)
        .into_iter()
        .enumerate()
    {
        egui::Area::new(egui::Id::new(("minimap_band", k)))
            .fixed_pos(strip.min)
            .constrain(false)
            .show(ctx, |ui| {
                let (_, response) =
                    ui.allocate_exact_size(strip.size(), egui::Sense::click_and_drag());
                if let Some(pointer) = response.interact_pointer_pos() {
                    active = Some((response, pointer));
                }
            });
    }
    active
}

/// Thin bands follow both slopes, leaving the ground beside the map clickable.
const STRIP: f32 = 6.0;

fn housing_strips(corners: [Pos2; 4], step: f32) -> Vec<Rect> {
    let [bottom, right, top, left] = corners;
    let (mid, half) = ((left.y + right.y) / 2.0, (right.x - left.x) / 2.0);
    let width_at = |y: f32| {
        let k = if y <= mid {
            (y - top.y) / (mid - top.y)
        } else {
            (bottom.y - y) / (bottom.y - mid)
        };
        half * k.clamp(0.0, 1.0)
    };
    let mut strips = Vec::new();
    let mut y0 = top.y;
    while y0 < bottom.y {
        let y1 = (y0 + step).min(bottom.y);
        let widest = width_at(mid.clamp(y0, y1));
        if widest > 0.0 {
            strips.push(Rect::from_min_max(
                pos2(top.x - widest, y0),
                pos2(top.x + widest, y1),
            ));
        }
        y0 = y1;
    }
    strips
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
        Stroke::new(1.5_f32, palette::GOLD),
    ));
    theme::paint_diamond(painter, d.corners(FRAME + CREST)[2], 4.0, palette::GOLD);
}

fn paint_frame(painter: &egui::Painter, d: Diamond) {
    painter.add(Shape::convex_polygon(
        d.corners(FRAME).to_vec(),
        palette::HUD,
        Stroke::new(1.0_f32, palette::GOLD_DIM),
    ));
    for corner in d.corners(FRAME - 1.0) {
        theme::paint_diamond(painter, corner, 3.5, palette::GOLD);
    }
}

/// Use the same projection for the setup screen’s landscape and city markers.
pub(super) fn paint_preview(
    painter: &egui::Painter,
    rect: Rect,
    texture: egui::TextureId,
    starts: &[(f32, f32)],
    colors: &[u8; shared::MAX_STARTS],
) {
    let d = Diamond {
        center: rect.center(),
        width: rect.width() - 12.0,
        aspect: 1.,
    };
    paint_map_layer(painter, d, texture, Color32::WHITE);
    painter.add(Shape::closed_line(
        d.corners(0.0).to_vec(),
        Stroke::new(1.0_f32, palette::GOLD_DIM),
    ));
    let size = (d.width / 38.).clamp(3.2, 6.8);
    for (index, (&(x, z), &color)) in starts.iter().zip(colors).enumerate() {
        let at = d.to_minimap(Vec2::new(x, z));
        let [r, g, b] = crate::render::TEAM_RGB[usize::from(color)];
        if index == 0 {
            theme::paint_diamond(painter, at, size + 4., palette::INK_DEEP);
            theme::paint_diamond(painter, at, size + 3., palette::GOLD_BRIGHT);
        }
        theme::paint_diamond(painter, at, size + 1.4, palette::INK_DEEP);
        theme::paint_diamond(painter, at, size, Color32::from_rgb(r, g, b));
    }
}

/// A map-sized texture (terrain, or the fog over it) laid on the diamond.
pub(super) fn paint_map_layer(
    painter: &egui::Painter,
    d: Diamond,
    texture: egui::TextureId,
    tint: Color32,
) {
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
            color: tint,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// The map's trees, peaks, fish and oil seeps the player has found.
fn paint_nodes(
    painter: &egui::Painter,
    d: Diamond,
    nodes: &[shared::MapNode],
    selection: &SelectionState,
    fog: Option<&FogOfWar>,
) {
    for node in nodes {
        let [x, _, z] = node.position;
        if fog.is_some_and(|fog| !fog.shows(selection.active_player, None, x, z)) {
            continue;
        }
        let color = match node.resource {
            // Fish sites, out on the water.
            ResourceType::Food => egui::Color32::from_rgb(196, 232, 240),
            ResourceType::Wood => TREE,
            ResourceType::Stone => palette::STONE,
            ResourceType::Gold => palette::GOLD_COIN,
            ResourceType::Knowledge => palette::KNOWLEDGE,
            ResourceType::Oil => palette::OIL,
        };
        let radius = if node.resource == ResourceType::Wood {
            1.6
        } else {
            2.4
        };
        painter.circle_filled(d.to_minimap(Vec2::new(x, z)), radius, color);
    }
}

/// The rare resource sites the player has found: a small gold-rimmed
/// diamond each, so they stand out from the nodes.
fn paint_rares(
    painter: &egui::Painter,
    d: Diamond,
    sites: &[shared::MapRare],
    selection: &SelectionState,
    fog: Option<&FogOfWar>,
) {
    for site in sites {
        let (x, z) = site.at();
        if fog.is_some_and(|fog| !fog.shows(selection.active_player, None, x, z)) {
            continue;
        }
        let at = d.to_minimap(Vec2::new(x, z));
        let r = 3.2;
        painter.add(Shape::convex_polygon(
            vec![
                at + egui::vec2(0.0, -r),
                at + egui::vec2(r, 0.0),
                at + egui::vec2(0.0, r),
                at + egui::vec2(-r, 0.0),
            ],
            egui::Color32::from_rgb(196, 120, 220),
            Stroke::new(1.0_f32, palette::GOLD_BRIGHT),
        ));
    }
}

fn paint_entities(
    painter: &egui::Painter,
    d: Diamond,
    snapshot: &shared::WorldSnapshot,
    selection: &SelectionState,
    fog: Option<&FogOfWar>,
) {
    // Buildings first, so units draw on top of them. Only what the fog of
    // war lets this player see.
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
    ordered.sort_by_key(|entity| matches!(entity.entity_type, EntityType::Unit(_)));

    for entity in ordered {
        let at = d.to_minimap(Vec2::new(entity.position[0], entity.position[2]));
        let team = theme::team_color(entity.owner);
        let selected = selection.selected.contains(&entity.id);
        match entity.entity_type {
            // Not in snapshots: `paint_nodes` draws them.
            EntityType::ResourceNode(_) => {}
            EntityType::Building(_) => {
                theme::paint_diamond(painter, at, 6.0, palette::INK_DEEP);
                theme::paint_diamond(painter, at, 4.5, team);
                if selected {
                    outline_diamond(painter, at, 6.5);
                }
            }
            EntityType::Unit(_) if entity.air.is_some() => {
                // An arrowhead, the way they fly; nothing while they are in
                // their base.
                if let Some(air) = entity.air.filter(|_| entity.airborne()) {
                    let ahead = d.to_minimap(
                        Vec2::new(entity.position[0], entity.position[2]) + Vec2::from(air.heading),
                    );
                    let edge = if selected {
                        Color32::WHITE
                    } else {
                        palette::INK_DEEP
                    };
                    paint_arrowhead(painter, at, (ahead - at).normalized(), team, edge);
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
                        Stroke::new(1.0_f32, Color32::WHITE),
                        egui::StrokeKind::Outside,
                    );
                }
            }
        }
    }
}

/// Aircraft, pointing along `ahead`.
fn paint_arrowhead(
    painter: &egui::Painter,
    at: Pos2,
    ahead: egui::Vec2,
    ink: Color32,
    edge: Color32,
) {
    let side = ahead.rot90();
    painter.add(Shape::convex_polygon(
        vec![
            at + ahead * 6.0,
            at - ahead * 3.5 + side * 4.0,
            at - ahead * 3.5 - side * 4.0,
        ],
        ink,
        Stroke::new(1.25_f32, edge),
    ));
}

/// Borders as thin team-coloured lines. They are drawn over the fog, so
/// other players' borders are left out where the map is still unexplored:
/// a rival across the sea is not given away before it is found.
fn paint_borders(
    painter: &egui::Painter,
    d: Diamond,
    borders: &DrawnBorders,
    viewer: shared::PlayerId,
    fog: Option<&FogOfWar>,
) {
    for path in &borders.paths {
        // At this scale a shared line is one pixel. Prefer the viewer's
        // colour on their own frontier, even beside unexplored land.
        let player = if path.right == viewer {
            viewer
        } else {
            path.left
        };
        let stroke = Stroke::new(1.25_f32, theme::team_color(Some(player)));
        // The world curve is much finer than a minimap pixel. Submit a
        // single stroke per visible run, breaking it at every fog gap.
        let mut visible = Vec::new();
        for pair in path.points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let mid = a.midpoint(b);
            if fog.is_some_and(|fog| !fog.shows_border(viewer, player, mid.x, mid.y)) {
                if !visible.is_empty() {
                    painter.add(Shape::line(std::mem::take(&mut visible), stroke));
                }
                continue;
            }
            if visible.is_empty() {
                visible.push(d.to_minimap(a));
            }
            let end = d.to_minimap(b);
            let n = visible.len();
            if n >= 2 && visible[n - 2].distance_sq(end) < 0.75 * 0.75 {
                visible.pop();
            }
            visible.push(end);
        }
        if !visible.is_empty() {
            painter.add(Shape::line(visible, stroke));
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
        Stroke::new(1.0_f32, Color32::WHITE),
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
    let clip = Rect::from_center_size(d.center, d.half() * 2.0);
    painter.with_clip_rect(clip).rect_stroke(
        view,
        0.0,
        Stroke::new(1.25_f32, palette::PARCHMENT),
        egui::StrokeKind::Middle,
    );
}

/// A glowing red ring at `at`, where the player is under attack, with a dot
/// at its middle to say just where: a ring that breathes, soft on both
/// sides, and another spreading out from it and fading every
/// [`ALARM_PULSE`] seconds. `size` is the minimap's size setting, `age` the
/// seconds the alarm has been up and `fade` how strongly to draw it, 0 to 1.
fn paint_alarm(painter: &egui::Painter, at: Pos2, size: f32, age: f32, fade: f32) {
    let radius = ALARM_RADIUS * size;
    let beat = (age / ALARM_PULSE).fract();
    let lit = |strength: f32| theme::with_alpha(ALARM, (255.0 * strength * fade).round() as u8);
    // Dark under the ring, so it shows on snow and sand too.
    painter.circle_stroke(
        at,
        radius,
        Stroke::new(
            3.5 * size.max(1.0),
            theme::with_alpha(palette::INK_DEEP, (110.0 * fade) as u8),
        ),
    );
    // The glow: brightest on the ring, gone a ring's width outside and
    // well short of the middle, so the dot there stands clear of it.
    let breath = 0.8 + 0.2 * (beat * std::f32::consts::TAU).cos();
    paint_halo(
        painter,
        at,
        [radius * 0.5, radius, radius * 1.9],
        lit(0.6 * breath),
    );
    painter.circle_stroke(at, radius, Stroke::new(1.6 * size.max(1.0), lit(breath)));
    // The dot, steady, with the same dark edge.
    let dot = ALARM_DOT * size;
    painter.circle_filled(
        at,
        dot + 1.0,
        theme::with_alpha(palette::INK_DEEP, (170.0 * fade) as u8),
    );
    painter.circle_filled(at, dot, lit(1.0));
    // The ring spreading out, to well over twice the size, to catch the eye.
    let spread = radius * (1.0 + 1.7 * beat);
    let left = 1.0 - beat;
    paint_halo(
        painter,
        at,
        [spread - radius * 0.6, spread, spread + radius * 0.6],
        lit(0.55 * left),
    );
    painter.circle_stroke(
        at,
        spread,
        Stroke::new(1.4 * size.max(1.0), lit(left.sqrt())),
    );
}

/// A soft ring round `at`: `color` at the middle radius of `radii`, fading
/// to nothing at the inner and the outer one.
fn paint_halo(painter: &egui::Painter, at: Pos2, radii: [f32; 3], color: Color32) {
    const SEGMENTS: u32 = 40;
    let mut mesh = Mesh::default();
    for k in 0..SEGMENTS {
        let angle = k as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        let out = vec2(angle.cos(), angle.sin());
        for (radius, color) in
            radii
                .into_iter()
                .zip([Color32::TRANSPARENT, color, Color32::TRANSPARENT])
        {
            mesh.colored_vertex(at + out * radius.max(0.0), color);
        }
    }
    for k in 0..SEGMENTS {
        // Three vertices to a spoke: inner, middle, outer.
        let (a, b) = (k * 3, (k + 1) % SEGMENTS * 3);
        for band in 0..2 {
            mesh.add_triangle(a + band, b + band, a + band + 1);
            mesh.add_triangle(b + band, b + band + 1, a + band + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Minimap colours for one biome: the land's palette (dark to light), its
/// coast, and its water from the shallows to the open sea.
struct BiomeColors {
    land: [(f32, [f32; 3]); 5],
    sand: [f32; 3],
    shallow: [f32; 3],
    deep: [f32; 3],
}

fn biome_colors(biome: Biome) -> BiomeColors {
    match biome {
        Biome::Temperate => BiomeColors {
            land: [
                (0.0, [0.19, 0.33, 0.15]),
                (0.35, [0.27, 0.45, 0.19]),
                (0.6, [0.38, 0.56, 0.23]),
                (0.8, [0.5, 0.62, 0.28]),
                (1.0, [0.63, 0.66, 0.36]),
            ],
            sand: [0.8, 0.71, 0.5],
            shallow: [0.42, 0.7, 0.74],
            deep: [0.1, 0.2, 0.36],
        },
        // Grass under patchy snow, a grey shore and a cold, dark sea.
        Biome::Winter => BiomeColors {
            land: [
                (0.0, [0.4, 0.47, 0.36]),
                (0.35, [0.52, 0.58, 0.5]),
                (0.6, [0.64, 0.69, 0.64]),
                (0.8, [0.76, 0.8, 0.78]),
                (1.0, [0.88, 0.9, 0.91]),
            ],
            sand: [0.68, 0.68, 0.66],
            shallow: [0.46, 0.62, 0.7],
            deep: [0.07, 0.13, 0.25],
        },
        // Dunes, a pale shore and a turquoise sea.
        Biome::Desert => BiomeColors {
            land: [
                (0.0, [0.66, 0.48, 0.26]),
                (0.35, [0.74, 0.56, 0.32]),
                (0.6, [0.8, 0.63, 0.38]),
                (0.8, [0.85, 0.7, 0.45]),
                (1.0, [0.89, 0.76, 0.52]),
            ],
            sand: [0.9, 0.81, 0.62],
            shallow: [0.34, 0.8, 0.78],
            deep: [0.04, 0.34, 0.46],
        },
    }
}

/// The map at one texel per tile: painted grass, sand along the coasts, and
/// water that darkens away from land, each in the colours of its biome and
/// blending where biomes meet.
fn terrain_image(map: &GameMap) -> egui::ColorImage {
    let half = map.half();
    let side = (half * 2 + 1) as usize;
    let colors = Biome::ALL.map(biome_colors);
    let depth = DepthField::new(map);
    let biomes = BiomeField::new(map);
    let mut pixels = Vec::with_capacity(side * side);
    // Row v is grid z, column u is grid x.
    for row in 0..side {
        for col in 0..side {
            let (x, z) = (col as i32 - half, row as i32 - half);
            let layer = layer_of(map, x, z);
            let shade = |c: &BiomeColors| match layer {
                TerrainLayer::Grass => {
                    let (fx, fz) = (col as f32, row as f32);
                    let v = 0.6 * value_noise(fx / 14.0, fz / 14.0, 1)
                        + 0.4 * value_noise(fx / 5.0, fz / 5.0, 2);
                    palette_at(&c.land, 0.15 + v * 0.65)
                }
                TerrainLayer::Sand => c.sand,
                TerrainLayer::Water => {
                    let t = depth.tile(x, z).sqrt();
                    [0, 1, 2].map(|i| c.shallow[i] + (c.deep[i] - c.shallow[i]) * t)
                }
            };
            let weights = biomes.tile(x, z);
            let mut rgb = [0.0; 3];
            for (c, weight) in colors.iter().zip(weights) {
                if weight > 0.0 {
                    for (sum, tone) in rgb.iter_mut().zip(shade(c)) {
                        *sum += tone * weight;
                    }
                }
            }
            pixels.push(Color32::from_rgb(
                (rgb[0] * 255.0) as u8,
                (rgb[1] * 255.0) as u8,
                (rgb[2] * 255.0) as u8,
            ));
        }
    }
    egui::ColorImage::new([side, side], pixels)
}

/// Roads at one texel per tile, faint over the terrain, and clear
/// everywhere else. The fog of war is drawn over them.
fn road_image(roads: &shared::RoadNetwork, half: i32) -> egui::ColorImage {
    let side = (half * 2 + 1) as usize;
    let mut pixels = vec![Color32::TRANSPARENT; side * side];
    let road = Color32::from_rgba_unmultiplied(206, 182, 140, 150);
    for (x, z) in roads.tiles() {
        let (col, row) = ((x + half) as usize, (z + half) as usize);
        if col < side && row < side {
            pixels[row * side + col] = road;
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

    #[test]
    fn both_projections_fill_the_frame_and_target_the_same_grid_tiles() {
        for hud_layout in [HudLayout::Crown, HudLayout::Classic] {
            for (w, h, minimap_size) in [(720., 480., 1.5), (1600., 900., 1.), (1600., 900., 0.7)] {
                let layout = super::super::bar_layout(
                    Rect::from_min_size(Pos2::ZERO, vec2(w, h)),
                    &crate::settings::Settings {
                        hud_layout,
                        minimap_size,
                        ..Default::default()
                    },
                );
                let d = diamond_in(&layout);
                let [bottom, right, top, left] = d.corners(FRAME + CREST);
                assert!(top.distance(layout.minimap.center_top()) < 0.001);
                assert!(bottom.distance(layout.minimap.center_bottom()) < 0.001);
                assert!(left.distance(layout.minimap.left_center()) < 0.001);
                assert!(right.distance(layout.minimap.right_center()) < 0.001);
                for grid in [
                    Vec2::new(21., -37.),
                    Vec2::ZERO,
                    Vec2::splat(map_half_side()),
                    Vec2::new(-1., 1.) * map_half_side(),
                ] {
                    let at = d.to_minimap(grid);
                    assert!(d.contains(at));
                    assert!(d.to_grid(at).distance(grid) < 0.002);
                }
            }
        }
    }

    #[test]
    fn both_layouts_handle_idle_clicks_drags_orders_and_the_corners_of_the_map() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1600., 900.));
        let ctx = egui::Context::default();
        let mut session = SimSession::default();
        session.start_skirmish(20, 101, &Default::default());
        session.previous.clone_from(&session.current);
        for hud_layout in [HudLayout::Crown, HudLayout::Classic] {
            let mut selection = SelectionState::default();
            let layout = super::super::bar_layout(
                screen,
                &crate::settings::Settings {
                    hud_layout,
                    ..Default::default()
                },
            );
            let d = diamond_in(&layout);
            let [(_, citizens), (_, army)] = super::super::idle_buttons::button_rects(&layout);
            let start = d.center - vec2(0., 52.);
            let end = d.center + vec2(0., 58.);
            let mut pass = |pos, button| {
                let mut events = vec![egui::Event::PointerMoved(pos)];
                if let Some((button, pressed)) = button {
                    events.push(egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                ctx.begin_pass(egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                });
                let active = map_surface(&ctx, &layout, d, |ui| {
                    super::super::idle_buttons::show(
                        ui,
                        &layout,
                        &session,
                        &mut selection,
                        Vec2::ZERO,
                        true,
                    )
                });
                ctx.end_pass().drop_without_applying_deltas();
                active
            };
            use egui::PointerButton::{Primary, Secondary};
            for (pointer, blocked) in [
                (d.center + vec2(0., -55.), true),
                (d.center + vec2(0., 55.), true),
                (d.center + vec2(90., 0.), true),
                (citizens.center(), true),
                (army.center(), true),
                (
                    layout.minimap.left_top() + vec2(8., 8.),
                    hud_layout == HudLayout::Classic,
                ),
                (
                    layout.minimap.right_bottom() - vec2(8., 8.),
                    hud_layout == HudLayout::Classic,
                ),
            ] {
                pass(pointer, None);
                pass(pointer, None);
                assert_eq!(
                    crate::ui::pointer_over_ui(&ctx),
                    blocked,
                    "{hud_layout:?} {pointer:?}"
                );
            }
            pass(start, None);
            pass(start, None);
            pass(start, Some((Secondary, true)));
            let (click, at) = pass(start, Some((Secondary, false))).unwrap();
            assert!(click.secondary_clicked());
            assert_eq!(at, start);
            pass(start, Some((Primary, true)));
            let (drag, at) = pass(end, None).unwrap();
            assert!(drag.dragged());
            assert_eq!(at, end);
            pass(end, Some((Primary, false)));
            pass(citizens.center(), None);
            pass(citizens.center(), Some((Primary, true)));
            pass(citizens.center(), Some((Primary, false)));
            assert_eq!(selection.selected.len(), 1, "{hud_layout:?}");
        }
    }

    #[test]
    fn strips_cover_both_halves_and_leave_the_corners_clear() {
        // A diamond 200 wide and 200 tall, centred at (300, 300).
        let corners = [
            pos2(300.0, 400.0),
            pos2(400.0, 300.0),
            pos2(300.0, 200.0),
            pos2(200.0, 300.0),
        ];
        let strips = housing_strips(corners, STRIP);
        let covered = |p: Pos2| strips.iter().any(|strip| strip.contains(p));
        // Inside the diamond: covered, to the edges.
        for p in [
            pos2(300.0, 203.0),
            pos2(300.0, 259.0),
            pos2(250.0, 255.0),
            pos2(343.0, 245.0),
            pos2(300., 397.),
            pos2(350., 348.),
        ] {
            assert!(covered(p), "{p:?}");
        }
        // Beside it (outside the sloping sides, by more than a strip's
        // slope).
        for p in [
            pos2(230.0, 215.0),
            pos2(370.0, 215.0),
            pos2(205.0, 255.0),
            pos2(220.0, 370.0),
        ] {
            assert!(!covered(p), "{p:?}");
        }
    }

    fn diamond_at(center: Pos2) -> Diamond {
        Diamond {
            center,
            width: 214.,
            aspect: 1.,
        }
    }

    #[test]
    fn map_corners_land_on_diamond_points() {
        let c = pos2(300.0, 200.0);
        let d = diamond_at(c);
        let l = map_half_side();
        let near = |a: Pos2, b: Pos2| (a - b).length() < 1e-3;
        // Grid +x runs to the upper right, +z to the upper left, as on screen.
        let [bottom, right, top, left] = d.corners(0.0);
        assert!(near(d.to_minimap(Vec2::new(-l, -l)), bottom));
        assert!(near(d.to_minimap(Vec2::new(l, -l)), right));
        assert!(near(d.to_minimap(Vec2::new(l, l)), top));
        assert!(near(d.to_minimap(Vec2::new(-l, l)), left));
        // A square on its corner: as tall as it is wide.
        assert!(((right.x - left.x) - (bottom.y - top.y) / d.aspect).abs() < 1e-3);
    }

    #[test]
    fn setup_preview_is_the_map_square_turned_on_its_corner() {
        // A step along grid x is as long as one along z, at right angles:
        // the map isn't squashed as the world view squashes it.
        let d = diamond_at(pos2(0.0, 0.0));
        let x = d.to_minimap(Vec2::new(1.0, 0.0)) - d.to_minimap(Vec2::ZERO);
        let z = d.to_minimap(Vec2::new(0.0, 1.0)) - d.to_minimap(Vec2::ZERO);
        assert!((x.length() - z.length()).abs() < 1e-4, "{x:?} {z:?}");
        assert!(x.dot(z).abs() < 1e-4, "{x:?} {z:?}");
        // Still pointing the way the world view does: grid x up and right,
        // grid z up and left.
        let screen = grid_to_screen(1.0, 0.0);
        assert!(screen.x > 0.0 && x.x > 0.0 && x.y < 0.0);
        assert!(z.x < 0.0 && z.y < 0.0);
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
        let half = d.half();
        assert!(d.contains(c));
        assert!(d.contains(c + half * 0.45));
        assert!(!d.contains(c + half * 0.6));
        // Wider than tall: a point well out to the side is still on it.
        assert!(d.contains(c + vec2(half.x * 0.9, 0.0)));
        assert!(!d.contains(c + vec2(0.0, half.y * 1.2)));
    }

    #[test]
    fn the_size_setting_scales_the_diamond() {
        for mode in [HudLayout::Crown, HudLayout::Classic] {
            let (normal, large) = (minimap_extent(mode, 1.), minimap_extent(mode, 1.2));
            assert!(large.x > normal.x && large.y > normal.y);
            assert!(normal.x > map_size(mode).x && normal.y > map_size(mode).y);
        }
    }
}
