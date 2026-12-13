//! Smooth curved walls across all three eras (classical, industrial, modern):
//! one continuous procedural ribbon mesh built across connected wall and gate
//! pieces, paired with one-tile gate towers (`gate_small_x`, `gate_small_z`,
//! and `gate_small_ew` on horizontal stretches) riding the smoothed line, and
//! posts (`wall_post`) only at free ends and junctions.
//!
//! All curve geometry lives in plain Rust functions with no Bevy ECS
//! dependency (`build_wall_curves`, `assign_arc_lengths`,
//! `curved_gate_tower_kind`). Edits retrace only affected components. Damage
//! and construction switch materials without rebuilding any geometry.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use bevy::asset::RenderAssetUsages;
use bevy::image::{
    CompressedImageFormats, ImageAddressMode, ImageFilterMode, ImageSampler,
    ImageSamplerDescriptor, ImageType,
};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};
use shared::{BuildingType, EntityId, EntityType, PlayerId, WorldSnapshot};

use super::layers;
use super::walls::{diagonal_step_unbridged, tile_of};
use crate::iso::grid_to_screen;
use crate::presentation::{depth, VisualMap};
use crate::session::SimSession;

/// One of the three one-tile gate tower orientations aligned to the wall direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateTowerKind {
    /// Wall along `(1, 0)`, doorway facing `-Z`.
    X,
    /// Wall along `(0, 1)`, doorway facing `-X`.
    Z,
    /// Wall along `(1, -1)` (across the screen), flat front doorway facing camera.
    Ew,
}

/// Number of simultaneous `(a + 2p + b) / 4` smoothing rounds applied to all
/// 2-link pieces (gates included), clamped within `0.5` tile of each tile centre.
pub const SMOOTH_ROUNDS: usize = 6;
/// Maximum per-axis displacement of a piece's control point from its tile centre.
pub const MAX_CTRL_OFFSET: f32 = 0.5;
/// Half-thickness of the curved wall ribbon, in grid tiles (~0.44 tile thick).
pub const WALL_HALF_THICK: f32 = 0.22;
/// Height of the curved wall ribbon in Blender Z / grid tile units, matching
/// `industrial_walls.py`'s coping top (`COPING + 0.035 = 1.015`).
pub const WALL_HEIGHT: f32 = 1.015;
/// Exact vertical screen pixels per Blender Z unit from `tools/art/blender/kit.py`:
/// `CAM_ROT = Euler(60°, 0°, -45°)`, `PX_PER_UNIT = 32 * sqrt(2)`,
/// `CAM_UP.z = sqrt(3)/2` => `16 * sqrt(6) = 39.191836`.
pub const WORLD_PX_PER_HEIGHT: f32 = 39.191_836;
/// Tiles per horizontal repeat of the baked wall strip textures.
pub const STRIP_PERIOD: f32 = 2.0;
/// Samples per quadratic Bézier piece (0.1 tile spacing: no facets at zoom 1.0).
const CURVE_SAMPLES: usize = 10;
/// Screen-space overhang past true strip edges (in world pixels) for smooth
/// 1-pixel shader anti-aliasing under `Msaa::Off`.
const EDGE_OVERHANG_PX: f32 = 1.6;
/// Ground shadow offset per unit height from `tools/art/blender/kit.py`
/// (`SUN_TILT = 34°`, `SUN_TURN = -100°`).
const SHADOW_OFFSET_GRID: Vec2 = Vec2::new(0.664_31 * WALL_HEIGHT, -0.117_14 * WALL_HEIGHT);
/// Sun direction toward the light source (horizontal X, Z components) from `kit.py`.
const SUN_HORIZ: Vec2 = Vec2::new(-0.550_67, 0.097_10);
/// Maximum horizontal `N · SUN_HORIZ` for the sunlit `-X` face (`wall_span_z`).
const SUN_REF_DOT: f32 = 0.550_67;

// ---------------------------------------------------------------------------
// Pure geometry (no Bevy ECS/render dependency)
// ---------------------------------------------------------------------------

/// Input piece for curved wall network construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PieceInput {
    pub tile: (i32, i32),
    pub owner: u8,
    pub is_gate: bool,
}

/// One curve segment belonging to a wall or gate piece.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CurvePart {
    /// Smooth quadratic Bézier from `m0` to `m1` with control point `ctrl`.
    Quadratic { m0: Vec2, ctrl: Vec2, m1: Vec2 },
    /// Straight half-segment from `a` to `b` (free end or junction leg).
    Line { a: Vec2, b: Vec2 },
}

impl CurvePart {
    pub fn eval(&self, t: f32) -> Vec2 {
        match *self {
            CurvePart::Quadratic { m0, ctrl, m1 } => {
                let u = 1.0 - t;
                m0 * (u * u) + ctrl * (2.0 * u * t) + m1 * (t * t)
            }
            CurvePart::Line { a, b } => a.lerp(b, t),
        }
    }

    pub fn tangent(&self, t: f32) -> Vec2 {
        match *self {
            CurvePart::Quadratic { m0, ctrl, m1 } => {
                (ctrl - m0) * (2.0 * (1.0 - t)) + (m1 - ctrl) * (2.0 * t)
            }
            CurvePart::Line { a, b } => b - a,
        }
    }

    #[cfg(test)]
    pub fn start(&self) -> Vec2 {
        self.eval(0.0)
    }

    #[cfg(test)]
    pub fn end(&self) -> Vec2 {
        self.eval(1.0)
    }

    pub fn arc_length(&self, samples: usize) -> f32 {
        let mut total = 0.0;
        let mut prev = self.eval(0.0);
        for k in 1..=samples {
            let cur = self.eval(k as f32 / samples as f32);
            total += prev.distance(cur);
            prev = cur;
        }
        total
    }

    /// Parameter `t in [0, 1]` on this curve nearest `target`.
    pub fn nearest_t(&self, target: Vec2) -> f32 {
        match *self {
            CurvePart::Line { a, b } => {
                let ab = b - a;
                let denom = ab.length_squared();
                if denom < 1e-8 {
                    0.0
                } else {
                    ((target - a).dot(ab) / denom).clamp(0.0, 1.0)
                }
            }
            CurvePart::Quadratic { .. } => {
                // Coarse uniform scan + golden-section refinement on `[lo, hi]`.
                const STEPS: usize = 64;
                let mut best_k = 0usize;
                let mut best_d2 = f32::INFINITY;
                for k in 0..=STEPS {
                    let t = k as f32 / STEPS as f32;
                    let d2 = self.eval(t).distance_squared(target);
                    if d2 < best_d2 {
                        best_d2 = d2;
                        best_k = k;
                    }
                }
                let mut lo = (best_k.saturating_sub(1)) as f32 / STEPS as f32;
                let mut hi = (best_k + 1).min(STEPS) as f32 / STEPS as f32;
                let inv_phi = 0.618_034;
                for _ in 0..20 {
                    let c = hi - (hi - lo) * inv_phi;
                    let d = lo + (hi - lo) * inv_phi;
                    if self.eval(c).distance_squared(target) < self.eval(d).distance_squared(target)
                    {
                        hi = d;
                    } else {
                        lo = c;
                    }
                }
                (lo + hi) * 0.5
            }
        }
    }
}

/// Smoothed curve geometry for a single wall or gate tile.
#[derive(Debug, Clone, PartialEq)]
pub struct PieceGeometry {
    pub tile: (i32, i32),
    pub owner: u8,
    pub is_gate: bool,
    pub links: Vec<(i32, i32)>,
    pub ctrl: Vec2,
    pub parts: Vec<CurvePart>,
    /// For gates (and non-gates), the point on the piece's curve nearest its
    /// tile centre where a gate tower sits.
    pub tower_pos: Vec2,
    /// Unit tangent direction of the curve at `tower_pos`.
    pub tower_dir: Vec2,
    /// Parameter `t` on `parts[0]` corresponding to `tower_pos` (for 2-link pieces).
    pub tower_t: f32,
}

fn tile_center(t: (i32, i32)) -> Vec2 {
    Vec2::new(t.0 as f32, t.1 as f32)
}

/// Build links, 6-round smoothed control points (gates included, clamped to
/// `±0.5` tile per axis), per-piece Bézier / line curves, and gate tower
/// attachment points on the curve.
pub fn build_wall_curves(pieces: &[PieceInput]) -> BTreeMap<(i32, i32), PieceGeometry> {
    let by_tile: BTreeMap<(i32, i32), PieceInput> =
        pieces.iter().copied().map(|p| (p.tile, p)).collect();

    // 1. Links: same owner, edge-adjacent OR corner-adjacent with no shared
    // edge neighbour of the same owner (`diagonal_step_unbridged`).
    let mut links_map: BTreeMap<(i32, i32), Vec<(i32, i32)>> = BTreeMap::new();
    for (&tile, &piece) in &by_tile {
        let has_same = |x: i32, z: i32| {
            by_tile
                .get(&(x, z))
                .is_some_and(|other| other.owner == piece.owner)
        };
        let mut links = Vec::new();
        for (dx, dz) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ] {
            let nb = (tile.0 + dx, tile.1 + dz);
            if !has_same(nb.0, nb.1) {
                continue;
            }
            if dx != 0 && dz != 0 && !diagonal_step_unbridged(tile, nb, has_same) {
                continue;
            }
            links.push(nb);
        }
        links.sort_unstable();
        links_map.insert(tile, links);
    }

    // 2. Control points: start at tile centres, then 6 simultaneous rounds of
    // `(a + 2p + b) / 4` for every 2-link piece (gates included), clamped to
    // ±0.5 tile of its own tile centre on each axis.
    let mut ctrls: BTreeMap<(i32, i32), Vec2> =
        by_tile.keys().map(|&t| (t, tile_center(t))).collect();
    // A 2-link tile whose two orthogonal neighbours form a filled 2x2 wall
    // block (the 4th corner is also a wall of the same owner) belongs to a
    // 2-tile-thick wall rather than a thin 1-tile bend; keep it anchored as
    // a straight junction post instead of rounding it into a tight loop.
    let is_filled_2x2_corner = |tile: (i32, i32), links: &[(i32, i32)]| -> bool {
        if links.len() != 2 {
            return false;
        }
        let (a, b) = (links[0], links[1]);
        if (a.0 - tile.0).abs() + (a.1 - tile.1).abs() != 1
            || (b.0 - tile.0).abs() + (b.1 - tile.1).abs() != 1
        {
            return false;
        }
        if (a.0 - b.0).abs() != 1 || (a.1 - b.1).abs() != 1 {
            return false;
        }
        let fourth = (a.0 + b.0 - tile.0, a.1 + b.1 - tile.1);
        by_tile
            .get(&fourth)
            .is_some_and(|p| p.owner == by_tile[&tile].owner)
    };
    let is_smooth_node = |tile: (i32, i32)| -> bool {
        let links = &links_map[&tile];
        links.len() == 2 && !is_filled_2x2_corner(tile, links)
    };

    for _ in 0..SMOOTH_ROUNDS {
        let prev = ctrls.clone();
        for (&tile, pt) in &mut ctrls {
            if is_smooth_node(tile) {
                let links = &links_map[&tile];
                let raw = (prev[&links[0]] + prev[&tile] * 2.0 + prev[&links[1]]) * 0.25;
                let c = tile_center(tile);
                *pt = Vec2::new(
                    raw.x.clamp(c.x - MAX_CTRL_OFFSET, c.x + MAX_CTRL_OFFSET),
                    raw.y.clamp(c.y - MAX_CTRL_OFFSET, c.y + MAX_CTRL_OFFSET),
                );
            }
        }
    }

    // 3. Curves per piece and tower anchor on the curve nearest tile centre.
    let mut out = BTreeMap::new();
    for (&tile, &piece) in &by_tile {
        let links = links_map[&tile].clone();
        let ctrl = ctrls[&tile];
        let c = tile_center(tile);
        let smooth = is_smooth_node(tile);
        let parts = if links.is_empty() {
            Vec::new()
        } else if smooth {
            let m0 = (ctrls[&links[0]] + ctrl) * 0.5;
            let m1 = (ctrl + ctrls[&links[1]]) * 0.5;
            vec![CurvePart::Quadratic { m0, ctrl, m1 }]
        } else {
            links
                .iter()
                .map(|nb| CurvePart::Line {
                    a: ctrl,
                    b: (ctrl + ctrls[nb]) * 0.5,
                })
                .collect()
        };
        let (tower_t, tower_pos, tower_dir) = if let Some(part) = parts.first() {
            if smooth {
                let t = part.nearest_t(c);
                (t, part.eval(t), part.tangent(t).normalize_or_zero())
            } else {
                (0.0, ctrl, part.tangent(0.0).normalize_or_zero())
            }
        } else {
            (0.0, ctrl, Vec2::ZERO)
        };
        out.insert(
            tile,
            PieceGeometry {
                tile,
                owner: piece.owner,
                is_gate: piece.is_gate,
                links,
                ctrl,
                parts,
                tower_pos,
                tower_dir,
                tower_t,
            },
        );
    }
    out
}

/// Assign continuous texture-length `(u_start, u_end)` in tiles to every
/// `CurvePart` so bricks never jump at piece boundaries and wrap seamlessly
/// around closed loops.
pub fn assign_arc_lengths(
    geoms: &BTreeMap<(i32, i32), PieceGeometry>,
) -> BTreeMap<(i32, i32), Vec<(f32, f32)>> {
    let mut result: BTreeMap<(i32, i32), Vec<(f32, f32)>> = geoms
        .iter()
        .map(|(&t, g)| (t, vec![(0.0, 0.0); g.parts.len()]))
        .collect();
    let mut visited_edges: BTreeSet<((i32, i32), (i32, i32))> = BTreeSet::new();
    let edge_key = |a: (i32, i32), b: (i32, i32)| if a < b { (a, b) } else { (b, a) };

    // Trace every chain starting from non-smooth anchors (ends / junctions /
    // 2-tile-thick block corners) first.
    let is_smooth =
        |g: &PieceGeometry| g.parts.len() == 1 && matches!(g.parts[0], CurvePart::Quadratic { .. });
    let anchors: Vec<(i32, i32)> = geoms
        .values()
        .filter(|g| !is_smooth(g))
        .map(|g| g.tile)
        .collect();

    for anchor in anchors {
        let g = &geoms[&anchor];
        for (leg_idx, &nb) in g.links.iter().enumerate() {
            if !visited_edges.insert(edge_key(anchor, nb)) {
                continue;
            }
            let leg_len = g.parts[leg_idx].arc_length(1);
            result.get_mut(&anchor).unwrap()[leg_idx] = (0.0, leg_len);
            let mut cursor_u = leg_len;
            let mut prev = anchor;
            let mut cur = nb;
            loop {
                let cg = &geoms[&cur];
                if !is_smooth(cg) {
                    if let Some(in_idx) = cg.links.iter().position(|&x| x == prev) {
                        let back_len = cg.parts[in_idx].arc_length(1);
                        result.get_mut(&cur).unwrap()[in_idx] = (cursor_u + back_len, cursor_u);
                    }
                    break;
                }
                let part = cg.parts[0];
                let seg_len = part.arc_length(CURVE_SAMPLES);
                let forward = cg.links[0] == prev;
                if forward {
                    result.get_mut(&cur).unwrap()[0] = (cursor_u, cursor_u + seg_len);
                } else {
                    result.get_mut(&cur).unwrap()[0] = (cursor_u + seg_len, cursor_u);
                }
                cursor_u += seg_len;
                let next = if forward { cg.links[1] } else { cg.links[0] };
                if !visited_edges.insert(edge_key(cur, next)) {
                    break;
                }
                prev = cur;
                cur = next;
            }
        }
    }

    // Trace remaining closed loops of pure 2-link pieces and scale slightly so
    // total length is an exact multiple of STRIP_PERIOD (zero closure seam).
    let all_tiles: Vec<(i32, i32)> = geoms.keys().copied().collect();
    for start in all_tiles {
        let g = &geoms[&start];
        if g.links.len() != 2 {
            continue;
        }
        let first_nb = g.links[1];
        if visited_edges.contains(&edge_key(start, first_nb)) {
            continue;
        }
        let mut loop_steps: Vec<((i32, i32), bool, f32)> = Vec::new();
        let mut prev = g.links[0];
        let mut cur = start;
        loop {
            let cg = &geoms[&cur];
            let forward = cg.links[0] == prev;
            let seg_len = cg.parts[0].arc_length(CURVE_SAMPLES);
            loop_steps.push((cur, forward, seg_len));
            let next = if forward { cg.links[1] } else { cg.links[0] };
            visited_edges.insert(edge_key(cur, next));
            prev = cur;
            cur = next;
            if cur == start {
                break;
            }
        }
        let total: f32 = loop_steps.iter().map(|&(_, _, l)| l).sum();
        let repeats = (total / STRIP_PERIOD).round().max(1.0);
        let scale = if total > 1e-4 {
            (repeats * STRIP_PERIOD) / total
        } else {
            1.0
        };
        let mut cursor_u = 0.0;
        for (tile, forward, seg_len) in loop_steps {
            let scaled = seg_len * scale;
            if forward {
                result.get_mut(&tile).unwrap()[0] = (cursor_u, cursor_u + scaled);
            } else {
                result.get_mut(&tile).unwrap()[0] = (cursor_u + scaled, cursor_u);
            }
            cursor_u += scaled;
        }
    }

    result
}

/// Whether a gate at `tile` with curve tangent `dir` should use `gate_small_x`
/// (`true`) or `gate_small_z` (`false`) under `CurvedWalls(true)`.
///
/// - Direction of the curve at the tower's point: more along x -> `x`,
///   more along z -> `z`.
/// - On an exact diagonal tie (or zero direction): pick the one whose
///   camera-facing doorway (`-Z` for `gate_small_x`, `-X` for `gate_small_z`)
///   faces a tile outside the owner's land; tie -> `gate_small_x`.
pub fn curved_gate_along_x(
    tile: (i32, i32),
    dir: Vec2,
    outside: impl Fn(i32, i32) -> bool,
) -> bool {
    let dx = dir.x.abs();
    let dz = dir.y.abs();
    if dx > dz + 1e-4 {
        return true;
    }
    if dz > dx + 1e-4 {
        return false;
    }
    let x_out = outside(tile.0, tile.1 - 1);
    let z_out = outside(tile.0 - 1, tile.1);
    !(z_out && !x_out)
}

/// Pick the one-tile gate tower orientation from the curve direction `dir`:
/// uses `Ew` (`gate_small_ew`) when `dir` is within 22.5° of screen-horizontal
/// `(1, -1)`, and `X`/`Z` (`curved_gate_along_x` with outside-territory
/// tie-break) everywhere else.
pub fn curved_gate_tower_kind(
    tile: (i32, i32),
    dir: Vec2,
    outside: impl Fn(i32, i32) -> bool,
) -> GateTowerKind {
    let d = dir.normalize_or_zero();
    if d.length_squared() >= 1e-6 {
        let cos_22_5 = 22.5f32.to_radians().cos();
        let ew_dot = (d.x - d.y).abs() * std::f32::consts::FRAC_1_SQRT_2;
        if ew_dot >= cos_22_5 - 1e-4 {
            return GateTowerKind::Ew;
        }
    }
    if curved_gate_along_x(tile, dir, outside) {
        GateTowerKind::X
    } else {
        GateTowerKind::Z
    }
}

type Tile = (i32, i32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Finish {
    Building(u8),
    Built(u8),
}

impl Finish {
    fn new(construction: Option<f32>, health: Option<(u32, u32)>) -> Self {
        match construction {
            Some(p) => Self::Building(quantise_ratio(p)),
            None => Self::Built(match health {
                Some((cur, max)) if max > 0 => quantise_ratio(cur as f32 / max as f32),
                _ => 20,
            }),
        }
    }

    fn tint(self) -> Vec4 {
        Vec4::from_array(match self {
            Self::Building(p) => piece_state_tint(Some(p as f32 / 20.0), 1.0),
            Self::Built(h) => piece_state_tint(None, h as f32 / 20.0),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Appearance {
    era: u8,
    finish: Finish,
}

struct PieceState {
    input: PieceInput,
    sim_id: EntityId,
    look: Appearance,
    seen: u64,
    mesh_revision: u64,
    gate: Option<(Vec2, GateTowerKind)>,
}

/// Quantise a `[0, 1]` progress/health fraction into 20 buckets (preserving
/// exact `0` and `1`) to share materials across the whole map.
fn quantise_ratio(r: f32) -> u8 {
    let clamped = r.clamp(0.0, 1.0);
    if clamped <= 0.0 {
        0
    } else if clamped >= 0.999 {
        20
    } else {
        ((clamped * 20.0).round() as u8).clamp(1, 19)
    }
}

fn snapshot_wall_inputs<'a>(
    snapshot: &'a WorldSnapshot,
    info: Option<&'a crate::session::MatchInfo>,
) -> impl Iterator<Item = (PieceInput, EntityId, Appearance)> + 'a {
    snapshot.entities.iter().filter_map(move |e| {
        let EntityType::Building(b) = e.entity_type else {
            return None;
        };
        if !b.is_wall() {
            return None;
        }
        Some((
            PieceInput {
                tile: tile_of(e),
                owner: e.owner?.0,
                is_gate: b == BuildingType::Gate,
            },
            e.id,
            Appearance {
                era: info.map_or(1, |i| i.era_of(e.owner)),
                finish: Finish::new(e.construction, e.health),
            },
        ))
    })
}

// ---------------------------------------------------------------------------
// Cached network resource
// ---------------------------------------------------------------------------

/// Only layout edits retrace curves. `presentation` and `arrows` share
/// the resulting anchors with [`sync_curved_walls`] (ribbon meshes).
#[derive(Resource, Default)]
pub struct CurvedWallNetwork {
    last_tick: Option<u64>,
    revision: u64,
    geoms: BTreeMap<Tile, PieceGeometry>,
    arc_us: BTreeMap<Tile, Vec<(f32, f32)>>,
    pieces: HashMap<Tile, PieceState>,
}

impl CurvedWallNetwork {
    fn update(
        &mut self,
        tick: u64,
        inputs: impl IntoIterator<Item = (PieceInput, EntityId, Appearance)>,
        territory: Option<&shared::Territory>,
    ) {
        let next = self.revision.wrapping_add(1);
        let mut edits = Vec::new();
        for (input, sim_id, look) in inputs {
            let tile = input.tile;
            if let Some(piece) = self.pieces.get_mut(&tile) {
                piece.seen = tick;
                if piece.input != input {
                    piece.input = input;
                    edits.push(tile);
                }
                if (piece.look, piece.sim_id) != (look, sim_id) {
                    piece.look = look;
                    piece.sim_id = sim_id;
                    self.revision = next;
                }
            } else {
                edits.push(tile);
                self.pieces.insert(
                    tile,
                    PieceState {
                        input,
                        sim_id,
                        look,
                        seen: tick,
                        mesh_revision: next,
                        gate: None,
                    },
                );
            }
        }
        self.pieces.retain(|&tile, piece| {
            if piece.seen != tick {
                edits.push(tile);
                return false;
            }
            true
        });
        if !edits.is_empty() {
            self.revision = next;
            self.retrace(edits);
        }

        // A border shift can turn a diagonal gate even without a wall edit.
        // The cutout affects the gate itself and the strips meeting it.
        for (&tile, g) in &self.geoms {
            let gate = g.is_gate.then(|| {
                let kind = self.gate_tower_kind(tile, Some(PlayerId(g.owner)), territory);
                (g.tower_pos, kind)
            });
            let piece = self.pieces.get_mut(&tile).unwrap();
            if piece.gate != gate {
                self.revision = next;
                piece.gate = gate;
                piece.mesh_revision = next;
                for link in &g.links {
                    self.pieces.get_mut(link).unwrap().mesh_revision = next;
                }
            }
        }
        self.last_tick = Some(tick);
    }

    /// Texture distance is continuous along chains and wraps around loops.
    /// Trace whole affected components, but only replace meshes where the
    /// actual curve, UV range or gate clipping changed.
    fn retrace(&mut self, mut pending: Vec<Tile>) {
        // On removal or capture the old component may split into several.
        // Start from every former neighbour as well as each edited tile.
        for i in 0..pending.len() {
            let tile = pending[i];
            if let Some(old) = self.geoms.get(&tile) {
                pending.extend_from_slice(&old.links);
            }
            if !self.pieces.contains_key(&tile) {
                self.geoms.remove(&tile);
                self.arc_us.remove(&tile);
            }
        }
        let mut seen = BTreeSet::new();
        let mut inputs = Vec::new();
        while let Some(tile) = pending.pop() {
            let Some(piece) = self.pieces.get(&tile) else {
                continue;
            };
            if !seen.insert(tile) {
                continue;
            }
            inputs.push(piece.input);
            // A bridged diagonal still connects via its common neighbour.
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let nb = (tile.0 + dx, tile.1 + dz);
                    if self
                        .pieces
                        .get(&nb)
                        .is_some_and(|p| p.input.owner == piece.input.owner)
                    {
                        pending.push(nb);
                    }
                }
            }
        }
        let geoms = build_wall_curves(&inputs);
        let mut arcs = assign_arc_lengths(&geoms);
        for (tile, geom) in geoms {
            let uv = arcs.remove(&tile).unwrap();
            if self.geoms.get(&tile) != Some(&geom) || self.arc_us.get(&tile) != Some(&uv) {
                self.pieces.get_mut(&tile).unwrap().mesh_revision = self.revision;
                self.geoms.insert(tile, geom);
                self.arc_us.insert(tile, uv);
            }
        }
    }

    /// True when `tile` is a smooth 2-link curve wall piece whose `wall_post`
    /// sprite should be hidden so only the continuous curved ribbon draws
    /// (free ends, junctions, and 2-tile-thick block corners keep their post).
    pub fn hide_wall_post(&self, tile: (i32, i32)) -> bool {
        self.geoms.get(&tile).is_some_and(|g| {
            !g.is_gate && g.parts.len() == 1 && matches!(g.parts[0], CurvePart::Quadratic { .. })
        })
    }

    /// Drawn grid position on the smoothed curve for any wall or gate piece at
    /// `tile` (used for sprite anchoring, click picking, selection ring,
    /// health bar, construction scaffold, and gate firing origin).
    pub fn piece_drawn_pos(&self, tile: (i32, i32)) -> Option<Vec2> {
        self.geoms.get(&tile).map(|g| g.tower_pos)
    }

    /// Position on the smoothed curve where a gate tower at `tile` is drawn.
    pub fn gate_tower_pos(&self, tile: (i32, i32)) -> Option<Vec2> {
        self.geoms
            .get(&tile)
            .filter(|g| g.is_gate)
            .map(|g| g.tower_pos)
    }

    /// Tower orientation (`X`, `Z`, or `Ew`) for a gate at `tile`.
    pub fn gate_tower_kind(
        &self,
        tile: (i32, i32),
        owner: Option<PlayerId>,
        territory: Option<&shared::Territory>,
    ) -> GateTowerKind {
        let dir = self
            .geoms
            .get(&tile)
            .map(|g| g.tower_dir)
            .unwrap_or(Vec2::ZERO);
        curved_gate_tower_kind(tile, dir, |x, z| {
            territory.is_none_or(|t| t.owner(x, z) != owner)
        })
    }
}

/// Observe wall changes once per simulation tick, not once per rendered frame.
pub fn sync_curved_wall_network(
    session: NonSend<SimSession>,
    mut network: ResMut<CurvedWallNetwork>,
) {
    let Some(snapshot) = session.current.as_ref() else {
        *network = CurvedWallNetwork::default();
        return;
    };
    if network.last_tick == Some(snapshot.tick) {
        return;
    }
    network.update(
        snapshot.tick,
        snapshot_wall_inputs(snapshot, session.info.as_ref()),
        session.info.as_ref().map(|i| i.territory()),
    );
}

// ---------------------------------------------------------------------------
// Bevy 0.17 material, mipmapped texture loader, and ribbon mesh builder
// ---------------------------------------------------------------------------

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct CurvedWallMaterial {
    #[uniform(0)]
    params: Vec4,
    #[texture(1)]
    #[sampler(2)]
    texture: Handle<Image>,
    #[uniform(3)]
    tint: Vec4,
}

impl Material2d for CurvedWallMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/curved_wall.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

pub struct CurvedWallMaterialPlugin;

impl Plugin for CurvedWallMaterialPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<CurvedWallMaterial>::default());
    }
}

/// Side and top strip materials for one era.
#[derive(Clone)]
pub struct EraStripMaterials {
    pub side: Handle<CurvedWallMaterial>,
    pub top: Handle<CurvedWallMaterial>,
}

/// Preloaded curved wall materials for all three eras (classical, industrial,
/// modern) plus the shared ground shadow material.
#[derive(Resource)]
pub struct CurvedWallArt {
    eras: [EraStripMaterials; 3],
    pub shadow: Handle<CurvedWallMaterial>,
}

impl CurvedWallArt {
    /// Side and top strip materials for the manifest's era key (`None` =
    /// classical/medieval, `Some("industrial")` = industrial, `Some("modern")`
    /// = modern).
    pub fn for_era_key(&self, key: Option<&str>) -> &EraStripMaterials {
        match key {
            Some("modern") => &self.eras[2],
            Some("industrial") => &self.eras[1],
            _ => &self.eras[0],
        }
    }
}

/// Decode a PNG via Bevy's built-in PNG loader and build a full linear-space
/// box mipmap chain so distant zoom (`1.85`) has zero brick shimmer or moiré.
fn load_mipmapped_strip(bytes: &[u8]) -> Image {
    let base = Image::from_buffer(
        bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Default,
        RenderAssetUsages::MAIN_WORLD,
    )
    .expect("valid baked wall strip png");
    let w0 = base.width();
    let h0 = base.height();
    let raw = base.data.expect("decoded wall strip bytes");
    let mut levels: Vec<(u32, u32, Vec<u8>)> = vec![(w0, h0, raw)];
    while levels.last().unwrap().0 > 1 || levels.last().unwrap().1 > 1 {
        let (pw, ph, ref prev) = *levels.last().unwrap();
        let nw = (pw / 2).max(1);
        let nh = (ph / 2).max(1);
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                let mut acc = [0.0f32; 4];
                let mut n = 0.0f32;
                for dy in 0..2 {
                    let sy = (y * 2 + dy).min(ph - 1);
                    for dx in 0..2 {
                        let sx = (x * 2 + dx).min(pw - 1);
                        let i = ((sy * pw + sx) * 4) as usize;
                        for c in 0..3 {
                            let s = prev[i + c] as f32 / 255.0;
                            acc[c] += s.powf(2.2);
                        }
                        acc[3] += prev[i + 3] as f32 / 255.0;
                        n += 1.0;
                    }
                }
                let oi = ((y * nw + x) * 4) as usize;
                for c in 0..3 {
                    let lin = (acc[c] / n).clamp(0.0, 1.0);
                    next[oi + c] = (lin.powf(1.0 / 2.2) * 255.0 + 0.5) as u8;
                }
                next[oi + 3] = ((acc[3] / n).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
        levels.push((nw, nh, next));
    }
    let mip_count = levels.len() as u32;
    let data: Vec<u8> = levels.into_iter().flat_map(|(_, _, buf)| buf).collect();
    let mut img = Image::new_uninit(
        Extent3d {
            width: w0,
            height: h0,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.texture_descriptor.mip_level_count = mip_count;
    img.data = Some(data);
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        // WebGL2 does not guarantee anisotropic filtering without the optional
        // extension, so clamp to 1 on wasm32.
        anisotropy_clamp: if cfg!(target_arch = "wasm32") { 1 } else { 8 },
        ..default()
    });
    img
}

/// Set up the curved wall materials for all three eras once at startup.
pub fn setup_curved_wall_art(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<CurvedWallMaterial>>,
) {
    let mut make_era = |side_bytes: &[u8], top_bytes: &[u8]| -> EraStripMaterials {
        let side_handle = images.add(load_mipmapped_strip(side_bytes));
        let top_handle = images.add(load_mipmapped_strip(top_bytes));
        EraStripMaterials {
            side: materials.add(CurvedWallMaterial {
                params: Vec4::new(0.0, 0.0, 0.0, 0.0),
                texture: side_handle,
                tint: Vec4::ONE,
            }),
            top: materials.add(CurvedWallMaterial {
                params: Vec4::new(0.0, 0.0, 0.0, 0.0),
                texture: top_handle,
                tint: Vec4::ONE,
            }),
        }
    };
    let eras = [
        make_era(
            include_bytes!("../../assets/sprites/buildings/wall_strip_side.png"),
            include_bytes!("../../assets/sprites/buildings/wall_strip_top.png"),
        ),
        make_era(
            include_bytes!("../../assets/sprites/buildings/wall_strip_side_industrial.png"),
            include_bytes!("../../assets/sprites/buildings/wall_strip_top_industrial.png"),
        ),
        make_era(
            include_bytes!("../../assets/sprites/buildings/wall_strip_side_modern.png"),
            include_bytes!("../../assets/sprites/buildings/wall_strip_top_modern.png"),
        ),
    ];
    let dummy_shadow = Image::new_fill(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[255, 255, 255, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    let shadow_handle = images.add(dummy_shadow);
    let shadow = materials.add(CurvedWallMaterial {
        params: Vec4::new(1.0, 0.48, 0.0, 0.0),
        texture: shadow_handle,
        tint: Vec4::ONE,
    });
    commands.insert_resource(CurvedWallArt { eras, shadow });
}

/// Project a 3D grid point `(p.x, p.y, h)` to 2D world pixels relative to `origin`.
fn project_rel(p: Vec2, h: f32, origin: Vec2) -> Vec2 {
    let g = grid_to_screen(p.x, p.y) - origin;
    Vec2::new(g.x, g.y + h * WORLD_PX_PER_HEIGHT)
}

/// Linear RGB directional lighting multiplier for a vertical wall face with
/// horizontal unit outward normal `n`, calibrated against `wall_span_x`
/// (`n = (0, -1)`), `wall_span_screen_ew` (`n = (-0.707, -0.707)`), and
/// `wall_span_z` (`n = (-1, 0)`).
fn side_face_tint(n: Vec2) -> [f32; 4] {
    let ndotl = n.dot(SUN_HORIZ).max(0.0);
    let t = (ndotl / SUN_REF_DOT).clamp(0.0, 1.04).powf(0.68);
    let r = 0.38 + (1.14 - 0.38) * t;
    let g = 0.32 + (1.06 - 0.32) * t;
    let b = 0.35 + (1.03 - 0.35) * t;
    [r, g, b, 1.0]
}

fn make_mesh(
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
) -> Option<Mesh> {
    if indices.is_empty() {
        return None;
    }
    let count = positions.len();
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices)),
    )
}

/// Oriented 2D masonry footprint of a one-tile gate tower centred at
/// `tower_pos`, matching `tools/art/blender/walls.py`:
/// - main body: `u ∈ [-POST_HALF, +POST_HALF]` (`±0.275`),
///   `v ∈ [-FACADE, +GATE_HALF]` (`[-0.44, +0.30]`)
/// - front flanking piers: `u ∈ [-TOWER_OUT, +TOWER_OUT]` (`±0.32`),
///   `v ∈ [-TOWER_FRONT, -GATE_HALF]` (`[-0.455, -0.30]`).
#[derive(Clone, Copy)]
struct GateBox {
    tower_pos: Vec2,
    u_hat: Vec2,
    v_hat: Vec2,
    u_lo: f32,
    u_hi: f32,
    v_lo: f32,
    v_hi: f32,
    pier_u_lo: f32,
    pier_u_hi: f32,
    pier_v_lo: f32,
    pier_v_hi: f32,
}

#[derive(Clone, Copy)]
struct GridVert {
    grid: Vec2,
    uv: Vec2,
}

impl GateBox {
    fn new(tower_pos: Vec2, kind: GateTowerKind) -> Self {
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let (u_hat, v_hat) = match kind {
            GateTowerKind::X => (Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)),
            GateTowerKind::Z => (Vec2::new(0.0, 1.0), Vec2::new(1.0, 0.0)),
            GateTowerKind::Ew => (Vec2::new(s, -s), Vec2::new(s, s)),
        };
        Self {
            tower_pos,
            u_hat,
            v_hat,
            u_lo: -0.275,
            u_hi: 0.275,
            v_lo: -0.44,
            v_hi: 0.30,
            pier_u_lo: -0.32,
            pier_u_hi: 0.32,
            pier_v_lo: -0.455,
            pier_v_hi: -0.30,
        }
    }

    fn to_local(&self, p: Vec2) -> Vec2 {
        let d = p - self.tower_pos;
        Vec2::new(d.dot(self.u_hat), d.dot(self.v_hat))
    }

    /// Clip a 1D segment `a -> b` against the exterior of one local AABB,
    /// returning sub-intervals in `[0, 1]`.
    fn clip_segment_outside_rect(
        &self,
        a: Vec2,
        b: Vec2,
        u_lo: f32,
        u_hi: f32,
        v_lo: f32,
        v_hi: f32,
    ) -> Vec<(f32, f32)> {
        let la = self.to_local(a);
        let lb = self.to_local(b);
        let d = lb - la;
        let mut t0 = 0.0f32;
        let mut t1 = 1.0f32;
        for (orig, delta, lo, hi) in [(la.x, d.x, u_lo, u_hi), (la.y, d.y, v_lo, v_hi)] {
            if delta.abs() < 1e-6 {
                if orig < lo || orig > hi {
                    return vec![(0.0, 1.0)];
                }
            } else {
                let mut e0 = (lo - orig) / delta;
                let mut e1 = (hi - orig) / delta;
                if e0 > e1 {
                    std::mem::swap(&mut e0, &mut e1);
                }
                t0 = t0.max(e0);
                t1 = t1.min(e1);
                if t0 >= t1 {
                    return vec![(0.0, 1.0)];
                }
            }
        }
        let mut out = Vec::new();
        if t0 > 1e-4 {
            out.push((0.0, t0));
        }
        if 1.0 - t1 > 1e-4 {
            out.push((t1, 1.0));
        }
        out
    }

    /// Clip a 1D segment `a -> b` against the exterior of both the main tower
    /// body and the proud front flanking piers.
    fn clip_segment_exterior(&self, a: Vec2, b: Vec2) -> Vec<(f32, f32)> {
        let first =
            self.clip_segment_outside_rect(a, b, self.u_lo, self.u_hi, self.v_lo, self.v_hi);
        let mut out = Vec::new();
        for (fa, fb) in first {
            let sa = a.lerp(b, fa);
            let sb = a.lerp(b, fb);
            for (ga, gb) in self.clip_segment_outside_rect(
                sa,
                sb,
                self.pier_u_lo,
                self.pier_u_hi,
                self.pier_v_lo,
                self.pier_v_hi,
            ) {
                let na = fa + (fb - fa) * ga;
                let nb = fa + (fb - fa) * gb;
                if nb - na > 1e-4 {
                    out.push((na, nb));
                }
            }
        }
        out
    }

    fn clip_poly_outside_rect(
        &self,
        poly: &[GridVert],
        u_lo: f32,
        u_hi: f32,
        v_lo: f32,
        v_hi: f32,
    ) -> Vec<Vec<GridVert>> {
        let clip_halfplane = |poly: &[GridVert], f: &dyn Fn(Vec2) -> f32| -> Vec<GridVert> {
            if poly.is_empty() {
                return Vec::new();
            }
            let mut out = Vec::with_capacity(poly.len() + 1);
            let n = poly.len();
            for i in 0..n {
                let cur = poly[i];
                let nxt = poly[(i + 1) % n];
                let dc = f(self.to_local(cur.grid));
                let dn = f(self.to_local(nxt.grid));
                let cur_in = dc >= -1e-6;
                let nxt_in = dn >= -1e-6;
                if cur_in {
                    out.push(cur);
                }
                if cur_in != nxt_in {
                    let denom = dc - dn;
                    let t = if denom.abs() > 1e-8 {
                        (dc / denom).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    out.push(GridVert {
                        grid: cur.grid.lerp(nxt.grid, t),
                        uv: cur.uv.lerp(nxt.uv, t),
                    });
                }
            }
            out
        };

        let mut polys = Vec::new();
        let r1 = clip_halfplane(poly, &|l| u_lo - l.x);
        if r1.len() >= 3 {
            polys.push(r1);
        }
        let r2 = clip_halfplane(poly, &|l| l.x - u_hi);
        if r2.len() >= 3 {
            polys.push(r2);
        }
        let mid_u = clip_halfplane(poly, &|l| l.x - u_lo);
        let mid_u = clip_halfplane(&mid_u, &|l| u_hi - l.x);
        if mid_u.len() >= 3 {
            let r3 = clip_halfplane(&mid_u, &|l| v_lo - l.y);
            if r3.len() >= 3 {
                polys.push(r3);
            }
            let r4 = clip_halfplane(&mid_u, &|l| l.y - v_hi);
            if r4.len() >= 3 {
                polys.push(r4);
            }
        }
        polys
    }

    /// Clip a convex quad in world grid space against the exterior of this
    /// oriented tower footprint (main body union front flanking piers). Both
    /// strip edges clip independently against the tower's faces, preserving
    /// the exact corner vertex between faces when the edges leave through
    /// different faces.
    fn clip_quad_exterior(&self, quad: &[GridVert]) -> Vec<Vec<GridVert>> {
        let first = self.clip_poly_outside_rect(quad, self.u_lo, self.u_hi, self.v_lo, self.v_hi);
        let mut out = Vec::new();
        for p in &first {
            out.extend(self.clip_poly_outside_rect(
                p,
                self.pier_u_lo,
                self.pier_u_hi,
                self.pier_v_lo,
                self.pier_v_hi,
            ));
        }
        out
    }
}

/// Vertex tint `[r, g, b, a]` for a wall piece given its construction progress
/// and health ratio: under-construction pieces fade in smoothly (`0.3..0.8`),
/// and damaged finished pieces darken with subtle warm weathering.
pub fn piece_state_tint(construction: Option<f32>, health_ratio: f32) -> [f32; 4] {
    if let Some(p) = construction {
        let alpha = (0.3 + 0.5 * p).clamp(0.3, 0.85);
        return [0.95, 0.95, 0.95, alpha];
    }
    let h = health_ratio.clamp(0.0, 1.0);
    if h >= 0.99 {
        return [1.0, 1.0, 1.0, 1.0];
    }
    let dmg = 1.0 - h;
    let r = 1.0 - 0.26 * dmg;
    let g = 1.0 - 0.36 * dmg;
    let b = 1.0 - 0.40 * dmg;
    [r, g, b, 1.0]
}

fn mul_rgba(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2], a[3] * b[3]]
}

#[derive(Default)]
struct StripBuffers {
    side_pos: Vec<[f32; 3]>,
    side_uv: Vec<[f32; 2]>,
    side_col: Vec<[f32; 4]>,
    side_idx: Vec<u32>,
    top_pos: Vec<[f32; 3]>,
    top_uv: Vec<[f32; 2]>,
    top_col: Vec<[f32; 4]>,
    top_idx: Vec<u32>,
    sh_pos: Vec<[f32; 3]>,
    sh_uv: Vec<[f32; 2]>,
    sh_col: Vec<[f32; 4]>,
    sh_idx: Vec<u32>,
}

impl StripBuffers {
    fn into_meshes(self) -> (Option<Mesh>, Option<Mesh>, Option<Mesh>) {
        (
            make_mesh(self.side_pos, self.side_uv, self.side_col, self.side_idx),
            make_mesh(self.top_pos, self.top_uv, self.top_col, self.top_idx),
            make_mesh(self.sh_pos, self.sh_uv, self.sh_col, self.sh_idx),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn push_subsegment(
        &mut self,
        p0: Vec2,
        p1: Vec2,
        n0: Vec2,
        n1: Vec2,
        ua: f32,
        ub: f32,
        origin: Vec2,
        clip_front: Option<GateBox>,
        emit_shadow: bool,
        piece_tint: [f32; 4],
    ) {
        let wall_px_h = WALL_HEIGHT * WORLD_PX_PER_HEIGHT;
        let side_pad_v = EDGE_OVERHANG_PX / wall_px_h;
        let n_mid = (n0 + n1).normalize_or_zero();

        // 1. Visible camera-facing side face (normal with nx + nz < 0).
        let dot_cam = n_mid.x + n_mid.y;
        let side_sign = if dot_cam <= 0.0 { 1.0 } else { -1.0 };
        let nf0 = n0 * side_sign;
        let nf1 = n1 * side_sign;
        let nf_mid = n_mid * side_sign;
        if -(nf_mid.x + nf_mid.y) > 0.002 {
            let e0 = p0 + nf0 * WALL_HALF_THICK;
            let e1 = p1 + nf1 * WALL_HALF_THICK;
            let intervals = match clip_front {
                Some(gb) => gb.clip_segment_exterior(e0, e1),
                None => vec![(0.0, 1.0)],
            };
            for (fa, fb) in intervals {
                let ce0 = e0.lerp(e1, fa);
                let ce1 = e0.lerp(e1, fb);
                let sua = ua + (ub - ua) * fa;
                let sub = ua + (ub - ua) * fb;
                let cnf0 = nf0.lerp(nf1, fa).normalize_or_zero();
                let cnf1 = nf0.lerp(nf1, fb).normalize_or_zero();
                let b0 = project_rel(ce0, 0.0, origin);
                let b1 = project_rel(ce1, 0.0, origin);
                let t0 = project_rel(ce0, WALL_HEIGHT, origin);
                let t1 = project_rel(ce1, WALL_HEIGHT, origin);
                let over = Vec2::new(0.0, EDGE_OVERHANG_PX);
                let c0 = mul_rgba(side_face_tint(cnf0), piece_tint);
                let c1 = mul_rgba(side_face_tint(cnf1), piece_tint);
                let base = self.side_pos.len() as u32;
                self.side_pos.extend_from_slice(&[
                    [t0.x + over.x, t0.y + over.y, 0.0],
                    [t1.x + over.x, t1.y + over.y, 0.0],
                    [b1.x - over.x, b1.y - over.y, 0.0],
                    [b0.x - over.x, b0.y - over.y, 0.0],
                ]);
                self.side_uv.extend_from_slice(&[
                    [sua, -side_pad_v],
                    [sub, -side_pad_v],
                    [sub, 1.0 + side_pad_v],
                    [sua, 1.0 + side_pad_v],
                ]);
                self.side_col.extend_from_slice(&[c0, c1, c1, c0]);
                self.side_idx.extend_from_slice(&[
                    base,
                    base + 1,
                    base + 2,
                    base,
                    base + 2,
                    base + 3,
                ]);
            }
        }

        // 2. Flat coping top strip: overhang long edges in grid space for 1px
        // shader AA, then clip against the tower's oriented box `R^2 \ B`.
        let la0 = p0 - n0 * WALL_HALF_THICK;
        let la1 = p1 - n1 * WALL_HALF_THICK;
        let rf0 = p0 + n0 * WALL_HALF_THICK;
        let rf1 = p1 + n1 * WALL_HALF_THICK;
        let span0_px = (project_rel(rf0, WALL_HEIGHT, origin)
            - project_rel(la0, WALL_HEIGHT, origin))
        .length()
        .max(1.0);
        let span1_px = (project_rel(rf1, WALL_HEIGHT, origin)
            - project_rel(la1, WALL_HEIGHT, origin))
        .length()
        .max(1.0);
        let pad0 = EDGE_OVERHANG_PX / span0_px;
        let pad1 = EDGE_OVERHANG_PX / span1_px;
        let over0 = n0 * (2.0 * WALL_HALF_THICK * pad0);
        let over1 = n1 * (2.0 * WALL_HALF_THICK * pad1);
        let raw_quad = [
            GridVert {
                grid: la0 - over0,
                uv: Vec2::new(ua, -pad0),
            },
            GridVert {
                grid: la1 - over1,
                uv: Vec2::new(ub, -pad1),
            },
            GridVert {
                grid: rf1 + over1,
                uv: Vec2::new(ub, 1.0 + pad1),
            },
            GridVert {
                grid: rf0 + over0,
                uv: Vec2::new(ua, 1.0 + pad0),
            },
        ];
        let polys = match clip_front {
            Some(gb) => gb.clip_quad_exterior(&raw_quad),
            None => vec![raw_quad.to_vec()],
        };
        for poly in polys {
            if poly.len() < 3 {
                continue;
            }
            let base = self.top_pos.len() as u32;
            for v in &poly {
                let sp = project_rel(v.grid, WALL_HEIGHT, origin);
                self.top_pos.push([sp.x, sp.y, 0.0]);
                self.top_uv.push([v.uv.x, v.uv.y]);
                self.top_col.push(piece_tint);
            }
            for i in 1..(poly.len() - 1) {
                self.top_idx
                    .extend_from_slice(&[base, base + i as u32, base + i as u32 + 1]);
            }
        }

        // 3. Soft ground shadow ribbon.
        if !emit_shadow {
            return;
        }
        let sh_reach = SHADOW_OFFSET_GRID * 1.15;
        let sh_a0 = project_rel(p0, 0.0, origin);
        let sh_a1 = project_rel(p1, 0.0, origin);
        let sh_b0 = project_rel(p0 + sh_reach, 0.0, origin);
        let sh_b1 = project_rel(p1 + sh_reach, 0.0, origin);
        let sh_len = (sh_b0 - sh_a0).length().max(1.0);
        let sh_dir = (sh_b0 - sh_a0) / sh_len;
        let sh_pad = EDGE_OVERHANG_PX / sh_len;
        let base = self.sh_pos.len() as u32;
        self.sh_pos.extend_from_slice(&[
            [
                sh_a0.x - sh_dir.x * EDGE_OVERHANG_PX,
                sh_a0.y - sh_dir.y * EDGE_OVERHANG_PX,
                0.0,
            ],
            [
                sh_a1.x - sh_dir.x * EDGE_OVERHANG_PX,
                sh_a1.y - sh_dir.y * EDGE_OVERHANG_PX,
                0.0,
            ],
            [
                sh_b1.x + sh_dir.x * EDGE_OVERHANG_PX,
                sh_b1.y + sh_dir.y * EDGE_OVERHANG_PX,
                0.0,
            ],
            [
                sh_b0.x + sh_dir.x * EDGE_OVERHANG_PX,
                sh_b0.y + sh_dir.y * EDGE_OVERHANG_PX,
                0.0,
            ],
        ]);
        self.sh_uv.extend_from_slice(&[
            [ua, -sh_pad],
            [ub, -sh_pad],
            [ub, 1.0 + sh_pad],
            [ua, 1.0 + sh_pad],
        ]);
        let sh_col = [1.0, 1.0, 1.0, piece_tint[3]];
        self.sh_col.extend_from_slice(&[sh_col; 4]);
        self.sh_idx
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Build back-depth `(side, top, shadow)` and optional front-of-tower `(side,
/// top)` meshes for one piece in local coordinates relative to `anchor_grid`.
///
/// For a gate piece, any half approaching from in front of `tower_pos`
/// (`M.x + M.y < tower_pos.x + tower_pos.y - 0.05`) is clipped flush against
/// the tower's front brick planes (`x = x_lo` / `z = z_lo`) and returned in
/// the front layer so it joins seamlessly with the neighbour in front without
/// a depth cliff or flat cut over the tower.
fn build_piece_meshes(
    geom: &PieceGeometry,
    part_us: &[(f32, f32)],
    anchor_grid: Vec2,
    own_gate_box: Option<GateBox>,
    neighbour_gate_boxes: &[GateBox],
    piece_tint: [f32; 4],
    with_shadow: bool,
) -> (
    (Option<Mesh>, Option<Mesh>, Option<Mesh>),
    (Option<Mesh>, Option<Mesh>),
) {
    let origin = grid_to_screen(anchor_grid.x, anchor_grid.y);
    let mut back = StripBuffers::default();
    let mut front = StripBuffers::default();

    for (part_idx, part) in geom.parts.iter().enumerate() {
        let samples = match part {
            CurvePart::Quadratic { .. } => CURVE_SAMPLES,
            CurvePart::Line { .. } => 2,
        };
        let (u0_tiles, u1_tiles) = part_us[part_idx];

        let mut pts: Vec<Vec2> = Vec::with_capacity(samples + 1);
        let mut norms: Vec<Vec2> = Vec::with_capacity(samples + 1);
        let mut cum: Vec<f32> = Vec::with_capacity(samples + 1);
        let mut ts: Vec<f32> = Vec::with_capacity(samples + 1);
        let mut total_len = 0.0f32;
        for k in 0..=samples {
            let t = k as f32 / samples as f32;
            let p = part.eval(t);
            let tan = part.tangent(t).normalize_or_zero();
            let n = if tan.length_squared() > 1e-6 {
                Vec2::new(-tan.y, tan.x)
            } else {
                Vec2::new(0.0, -1.0)
            };
            if k > 0 {
                total_len += pts[k - 1].distance(p);
            }
            pts.push(p);
            norms.push(n);
            cum.push(total_len);
            ts.push(t);
        }
        if total_len < 1e-5 {
            continue;
        }

        // For a 2-link gate, check whether each half genuinely approaches from
        // in front of the tower (`m.x + m.y < tower_pos.x + tower_pos.y - 0.15`,
        // excluding face-on approaches which sit beside/behind the tower).
        let (half0_in_front, half1_in_front) = if let Some(gb) = own_gate_box {
            let m0 = pts[0];
            let m1 = pts[samples];
            let tz = gb.tower_pos.x + gb.tower_pos.y;
            (m0.x + m0.y < tz - 0.15, m1.x + m1.y < tz - 0.15)
        } else {
            (false, false)
        };

        let mut segs: Vec<usize> = (0..samples).collect();
        segs.sort_by(|&a, &b| {
            let za = (pts[a].x + pts[a].y + pts[a + 1].x + pts[a + 1].y) * 0.5;
            let zb = (pts[b].x + pts[b].y + pts[b + 1].x + pts[b + 1].y) * 0.5;
            zb.total_cmp(&za)
        });

        for k in segs {
            let f0 = cum[k] / total_len;
            let f1 = cum[k + 1] / total_len;
            let ua = (u0_tiles + (u1_tiles - u0_tiles) * f0) / STRIP_PERIOD;
            let ub = (u0_tiles + (u1_tiles - u0_tiles) * f1) / STRIP_PERIOD;
            let p0 = pts[k];
            let p1 = pts[k + 1];
            let n0 = norms[k];
            let n1 = norms[k + 1];
            let mid = (p0 + p1) * 0.5;
            let t_mid = (ts[k] + ts[k + 1]) * 0.5;

            let emit_shadow = with_shadow && !(geom.is_gate && mid.distance(geom.tower_pos) < 0.34);

            if let Some(gb) = own_gate_box {
                let in_front_half = if t_mid < geom.tower_t {
                    half0_in_front
                } else {
                    half1_in_front
                };
                if in_front_half {
                    front.push_subsegment(
                        p0,
                        p1,
                        n0,
                        n1,
                        ua,
                        ub,
                        origin,
                        Some(gb),
                        false,
                        piece_tint,
                    );
                    if emit_shadow {
                        // Ground shadow still goes on the ground layer.
                        let sh_reach = SHADOW_OFFSET_GRID * 1.15;
                        let sh_a0 = project_rel(p0, 0.0, origin);
                        let sh_a1 = project_rel(p1, 0.0, origin);
                        let sh_b0 = project_rel(p0 + sh_reach, 0.0, origin);
                        let sh_b1 = project_rel(p1 + sh_reach, 0.0, origin);
                        let sh_len = (sh_b0 - sh_a0).length().max(1.0);
                        let sh_dir = (sh_b0 - sh_a0) / sh_len;
                        let sh_pad = EDGE_OVERHANG_PX / sh_len;
                        let base = back.sh_pos.len() as u32;
                        back.sh_pos.extend_from_slice(&[
                            [
                                sh_a0.x - sh_dir.x * EDGE_OVERHANG_PX,
                                sh_a0.y - sh_dir.y * EDGE_OVERHANG_PX,
                                0.0,
                            ],
                            [
                                sh_a1.x - sh_dir.x * EDGE_OVERHANG_PX,
                                sh_a1.y - sh_dir.y * EDGE_OVERHANG_PX,
                                0.0,
                            ],
                            [
                                sh_b1.x + sh_dir.x * EDGE_OVERHANG_PX,
                                sh_b1.y + sh_dir.y * EDGE_OVERHANG_PX,
                                0.0,
                            ],
                            [
                                sh_b0.x + sh_dir.x * EDGE_OVERHANG_PX,
                                sh_b0.y + sh_dir.y * EDGE_OVERHANG_PX,
                                0.0,
                            ],
                        ]);
                        back.sh_uv.extend_from_slice(&[
                            [ua, -sh_pad],
                            [ub, -sh_pad],
                            [ub, 1.0 + sh_pad],
                            [ua, 1.0 + sh_pad],
                        ]);
                        let sh_col = [1.0, 1.0, 1.0, piece_tint[3]];
                        back.sh_col.extend_from_slice(&[sh_col; 4]);
                        back.sh_idx.extend_from_slice(&[
                            base,
                            base + 1,
                            base + 2,
                            base,
                            base + 2,
                            base + 3,
                        ]);
                    }
                    continue;
                }
            }

            // If this non-gate wall piece draws in front of a neighbouring
            // gate tower (`anchor.x + anchor.y < tower.x + tower.y`), always
            // clip against that tower's footprint so no coping or brick lies
            // over the tower's faces.
            let clip_nb = neighbour_gate_boxes.iter().copied().find(|gb| {
                let tz = gb.tower_pos.x + gb.tower_pos.y;
                anchor_grid.x + anchor_grid.y < tz
            });
            back.push_subsegment(
                p0,
                p1,
                n0,
                n1,
                ua,
                ub,
                origin,
                clip_nb,
                emit_shadow,
                piece_tint,
            );
        }
    }

    let (b_side, b_top, b_sh) = back.into_meshes();
    let (f_side, f_top, _) = front.into_meshes();
    ((b_side, b_top, b_sh), (f_side, f_top))
}

/// Build `(side, top)` meshes for a single piece of a curved placement ghost
/// (no shadow, custom translucent tint).
pub fn build_ghost_piece_meshes(
    geom: &PieceGeometry,
    part_us: &[(f32, f32)],
    own_gate_kind: Option<GateTowerKind>,
    neighbour_gates: &[(Vec2, GateTowerKind)],
    tint: [f32; 4],
) -> (Option<Mesh>, Option<Mesh>) {
    let own_box = own_gate_kind.map(|k| GateBox::new(geom.tower_pos, k));
    let nb_boxes: Vec<GateBox> = neighbour_gates
        .iter()
        .map(|&(pos, k)| GateBox::new(pos, k))
        .collect();
    let ((b_side, b_top, _), (f_side, f_top)) = build_piece_meshes(
        geom,
        part_us,
        geom.tower_pos,
        own_box,
        &nb_boxes,
        tint,
        false,
    );
    (b_side.or(f_side), b_top.or(f_top))
}

/// Marker for curved wall child mesh entities.
#[derive(Component)]
pub struct CurvedWallPart;

#[derive(Clone, Copy)]
enum Strip {
    Side,
    Top,
    Shadow,
}

struct DrawnPiece {
    parent: Entity,
    children: Vec<(Entity, Strip)>,
    mesh_revision: u64,
    look: Appearance,
}

impl DrawnPiece {
    fn despawn(&self, commands: &mut Commands) {
        for &(child, _) in &self.children {
            commands.entity(child).try_despawn();
        }
    }
}

/// At most 21 construction and 21 damage levels per base material. The
/// common finished, undamaged case uses the base material directly.
#[derive(Default)]
struct WallTints(HashMap<(AssetId<CurvedWallMaterial>, Finish), Handle<CurvedWallMaterial>>);

impl WallTints {
    fn get(
        &mut self,
        materials: &mut Assets<CurvedWallMaterial>,
        base: &Handle<CurvedWallMaterial>,
        finish: Finish,
    ) -> MeshMaterial2d<CurvedWallMaterial> {
        if finish == Finish::Built(20) {
            return MeshMaterial2d(base.clone());
        }
        let handle = self.0.entry((base.id(), finish)).or_insert_with(|| {
            let mut variant = materials.get(base).expect("wall strip material").clone();
            variant.tint = finish.tint();
            materials.add(variant)
        });
        MeshMaterial2d(handle.clone())
    }
}

#[derive(Resource, Default)]
pub struct DrawnCurvedWalls {
    drawn: HashMap<Tile, DrawnPiece>,
    tints: WallTints,
    synced: Option<(u64, u64)>,
}

/// Keep existing child entities and GPU meshes for appearance-only changes.
#[allow(clippy::too_many_arguments)]
pub fn sync_curved_walls(
    mut commands: Commands,
    session: NonSend<SimSession>,
    visuals: Res<VisualMap>,
    art_assets: Option<Res<super::ArtAssets>>,
    art: Option<Res<CurvedWallArt>>,
    network: Res<CurvedWallNetwork>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<CurvedWallMaterial>>,
    mut state: ResMut<DrawnCurvedWalls>,
) {
    if session.current.is_none() {
        if state.synced.take().is_some() {
            for (_, piece) in state.drawn.drain() {
                piece.despawn(&mut commands);
            }
        }
        return;
    }
    let Some(art) = art else {
        return;
    };

    let key = (network.revision, visuals.wall_revision);
    if state.synced == Some(key) {
        return;
    }
    state.synced = Some(key);
    let DrawnCurvedWalls { drawn, tints, .. } = &mut *state;
    drawn.retain(|tile, old| {
        let keep = network.pieces.get(tile).is_some_and(|p| {
            old.mesh_revision == p.mesh_revision && visuals.root(p.sim_id) == Some(old.parent)
        });
        if !keep {
            old.despawn(&mut commands);
        }
        keep
    });
    let gate_box = |tile: &Tile| {
        network.pieces[tile]
            .gate
            .map(|(pos, kind)| GateBox::new(pos, kind))
    };
    for (&tile, geom) in &network.geoms {
        if geom.parts.is_empty() {
            continue;
        }
        let meta = &network.pieces[&tile];
        let existing = drawn.get_mut(&tile);
        if existing.as_ref().is_some_and(|old| old.look == meta.look) {
            continue;
        }
        let era_key = art_assets.as_deref().and_then(|a| a.era_key(meta.look.era));
        let era_art = art.for_era_key(era_key);
        let mut material = |strip| {
            let base = match strip {
                Strip::Shadow => &art.shadow,
                Strip::Side => &era_art.side,
                Strip::Top => &era_art.top,
            };
            tints.get(&mut materials, base, meta.look.finish)
        };
        if let Some(old) = existing {
            for &(child, strip) in &old.children {
                commands.entity(child).insert(material(strip));
            }
            old.look = meta.look;
            continue;
        }
        let Some(parent) = visuals.root(meta.sim_id) else {
            continue;
        };
        let anchor_grid = geom.tower_pos;
        let nb_boxes: Vec<_> = geom.links.iter().filter_map(gate_box).collect();
        let ((side_mesh, top_mesh, shadow_mesh), (front_side, front_top)) = build_piece_meshes(
            geom,
            &network.arc_us[&tile],
            anchor_grid,
            gate_box(&tile),
            &nb_boxes,
            [1.0; 4],
            true,
        );
        let parent_z = depth(anchor_grid);
        let mut children = Vec::new();
        for (mesh, strip, z) in [
            (shadow_mesh, Strip::Shadow, layers::ROADS + 0.1 - parent_z),
            (side_mesh, Strip::Side, -0.12 * layers::DEPTH_PER_TILE),
            (top_mesh, Strip::Top, -0.115 * layers::DEPTH_PER_TILE),
            (front_side, Strip::Side, 0.05 * layers::DEPTH_PER_TILE),
            (front_top, Strip::Top, 0.055 * layers::DEPTH_PER_TILE),
        ] {
            let Some(mesh) = mesh else { continue };
            let e = commands
                .spawn((
                    CurvedWallPart,
                    Mesh2d(meshes.add(mesh)),
                    material(strip),
                    Transform::from_xyz(0.0, 0.0, z),
                    Visibility::Inherited,
                    ChildOf(parent),
                ))
                .id();
            children.push((e, strip));
        }
        drawn.insert(
            tile,
            DrawnPiece {
                parent,
                children,
                mesh_revision: meta.mesh_revision,
                look: meta.look,
            },
        );
    }
}

/// Remove all curved wall meshes and reset the cached network when leaving a match.
pub fn teardown_curved_walls(
    mut commands: Commands,
    mut state: ResMut<DrawnCurvedWalls>,
    mut network: ResMut<CurvedWallNetwork>,
    parts: Query<Entity, With<CurvedWallPart>>,
) {
    for entity in &parts {
        commands.entity(entity).try_despawn();
    }
    *state = DrawnCurvedWalls::default();
    *network = CurvedWallNetwork::default();
}

// ---------------------------------------------------------------------------
// Pure geometry unit tests (no Bevy App)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use shared::map::{GameMap, MapKind};
    use shared::territory::{Claim, Territory};
    use shared::walls::{snap_to_border, wall_plan, TileGround};
    use shared::{Occupant, OccupantKind, PlayerId};

    fn wall_in(tiles: &[(i32, i32)]) -> Vec<PieceInput> {
        tiles
            .iter()
            .map(|&tile| PieceInput {
                tile,
                owner: 1,
                is_gate: false,
            })
            .collect()
    }

    const FINISHED: Appearance = Appearance {
        era: 1,
        finish: Finish::Built(20),
    };

    #[test]
    fn wall_progress_damage_and_era_only_change_materials() {
        let mut network = CurvedWallNetwork::default();
        let line = wall_in(&[(0, 0), (1, 0), (2, 0)]);
        let mut update = |tick, look| {
            network.update(
                tick,
                line.iter().enumerate().map(|(i, &piece)| {
                    (
                        piece,
                        EntityId(i as u64),
                        if i == 1 { look } else { FINISHED },
                    )
                }),
                None,
            );
            assert!(network.pieces.values().all(|p| p.mesh_revision == 1));
            assert_eq!(network.pieces[&(1, 0)].look, look);
            network.revision
        };
        let building = |progress| Appearance {
            finish: Finish::new(Some(progress), None),
            ..FINISHED
        };
        assert_eq!(update(1, building(0.2)), 1);
        assert_eq!(update(2, building(0.21)), 1);
        assert_eq!(update(3, building(0.6)), 2);
        assert_eq!(update(4, FINISHED), 3);
        assert_eq!(
            update(
                5,
                Appearance {
                    finish: Finish::new(None, Some((200, 500))),
                    ..FINISHED
                }
            ),
            4
        );
        assert_eq!(update(6, Appearance { era: 2, ..FINISHED }), 5);
    }

    #[test]
    fn local_edits_match_full_curves_and_uvs_without_replacing_unrelated_meshes() {
        let mut network = CurvedWallNetwork::default();
        let mut pieces = wall_in(&[
            (0, 0),
            (1, 0),
            (2, 0),
            (2, 1),
            (2, 2),
            (1, 2),
            (0, 2),
            (0, 1),
            (20, 0),
            (21, 0),
        ]);
        let mut check = |tick, inputs: &[PieceInput]| {
            network.update(
                tick,
                inputs
                    .iter()
                    .enumerate()
                    .map(|(i, &p)| (p, EntityId(i as u64), FINISHED)),
                None,
            );
            let full = build_wall_curves(inputs);
            assert_eq!(network.geoms, full);
            assert_eq!(network.arc_us, assign_arc_lengths(&full));
            assert_eq!(network.pieces[&(20, 0)].mesh_revision, 1);
            assert_eq!(network.pieces[&(21, 0)].mesh_revision, 1);
        };
        check(1, &pieces);
        pieces[1].is_gate = true;
        check(2, &pieces);
        pieces[1].owner = 2;
        check(3, &pieces);
        pieces.remove(1);
        pieces.remove(4);
        check(4, &pieces);
        pieces.extend(wall_in(&[(1, 0), (1, 2), (1, 1)]));
        check(5, &pieces);
        pieces.retain(|p| p.tile.0 >= 20);
        check(6, &pieces);
    }

    #[test]
    fn replacing_a_wall_with_a_gate_also_reclips_the_adjacent_strips() {
        let mut network = CurvedWallNetwork::default();
        for tick in 1..=2 {
            let inputs = (0..7).map(|x| {
                let piece = PieceInput {
                    tile: (x, 0),
                    owner: 1,
                    is_gate: x == 3 && tick == 2,
                };
                (piece, EntityId(x as u64), FINISHED)
            });
            network.update(tick, inputs, None);
        }
        for x in 0..7 {
            let expected = if (2..=4).contains(&x) { 2 } else { 1 };
            assert_eq!(network.pieces[&(x, 0)].mesh_revision, expected);
        }
    }

    fn dist_to_tile_square(p: Vec2, (tx, tz): (i32, i32)) -> f32 {
        let dx = (p.x - tx as f32).abs() - 0.5;
        let dz = (p.y - tz as f32).abs() - 0.5;
        Vec2::new(dx.max(0.0), dz.max(0.0)).length()
    }

    fn min_dist_to_walled_tiles(p: Vec2, tiles: &[(i32, i32)]) -> f32 {
        tiles
            .iter()
            .map(|&t| dist_to_tile_square(p, t))
            .fold(f32::INFINITY, f32::min)
    }

    fn dist_to_line(p: Vec2, a: Vec2, b: Vec2) -> f32 {
        let ab = (b - a).normalize();
        ((p - a).perp_dot(ab)).abs()
    }

    fn build_full_default_smoothed_ring() -> Vec<PieceInput> {
        let map = GameMap::generate(MapKind::Open, 1, 50);
        let me = PlayerId(1);
        let claims = [Claim::new(1, me, 0.5, 0.5)];
        let territory = Territory::compute(map.half(), &claims);
        let anchors = [
            snap_to_border(&map, &territory, me, 21.0, 4.0).unwrap(),
            snap_to_border(&map, &territory, me, -4.0, 21.0).unwrap(),
            snap_to_border(&map, &territory, me, -21.0, -4.0).unwrap(),
            snap_to_border(&map, &territory, me, 4.0, -21.0).unwrap(),
        ];
        let mut occupants: Vec<Occupant> = Vec::new();
        let mut inputs: Vec<PieceInput> = Vec::new();
        for s in 0..4 {
            let ground = TileGround::new(&occupants);
            let plan = wall_plan(
                &map,
                &territory,
                me,
                anchors[s],
                anchors[(s + 1) % 4],
                &ground,
                |_, _| false,
            )
            .unwrap();
            for p in plan {
                occupants.push(Occupant {
                    x: p.tile.0 as f32,
                    z: p.tile.1 as f32,
                    size: 1,
                    kind: OccupantKind::Building(if p.gate {
                        BuildingType::Gate
                    } else {
                        BuildingType::Wall
                    }),
                    owner: Some(me),
                    claimed: false,
                });
                inputs.push(PieceInput {
                    tile: p.tile,
                    owner: me.0,
                    is_gate: p.gate,
                });
            }
        }
        inputs
    }

    #[test]
    fn full_default_smoothed_ring_has_no_reverse_turn_over_one_degree() {
        let inputs = build_full_default_smoothed_ring();
        let geoms = build_wall_curves(&inputs);
        // Walk the closed loop of pieces in order.
        let start = *geoms.keys().next().unwrap();
        let mut loop_tiles = vec![start];
        let mut prev = start;
        let mut cur = geoms[&start].links[0];
        while cur != start {
            loop_tiles.push(cur);
            let g = &geoms[&cur];
            assert_eq!(
                g.links.len(),
                2,
                "ring tile {cur:?} degree {}",
                g.links.len()
            );
            let next = if g.links[0] == prev {
                g.links[1]
            } else {
                g.links[0]
            };
            prev = cur;
            cur = next;
        }
        assert_eq!(
            loop_tiles.len(),
            geoms.len(),
            "ring must be one closed loop"
        );

        let n = loop_tiles.len();
        let pts: Vec<Vec2> = loop_tiles.iter().map(|t| geoms[t].ctrl).collect();
        let mut turns = Vec::with_capacity(n);
        let mut total_turn = 0.0f32;
        for i in 0..n {
            let p_prev = pts[(i + n - 1) % n];
            let p_cur = pts[i];
            let p_next = pts[(i + 1) % n];
            let v_in = p_cur - p_prev;
            let v_out = p_next - p_cur;
            let deg = v_in.perp_dot(v_out).atan2(v_in.dot(v_out)).to_degrees();
            turns.push((loop_tiles[i], deg));
            total_turn += deg;
        }
        let ring_sign = if total_turn >= 0.0 { 1.0 } else { -1.0 };
        let mut worst_deg = 0.0f32;
        let mut offenders = Vec::new();
        for &(tile, deg) in &turns {
            let against = -(deg * ring_sign);
            if against > worst_deg {
                worst_deg = against;
            }
            if against > 1.0 {
                offenders.push((tile, against));
            }
        }
        eprintln!(
            "full smoothed ring ({n} pieces): worst reverse turn = {worst_deg:.4} deg, offenders >1 deg = {}",
            offenders.len()
        );
        assert!(
            offenders.is_empty(),
            "reverse turns > 1 deg on full smoothed ring (worst {worst_deg:.3} deg): {offenders:?}"
        );
    }

    #[test]
    fn straight_and_diagonal_lines_stay_straight_through_centres() {
        let straight = wall_in(&[(0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (5, 0)]);
        let geoms = build_wall_curves(&straight);
        for &(x, z) in &[(1, 0), (2, 0), (3, 0), (4, 0)] {
            let g = &geoms[&(x, z)];
            assert!((g.ctrl - Vec2::new(x as f32, z as f32)).length() < 1e-5);
            for k in 0..=10 {
                let p = g.parts[0].eval(k as f32 / 10.0);
                assert!(p.y.abs() < 1e-5, "not straight at {p:?}");
            }
        }

        let diag = wall_in(&[(0, 0), (1, 1), (2, 2), (3, 3), (4, 4), (5, 5)]);
        let geoms = build_wall_curves(&diag);
        for &(x, z) in &[(1, 1), (2, 2), (3, 3), (4, 4)] {
            let g = &geoms[&(x, z)];
            assert!((g.ctrl - Vec2::new(x as f32, z as f32)).length() < 1e-5);
            for k in 0..=10 {
                let p = g.parts[0].eval(k as f32 / 10.0);
                assert!((p.x - p.y).abs() < 1e-5, "not straight diagonal at {p:?}");
            }
        }
    }

    #[test]
    fn middle_of_long_stair_step_and_slanted_runs_are_straight() {
        // Long stair-step run: fixed ends, check the interior middle pieces.
        let mut stairs = Vec::new();
        for k in 0..10 {
            stairs.push((k, k));
            stairs.push((k + 1, k));
        }
        stairs.push((10, 10));
        let geoms = build_wall_curves(&wall_in(&stairs));
        for &tile in &[(4, 4), (5, 4), (5, 5), (6, 5), (6, 6)] {
            let part = geoms[&tile].parts[0];
            for k in 0..=10 {
                let p = part.eval(k as f32 / 10.0);
                assert!(
                    ((p.x - p.y) - 0.5).abs() < 1e-3,
                    "stair {tile:?} curve {p:?} off x - z = 0.5"
                );
            }
        }

        // Long one-along, one-diagonal run: (0,0),(1,0),(2,1),(3,1),(4,2),...
        let mut slanted = Vec::new();
        for k in 0..10 {
            slanted.push((2 * k, k));
            slanted.push((2 * k + 1, k));
        }
        slanted.push((20, 10));
        let geoms = build_wall_curves(&wall_in(&slanted));
        let line_a = Vec2::new(0.5, 0.0);
        let line_b = Vec2::new(2.5, 1.0);
        for &tile in &[(8, 4), (9, 4), (10, 5), (11, 5), (12, 6)] {
            let part = geoms[&tile].parts[0];
            for k in 0..=10 {
                let p = part.eval(k as f32 / 10.0);
                assert!(
                    dist_to_line(p, line_a, line_b) < 1e-3,
                    "slanted {tile:?} curve {p:?} off straight line"
                );
            }
        }
    }

    #[test]
    fn l_corner_rounds_more_under_six_passes_and_stays_inside_corner_tile() {
        let corner = wall_in(&[
            (-6, 0),
            (-5, 0),
            (-4, 0),
            (-3, 0),
            (-2, 0),
            (-1, 0),
            (0, 0),
            (0, 1),
            (0, 2),
            (0, 3),
            (0, 4),
            (0, 5),
            (0, 6),
        ]);
        let geoms = build_wall_curves(&corner);
        let g = &geoms[&(0, 0)];
        // Corner control point stays inside the corner tile [-0.5, 0.5]^2.
        assert!(g.ctrl.x.abs() <= 0.5 + 1e-5 && g.ctrl.y.abs() <= 0.5 + 1e-5);
        let mid = g.parts[0].eval(0.5);
        // Passes inside the corner quadrant (-x, +z), rounds more than 1-pass
        // (0.44), and stays within 0.1 tile of the corner tile square.
        assert!(
            mid.x < 0.0 && mid.y > 0.0,
            "expected inside corner, got {mid:?}"
        );
        assert!(
            mid.length() > 0.45,
            "expected 6-round L-corner to round more than 1-pass (0.44), got {:.3}",
            mid.length()
        );
        assert!(
            dist_to_tile_square(mid, (0, 0)) <= 0.10,
            "corner midpoint {mid:?} drifted too far from corner tile ({:.4})",
            dist_to_tile_square(mid, (0, 0))
        );
    }

    #[test]
    fn neighbouring_pieces_meet_at_same_point_with_same_direction() {
        let mixed = vec![
            PieceInput {
                tile: (0, 0),
                owner: 1,
                is_gate: false,
            },
            PieceInput {
                tile: (1, 0),
                owner: 1,
                is_gate: false,
            },
            PieceInput {
                tile: (2, 0),
                owner: 1,
                is_gate: true,
            },
            PieceInput {
                tile: (3, 0),
                owner: 1,
                is_gate: false,
            },
            PieceInput {
                tile: (4, 1),
                owner: 1,
                is_gate: false,
            },
            PieceInput {
                tile: (5, 1),
                owner: 1,
                is_gate: false,
            },
            PieceInput {
                tile: (5, 2),
                owner: 1,
                is_gate: false,
            },
            PieceInput {
                tile: (5, 3),
                owner: 1,
                is_gate: false,
            },
        ];
        let geoms = build_wall_curves(&mixed);
        for pair in mixed.windows(2) {
            let (a, b) = (pair[0].tile, pair[1].tile);
            let ga = &geoms[&a];
            let gb = &geoms[&b];
            let end_a = if ga.links.len() == 2 {
                if ga.links[0] == b {
                    (ga.parts[0].start(), -ga.parts[0].tangent(0.0).normalize())
                } else {
                    (ga.parts[0].end(), ga.parts[0].tangent(1.0).normalize())
                }
            } else {
                let idx = ga.links.iter().position(|&t| t == b).unwrap();
                (ga.parts[idx].end(), ga.parts[idx].tangent(1.0).normalize())
            };
            let start_b = if gb.links.len() == 2 {
                if gb.links[0] == a {
                    (gb.parts[0].start(), gb.parts[0].tangent(0.0).normalize())
                } else {
                    (gb.parts[0].end(), -gb.parts[0].tangent(1.0).normalize())
                }
            } else {
                let idx = gb.links.iter().position(|&t| t == a).unwrap();
                (gb.parts[idx].end(), -gb.parts[idx].tangent(1.0).normalize())
            };
            assert!(
                end_a.0.distance(start_b.0) < 1e-5,
                "{a:?}->{b:?} point mismatch {:?} vs {:?}",
                end_a.0,
                start_b.0
            );
            assert!(
                end_a.1.dot(start_b.1) > 0.9999,
                "{a:?}->{b:?} tangent mismatch {:?} vs {:?}",
                end_a.1,
                start_b.1
            );
        }
    }

    #[test]
    fn points_within_half_tile_towers_on_curve_and_centreline_within_quarter_tile() {
        let inputs = build_full_default_smoothed_ring();
        let tiles: Vec<(i32, i32)> = inputs.iter().map(|p| p.tile).collect();
        let geoms = build_wall_curves(&inputs);
        let arc_us = assign_arc_lengths(&geoms);

        let mut gates_checked = 0usize;
        let mut max_gate_offset = 0.0f32;
        let mut sum_gate_offset = 0.0f32;
        for (&tile, geom) in &geoms {
            // Every control point within 0.5 tile of its tile centre on each axis.
            let c = tile_center(tile);
            assert!(
                (geom.ctrl.x - c.x).abs() <= 0.5 + 1e-5 && (geom.ctrl.y - c.y).abs() <= 0.5 + 1e-5,
                "ctrl {:?} out of 0.5-tile box around {tile:?}",
                geom.ctrl
            );
            if geom.is_gate {
                gates_checked += 1;
                // Gate tower's drawn point lies on its piece's curve.
                let on_curve = geom.parts[0].eval(geom.tower_t);
                assert!(
                    on_curve.distance(geom.tower_pos) < 1e-5,
                    "gate {tile:?} tower_pos {:?} not on curve ({on_curve:?})",
                    geom.tower_pos
                );
                let off = geom.tower_pos.distance(c);
                max_gate_offset = max_gate_offset.max(off);
                sum_gate_offset += off;
            }
            for part in &geom.parts {
                for k in 0..=10 {
                    let p = part.eval(k as f32 / 10.0);
                    let d = min_dist_to_walled_tiles(p, &tiles);
                    assert!(
                        d <= 0.25,
                        "piece {tile:?} curve point {p:?} is {d:.4} > 0.25 from walled tiles"
                    );
                }
            }
            assert_eq!(arc_us[&tile].len(), geom.parts.len());
        }
        assert!(gates_checked >= 12);
        eprintln!(
            "ring gates ({gates_checked}): tower off-centre mean={:.3}, max={:.3} tile",
            sum_gate_offset / gates_checked as f32,
            max_gate_offset
        );

        // Hand cases also stay within 0.25 tile of walled tiles and 0.5 per axis.
        for case in [
            vec![
                (-4, 0),
                (-3, 0),
                (-2, 0),
                (-1, 0),
                (0, 0),
                (0, 1),
                (0, 2),
                (0, 3),
                (0, 4),
            ],
            vec![(0, 0), (1, 0), (1, 1), (2, 1), (2, 2), (3, 2), (3, 3)],
            vec![(0, 0), (1, 0), (2, 1), (3, 1), (4, 2), (5, 2), (6, 3)],
        ] {
            let gs = build_wall_curves(&wall_in(&case));
            for (&tile, g) in &gs {
                let c = tile_center(tile);
                assert!(
                    (g.ctrl.x - c.x).abs() <= 0.5 + 1e-5 && (g.ctrl.y - c.y).abs() <= 0.5 + 1e-5
                );
                for part in &g.parts {
                    for k in 0..=10 {
                        let p = part.eval(k as f32 / 10.0);
                        let d = min_dist_to_walled_tiles(p, &case);
                        assert!(d <= 0.25, "hand case {tile:?} point {p:?} d={d:.4}");
                    }
                }
            }
        }
    }

    #[test]
    fn curved_gate_orientation_follows_curve_direction_and_outside_on_diagonal_ties() {
        // Mostly along X -> gate_small_x
        assert!(curved_gate_along_x((5, 5), Vec2::new(1.0, 0.2), |_, _| {
            false
        }));
        // Mostly along Z -> gate_small_z
        assert!(!curved_gate_along_x((5, 5), Vec2::new(0.2, 1.0), |_, _| {
            false
        }));
        // Exact diagonal: -X outside, -Z inside (left arc) -> gate_small_z
        assert!(!curved_gate_along_x(
            (5, 5),
            Vec2::new(1.0, 1.0).normalize(),
            |x, z| (x, z) == (4, 5)
        ));
        // Exact diagonal: -Z outside, -X inside (right arc) -> gate_small_x
        assert!(curved_gate_along_x(
            (5, 5),
            Vec2::new(1.0, 1.0).normalize(),
            |x, z| (x, z) == (5, 4)
        ));
        // Exact diagonal tie -> gate_small_x
        assert!(curved_gate_along_x(
            (5, 5),
            Vec2::new(1.0, -1.0).normalize(),
            |_, _| true
        ));
    }

    #[test]
    fn tower_picker_uses_ew_within_22_5_degrees_and_matches_two_tower_elsewhere() {
        let ew_axis = Vec2::new(1.0, -1.0).normalize();
        for outside_is_neg_x in [false, true] {
            let outside = |x: i32, z: i32| {
                if outside_is_neg_x {
                    x < 5
                } else {
                    z < 5
                }
            };
            for deg in 0..360 {
                let rad = (deg as f32).to_radians();
                let dir = Vec2::new(rad.cos(), rad.sin());
                let angle_to_ew = dir.dot(ew_axis).abs().clamp(0.0, 1.0).acos().to_degrees();
                let picked = curved_gate_tower_kind((5, 5), dir, outside);
                let expected_two = if curved_gate_along_x((5, 5), dir, outside) {
                    GateTowerKind::X
                } else {
                    GateTowerKind::Z
                };
                if angle_to_ew <= 22.5 - 0.05 {
                    assert_eq!(
                        picked,
                        GateTowerKind::Ew,
                        "deg={deg} ({angle_to_ew:.2}° from ew) should pick Ew"
                    );
                } else if angle_to_ew >= 22.5 + 0.05 {
                    assert_eq!(
                        picked, expected_two,
                        "deg={deg} ({angle_to_ew:.2}° from ew) must match Two ({expected_two:?})"
                    );
                }
            }
        }
    }

    #[test]
    fn two_tile_thick_wall_links_orthogonally_and_keeps_junction_posts() {
        // Two parallel rows of wall tiles side by side (2 tiles thick).
        let tiles = [
            (0, 0),
            (1, 0),
            (2, 0),
            (3, 0),
            (0, 1),
            (1, 1),
            (2, 1),
            (3, 1),
        ];
        let geoms = build_wall_curves(&wall_in(&tiles));
        assert_eq!(geoms.len(), 8);
        // Inner tiles have 3 orthogonal links (left, right, across) so they
        // stay anchored as junctions with straight cross-ribs and visible posts.
        for inner in [(1, 0), (2, 0), (1, 1), (2, 1)] {
            let g = &geoms[&inner];
            assert_eq!(g.links.len(), 3, "inner tile {inner:?} links={:?}", g.links);
            assert_eq!(g.parts.len(), 3);
            assert_eq!(g.tower_pos, Vec2::new(inner.0 as f32, inner.1 as f32));
        }
        // Every arc length and mesh builds cleanly with non-empty geometry.
        let arc_us = assign_arc_lengths(&geoms);
        for (&tile, g) in &geoms {
            let ((side, top, shadow), _) =
                build_piece_meshes(g, &arc_us[&tile], g.tower_pos, None, &[], [1.0; 4], true);
            assert!(side.is_some() || top.is_some());
            assert!(shadow.is_some());
        }
    }

    #[test]
    fn late_game_six_walled_empires_build_quickly() {
        // Simulate 6 fully walled empires (~750 wall & gate pieces total).
        let base_ring = build_full_default_smoothed_ring();
        let mut all = Vec::with_capacity(base_ring.len() * 6);
        for emp in 0..6u8 {
            let ox = (emp as i32 % 3) * 80;
            let oz = (emp as i32 / 3) * 80;
            for p in &base_ring {
                all.push(PieceInput {
                    tile: (p.tile.0 + ox, p.tile.1 + oz),
                    owner: emp + 1,
                    is_gate: p.is_gate,
                });
            }
        }
        let t0 = std::time::Instant::now();
        let geoms = build_wall_curves(&all);
        let arc_us = assign_arc_lengths(&geoms);
        let mut mesh_count = 0usize;
        for (&tile, g) in &geoms {
            let ((side, top, sh), (fs, ft)) =
                build_piece_meshes(g, &arc_us[&tile], g.tower_pos, None, &[], [1.0; 4], true);
            mesh_count += usize::from(side.is_some())
                + usize::from(top.is_some())
                + usize::from(sh.is_some())
                + usize::from(fs.is_some())
                + usize::from(ft.is_some());
        }
        let elapsed = t0.elapsed();
        assert!(geoms.len() > 600);
        assert!(mesh_count > 1500);
        // Full 6-empire rebuild (only triggered when a wall changes) completes
        // well under a single 16ms frame budget in optimized test/release mode,
        // and under 200ms even in unoptimized debug builds.
        assert!(
            elapsed.as_millis() < 200,
            "6-empire rebuild ({} pieces) took {:?}",
            geoms.len(),
            elapsed
        );
    }

    #[test]
    fn oriented_gate_box_clips_both_edges_and_preserves_corner_between_faces() {
        let gb = GateBox::new(Vec2::ZERO, GateTowerKind::X);
        // A wide quad sweeping diagonally across the front-left flanking pier
        // corner (pier_u_lo = -0.32, pier_v_lo = -0.455).
        let quad = [
            GridVert {
                grid: Vec2::new(-0.8, -0.1),
                uv: Vec2::new(0.0, 0.0),
            },
            GridVert {
                grid: Vec2::new(0.0, 0.1),
                uv: Vec2::new(1.0, 0.0),
            },
            GridVert {
                grid: Vec2::new(0.1, -0.7),
                uv: Vec2::new(1.0, 1.0),
            },
            GridVert {
                grid: Vec2::new(-0.7, -0.9),
                uv: Vec2::new(0.0, 1.0),
            },
        ];
        let polys = gb.clip_quad_exterior(&quad);
        assert!(
            polys.len() >= 2,
            "expected corner split across -u and -v faces"
        );
        // No vertex of any exterior polygon lies strictly inside either box.
        let mut saw_corner = false;
        for poly in &polys {
            for v in poly {
                let l = gb.to_local(v.grid);
                let in_body = l.x > gb.u_lo + 1e-4
                    && l.x < gb.u_hi - 1e-4
                    && l.y > gb.v_lo + 1e-4
                    && l.y < gb.v_hi - 1e-4;
                let in_pier = l.x > gb.pier_u_lo + 1e-4
                    && l.x < gb.pier_u_hi - 1e-4
                    && l.y > gb.pier_v_lo + 1e-4
                    && l.y < gb.pier_v_hi - 1e-4;
                assert!(!in_body && !in_pier, "vertex {:?} penetrated tower box", l);
                if (l.x - gb.pier_u_lo).abs() < 1e-4 && (l.y - gb.pier_v_lo).abs() < 1e-4 {
                    saw_corner = true;
                }
            }
        }
        assert!(
            saw_corner,
            "expected exact (-pier_u, -pier_v) tower corner vertex"
        );

        // Turned Ew box clips squarely along its rotated (1, -1) / (1, 1) faces.
        let ew = GateBox::new(Vec2::ZERO, GateTowerKind::Ew);
        let seg = ew.clip_segment_exterior(Vec2::new(-1.0, 1.0), Vec2::new(0.0, 0.0));
        assert_eq!(seg.len(), 1);
        let end = Vec2::new(-1.0, 1.0).lerp(Vec2::ZERO, seg[0].1);
        assert!((ew.to_local(end).x - ew.u_lo).abs() < 1e-4);
    }
}
