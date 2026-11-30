//! Snapshot presentation.
//!
//! Visual entities are keyed by sim id and follow interpolated grid positions.
//! Nothing in this module writes back into the simulation.

use std::collections::{HashMap, HashSet};

use bevy::ecs::system::{NonSend, NonSendMut};
use bevy::prelude::*;
use bevy::sprite::Anchor;
use shared::{
    BuildingType, EntityId, EntitySnapshot, EntityType, PlayerId, ResourceType, UnitType,
};

use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::iso::{self, grid_to_screen, MAP_HALF};
use crate::render::layers;
use crate::render::SpriteAssets;
use crate::session::SimSession;

#[derive(Resource, Clone)]
pub struct MapExtents {
    pub half_x: f32,
    pub half_y: f32,
}

#[derive(Component)]
pub struct SimVisual {
    pub sim_id: EntityId,
    pub kind: EntityType,
    pub size: Vec2,
}

#[derive(Component)]
struct InterpPos {
    previous: Vec2,
    current: Vec2,
}

#[derive(Component)]
struct SelectionRing {
    sim_id: EntityId,
}

#[derive(Component)]
struct HealthBar {
    sim_id: EntityId,
}

#[derive(Component)]
struct IsoTile;

#[derive(Clone, Copy)]
struct VisualLink {
    root: Entity,
    ring: Entity,
    bar: Option<Entity>,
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

    let overlap = 1.04;
    let scale = Vec3::new(
        iso::TILE_W / std::f32::consts::SQRT_2 * overlap,
        iso::TILE_H / std::f32::consts::SQRT_2 * overlap,
        1.0,
    );
    let rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_4);

    for x in -MAP_HALF..=MAP_HALF {
        for z in -MAP_HALF..=MAP_HALF {
            let screen = grid_to_screen(x as f32, z as f32);
            let color = if x % 4 == 0 || z % 4 == 0 {
                Color::srgb(0.16, 0.36, 0.14)
            } else if ((x + z) & 1) == 0 {
                Color::srgb(0.24, 0.50, 0.20)
            } else {
                Color::srgb(0.19, 0.43, 0.16)
            };
            commands.spawn((
                IsoTile,
                Sprite {
                    color,
                    custom_size: Some(Vec2::ONE),
                    ..default()
                },
                Transform {
                    translation: screen.extend(layers::GROUND),
                    rotation,
                    scale,
                },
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

fn sync_presentation(
    mut commands: Commands,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    assets: Option<Res<SpriteAssets>>,
    mut map: ResMut<VisualMap>,
    mut roots: Query<(&SimVisual, &mut InterpPos, &mut Transform, &mut Sprite)>,
    mut rings: Query<
        (&SelectionRing, &mut Transform, &mut Visibility, &mut Sprite),
        Without<SimVisual>,
    >,
    mut bars: Query<
        (&HealthBar, &mut Transform, &mut Sprite),
        (Without<SimVisual>, Without<SelectionRing>),
    >,
) {
    let Some(current) = session.current.as_ref() else {
        return;
    };
    let alpha = session.alpha.clamp(0.0, 1.0);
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
        let z = layer_z(entity.entity_type, shown);

        if let Some(link) = map.entities.get(&entity.id).copied() {
            if let Ok((_, mut interp, mut transform, mut sprite)) = roots.get_mut(link.root) {
                interp.previous = previous_grid;
                interp.current = current_grid;
                transform.translation = screen.extend(z);
                if matches!(entity.entity_type, EntityType::Unit(_)) {
                    let delta = grid_to_screen(current_grid.x, current_grid.y)
                        - grid_to_screen(previous_grid.x, previous_grid.y);
                    if delta.x.abs() > 0.4 {
                        sprite.flip_x = delta.x < 0.0;
                    }
                }
            }
            let selected = selection.selected.contains(&entity.id);
            if let Ok((_, mut transform, mut visibility, _)) = rings.get_mut(link.ring) {
                transform.translation = Vec3::new(screen.x, screen.y - 6.0, z - 0.05);
                *visibility = if selected {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                };
            }
            if let Some(bar) = link.bar {
                if let Ok((_, mut transform, mut sprite)) = bars.get_mut(bar) {
                    let ratio = health_ratio(entity);
                    let width = (visual_size(entity.entity_type).x * 0.8 * ratio).max(2.0);
                    sprite.custom_size = Some(Vec2::new(width, 5.0));
                    sprite.color = if ratio > 0.35 {
                        Color::srgb(0.25, 0.85, 0.3)
                    } else {
                        Color::srgb(0.85, 0.25, 0.2)
                    };
                    let height = visual_size(entity.entity_type).y;
                    transform.translation = Vec3::new(screen.x, screen.y + height + 8.0, z + 0.2);
                }
            }
        } else {
            let link = spawn_visual(&mut commands, assets.as_deref(), entity, shown, screen, z);
            map.entities.insert(entity.id, link);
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

fn spawn_visual(
    commands: &mut Commands,
    assets: Option<&SpriteAssets>,
    entity: &EntitySnapshot,
    grid: Vec2,
    screen: Vec2,
    z: f32,
) -> VisualLink {
    let size = visual_size(entity.entity_type);
    let mut sprite = Sprite {
        color: fallback_color(entity),
        custom_size: Some(size),
        ..default()
    };
    if let Some(image) = assets.and_then(|assets| texture_for(assets, entity.entity_type)) {
        sprite.image = image;
        sprite.color = Color::WHITE;
    }

    let root = commands
        .spawn((
            SimVisual {
                sim_id: entity.id,
                kind: entity.entity_type,
                size,
            },
            InterpPos {
                previous: grid,
                current: grid,
            },
            sprite,
            Anchor::BOTTOM_CENTER,
            Transform::from_xyz(screen.x, screen.y, z),
        ))
        .id();

    let ring = commands
        .spawn((
            SelectionRing { sim_id: entity.id },
            Sprite {
                color: Color::srgba(0.35, 0.95, 0.4, 0.9),
                custom_size: Some(Vec2::new(size.x * 0.9, 14.0)),
                ..default()
            },
            Transform::from_xyz(screen.x, screen.y - 6.0, z - 0.05),
            Visibility::Hidden,
        ))
        .id();

    let bar = entity.health.map(|(current, max)| {
        let ratio = if max == 0 {
            0.0
        } else {
            current as f32 / max as f32
        };
        commands
            .spawn((
                HealthBar { sim_id: entity.id },
                Sprite {
                    color: Color::srgb(0.25, 0.85, 0.3),
                    custom_size: Some(Vec2::new((size.x * 0.8 * ratio).max(2.0), 5.0)),
                    ..default()
                },
                Transform::from_xyz(screen.x, screen.y + size.y + 8.0, z + 0.2),
            ))
            .id()
    });

    VisualLink { root, ring, bar }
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

fn layer_z(kind: EntityType, grid: Vec2) -> f32 {
    let base = match kind {
        EntityType::ResourceNode(_) => layers::RESOURCES,
        EntityType::Building(_) => layers::BUILDINGS,
        EntityType::Unit(_) => layers::UNITS_BASE,
    };
    base + (grid.x + grid.y) * 0.02
}

fn visual_size(kind: EntityType) -> Vec2 {
    match kind {
        EntityType::Unit(UnitType::Villager) => Vec2::new(48.0, 64.0),
        EntityType::Unit(UnitType::Soldier) => Vec2::new(52.0, 68.0),
        EntityType::Building(BuildingType::TownCenter) => Vec2::new(128.0, 112.0),
        EntityType::Building(BuildingType::Barracks) => Vec2::new(96.0, 84.0),
        EntityType::ResourceNode(ResourceType::Wood) => Vec2::new(56.0, 78.0),
        EntityType::ResourceNode(ResourceType::Food) => Vec2::new(42.0, 42.0),
        EntityType::ResourceNode(ResourceType::Gold) => Vec2::new(64.0, 48.0),
        EntityType::ResourceNode(ResourceType::Stone) => Vec2::new(64.0, 48.0),
    }
}

fn fallback_color(entity: &EntitySnapshot) -> Color {
    match entity.entity_type {
        EntityType::ResourceNode(ResourceType::Wood) => Color::srgb(0.13, 0.42, 0.16),
        EntityType::ResourceNode(ResourceType::Food) => Color::srgb(0.72, 0.18, 0.22),
        EntityType::ResourceNode(ResourceType::Gold) => Color::srgb(0.86, 0.72, 0.22),
        EntityType::ResourceNode(ResourceType::Stone) => Color::srgb(0.55, 0.56, 0.6),
        _ => match entity.owner {
            Some(PlayerId::PLAYER_1) => Color::srgb(0.25, 0.48, 0.9),
            Some(PlayerId::PLAYER_2) => Color::srgb(0.86, 0.28, 0.22),
            _ => Color::srgb(0.6, 0.6, 0.62),
        },
    }
}

fn texture_for(assets: &SpriteAssets, kind: EntityType) -> Option<Handle<Image>> {
    match kind {
        EntityType::Unit(UnitType::Villager) => assets.villager.clone(),
        EntityType::Unit(UnitType::Soldier) => assets.soldier.clone(),
        EntityType::Building(BuildingType::TownCenter) => assets.town_center.clone(),
        EntityType::Building(BuildingType::Barracks) => assets.barracks.clone(),
        EntityType::ResourceNode(ResourceType::Wood) => assets.tree.clone(),
        EntityType::ResourceNode(ResourceType::Food) => assets.berry_bush.clone(),
        EntityType::ResourceNode(ResourceType::Gold) => assets.gold_mine.clone(),
        EntityType::ResourceNode(ResourceType::Stone) => assets.stone_quarry.clone(),
    }
}
