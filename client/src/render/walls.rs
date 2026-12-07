//! Walls on the map: each piece of a wall (`BuildingType::Wall`) is drawn
//! by `presentation` as a post and each gate across its wall; this draws
//! the stretch of wall between two finished pieces side by side of the same
//! owner. And the wall being placed: two clicks along the player's border,
//! with the pieces `shared::walls::wall_plan` would lay between them shown
//! as they would go, gates and all.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::walls::{snap_to_border, wall_plan, TileGround, WallPiece};
use shared::{BuildingType, EntityType, PlayerId, WorldSnapshot};

use super::{gate_art, layers, wall_span_art, ArtAssets};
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
        .map(tile_of)
        .collect()
}

/// A stretch of wall between two pieces: a child of the piece nearer the
/// front (the lower tile), so it is hidden, faded and removed with it.
#[derive(Component)]
pub struct WallSpan;

/// The stretches drawn.
#[derive(Resource, Default)]
pub struct WallSpans {
    /// By the lower piece's tile and whether the stretch runs along x: its
    /// sprite, and the piece's sprite it hangs from.
    drawn: HashMap<((i32, i32), bool), (Entity, Entity)>,
    /// The snapshot they were drawn for.
    tick: Option<u64>,
}

/// Where the stretches from each finished piece go: to the piece beside it
/// along +x and along +z, where that is a finished piece of the same
/// owner's. By the lower piece's tile and the way it runs, with that
/// piece's id.
pub fn spans(snapshot: &WorldSnapshot) -> BTreeMap<((i32, i32), bool), shared::EntityId> {
    let pieces: BTreeMap<(i32, i32), (shared::EntityId, Option<PlayerId>)> = snapshot
        .entities
        .iter()
        .filter(|e| matches!(e.entity_type, EntityType::Building(b) if b.is_wall()))
        .filter(|e| e.construction.is_none())
        .map(|e| (tile_of(e), (e.id, e.owner)))
        .collect();
    let mut spans = BTreeMap::new();
    for (&(x, z), &(id, owner)) in &pieces {
        for (along_x, next) in [(true, (x + 1, z)), (false, (x, z + 1))] {
            if pieces
                .get(&next)
                .is_some_and(|&(_, theirs)| theirs == owner)
            {
                spans.insert(((x, z), along_x), id);
            }
        }
    }
    spans
}

pub fn sync_wall_spans(
    mut commands: Commands,
    session: NonSend<SimSession>,
    visuals: Res<VisualMap>,
    cultures: Res<PlayerCultures>,
    art: Option<Res<ArtAssets>>,
    mut drawn: ResMut<WallSpans>,
) {
    let (Some(current), Some(art)) = (session.current.as_ref(), art.as_deref()) else {
        return;
    };
    if drawn.tick == Some(current.tick) {
        return;
    }
    drawn.tick = Some(current.tick);
    let wanted = spans(current);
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
    for (&(tile, along_x), &id) in &wanted {
        if drawn.drawn.contains_key(&(tile, along_x)) {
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
        let look = art.cultured_sprite(wall_span_art(along_x), cultures.of(owner), era);
        let (Some(parent), Some(sprite)) = (visuals.root(id), look) else {
            continue;
        };
        let here = Vec2::new(tile.0 as f32, tile.1 as f32);
        let middle = here
            + if along_x {
                Vec2::new(0.5, 0.0)
            } else {
                Vec2::new(0.0, 0.5)
            };
        let offset = grid_to_screen(middle.x, middle.y) - grid_to_screen(here.x, here.y);
        let depth = crate::presentation::depth(middle) - crate::presentation::depth(here);
        let root_sprite = Sprite {
            image: sprite.layers.base.clone(),
            custom_size: Some(sprite.size),
            ..default()
        };
        let span = commands
            .spawn((
                WallSpan,
                root_sprite.clone(),
                sprite.anchor,
                Transform::from_translation(offset.extend(depth)),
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
        drawn.drawn.insert((tile, along_x), (span, parent));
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
    // Shown in the player's own culture and era, as they will be laid.
    let player = Some(selection.active_player);
    let culture = cultures.of(player);
    let era = session.info.as_ref().map_or(1, |info| info.era_of(player));
    for (index, piece) in preview.plan.iter().enumerate() {
        let tint = if index < preview.affordable {
            GHOST_OK
        } else {
            GHOST_SHORT
        };
        let name = if piece.gate {
            gate_art(shared::walls::runs_along_x(piece.tile, |x, z| {
                walled.contains(&(x, z))
            }))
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

/// Forget the walls drawn and placed, when a match ends.
pub fn teardown_walls(
    mut commands: Commands,
    mut spans: ResMut<WallSpans>,
    mut ghosts: ResMut<WallGhosts>,
    sprites: Query<Entity, With<WallGhost>>,
) {
    for sprite in &sprites {
        commands.entity(sprite).despawn();
    }
    *spans = WallSpans::default();
    *ghosts = WallGhosts::default();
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
            // Another player's, beside it: no stretch to it.
            piece(4, BuildingType::Wall, 2, (2, 0)),
            // Diagonal to the first: no stretch.
            piece(5, BuildingType::Wall, 1, (-1, -1)),
        ];
        let mut unfinished = piece(6, BuildingType::Wall, 1, (0, 1));
        unfinished.construction = Some(0.5);
        snapshot.entities.push(unfinished);
        let spans = spans(&snapshot);
        assert_eq!(
            spans.into_iter().collect::<Vec<_>>(),
            vec![
                (((0, 0), true), EntityId(1)),
                (((1, 0), false), EntityId(2)),
            ]
        );
    }
}
