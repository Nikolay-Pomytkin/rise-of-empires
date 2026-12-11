//! Walls on the map: each piece of a wall (`BuildingType::Wall`) is drawn
//! by `presentation` as a post and each gate across its wall; this draws
//! the stretch of wall between two finished pieces side by side of the same
//! owner. And the wall being placed: two clicks along the player's border,
//! with the pieces `shared::walls::wall_plan` would lay between them shown
//! as they would go, gates and all.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::walls::{runs_along_x, snap_to_border, wall_plan, TileGround, WallPiece};
use shared::{BuildingType, EntityType, PlayerId, WorldSnapshot};

use super::{
    gate_art, layers, wall_span_art, wall_span_screen_ew_art, wall_span_screen_ns_art, ArtAssets,
};
use crate::game_state::PlayerCultures;
use crate::input::{BuildingPlacementState, InputState, SelectionState};
use crate::iso::grid_to_screen;
use crate::presentation::VisualMap;
use crate::session::SimSession;

const GHOST_OK: Color = Color::srgba(0.75, 1.0, 0.75, 0.6);
const GHOST_SHORT: Color = Color::srgba(1.0, 0.4, 0.35, 0.6);

/// The tile a piece of wall stands on.
pub fn tile_of(entity: &shared::EntitySnapshot) -> (i32, i32) {
    (
        entity.position[0].round() as i32,
        entity.position[2].round() as i32,
    )
}

/// The tiles `owner`'s pieces of wall and gates stand on.
pub fn walled(snapshot: &WorldSnapshot, owner: Option<PlayerId>) -> BTreeSet<(i32, i32)> {
    snapshot
        .entities
        .iter()
        .filter(|e| e.owner == owner)
        .filter(|e| matches!(e.entity_type, EntityType::Building(b) if b.is_wall()))
        .map(|e| tile_of(e))
        .collect()
}

/// A gate drawn as a three-tile gatehouse: run direction and its wing walls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gatehouse {
    pub center: (i32, i32),
    pub along_x: bool,
    pub wings: [shared::EntityId; 2],
}

/// Gatehouse layout for the current snapshot tick (filled by
/// [`sync_gatehouse_layout`], read by presentation and wall spans).
#[derive(Resource, Clone, Default)]
pub struct GatehouseLayout {
    tick: Option<u64>,
    pub gatehouses: BTreeMap<shared::EntityId, Gatehouse>,
    pub wing_tiles: BTreeMap<(i32, i32), shared::EntityId>,
}

impl GatehouseLayout {
    pub fn is_wing_tile(&self, tile: (i32, i32)) -> bool {
        self.wing_tiles.contains_key(&tile)
    }
}

#[derive(Clone, Copy)]
enum FinishedWall {
    Wall(shared::EntityId, PlayerId),
}

/// Builds gatehouse layout from a snapshot (tile-indexed; one pass over entities).
pub fn build_gatehouse_layout(snapshot: &WorldSnapshot) -> GatehouseLayout {
    let mut walls: BTreeMap<(i32, i32), FinishedWall> = BTreeMap::new();
    for entity in &snapshot.entities {
        if entity.construction.is_some() {
            continue;
        }
        let Some(owner) = entity.owner else {
            continue;
        };
        if !matches!(entity.entity_type, EntityType::Building(BuildingType::Wall)) {
            continue;
        }
        walls.insert(tile_of(entity), FinishedWall::Wall(entity.id, owner));
    }

    let mut gates: Vec<&shared::EntitySnapshot> = snapshot
        .entities
        .iter()
        .filter(|e| {
            matches!(e.entity_type, EntityType::Building(BuildingType::Gate))
                && e.construction.is_none()
        })
        .collect();
    gates.sort_by_key(|e| e.id);

    let wall_at = |owner: PlayerId, x: i32, z: i32| -> bool {
        walls
            .get(&(x, z))
            .is_some_and(|w| matches!(w, FinishedWall::Wall(_, o) if *o == owner))
    };

    let mut wing_claim: BTreeSet<(i32, i32)> = BTreeSet::new();
    let mut gatehouses = BTreeMap::new();
    let mut wing_tiles = BTreeMap::new();

    for gate in gates {
        let center = tile_of(gate);
        let Some(owner) = gate.owner else {
            continue;
        };
        let prefer_x = runs_along_x(center, |x, z| wall_at(owner, x, z));
        let Some(gh) = try_gatehouse_at(center, owner, prefer_x, &walls, &mut wing_claim)
            .or_else(|| try_gatehouse_at(center, owner, !prefer_x, &walls, &mut wing_claim))
        else {
            continue;
        };
        let wings = wing_tiles_for(&gh);
        gatehouses.insert(gate.id, gh);
        wing_tiles.insert(wings[0], gate.id);
        wing_tiles.insert(wings[1], gate.id);
    }

    GatehouseLayout {
        tick: Some(snapshot.tick),
        gatehouses,
        wing_tiles,
    }
}

pub fn sync_gatehouse_layout(session: NonSend<SimSession>, mut layout: ResMut<GatehouseLayout>) {
    let Some(current) = session.current.as_ref() else {
        *layout = GatehouseLayout::default();
        return;
    };
    if layout.tick == Some(current.tick) {
        return;
    }
    *layout = build_gatehouse_layout(current);
}

fn try_gatehouse_at(
    center: (i32, i32),
    owner: PlayerId,
    along_x: bool,
    walls: &BTreeMap<(i32, i32), FinishedWall>,
    wing_claim: &mut BTreeSet<(i32, i32)>,
) -> Option<Gatehouse> {
    let wings = wing_tiles_for(&Gatehouse {
        center,
        along_x,
        wings: [shared::EntityId(0); 2],
    });
    let Some(FinishedWall::Wall(w0, o0)) = walls.get(&wings[0]) else {
        return None;
    };
    let Some(FinishedWall::Wall(w1, o1)) = walls.get(&wings[1]) else {
        return None;
    };
    if *o0 != owner || *o1 != owner {
        return None;
    }
    if wing_claim.contains(&wings[0]) || wing_claim.contains(&wings[1]) {
        return None;
    }
    wing_claim.insert(wings[0]);
    wing_claim.insert(wings[1]);
    Some(Gatehouse {
        center,
        along_x,
        wings: [*w0, *w1],
    })
}

/// Still sprite name for a gate in this snapshot (`gate_small_*` or `gate_*`).
pub fn gate_sprite_name(
    entity: &shared::EntitySnapshot,
    snapshot: &WorldSnapshot,
    layout: &GatehouseLayout,
) -> &'static str {
    let along_x = gate_runs_along_x(entity, snapshot, layout);
    let gatehouse = layout.gatehouses.contains_key(&entity.id);
    let tier = entity
        .gate_upgrades
        .iter()
        .map(|upgrade| upgrade.tier())
        .max()
        .unwrap_or(1);
    crate::render::gate_art(along_x, tier, !entity.gate_upgrades.is_empty(), gatehouse)
}

/// Which way a gate's art runs: gatehouse layout first, else wing pairs on
/// each axis (so T-junctions follow the straight run, not `runs_along_x`).
/// Wing tiles count for direction even while under construction.
pub fn gate_runs_along_x(
    entity: &shared::EntitySnapshot,
    snapshot: &WorldSnapshot,
    layout: &GatehouseLayout,
) -> bool {
    if let Some(gh) = layout.gatehouses.get(&entity.id) {
        return gh.along_x;
    }
    let center = tile_of(entity);
    let Some(owner) = entity.owner else {
        return runs_along_x(center, |x, z| walled(snapshot, None).contains(&(x, z)));
    };
    let wall_here = |x: i32, z: i32| wall_present_at_owner(snapshot, owner, x, z);
    let prefer_x = runs_along_x(center, |x, z| wall_here(x, z));
    if wing_pair_present(center, true, owner, snapshot) {
        return true;
    }
    if wing_pair_present(center, false, owner, snapshot) {
        return false;
    }
    prefer_x
}

fn wall_present_at_owner(snapshot: &WorldSnapshot, owner: PlayerId, x: i32, z: i32) -> bool {
    snapshot.entities.iter().any(|e| {
        e.owner == Some(owner)
            && matches!(e.entity_type, EntityType::Building(BuildingType::Wall))
            && tile_of(e) == (x, z)
    })
}

fn wing_pair_present(
    center: (i32, i32),
    along_x: bool,
    owner: PlayerId,
    snapshot: &WorldSnapshot,
) -> bool {
    let wings = wing_tiles_for(&Gatehouse {
        center,
        along_x,
        wings: [shared::EntityId(0); 2],
    });
    wings
        .iter()
        .all(|tile| wall_present_at_owner(snapshot, owner, tile.0, tile.1))
}

fn wing_tiles_for(gh: &Gatehouse) -> [(i32, i32); 2] {
    let (x, z) = gh.center;
    if gh.along_x {
        [(x - 1, z), (x + 1, z)]
    } else {
        [(x, z - 1), (x, z + 1)]
    }
}

/// Whether a span between two wall pieces should be hidden for a gatehouse.
pub fn suppress_gatehouse_span(gh: &Gatehouse, from: (i32, i32), way: SpanWay) -> bool {
    let wings = wing_tiles_for(gh);
    let (cx, cz) = gh.center;
    if gh.along_x {
        (from == wings[0] && way == SpanWay::PlusX) || (from == (cx, cz) && way == SpanWay::PlusX)
    } else {
        (from == wings[0] && way == SpanWay::PlusZ) || (from == (cx, cz) && way == SpanWay::PlusZ)
    }
}

/// A stretch of wall between two pieces: a child of the piece nearer the
/// front (the lower tile), so it is hidden, faded and removed with it.
#[derive(Component)]
pub struct WallSpan;

/// Which way a stretch of wall runs from its anchor tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum SpanWay {
    PlusX,
    PlusZ,
    DiagPlusXMinusZ,
    DiagMinusXPlusZ,
}

/// When false (default), screen-diagonal runs use rotated cardinal spans
/// (stair-step). When true, baked `wall_span_screen_*` sprites are drawn
/// without extra rotation (dev capture / experiments only).
#[derive(Resource, Default)]
pub struct ScreenDiagonalWallSpans(pub bool);

/// The stretches drawn.
#[derive(Resource, Default)]
pub struct WallSpans {
    /// By the lower piece's tile and the way the stretch runs: its sprite,
    /// and the piece's sprite it hangs from.
    drawn: HashMap<((i32, i32), SpanWay), (Entity, Entity)>,
    /// The snapshot they were drawn for.
    tick: Option<u64>,
}

pub fn spans_with_diagonals(
    snapshot: &WorldSnapshot,
    layout: &GatehouseLayout,
    screen_diagonal: bool,
) -> BTreeMap<((i32, i32), SpanWay), shared::EntityId> {
    let layouts = &layout.gatehouses;
    let mut pieces: BTreeMap<(i32, i32), (shared::EntityId, Option<PlayerId>)> = BTreeMap::new();
    for entity in snapshot
        .entities
        .iter()
        .filter(|e| matches!(e.entity_type, EntityType::Building(b) if b.is_wall()))
        .filter(|e| e.construction.is_none())
    {
        let id_owner = (entity.id, entity.owner);
        pieces.insert(tile_of(entity), id_owner);
    }
    let mut spans = BTreeMap::new();
    for (&(x, z), &(id, owner)) in &pieces {
        let mut ways = vec![(SpanWay::PlusX, (x + 1, z)), (SpanWay::PlusZ, (x, z + 1))];
        if screen_diagonal {
            ways.push((SpanWay::DiagPlusXMinusZ, (x + 1, z - 1)));
            ways.push((SpanWay::DiagMinusXPlusZ, (x - 1, z + 1)));
        }
        for (way, next) in ways {
            if screen_diagonal && way == SpanWay::DiagMinusXPlusZ {
                continue;
            }
            if pieces
                .get(&next)
                .is_some_and(|&(next_id, theirs)| theirs == owner && next_id != id)
                && !layouts
                    .values()
                    .any(|gh| suppress_gatehouse_span(gh, (x, z), way))
            {
                spans.insert(((x, z), way), id);
            }
        }
    }
    spans
}

/// Whether the post sprite on a wall tile should be hidden (gatehouse wing).
pub fn hide_wall_post(tile: (i32, i32), layout: &GatehouseLayout) -> bool {
    layout.is_wing_tile(tile)
}

/// Depth nudge for a wall post where a gatehouse wing meets a corner post.
/// Returns a fraction of [`crate::render::layers::DEPTH_PER_TILE`]: positive
/// draws the post in front of the gatehouse, negative behind it.
pub fn gatehouse_post_depth_nudge(tile: (i32, i32), layout: &GatehouseLayout) -> f32 {
    const NUDGE: f32 = 0.25;
    for gh in layout.gatehouses.values() {
        let (cx, cz) = gh.center;
        let corner = if gh.along_x {
            tile == (cx + 1, cz - 1) || tile == (cx - 1, cz + 1)
        } else {
            tile == (cx - 1, cz + 1) || tile == (cx + 1, cz - 1)
        };
        if !corner {
            continue;
        }
        let forward = if gh.along_x {
            tile == (cx + 1, cz - 1)
        } else {
            tile == (cx - 1, cz + 1)
        };
        return if forward {
            NUDGE * crate::render::layers::DEPTH_PER_TILE
        } else {
            -NUDGE * crate::render::layers::DEPTH_PER_TILE
        };
    }
    0.0
}

/// Marks a wall post hidden while its outward spans stay visible; keeps the
/// pick rect to restore when the layout no longer treats this tile as a wing.
#[derive(Component)]
pub(crate) struct GatehouseWingPost {
    pub(crate) saved_pick: bevy::math::Rect,
}

pub fn sync_wall_spans(
    mut commands: Commands,
    session: NonSend<SimSession>,
    visuals: Res<VisualMap>,
    cultures: Res<PlayerCultures>,
    art: Option<Res<ArtAssets>>,
    mut drawn: ResMut<WallSpans>,
    screen_diag: Res<ScreenDiagonalWallSpans>,
    layout: Res<GatehouseLayout>,
) {
    let (Some(current), Some(art)) = (session.current.as_ref(), art.as_deref()) else {
        return;
    };
    if drawn.tick == Some(current.tick) {
        return;
    }
    drawn.tick = Some(current.tick);
    let wanted = spans_with_diagonals(current, &layout, screen_diag.0);
    // Those no longer wanted, or whose piece was drawn again: a piece drawn
    // again (or gone, fading) took its stretches with it.
    drawn.drawn.retain(|key, &mut (span, parent)| {
        if wanted.get(key).and_then(|&id| visuals.root(id)) == Some(parent) {
            return true;
        }
        // Not wanted any more: taken away, unless its piece is gone (and
        // fading) or drawn again, which took it with it.
        if visuals.has_root(parent) {
            commands.entity(span).despawn();
        }
        false
    });
    for (&(tile, way), &id) in &wanted {
        if drawn.drawn.contains_key(&(tile, way)) {
            continue;
        }
        let owner = current
            .entities
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.owner);
        // In its owner's era, like the piece it hangs from: a piece drawn
        // again in a new era takes its stretches with it, and they are hung
        // again here.
        let era = session.info.as_ref().map_or(1, |info| info.era_of(owner));
        let diagonal = matches!(way, SpanWay::DiagPlusXMinusZ | SpanWay::DiagMinusXPlusZ);
        let use_screen_diag = screen_diag.0;
        let sprite_name = if diagonal && use_screen_diag {
            match way {
                SpanWay::DiagPlusXMinusZ => wall_span_screen_ew_art(),
                SpanWay::DiagMinusXPlusZ => wall_span_screen_ns_art(),
                _ => unreachable!(),
            }
        } else {
            match way {
                SpanWay::PlusX => wall_span_art(true),
                SpanWay::PlusZ => wall_span_art(false),
                SpanWay::DiagPlusXMinusZ | SpanWay::DiagMinusXPlusZ => unreachable!(),
            }
        };
        let look = art.cultured_sprite(sprite_name, cultures.of(owner), era);
        let (Some(parent), Some(sprite)) = (visuals.root(id), look) else {
            continue;
        };
        let here = Vec2::new(tile.0 as f32, tile.1 as f32);
        let step = match way {
            SpanWay::PlusX => Vec2::new(1.0, 0.0),
            SpanWay::PlusZ => Vec2::new(0.0, 1.0),
            SpanWay::DiagPlusXMinusZ => Vec2::new(1.0, -1.0),
            SpanWay::DiagMinusXPlusZ => Vec2::new(-1.0, 1.0),
        };
        let middle = here + step * 0.5;
        let offset = grid_to_screen(middle.x, middle.y) - grid_to_screen(here.x, here.y);
        let depth = crate::presentation::depth(middle) - crate::presentation::depth(here);
        let size = sprite.size;
        let screen_step =
            grid_to_screen(here.x + step.x, here.y + step.y) - grid_to_screen(here.x, here.y);
        let angle = if diagonal && use_screen_diag {
            screen_step.y.atan2(screen_step.x)
        } else {
            0.0
        };
        let root_sprite = Sprite {
            image: sprite.layers.base.clone(),
            custom_size: Some(size),
            ..default()
        };
        let span = commands
            .spawn((
                WallSpan,
                root_sprite.clone(),
                sprite.anchor,
                Transform::from_translation(offset.extend(depth))
                    .with_rotation(Quat::from_rotation_z(angle)),
            ))
            .id();
        if let Some(team) = &sprite.layers.team {
            let tint = crate::overlays::team_tint(owner);
            let layer = commands
                .spawn((
                    crate::overlays::team_layer_sprite(&root_sprite, team.clone(), tint),
                    sprite.anchor,
                    Transform::from_xyz(0.0, 0.0, 0.00001),
                ))
                .id();
            commands.entity(span).add_child(layer);
        }
        commands.entity(parent).add_child(span);
        drawn.drawn.insert((tile, way), (span, parent));
    }
}

/// What a wall placed from the first click (or the pointer, before it) to
/// the pointer would be.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct WallPreview {
    /// Its pieces, in the order they are laid.
    pub plan: Vec<WallPiece>,
    /// How many of them the player can pay for: the sim lays them in order
    /// while it can.
    pub affordable: usize,
    /// Why it can't be laid, if it can't.
    pub problem: Option<String>,
}

/// The wall `player` would lay from the border tile `from` (the first
/// click's; the pointer's before there is one) to the border nearest
/// `pointer`, by the rules the sim applies to `GameCommand::BuildWall`.
pub fn wall_preview(
    session: &SimSession,
    player: PlayerId,
    from: Option<(i32, i32)>,
    pointer: Vec2,
) -> WallPreview {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return WallPreview::default();
    };
    let problem = |text: &str| WallPreview {
        problem: Some(text.to_owned()),
        ..WallPreview::default()
    };
    let (Some(wall), Some(gate)) = (
        info.building_def(BuildingType::Wall),
        info.building_def(BuildingType::Gate),
    ) else {
        return WallPreview::default();
    };
    let Some(me) = snapshot.players.iter().find(|p| p.id == player) else {
        return WallPreview::default();
    };
    if let Some(reason) = info.locked_because(BuildingType::Wall, &me.researched_techs) {
        return problem(&reason);
    }
    if let Some(age) = &wall.required_age {
        let tree = info.tech_tree();
        if !tree.age_reached(&me.current_age.0, age) {
            let name = tree
                .get_age(age)
                .map_or(age.as_str(), |age| age.name.as_str());
            return problem(&format!("Needs the {name}"));
        }
    }
    let Some(to) = snap_to_border(info.map(), info.territory(), player, pointer.x, pointer.y)
    else {
        return problem("Walls go along your border");
    };
    let from = from.unwrap_or(to);
    let occupants = super::occupants(session);
    let ground = TileGround::new(&occupants);
    let Some(plan) = wall_plan(
        info.map(),
        info.territory(),
        player,
        from,
        to,
        &ground,
        |x, z| info.roads().is_road(x, z),
    ) else {
        return problem("No way along your border between these");
    };
    // Paid for in order while the stock lasts.
    let mut left = me.resources;
    let affordable = plan
        .iter()
        .take_while(|piece| {
            let cost = if piece.gate { gate.cost } else { wall.cost };
            left.subtract(&cost)
        })
        .count();
    WallPreview {
        problem: (affordable == 0 && !plan.is_empty()).then(|| "Not enough resources".to_owned()),
        plan,
        affordable,
    }
}

/// A piece of the wall being placed.
#[derive(Component)]
pub struct WallGhost;

/// The wall being placed, as drawn.
#[derive(Resource, Default)]
pub struct WallGhosts {
    shown: WallPreview,
    sprites: Vec<Entity>,
}

/// Draw the wall being placed, piece by piece, and say what it is and why
/// it can't be laid (`BuildingPlacementState::blocked`, `wall_note`).
pub fn update_wall_ghost(
    mut commands: Commands,
    mut placement: ResMut<BuildingPlacementState>,
    input: Res<InputState>,
    selection: Res<SelectionState>,
    session: NonSend<SimSession>,
    cultures: Res<PlayerCultures>,
    art: Option<Res<ArtAssets>>,
    mut ghosts: ResMut<WallGhosts>,
) {
    let placing = placement.placing == Some(BuildingType::Wall);
    if !placing {
        if placement.wall_from.is_some() {
            placement.wall_from = None;
        }
        if !ghosts.sprites.is_empty() {
            for sprite in ghosts.sprites.drain(..) {
                commands.entity(sprite).despawn();
            }
            ghosts.shown = WallPreview::default();
        }
        return;
    }
    let preview = input
        .mouse_grid
        .map_or_else(WallPreview::default, |pointer| {
            wall_preview(
                &session,
                selection.active_player,
                placement.wall_from,
                pointer,
            )
        });
    placement.blocked = preview.problem.clone();
    let gates = preview.plan.iter().filter(|p| p.gate).count();
    let note = (!preview.plan.is_empty()).then(|| {
        let pieces = preview.plan.len();
        let short = pieces - preview.affordable;
        let mut note = match (pieces, gates) {
            (1, 0) => "A piece of wall".to_string(),
            (1, _) => "A gate".to_string(),
            (_, 0) => format!("{pieces} pieces of wall"),
            (_, 1) => format!("{pieces} pieces of wall, a gate among them"),
            _ => format!("{pieces} pieces of wall, {gates} gates among them"),
        };
        if short > 0 && preview.affordable > 0 {
            note.push_str(&format!(" · {short} more than you can pay for"));
        }
        note
    });
    if placement.wall_note != note {
        placement.wall_note = note;
    }
    if ghosts.shown == preview && !ghosts.sprites.is_empty() {
        return;
    }
    for sprite in ghosts.sprites.drain(..) {
        commands.entity(sprite).despawn();
    }
    let walled: BTreeSet<(i32, i32)> = preview.plan.iter().map(|p| p.tile).collect();
    let ghost_gatehouses = ghost_gatehouses_from_plan(&preview.plan);
    // Shown in the player's own culture and era, as they will be laid.
    let player = Some(selection.active_player);
    let culture = cultures.of(player);
    let era = session.info.as_ref().map_or(1, |info| info.era_of(player));
    for (index, piece) in preview.plan.iter().enumerate() {
        let tile = piece.tile;
        if !piece.gate
            && ghost_gatehouses.values().any(|gh| {
                let wings = if gh.along_x {
                    [(tile.0 - 1, tile.1), (tile.0 + 1, tile.1)]
                } else {
                    [(tile.0, tile.1 - 1), (tile.0, tile.1 + 1)]
                };
                wings.contains(&tile)
            })
        {
            continue;
        }
        let tint = if index < preview.affordable {
            GHOST_OK
        } else {
            GHOST_SHORT
        };
        let name = if piece.gate {
            let along_x = runs_along_x(piece.tile, |x, z| walled.contains(&(x, z)));
            let gatehouse = ghost_gatehouses.contains_key(&piece.tile);
            gate_art(along_x, 1, false, gatehouse)
        } else {
            "wall_post"
        };
        let (x, z) = (piece.tile.0 as f32, piece.tile.1 as f32);
        // Front pieces over back ones.
        let depth = layers::PLACEMENT_GHOST - (x + z) * layers::DEPTH_PER_TILE;
        let at = grid_to_screen(x, z).extend(depth);
        let look = art
            .as_deref()
            .and_then(|art| art.cultured_sprite(name, culture, era));
        let (sprite, anchor) = match look {
            Some(look) => (
                Sprite {
                    image: look.layers.base.clone(),
                    color: tint,
                    custom_size: Some(look.size),
                    ..default()
                },
                look.anchor,
            ),
            None => (
                Sprite {
                    color: tint,
                    custom_size: Some(Vec2::new(20.0, 36.0)),
                    ..default()
                },
                bevy::sprite::Anchor::BOTTOM_CENTER,
            ),
        };
        ghosts.sprites.push(
            commands
                .spawn((WallGhost, sprite, anchor, Transform::from_translation(at)))
                .id(),
        );
    }
    ghosts.shown = preview;
}

fn ghost_gatehouses_from_plan(plan: &[WallPiece]) -> BTreeMap<(i32, i32), Gatehouse> {
    let walled = |tile: (i32, i32)| plan.iter().any(|p| p.tile == tile && !p.gate);
    let mut out = BTreeMap::new();
    for piece in plan.iter().filter(|p| p.gate) {
        let center = piece.tile;
        let along_x = runs_along_x(center, |x, z| walled((x, z)));
        let gh = Gatehouse {
            center,
            along_x,
            wings: [shared::EntityId(0); 2],
        };
        let wings = wing_tiles_for(&gh);
        if walled(wings[0]) && walled(wings[1]) {
            out.insert(center, gh);
        }
    }
    out
}

/// Forget the walls drawn and placed, when a match ends.
pub fn teardown_walls(
    mut commands: Commands,
    mut spans: ResMut<WallSpans>,
    mut ghosts: ResMut<WallGhosts>,
    mut gate_layout: ResMut<GatehouseLayout>,
    sprites: Query<Entity, With<WallGhost>>,
) {
    for sprite in &sprites {
        commands.entity(sprite).despawn();
    }
    *spans = WallSpans::default();
    *ghosts = WallGhosts::default();
    *gate_layout = GatehouseLayout::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{EntityId, EntitySnapshot};

    fn piece(id: u64, kind: BuildingType, owner: u8, (x, z): (i32, i32)) -> EntitySnapshot {
        let mut entity = shared::MapNode {
            id: EntityId(id),
            resource: shared::ResourceType::Wood,
            position: [x as f32, 0.0, z as f32],
        }
        .entity();
        entity.entity_type = EntityType::Building(kind);
        entity.owner = Some(PlayerId(owner));
        entity
    }

    #[test]
    fn a_stretch_joins_each_two_finished_pieces_of_one_owner_side_by_side() {
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.entities = vec![
            piece(1, BuildingType::Wall, 1, (0, 0)),
            piece(2, BuildingType::Gate, 1, (1, 0)),
            piece(3, BuildingType::Wall, 1, (1, 1)),
            piece(4, BuildingType::Wall, 2, (2, 0)),
            piece(5, BuildingType::Wall, 1, (-1, -1)),
        ];
        let mut unfinished = piece(6, BuildingType::Wall, 1, (0, 1));
        unfinished.construction = Some(0.5);
        snapshot.entities.push(unfinished);
        let layout = build_gatehouse_layout(&snapshot);
        let spans = spans_with_diagonals(&snapshot, &layout, false);
        assert_eq!(
            spans.into_iter().collect::<Vec<_>>(),
            vec![
                (((0, 0), SpanWay::PlusX), EntityId(1)),
                (((1, 0), SpanWay::PlusZ), EntityId(2)),
            ]
        );
    }

    #[test]
    fn a_corner_stair_has_no_diagonal_span_when_screen_diagonals_are_off() {
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.entities = vec![
            piece(1, BuildingType::Wall, 1, (0, 0)),
            piece(2, BuildingType::Wall, 1, (1, 0)),
            piece(3, BuildingType::Wall, 1, (1, -1)),
            piece(4, BuildingType::Wall, 1, (2, -1)),
        ];
        let layout = build_gatehouse_layout(&snapshot);
        let spans = spans_with_diagonals(&snapshot, &layout, false);
        assert_eq!(
            spans.into_iter().collect::<Vec<_>>(),
            vec![
                (((0, 0), SpanWay::PlusX), EntityId(1)),
                (((1, -1), SpanWay::PlusX), EntityId(3)),
                (((1, -1), SpanWay::PlusZ), EntityId(3)),
            ]
        );
    }

    #[test]
    fn a_straight_run_gives_a_gatehouse() {
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.entities = vec![
            piece(1, BuildingType::Wall, 1, (0, 0)),
            piece(2, BuildingType::Gate, 1, (1, 0)),
            piece(3, BuildingType::Wall, 1, (2, 0)),
        ];
        let layout = build_gatehouse_layout(&snapshot);
        assert_eq!(layout.gatehouses.len(), 1);
        let gh = layout.gatehouses.get(&EntityId(2)).unwrap();
        assert!(gh.along_x);
        assert_eq!(gh.wings, [EntityId(1), EntityId(3)]);
    }

    #[test]
    fn a_t_junction_gatehouse_runs_along_z() {
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.entities = vec![
            piece(1, BuildingType::Wall, 1, (0, -1)),
            piece(2, BuildingType::Wall, 1, (0, 1)),
            piece(3, BuildingType::Gate, 1, (0, 0)),
            piece(4, BuildingType::Wall, 1, (1, 0)),
        ];
        let layout = build_gatehouse_layout(&snapshot);
        assert_eq!(layout.gatehouses.len(), 1);
        let gh = layout.gatehouses.get(&EntityId(3)).unwrap();
        assert!(!gh.along_x);
        assert_eq!(gh.wings, [EntityId(1), EntityId(2)]);
        assert!(!gate_runs_along_x(
            &snapshot.entities[2],
            &snapshot,
            &layout
        ));
    }

    #[test]
    fn a_corner_and_stair_give_no_gatehouse() {
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.entities = vec![
            piece(1, BuildingType::Wall, 1, (0, 0)),
            piece(2, BuildingType::Wall, 1, (1, 0)),
            piece(3, BuildingType::Gate, 1, (1, -1)),
            piece(4, BuildingType::Wall, 1, (2, -1)),
        ];
        assert!(build_gatehouse_layout(&snapshot).gatehouses.is_empty());
    }

    #[test]
    fn a_wing_under_construction_gives_no_gatehouse() {
        let mut snapshot = WorldSnapshot::new(1);
        let mut wing = piece(1, BuildingType::Wall, 1, (0, 0));
        wing.construction = Some(0.5);
        snapshot.entities = vec![
            wing,
            piece(2, BuildingType::Gate, 1, (1, 0)),
            piece(3, BuildingType::Wall, 1, (2, 0)),
        ];
        assert!(build_gatehouse_layout(&snapshot).gatehouses.is_empty());
    }

    #[test]
    fn another_owners_wing_gives_no_gatehouse() {
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.entities = vec![
            piece(1, BuildingType::Wall, 2, (0, 0)),
            piece(2, BuildingType::Gate, 1, (1, 0)),
            piece(3, BuildingType::Wall, 1, (2, 0)),
        ];
        assert!(build_gatehouse_layout(&snapshot).gatehouses.is_empty());
    }

    #[test]
    fn two_gates_sharing_a_wing_only_the_lower_id_gets_a_gatehouse() {
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.entities = vec![
            piece(10, BuildingType::Wall, 1, (-1, 0)),
            piece(20, BuildingType::Gate, 1, (0, 0)),
            piece(25, BuildingType::Wall, 1, (1, 0)),
            piece(30, BuildingType::Gate, 1, (2, 0)),
            piece(40, BuildingType::Wall, 1, (3, 0)),
        ];
        let layout = build_gatehouse_layout(&snapshot);
        assert_eq!(layout.gatehouses.len(), 1);
        assert!(layout.gatehouses.contains_key(&EntityId(20)));
    }

    #[test]
    fn a_gate_beside_a_gate_gives_no_gatehouse() {
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.entities = vec![
            piece(1, BuildingType::Gate, 1, (0, 0)),
            piece(2, BuildingType::Gate, 1, (1, 0)),
            piece(3, BuildingType::Wall, 1, (2, 0)),
        ];
        assert!(build_gatehouse_layout(&snapshot).gatehouses.is_empty());
    }

    #[test]
    fn gate_sprite_name_turns_into_a_gatehouse_when_wings_finish() {
        let gate = piece(2, BuildingType::Gate, 1, (1, 0));
        let mut early = WorldSnapshot::new(1);
        early.entities = vec![gate.clone()];
        let mut late = WorldSnapshot::new(2);
        late.entities = vec![
            piece(1, BuildingType::Wall, 1, (0, 0)),
            gate.clone(),
            piece(3, BuildingType::Wall, 1, (2, 0)),
        ];
        let early_name = gate_sprite_name(&gate, &early, &build_gatehouse_layout(&early));
        let late_name = gate_sprite_name(&gate, &late, &build_gatehouse_layout(&late));
        assert_ne!(early_name, late_name);
        assert!(early_name.contains("small"));
        assert!(!late_name.contains("small"));
    }

    #[test]
    fn gatehouse_corner_posts_are_nudged_in_front_and_behind() {
        let gh = Gatehouse {
            center: (3, -5),
            along_x: false,
            wings: [EntityId(0); 2],
        };
        let layout = GatehouseLayout {
            gatehouses: [(EntityId(1), gh)].into_iter().collect(),
            ..Default::default()
        };
        let nudge = crate::render::layers::DEPTH_PER_TILE * 0.25;
        assert_eq!(gatehouse_post_depth_nudge((2, -4), &layout), nudge);
        assert_eq!(gatehouse_post_depth_nudge((4, -6), &layout), -nudge);
        assert_eq!(gatehouse_post_depth_nudge((2, -3), &layout), 0.0);
    }

    #[test]
    fn gatehouse_along_x_nudges_corner_posts() {
        let gh = Gatehouse {
            center: (0, 2),
            along_x: true,
            wings: [EntityId(0); 2],
        };
        let layout = GatehouseLayout {
            gatehouses: [(EntityId(1), gh)].into_iter().collect(),
            ..Default::default()
        };
        let nudge = crate::render::layers::DEPTH_PER_TILE * 0.25;
        assert_eq!(gatehouse_post_depth_nudge((1, 1), &layout), nudge);
        assert_eq!(gatehouse_post_depth_nudge((-1, 3), &layout), -nudge);
    }

    #[test]
    fn a_gate_with_unfinished_z_walls_runs_along_z() {
        let gate = piece(2, BuildingType::Gate, 1, (1, 0));
        let mut wing_near = piece(1, BuildingType::Wall, 1, (1, -1));
        wing_near.construction = Some(0.4);
        let mut wing_far = piece(3, BuildingType::Wall, 1, (1, 1));
        wing_far.construction = Some(0.4);
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.entities = vec![wing_near, gate, wing_far];
        let layout = GatehouseLayout::default();
        assert!(!gate_runs_along_x(
            snapshot
                .entities
                .iter()
                .find(|e| e.id == EntityId(2))
                .unwrap(),
            &snapshot,
            &layout,
        ));
    }

    #[test]
    fn a_large_border_gives_one_gatehouse_per_straight_gate() {
        let mut snapshot = WorldSnapshot::new(1);
        let mut entities = Vec::with_capacity(4_000);
        for id in 1..3_340u64 {
            entities.push(piece(id, BuildingType::Wall, 3, (id as i32, 100)));
        }
        for x in 0..310i32 {
            entities.push(piece(4_000 + x as u64, BuildingType::Wall, 1, (x, 0)));
        }
        for x in 0..290i32 {
            entities.push(piece(4_400 + x as u64, BuildingType::Wall, 1, (x, 1)));
        }
        for i in 0..60i32 {
            let x = 10 + i * 5;
            entities.push(piece(4_800 + i as u64, BuildingType::Gate, 1, (x, 0)));
        }
        snapshot.entities = entities;
        let layout = build_gatehouse_layout(&snapshot);
        assert_eq!(layout.gatehouses.len(), 60);
        assert_eq!(layout.wing_tiles.len(), 120);
    }
}
