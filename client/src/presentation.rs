//! Snapshot presentation.
//!
//! Visual entities are keyed by sim id and follow interpolated grid positions.
//! Nothing in this module writes back into the simulation.

use std::collections::{HashMap, HashSet};
use std::f32::consts::FRAC_PI_4;

use bevy::ecs::system::{NonSend, NonSendMut};
use bevy::prelude::*;
use bevy::sprite::Anchor;
use shared::{
    BuildingType, EntityId, EntitySnapshot, EntityType, PlayerId, ResourceType, UnitType,
};

use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::iso::{self, grid_to_screen, MAP_HALF};
use crate::render::{layers, team_index, ArtAssets, CitizenAnim};
use crate::session::SimSession;

#[derive(Resource, Clone)]
pub struct MapExtents {
    pub half_x: f32,
    pub half_y: f32,
}

#[derive(Component)]
pub struct SimVisual {
    pub sim_id: EntityId,
    /// Height above the ground point where clicks should be tested, in world px.
    pub pick_offset: f32,
}

/// Per-citizen animation state, driven by observed movement and gathering.
#[derive(Component)]
struct CitizenVisual {
    anim: CitizenAnim,
    direction: usize,
    clock: f32,
    last_grid: Vec2,
    still_for: f32,
    team: usize,
}

#[derive(Component)]
struct SelectionRing;

#[derive(Component)]
struct HealthBar {
    width: f32,
}

#[derive(Component)]
struct IsoTile;

#[derive(Clone, Copy)]
struct VisualLink {
    root: Entity,
    ring: Entity,
    bar: Option<Entity>,
    /// Height of the health bar above the ground point, in world px.
    bar_height: f32,
}

#[derive(Resource, Default)]
pub struct VisualMap {
    entities: HashMap<EntityId, VisualLink>,
}

pub struct PresentationPlugin;

impl Plugin for PresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VisualMap>()
            .add_systems(OnEnter(GameState::InGame), spawn_terrain)
            .add_systems(OnEnter(GameState::MainMenu), teardown_match)
            .add_systems(OnEnter(GameState::PlayMenu), teardown_match)
            .add_systems(OnEnter(GameState::GameSetup), teardown_match)
            .add_systems(
                Update,
                sync_presentation
                    .after(crate::session::drive_sim)
                    .run_if(in_state(GameState::InGame).or(in_state(GameState::Paused))),
            );
    }
}

fn spawn_terrain(
    mut commands: Commands,
    existing: Query<Entity, With<IsoTile>>,
    extents: Option<Res<MapExtents>>,
    art: Option<Res<ArtAssets>>,
) {
    if !existing.is_empty() {
        return;
    }
    if extents.is_none() {
        let half = iso::map_half_extents();
        commands.insert_resource(MapExtents {
            half_x: half.x,
            half_y: half.y,
        });
    }

    for x in -MAP_HALF..=MAP_HALF {
        for z in -MAP_HALF..=MAP_HALF {
            let screen = grid_to_screen(x as f32, z as f32);
            let sprite = match art.as_deref() {
                Some(art) => Sprite {
                    image: art.terrain.image.clone(),
                    texture_atlas: Some(TextureAtlas {
                        layout: art.terrain.layout.clone(),
                        index: art.terrain.index(x, z),
                    }),
                    custom_size: Some(art.terrain.cell_size),
                    ..default()
                },
                // Plain diamonds if the art manifest failed to load.
                None => Sprite {
                    color: Color::srgb(0.24, 0.45, 0.19),
                    custom_size: Some(Vec2::new(iso::TILE_W, iso::TILE_H)),
                    ..default()
                },
            };
            commands.spawn((
                IsoTile,
                sprite,
                Transform::from_translation(screen.extend(layers::GROUND)),
            ));
        }
    }
    info!(
        "Isometric terrain spawned ({} tiles across)",
        MAP_HALF * 2 + 1
    );
}

fn teardown_match(
    mut commands: Commands,
    mut session: NonSendMut<SimSession>,
    mut map: ResMut<VisualMap>,
    visuals: Query<
        Entity,
        Or<(
            With<SimVisual>,
            With<IsoTile>,
            With<SelectionRing>,
            With<HealthBar>,
        )>,
    >,
) {
    for entity in visuals.iter() {
        commands.entity(entity).despawn();
    }
    map.entities.clear();
    *session = SimSession::default();
}

#[allow(clippy::too_many_arguments)]
fn sync_presentation(
    mut commands: Commands,
    time: Res<Time>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    art: Option<Res<ArtAssets>>,
    mut map: ResMut<VisualMap>,
    mut roots: Query<(&mut Transform, &mut Sprite, Option<&mut CitizenVisual>), With<SimVisual>>,
    mut rings: Query<(&mut Transform, &mut Visibility), (With<SelectionRing>, Without<SimVisual>)>,
    mut bars: Query<
        (&HealthBar, &mut Transform, &mut Sprite),
        (Without<SimVisual>, Without<SelectionRing>),
    >,
) {
    let Some(current) = session.current.as_ref() else {
        return;
    };
    let alpha = session.alpha.clamp(0.0, 1.0);
    let dt = time.delta_secs();
    let mut alive = HashSet::new();

    for entity in &current.entities {
        alive.insert(entity.id);
        let current_grid = Vec2::new(entity.position[0], entity.position[2]);
        let previous_grid = session
            .previous
            .as_ref()
            .and_then(|snapshot| grid_of(snapshot, entity.id))
            .unwrap_or(current_grid);
        let shown = previous_grid.lerp(current_grid, alpha);
        let screen = grid_to_screen(shown.x, shown.y);
        let z = depth(shown);

        let Some(link) = map.entities.get(&entity.id).copied() else {
            let link = spawn_visual(&mut commands, art.as_deref(), entity, shown, screen);
            map.entities.insert(entity.id, link);
            continue;
        };

        if let Ok((mut transform, mut sprite, citizen)) = roots.get_mut(link.root) {
            transform.translation = screen.extend(z);
            if let (Some(mut citizen), Some(art)) = (citizen, art.as_deref()) {
                animate_citizen(&mut citizen, &mut sprite, art, entity, current, shown, dt);
            }
        }
        if let Ok((mut transform, mut visibility)) = rings.get_mut(link.ring) {
            transform.translation = screen.extend(layers::GROUND_DECAL);
            *visibility = if selection.selected.contains(&entity.id) {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
        }
        if let Some(bar) = link.bar {
            if let Ok((bar_info, mut transform, mut sprite)) = bars.get_mut(bar) {
                let ratio = health_ratio(entity);
                sprite.custom_size = Some(Vec2::new((bar_info.width * ratio).max(2.0), 4.0));
                sprite.color = health_color(ratio);
                transform.translation = Vec3::new(
                    screen.x - bar_info.width * (1.0 - ratio) * 0.5,
                    screen.y + link.bar_height,
                    layers::OVERLAY,
                );
            }
        }
    }

    let stale: Vec<EntityId> = map
        .entities
        .keys()
        .copied()
        .filter(|id| !alive.contains(id))
        .collect();
    for id in stale {
        if let Some(link) = map.entities.remove(&id) {
            commands.entity(link.root).despawn();
            commands.entity(link.ring).despawn();
            if let Some(bar) = link.bar {
                commands.entity(bar).despawn();
            }
        }
    }
}

/// Pick the citizen's animation and facing from what the snapshot shows.
fn animate_citizen(
    citizen: &mut CitizenVisual,
    sprite: &mut Sprite,
    art: &ArtAssets,
    entity: &EntitySnapshot,
    snapshot: &shared::WorldSnapshot,
    shown: Vec2,
    dt: f32,
) {
    let step = shown - citizen.last_grid;
    citizen.last_grid = shown;
    if step.length_squared() > 1e-8 {
        citizen.still_for = 0.0;
        citizen.direction = direction_index(step, art.citizen.directions);
    } else {
        citizen.still_for += dt;
    }
    // Snapshots arrive at the sim rate, so a frame or two without movement
    // is normal while walking. Only switch to idle after a short pause.
    let moving = citizen.still_for < 0.15;

    let gather_target = entity
        .gatherer_state
        .as_ref()
        .filter(|gatherer| !gatherer.is_returning)
        .and_then(|gatherer| gatherer.target_node)
        .and_then(|node| grid_of(snapshot, node))
        .filter(|node| node.distance(shown) < 1.8);

    let anim = if moving {
        CitizenAnim::Walk
    } else if let Some(node) = gather_target {
        citizen.direction = direction_index(node - shown, art.citizen.directions);
        CitizenAnim::Gather
    } else {
        CitizenAnim::Idle
    };
    if anim != citizen.anim {
        citizen.anim = anim;
        citizen.clock = 0.0;
    }
    citizen.clock += dt;

    let sheet = art.citizen.anim(anim);
    let frame = (citizen.clock * sheet.fps) as usize % sheet.frames;
    let image = sheet.image(citizen.team);
    if sprite.image != image {
        sprite.image = image;
    }
    sprite.texture_atlas = Some(TextureAtlas {
        layout: sheet.layout.clone(),
        index: citizen.direction * sheet.frames + frame,
    });
}

/// Facing index for a grid-space vector: 0 = +x, counter-clockwise toward +z
/// in 45 degree steps. Matches the order the art pipeline renders in.
fn direction_index(v: Vec2, directions: usize) -> usize {
    let steps = (v.y.atan2(v.x) / FRAC_PI_4).round() as i32;
    steps.rem_euclid(directions as i32) as usize
}

fn spawn_visual(
    commands: &mut Commands,
    art: Option<&ArtAssets>,
    entity: &EntitySnapshot,
    grid: Vec2,
    screen: Vec2,
) -> VisualLink {
    let team = team_index(entity.owner);
    let footprint = footprint_px(entity.entity_type);
    let position = screen.extend(depth(grid));

    let citizen_art = art.filter(|_| entity.entity_type == EntityType::Unit(UnitType::Citizen));
    let static_art = art.and_then(|art| art.for_entity(entity.entity_type, entity.id));

    let (root, top) = if let Some(art) = citizen_art {
        let sheet = art.citizen.anim(CitizenAnim::Idle);
        let root = commands
            .spawn((
                SimVisual {
                    sim_id: entity.id,
                    pick_offset: 24.0,
                },
                CitizenVisual {
                    anim: CitizenAnim::Idle,
                    direction: 6,
                    clock: 0.0,
                    last_grid: grid,
                    still_for: 1.0,
                    team,
                },
                Sprite {
                    image: sheet.image(team),
                    texture_atlas: Some(TextureAtlas {
                        layout: sheet.layout.clone(),
                        index: 6 * sheet.frames,
                    }),
                    custom_size: Some(art.citizen.size),
                    ..default()
                },
                art.citizen.anchor,
                Transform::from_translation(position),
            ))
            .id();
        (root, 58.0)
    } else if let Some(sprite) = static_art {
        let top = sprite.top();
        let root = commands
            .spawn((
                SimVisual {
                    sim_id: entity.id,
                    pick_offset: top * 0.4,
                },
                Sprite {
                    image: sprite.image(team),
                    custom_size: Some(sprite.size),
                    ..default()
                },
                sprite.anchor,
                Transform::from_translation(position),
            ))
            .id();
        (root, top)
    } else {
        // No art yet (soldiers): a team-coloured placeholder block.
        let size = Vec2::new(26.0, 44.0);
        let root = commands
            .spawn((
                SimVisual {
                    sim_id: entity.id,
                    pick_offset: size.y * 0.5,
                },
                Sprite {
                    color: placeholder_color(entity.owner),
                    custom_size: Some(size),
                    ..default()
                },
                Anchor::BOTTOM_CENTER,
                Transform::from_translation(position),
            ))
            .id();
        (root, size.y)
    };

    let ring_sprite = match art.and_then(|art| art.sprite("selection_ring")) {
        Some(ring) => Sprite {
            image: ring.image(0),
            color: Color::srgba(0.98, 0.86, 0.5, 0.95),
            custom_size: Some(Vec2::new(footprint, footprint * 0.5)),
            ..default()
        },
        None => Sprite {
            color: Color::srgba(0.98, 0.86, 0.5, 0.6),
            custom_size: Some(Vec2::new(footprint, 6.0)),
            ..default()
        },
    };
    let ring = commands
        .spawn((
            SelectionRing,
            ring_sprite,
            Transform::from_translation(screen.extend(layers::GROUND_DECAL)),
            Visibility::Hidden,
        ))
        .id();

    let bar_height = top + 6.0;
    let bar = entity.health.map(|_| {
        let width = (footprint * 0.7).clamp(28.0, 90.0);
        let ratio = health_ratio(entity);
        commands
            .spawn((
                HealthBar { width },
                Sprite {
                    color: health_color(ratio),
                    custom_size: Some(Vec2::new((width * ratio).max(2.0), 4.0)),
                    ..default()
                },
                Transform::from_xyz(screen.x, screen.y + bar_height, layers::OVERLAY),
            ))
            .id()
    });

    VisualLink {
        root,
        ring,
        bar,
        bar_height,
    }
}

fn grid_of(snapshot: &shared::WorldSnapshot, id: EntityId) -> Option<Vec2> {
    snapshot
        .entities
        .iter()
        .find(|entity| entity.id == id)
        .map(|entity| Vec2::new(entity.position[0], entity.position[2]))
}

fn health_ratio(entity: &EntitySnapshot) -> f32 {
    match entity.health {
        Some((current, max)) if max > 0 => current as f32 / max as f32,
        _ => 1.0,
    }
}

fn health_color(ratio: f32) -> Color {
    if ratio > 0.35 {
        Color::srgb(0.55, 0.8, 0.5)
    } else {
        Color::srgb(0.85, 0.42, 0.33)
    }
}

/// One depth order for every object: further back (higher x + z) draws first.
fn depth(grid: Vec2) -> f32 {
    layers::OBJECTS - (grid.x + grid.y) * layers::DEPTH_PER_TILE
}

/// Selection ring width in world pixels, roughly the object's footprint.
fn footprint_px(kind: EntityType) -> f32 {
    match kind {
        EntityType::Unit(_) => 40.0,
        EntityType::Building(BuildingType::TownCenter) => 200.0,
        EntityType::Building(BuildingType::Barracks) => 165.0,
        EntityType::ResourceNode(ResourceType::Wood) => 56.0,
        EntityType::ResourceNode(ResourceType::Food) => 60.0,
        EntityType::ResourceNode(ResourceType::Gold | ResourceType::Stone) => 120.0,
    }
}

fn placeholder_color(owner: Option<PlayerId>) -> Color {
    match owner {
        Some(PlayerId::PLAYER_1) => Color::srgb(0.3, 0.46, 0.78),
        Some(PlayerId::PLAYER_2) => Color::srgb(0.78, 0.3, 0.24),
        _ => Color::srgb(0.6, 0.6, 0.62),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_index_matches_render_order() {
        assert_eq!(direction_index(Vec2::new(1.0, 0.0), 8), 0);
        assert_eq!(direction_index(Vec2::new(1.0, 1.0), 8), 1);
        assert_eq!(direction_index(Vec2::new(0.0, 1.0), 8), 2);
        assert_eq!(direction_index(Vec2::new(-1.0, 0.0), 8), 4);
        assert_eq!(direction_index(Vec2::new(0.0, -1.0), 8), 6);
        assert_eq!(direction_index(Vec2::new(1.0, -1.0), 8), 7);
    }

    #[test]
    fn closer_objects_draw_in_front() {
        // Lower x + z is closer to the camera, so it must have the higher z.
        assert!(depth(Vec2::new(0.0, 0.0)) > depth(Vec2::new(1.0, 1.0)));
    }
}
