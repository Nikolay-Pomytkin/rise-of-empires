//! Snapshot presentation.
//!
//! Visual entities are keyed by sim id and follow interpolated grid positions.
//! Nothing in this module writes back into the simulation.

use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;

use bevy::ecs::system::{NonSend, NonSendMut, SystemParam};
use bevy::prelude::*;
use bevy::sprite::Anchor;
use shared::{
    BuildingType, CitizenActivity, Culture, EntityId, EntitySnapshot, EntityType, PlayerId,
    ResourceType, UnitType,
};

use crate::crops::{CropFade, FarmCrops, FarmStage, FarmStages};
use crate::fog::{spawn_fog, teardown_fog, FogOfWar, Knowledge};
use crate::game_state::{GameState, PlayerCultures};
use crate::input::{BuildingPlacementState, SelectionState};
use crate::iso::{self, grid_to_screen};
use crate::overlays::{
    silhouette_tint, sync_team_layers, team_layer_sprite, team_tint, update_silhouettes,
    Silhouette, TeamLayer,
};
use crate::render::{
    layers, spawn_terrain_chunks, team_rgb, update_fill, ArtAssets, CitizenAnim, HealthBar,
    HealthBarArt, HealthFill, PlacementGhost, TerrainAssets, TerrainChunk, SQUARE_RING_LINE,
};
use crate::session::SimSession;

#[derive(Resource, Clone)]
pub struct MapExtents {
    pub half_x: f32,
    pub half_y: f32,
}

#[derive(Component)]
pub struct SimVisual {
    pub sim_id: EntityId,
    /// Shown to the local player through the fog of war. Hidden entities
    /// can't be picked.
    pub revealed: bool,
    /// Clickable area relative to the ground point, in world px.
    pub pick: Rect,
    /// A building, tree or mountain: units behind it show a silhouette.
    pub occludes: bool,
}

impl SimVisual {
    /// Centre of the clickable area, for box selection.
    pub fn pick_center(&self, ground: Vec2) -> Vec2 {
        ground + self.pick.center()
    }

    /// Distance from the cursor to the clickable area's centre, if the
    /// cursor is inside it. Smaller wins when areas overlap.
    pub fn pick_distance(&self, ground: Vec2, cursor: Vec2) -> Option<f32> {
        let local = cursor - ground;
        self.pick
            .contains(local)
            .then(|| local.distance(self.pick.center()))
    }
}

/// Clickable area for a sprite: its image bounds, trimmed at the sides where
/// shadows and padding sit.
fn sprite_pick_rect(size: Vec2, anchor: Anchor) -> Rect {
    let min = -size * (anchor.0 + Vec2::splat(0.5));
    let full = Rect::from_corners(min, min + size);
    Rect::from_center_size(full.center(), full.size() * Vec2::new(0.8, 0.95))
}

/// Animation state for a unit with sheets (citizens, boats, scholars),
/// driven by observed movement and what the snapshot says it is doing.
#[derive(Component)]
pub(crate) struct CitizenVisual {
    kind: UnitType,
    anim: CitizenAnim,
    direction: usize,
    clock: f32,
    last_grid: Vec2,
    still_for: f32,
    /// Smoothed ground speed in tiles per second, for pacing the walk cycle.
    pace: f32,
    culture: Culture,
    /// The era of its tier, kept up to date: a promoted unit's look, where
    /// the art has one.
    era: u8,
    /// Blows struck, as last seen: a new one starts the attack over.
    strikes: u32,
}

impl CitizenVisual {
    /// The sheets for this unit, while its culture's art is loaded.
    fn looks<'a>(&self, art: &'a ArtAssets) -> Option<&'a crate::render::CitizenArt> {
        art.unit(self.kind, self.culture, self.era)
    }

    /// The sheet the unit is playing.
    pub(crate) fn sheet<'a>(&self, art: &'a ArtAssets) -> Option<&'a crate::render::SheetAnim> {
        Some(self.looks(art)?.anim(self.anim))
    }
}

/// Tint of trees a lumber camp works (or would, while placing one).
const WORKED_NODE_TINT: Color = Color::srgb(1.0, 0.45, 0.4);

/// Ground speed, in tiles per second, that the walk cycle's stride was
/// rendered for. Faster units play it faster so their feet don't slide.
const WALK_CYCLE_SPEED: f32 = 2.0;

#[derive(Component)]
pub(crate) struct SelectionRing;

#[derive(Clone, Copy)]
struct VisualLink {
    root: Entity,
    ring: Entity,
    bar: Option<Entity>,
    /// Scaffolding drawn in front of a building while it's being built.
    scaffold: Option<Entity>,
    /// Height of the health bar above the ground point, in world px.
    bar_height: f32,
    /// A citizen's silhouette, shown when it is behind something.
    silhouette: Option<Entity>,
    /// Whose colours and culture it was drawn in: a building that changes
    /// hands is drawn again.
    owner: Option<PlayerId>,
    /// A unit or building, which fades out when it is gone.
    fades: bool,
    /// Drawn before its owner's culture was loaded (a rival met late,
    /// `render::load_match_cultures`), so with a stand-in or nothing: drawn
    /// again once that culture's art is there.
    stand_in: bool,
    /// The era it was drawn for (its owner's, or a unit's tier's): a
    /// building whose owner reaches an era with a look of its own is drawn
    /// again.
    era: u8,
    /// What it was drawn as: a unit that becomes another (a scholar let out
    /// of its university is a citizen) is drawn again.
    kind: EntityType,
}

/// The era a unit or building of `entity`'s owner is drawn in: a unit by
/// its tier, or its owner's era if it has one tier only
/// (`MatchInfo::look_era`), anything else by its owner's era.
fn era_of(info: Option<&crate::session::MatchInfo>, entity: &EntitySnapshot) -> u8 {
    let Some(info) = info else {
        return 1;
    };
    match entity.entity_type {
        EntityType::Unit(unit) => info.look_era(entity.owner, unit),
        _ => info.era_of(entity.owner),
    }
}

/// A unit or building that has died or been destroyed, fading out.
#[derive(Component)]
pub(crate) struct Fading {
    left: f32,
}

/// How long the dead take to fade, in seconds.
const FADE_SECONDS: f32 = 0.6;

/// Construction scaffolding in front of an unfinished building.
#[derive(Component)]
pub(crate) struct Scaffold;

/// A finished wonder's top, drawn again above the fog. Every player sees a
/// finished wonder, but only the ground right round it, so the fog over the
/// land behind would cut off whatever stands higher (the Colossus's head).
/// It is shown only while that land is out of sight ([`show_wonder_tops`]),
/// so it never covers the silhouette of a unit the player can see there.
#[derive(Component)]
pub(crate) struct WonderTop {
    sim_id: EntityId,
    /// A point on the ground behind the wonder, under its top.
    behind: Vec2,
}

#[derive(Resource, Default)]
pub struct VisualMap {
    entities: HashMap<EntityId, VisualLink>,
}

impl VisualMap {
    /// How far above an entity's ground point its health bar floats, in
    /// world px, if it is on screen and has one.
    pub fn bar_height(&self, id: EntityId) -> Option<f32> {
        self.entities
            .get(&id)
            .filter(|link| link.bar.is_some())
            .map(|link| link.bar_height)
    }
}

pub struct PresentationPlugin;

impl Plugin for PresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VisualMap>()
            .init_resource::<FarmStages>()
            .add_systems(
                OnEnter(GameState::InGame),
                spawn_terrain.after(crate::session::begin_match),
            )
            .add_systems(OnEnter(GameState::MainMenu), (teardown_match, teardown_fog))
            .add_systems(OnEnter(GameState::PlayMenu), (teardown_match, teardown_fog))
            .add_systems(
                OnEnter(GameState::Multiplayer),
                (teardown_match, teardown_fog),
            )
            .add_systems(
                OnEnter(GameState::GameSetup),
                (teardown_match, teardown_fog),
            )
            .add_systems(
                Update,
                (
                    sync_presentation,
                    show_wonder_tops,
                    crate::crops::grow_crops,
                    sync_team_layers,
                    update_silhouettes,
                    fade_the_dead,
                    crate::arrows::loose_arrows,
                    crate::arrows::fly_arrows,
                )
                    .chain()
                    .after(crate::session::drive_sim)
                    // Sprites take their owner's culture when they spawn, so
                    // the first frame of a match must already know it.
                    .after(crate::game_state::update_cultures)
                    .run_if(in_state(GameState::InGame).or(in_state(GameState::Paused))),
            );
    }
}

/// Build the terrain from the sim's map. Runs after the match starts, so
/// the session and its map exist; skips if terrain is already up (resuming
/// from pause re-enters `InGame`).
fn spawn_terrain(
    mut commands: Commands,
    existing: Query<(), With<TerrainChunk>>,
    session: NonSend<SimSession>,
    mut art: Option<ResMut<ArtAssets>>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut water_materials: ResMut<Assets<crate::render::WaterMaterial>>,
    mut land_materials: ResMut<Assets<crate::render::LandMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if !existing.is_empty() {
        return;
    }
    let Some(info) = session.info.as_ref() else {
        return;
    };
    let half = iso::map_half_extents();
    commands.insert_resource(MapExtents {
        half_x: half.x,
        half_y: half.y,
    });

    let map = info.map();
    // Only the climates on this map: their terrain, trees and peaks (the
    // match waits for them, with its cultures).
    if let Some(art) = art.as_mut() {
        art.load_biomes(&map.biomes_present(), &asset_server);
    }
    spawn_fog(
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut images,
        map.half(),
    );
    let chunks = spawn_terrain_chunks(
        &mut commands,
        TerrainAssets {
            meshes: &mut meshes,
            materials: &mut materials,
            land_materials: &mut land_materials,
            water_materials: &mut water_materials,
            images: &mut images,
        },
        art.as_deref(),
        map,
    );
    info!(
        "Terrain built: {} tiles across in {chunks} chunk meshes",
        map.half() * 2 + 1
    );
}

fn teardown_match(
    mut commands: Commands,
    mut session: NonSendMut<SimSession>,
    mut map: ResMut<VisualMap>,
    mut placement: ResMut<BuildingPlacementState>,
    mut roster: ResMut<crate::session::MatchRoster>,
    visuals: Query<
        Entity,
        Or<(
            With<SimVisual>,
            With<TerrainChunk>,
            With<SelectionRing>,
            With<HealthBar>,
            With<PlacementGhost>,
            With<Scaffold>,
            With<Silhouette>,
            With<Fading>,
            With<crate::arrows::Arrow>,
            With<crate::arrows::Dust>,
        )>,
    >,
) {
    for entity in visuals.iter() {
        commands.entity(entity).despawn();
    }
    map.entities.clear();
    placement.placing = None;
    *session = SimSession::default();
    roster.seats.clear();
}

type BarQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static HealthBar,
        &'static mut Transform,
        &'static mut Visibility,
    ),
    (
        Without<SimVisual>,
        Without<SelectionRing>,
        Without<HealthFill>,
    ),
>;

type FillFilter = (
    With<HealthFill>,
    Without<HealthBar>,
    Without<SimVisual>,
    Without<SelectionRing>,
    Without<Scaffold>,
);

/// Health bars and their fills, as [`sync_presentation`] moves them.
#[derive(SystemParam)]
pub struct HealthBars<'w, 's> {
    art: Res<'w, HealthBarArt>,
    bars: BarQuery<'w, 's>,
    fills: Query<'w, 's, (&'static mut Transform, &'static mut Sprite), FillFilter>,
}

#[allow(clippy::too_many_arguments)]
pub fn sync_presentation(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    art: Option<Res<ArtAssets>>,
    fog: Option<Res<FogOfWar>>,
    cultures: Res<PlayerCultures>,
    settings: Res<crate::settings::Settings>,
    input: Res<crate::input::InputState>,
    // What is being placed, and each farm's season.
    (placement, farm_stages): (Res<BuildingPlacementState>, Res<FarmStages>),
    mut map: ResMut<VisualMap>,
    mut roots: Query<(
        &mut SimVisual,
        &mut Transform,
        &mut Sprite,
        &mut Visibility,
        Option<(&mut CitizenVisual, &mut Anchor)>,
    )>,
    mut rings: Query<(&mut Transform, &mut Visibility), (With<SelectionRing>, Without<SimVisual>)>,
    mut health_bars: HealthBars,
    mut scaffolds: Query<
        (&mut Transform, &mut Visibility),
        (
            With<Scaffold>,
            Without<SimVisual>,
            Without<SelectionRing>,
            Without<HealthBar>,
            Without<HealthFill>,
        ),
    >,
) {
    let Some(current) = session.current.as_ref() else {
        return;
    };
    let alpha = session.alpha.clamp(0.0, 1.0);
    // The sim stops while paused, so animations hold their current frame.
    let dt = if *state.get() == GameState::Paused {
        0.0
    } else {
        time.delta_secs()
    };
    let mut alive = HashSet::new();
    // Trees a lumber camp works: the ones the camp being placed would claim,
    // and those of a selected camp.
    let mut worked: HashSet<EntityId> = placement.claims.iter().copied().collect();
    for entity in current
        .entities
        .iter()
        .filter(|e| selection.selected.contains(&e.id))
    {
        if let Some(workplace) = &entity.workplace {
            worked.extend(workplace.nodes.iter().copied());
        }
    }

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
        let z = object_depth(entity.entity_type, shown);
        // Fog of war: what this player may see of the entity right now. A
        // unit inside a building (a scholar at work) is never drawn.
        let revealed = entity.inside.is_none()
            && fog.as_deref().is_none_or(|fog| {
                fog.shows(selection.active_player, entity.owner, shown.x, shown.y)
            });
        let shown_if = |show: bool| {
            if show {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            }
        };

        // A building that changed hands is drawn again in its new owner's
        // colours and culture, a unit that became another as what it is
        // now, anything drawn before its owner's culture
        // was loaded is drawn again once it is, and a building whose owner
        // reached an era with a look of its own in another.
        let era = era_of(session.info.as_ref(), entity);
        let new_look = |link: &VisualLink| {
            link.era != era
                && !matches!(entity.entity_type, EntityType::Unit(_))
                && art.as_deref().is_some_and(|art| {
                    let culture = cultures.of(entity.owner);
                    let biome = shared::Biome::Temperate;
                    let then =
                        art.for_entity(entity.entity_type, entity.id, culture, biome, link.era);
                    let now = art.for_entity(entity.entity_type, entity.id, culture, biome, era);
                    !matches!((then, now), (Some(a), Some(b)) if std::ptr::eq(a, b))
                        && (then.is_some() || now.is_some())
                })
        };
        let redraw = |link: &VisualLink| {
            link.owner != entity.owner
                || link.kind != entity.entity_type
                || (link.stand_in
                    && art.as_deref().is_some_and(|art| {
                        art.loaded_cultures().contains(&cultures.of(entity.owner))
                    }))
                || new_look(link)
        };
        if map.entities.get(&entity.id).is_some_and(redraw) {
            if let Some(link) = map.entities.remove(&entity.id) {
                despawn_link(&mut commands, link, false);
            }
        } else if let Some(link) = map.entities.get_mut(&entity.id) {
            // A new era that looks the same: nothing to draw again. But only
            // once its looks are loaded: until then the new era looks like
            // the old one because its art isn't there yet (an `age` cheat,
            // or a keyframe, jumps an era with no advance to load it ahead).
            if art.as_deref().is_some_and(|art| art.has_era(era)) {
                link.era = era;
            }
        }
        let Some(link) = map.entities.get(&entity.id).copied() else {
            let def = match entity.entity_type {
                EntityType::Building(building) => session
                    .info
                    .as_ref()
                    .and_then(|info| info.building_def(building)),
                _ => None,
            };
            let tiles = def.map(|def| def.footprint);
            let culture = cultures.of(entity.owner);
            // Trees and peaks dress for the climate they stand in.
            let biome = session
                .info
                .as_ref()
                .map_or(shared::Biome::Temperate, |info| {
                    info.map().biome_at(current_grid.x, current_grid.y)
                });
            // A dockyard turns its jetty toward the water.
            let waterside = match (entity.entity_type, session.info.as_ref(), tiles) {
                (EntityType::Building(BuildingType::Dockyard), Some(info), Some(tiles)) => {
                    shared::coast_side(info.map(), tiles, current_grid.x, current_grid.y)
                }
                _ => None,
            };
            let link = spawn_visual(
                &mut commands,
                art.as_deref(),
                &health_bars.art,
                entity,
                shown,
                screen,
                tiles,
                culture,
                biome,
                waterside,
                era,
            );
            let wonder_art = def
                .filter(|def| def.is_wonder())
                .zip(art.as_deref())
                .and_then(|(def, art)| {
                    Some((
                        def,
                        art.for_entity(entity.entity_type, entity.id, culture, biome, era)?,
                    ))
                });
            if let Some((def, sprite)) = wonder_art {
                spawn_wonder_top(
                    &mut commands,
                    sprite,
                    link.root,
                    entity,
                    shown,
                    def.footprint,
                    z,
                );
            }
            if !revealed {
                // Hidden from the first frame, so nothing flashes up in the fog.
                commands.entity(link.root).insert(Visibility::Hidden);
                if let Some(bar) = link.bar {
                    commands.entity(bar).insert(Visibility::Hidden);
                }
            }
            map.entities.insert(entity.id, link);
            continue;
        };

        if let Ok((mut visual, mut transform, mut sprite, mut visibility, citizen)) =
            roots.get_mut(link.root)
        {
            transform.translation = screen.extend(z);
            visual.revealed = revealed;
            visibility.set_if_neq(shown_if(revealed));
            if let (Some((mut citizen, mut anchor)), Some(art)) = (citizen, art.as_deref()) {
                // Promoted: the new tier's look, from this frame on.
                if citizen.era != era {
                    citizen.era = era;
                }
                let on_water = session
                    .info
                    .as_ref()
                    .is_some_and(|info| !info.map().is_land(shown.x, shown.y));
                // A fishing boat at its site faces the fish.
                let fish = entity
                    .fishing
                    .filter(|f| f.casting)
                    .and_then(|f| grid_of(current, f.node));
                // A unit fighting within reach faces what it fights.
                let foe = entity
                    .combat
                    .filter(|c| c.in_range)
                    .and_then(|c| grid_of(current, c.target));
                let works = work_anim_at(current, session.info.as_ref(), &farm_stages, entity);
                animate_citizen(
                    &mut citizen,
                    (&mut sprite, &mut anchor),
                    art,
                    entity,
                    (shown, on_water, fish, foe),
                    works,
                    dt,
                );
            }
            if matches!(entity.entity_type, EntityType::ResourceNode(_)) {
                let tint = if worked.contains(&entity.id) {
                    WORKED_NODE_TINT
                } else {
                    Color::WHITE
                };
                if sprite.color != tint {
                    sprite.color = tint;
                }
            }
            // Unfinished buildings are faded, filling in as they go up.
            if matches!(entity.entity_type, EntityType::Building(_)) {
                let alpha = entity.construction.map_or(1.0, |p| 0.3 + 0.5 * p);
                let color = sprite.color.to_srgba();
                if (color.alpha - alpha).abs() > 0.004 {
                    sprite.color = Color::srgba(color.red, color.green, color.blue, alpha);
                }
            }
        }
        if let Some(scaffold) = link.scaffold {
            if let Ok((mut transform, mut visibility)) = scaffolds.get_mut(scaffold) {
                transform.translation = screen.extend(z + 0.0005);
                visibility.set_if_neq(shown_if(revealed && entity.construction.is_some()));
            }
        }
        if let Ok((mut transform, mut visibility)) = rings.get_mut(link.ring) {
            transform.translation = screen.extend(layers::GROUND_DECAL);
            *visibility = if revealed && selection.selected.contains(&entity.id) {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
        }
        if let Some(bar) = link.bar {
            if let Ok((bar_info, mut transform, mut visibility)) = health_bars.bars.get_mut(bar) {
                let ratio = health_ratio(entity);
                let selected = selection.selected.contains(&entity.id);
                let hovered = input.hovered == Some(entity.id);
                visibility.set_if_neq(shown_if(
                    revealed && settings.health_bars.shows(ratio, selected, hovered),
                ));
                transform.translation =
                    Vec3::new(screen.x, screen.y + link.bar_height, layers::OVERLAY);
                if let Ok((mut fill_transform, mut fill)) = health_bars.fills.get_mut(bar_info.fill)
                {
                    update_fill(
                        &mut fill,
                        &mut fill_transform,
                        bar_info.width,
                        ratio,
                        health_color(ratio),
                    );
                }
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
            let seen = roots
                .get(link.root)
                .is_ok_and(|(visual, ..)| visual.revealed);
            despawn_link(&mut commands, link, link.fades && seen);
        }
    }
}

/// Pick a unit's animation and facing from what the snapshot shows. `at`
/// is where it is drawn, whether that is on water, the fish site it is
/// netting (a fishing boat), and the enemy it is striking; `works` is how
/// it works at its workplace.
fn animate_citizen(
    citizen: &mut CitizenVisual,
    (sprite, anchor): (&mut Sprite, &mut Anchor),
    art: &ArtAssets,
    entity: &EntitySnapshot,
    (shown, on_water, fish, foe): (Vec2, bool, Option<Vec2>, Option<Vec2>),
    works: CitizenAnim,
    dt: f32,
) {
    let Some(looks) = citizen.looks(art) else {
        return;
    };
    let directions = looks.directions;
    let step = shown - citizen.last_grid;
    citizen.last_grid = shown;
    if step.length_squared() > 1e-8 {
        citizen.still_for = 0.0;
        citizen.direction = direction_index(step, directions);
    } else {
        citizen.still_for += dt;
    }
    if dt > 0.0 {
        let observed = step.length() / dt;
        citizen.pace += (observed - citizen.pace) * (1.0 - (-dt * 8.0).exp());
    }

    let state = entity.citizen.as_ref();
    let moving = citizen.still_for < 0.15;
    // Each new blow starts the attack over.
    let strikes = entity.combat.map_or(citizen.strikes, |c| c.strikes);
    let struck = strikes != citizen.strikes;
    citizen.strikes = strikes;
    let anim = match citizen.kind {
        // Striking: soldiers have an attack of their own, citizens swing
        // their axes, galleys hold still and loose arrows.
        _ if foe.is_some() && !on_water => {
            if let Some(foe) = foe {
                citizen.direction = direction_index(foe - shown, directions);
            }
            if looks.has(CitizenAnim::Attack) {
                CitizenAnim::Attack
            } else if citizen.kind == UnitType::Citizen {
                CitizenAnim::Chop
            } else {
                CitizenAnim::Idle
            }
        }
        // Boats sail, and a fishing boat at its site casts its nets.
        UnitType::FishingBoat | UnitType::Warship => {
            if let Some(fish) = fish {
                citizen.direction = direction_index(fish - shown, directions);
                CitizenAnim::Fish
            } else if moving {
                CitizenAnim::Sail
            } else {
                CitizenAnim::Idle
            }
        }
        // On the water, a land unit rows its little boat.
        _ if on_water && looks.has(CitizenAnim::Row) => CitizenAnim::Row,
        _ => {
            let builds = builder_anim(entity.id, state.and_then(|c| c.building));
            citizen_anim(
                state,
                &mut citizen.direction,
                shown,
                directions,
                moving,
                (builds, works),
            )
        }
    };
    if anim != citizen.anim || (struck && anim == CitizenAnim::Attack) {
        citizen.anim = anim;
        citizen.clock = 0.0;
    }
    citizen.clock += match anim {
        CitizenAnim::Walk => dt * (citizen.pace / WALK_CYCLE_SPEED).clamp(0.6, 3.0),
        _ => dt,
    };

    let sheet = looks.anim(anim);
    let played = (citizen.clock * sheet.fps) as usize;
    // One blow plays once and holds its last frame until the next.
    let frame = if anim == CitizenAnim::Attack {
        played.min(sheet.frames - 1)
    } else {
        played % sheet.frames
    };
    if sprite.image != sheet.layers.base {
        sprite.image = sheet.layers.base.clone();
    }
    // Each animation's frames are their own size, with their own anchor.
    if sprite.custom_size != Some(sheet.size) {
        sprite.custom_size = Some(sheet.size);
    }
    if *anchor != sheet.anchor {
        *anchor = sheet.anchor;
    }
    let index = citizen.direction * sheet.frames + frame;
    // Only touch the atlas when the frame changes, so Bevy doesn't see the
    // sprite as modified every frame.
    let unchanged = sprite
        .texture_atlas
        .as_ref()
        .is_some_and(|atlas| atlas.index == index && atlas.layout == sheet.layout);
    if !unchanged {
        sprite.texture_atlas = Some(TextureAtlas {
            layout: sheet.layout.clone(),
            index,
        });
    }
}

/// How a citizen builds: kneeling to saw or standing to hammer. Each
/// builder keeps to one at a site, and the next builder along does the
/// other, so a crew does both.
fn builder_anim(citizen: EntityId, site: Option<EntityId>) -> CitizenAnim {
    let site = site.map_or(0, |site| site.0);
    if citizen.0.wrapping_add(site) % 2 == 0 {
        CitizenAnim::Saw
    } else {
        CitizenAnim::Hammer
    }
}

/// How a citizen works at a workplace gathering `resource`: chopping wood,
/// mining stone (or gold), and on a farm sowing while the crop grows and
/// reaping it once it is ripe (`stage`, the field's season on this client).
fn work_anim(resource: Option<ResourceType>, stage: Option<FarmStage>) -> CitizenAnim {
    match resource {
        Some(ResourceType::Food) if stage == Some(FarmStage::Ripe) => CitizenAnim::Reap,
        Some(ResourceType::Food) => CitizenAnim::Sow,
        Some(ResourceType::Stone | ResourceType::Gold) => CitizenAnim::Mine,
        _ => CitizenAnim::Chop,
    }
}

/// How `entity` works where it works, from its workplace in the snapshot.
fn work_anim_at(
    snapshot: &shared::WorldSnapshot,
    info: Option<&crate::session::MatchInfo>,
    stages: &FarmStages,
    entity: &EntitySnapshot,
) -> CitizenAnim {
    let site = entity.citizen.as_ref().and_then(|c| c.building);
    let resource = site
        .and_then(|site| {
            let i = snapshot
                .entities
                .binary_search_by_key(&site.0, |e| e.id.0)
                .ok()?;
            match snapshot.entities[i].entity_type {
                EntityType::Building(building) => info?.building_def(building)?.work,
                _ => None,
            }
        })
        .map(|work| work.resource);
    work_anim(resource, site.and_then(|site| stages.0.get(&site).copied()))
}

/// A land unit's animation on land: what its task says, or walking while
/// it moves. `builds` and `works` are how it builds and how it works.
fn citizen_anim(
    state: Option<&shared::CitizenState>,
    direction: &mut usize,
    shown: Vec2,
    directions: usize,
    moving: bool,
    (builds, works): (CitizenAnim, CitizenAnim),
) -> CitizenAnim {
    match state.map(|c| c.activity) {
        // The sim says what the citizen is doing; trust it over guesses.
        Some(activity @ (CitizenActivity::Building | CitizenActivity::Working)) => {
            if let Some([x, z]) = state.and_then(|c| c.facing) {
                *direction = direction_index(Vec2::new(x, z) - shown, directions);
            }
            if activity == CitizenActivity::Building {
                builds
            } else {
                works
            }
        }
        Some(CitizenActivity::ToSite | CitizenActivity::ToWork) => CitizenAnim::Walk,
        // Plain move orders: snapshots arrive at the sim rate, so a frame or
        // two without movement is normal while walking.
        Some(CitizenActivity::Idle) | None if moving => CitizenAnim::Walk,
        Some(CitizenActivity::Idle) | None => CitizenAnim::Idle,
    }
}

/// Facing index for a grid-space vector: 0 = +x, counter-clockwise toward +z,
/// in equal steps. Matches the order the art pipeline renders in.
fn direction_index(v: Vec2, directions: usize) -> usize {
    let step = TAU / directions as f32;
    let steps = (v.y.atan2(v.x) / step).round() as i32;
    steps.rem_euclid(directions as i32) as usize
}

#[allow(clippy::too_many_arguments)]
fn spawn_visual(
    commands: &mut Commands,
    art: Option<&ArtAssets>,
    bar_art: &HealthBarArt,
    entity: &EntitySnapshot,
    grid: Vec2,
    screen: Vec2,
    footprint_tiles: Option<u32>,
    culture: Culture,
    biome: shared::Biome,
    waterside: Option<shared::Side>,
    era: u8,
) -> VisualLink {
    let mut footprint = footprint_px(entity.entity_type);
    let tint = team_tint(entity.owner);
    // The team layer goes on as a child, tinted with the owner's colour.
    let with_team_layer = |commands: &mut Commands,
                           root: Entity,
                           sprite: &Sprite,
                           team: &Option<Handle<Image>>,
                           anchor: Anchor| {
        if let Some(image) = team {
            let layer = commands
                .spawn((
                    TeamLayer { tint },
                    team_layer_sprite(sprite, image.clone(), tint),
                    anchor,
                    Transform::from_xyz(0.0, 0.0, 0.00001),
                ))
                .id();
            commands.entity(root).add_child(layer);
        }
    };
    let mut silhouette = None;
    let position = screen.extend(object_depth(entity.entity_type, grid));

    let unit_art = match entity.entity_type {
        EntityType::Unit(unit) => art.and_then(|art| Some((unit, art.unit(unit, culture, era)?))),
        _ => None,
    };
    let farm = entity.entity_type == EntityType::Building(BuildingType::Farm);
    let static_art = art.and_then(|art| match (entity.entity_type, waterside) {
        (EntityType::Building(BuildingType::Dockyard), Some(side)) => {
            art.dockyard(side, culture, era)
        }
        // A new field starts the season bare (`crops.rs` grows it).
        _ if farm => art
            .cultured_sprite(FarmStage::Tilled.art(), culture, era)
            .or_else(|| art.for_entity(entity.entity_type, entity.id, culture, biome, era)),
        _ => art.for_entity(entity.entity_type, entity.id, culture, biome, era),
    });

    let (root, top) = if let Some((kind, looks)) = unit_art {
        // People on foot, as opposed to boats.
        let walker = matches!(
            kind,
            UnitType::Citizen | UnitType::Scout | UnitType::Infantry | UnitType::Archer
        );
        let sheet = looks.anim(CitizenAnim::Idle);
        let facing = 6 % looks.directions; // toward the camera
        footprint = looks.footprint;
        let root_sprite = Sprite {
            image: sheet.layers.base.clone(),
            texture_atlas: Some(TextureAtlas {
                layout: sheet.layout.clone(),
                index: facing * sheet.frames,
            }),
            custom_size: Some(looks.size),
            ..default()
        };
        let root = commands
            .spawn((
                SimVisual {
                    sim_id: entity.id,
                    revealed: true,
                    // The body, not the whole frame (which has room for the
                    // axe swing); a boat, most of its frame.
                    pick: if walker {
                        Rect::new(-15.0, -4.0, 15.0, 58.0)
                    } else {
                        sprite_pick_rect(looks.size, looks.anchor)
                    },
                    occludes: false,
                },
                CitizenVisual {
                    kind,
                    anim: CitizenAnim::Idle,
                    direction: facing,
                    clock: 0.0,
                    last_grid: grid,
                    still_for: 1.0,
                    pace: 0.0,
                    culture,
                    era,
                    strikes: entity.combat.map_or(0, |c| c.strikes),
                },
                root_sprite.clone(),
                looks.anchor,
                Transform::from_translation(position),
            ))
            .id();
        with_team_layer(
            commands,
            root,
            &root_sprite,
            &sheet.layers.team,
            looks.anchor,
        );
        if let Some(image) = sheet.layers.silhouette.clone() {
            silhouette = Some(
                commands
                    .spawn((
                        Silhouette {
                            unit: root,
                            tint: silhouette_tint(entity.owner),
                        },
                        Sprite {
                            image,
                            ..root_sprite.clone()
                        },
                        looks.anchor,
                        Transform::from_translation(position.truncate().extend(layers::SILHOUETTE)),
                        Visibility::Hidden,
                    ))
                    .id(),
            );
        }
        let top = if walker {
            58.0
        } else {
            looks.size.y * (0.5 - looks.anchor.0.y) * 0.8
        };
        (root, top)
    } else if let Some(sprite) = static_art {
        let top = sprite.top();
        footprint = sprite.footprint;
        let root_sprite = Sprite {
            image: sprite.layers.base.clone(),
            custom_size: Some(sprite.size),
            ..default()
        };
        let root = commands
            .spawn((
                SimVisual {
                    sim_id: entity.id,
                    revealed: true,
                    // The subject itself, not its shadow, when the art says
                    // where that is.
                    pick: sprite
                        .pick
                        .unwrap_or_else(|| sprite_pick_rect(sprite.size, sprite.anchor)),
                    occludes: occludes(entity.entity_type),
                },
                root_sprite.clone(),
                sprite.anchor,
                Transform::from_translation(position),
            ))
            .id();
        with_team_layer(
            commands,
            root,
            &root_sprite,
            &sprite.layers.team,
            sprite.anchor,
        );
        if farm {
            // The next stage of the season fades in over the field, under
            // its team layer.
            let fade = commands
                .spawn((
                    CropFade,
                    Sprite {
                        color: Color::NONE,
                        ..root_sprite.clone()
                    },
                    sprite.anchor,
                    Transform::from_xyz(0.0, 0.0, 0.000005),
                    Visibility::Hidden,
                ))
                .id();
            commands
                .entity(root)
                .insert(FarmCrops::new(culture, era))
                .add_child(fade);
        }
        (root, top)
    } else {
        // No art yet (soldiers): a team-coloured placeholder block.
        let size = Vec2::new(26.0, 44.0);
        let root = commands
            .spawn((
                SimVisual {
                    sim_id: entity.id,
                    revealed: true,
                    pick: sprite_pick_rect(size, Anchor::BOTTOM_CENTER),
                    occludes: false,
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

    // Buildings stand on a square of ground, so their ring is that square
    // (a diamond on screen), just outside it; everything else gets a round
    // one.
    let square = footprint_tiles.and_then(|tiles| {
        let ring = art?.sprite("selection_square")?;
        Some((ring, square_ring_width(tiles)))
    });
    let ring_sprite = match (square, art.and_then(|art| art.sprite("selection_ring"))) {
        (Some((ring, width)), _) => Sprite {
            image: ring.layers.base.clone(),
            color: Color::srgba(0.98, 0.86, 0.5, 0.95),
            custom_size: Some(Vec2::new(width, width * 0.5)),
            ..default()
        },
        (None, Some(ring)) => Sprite {
            image: ring.layers.base.clone(),
            color: Color::srgba(0.98, 0.86, 0.5, 0.95),
            custom_size: Some(Vec2::new(footprint, footprint * 0.5)),
            ..default()
        },
        (None, None) => Sprite {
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
        bar_art.spawn(
            commands,
            width,
            ratio,
            health_color(ratio),
            Vec3::new(screen.x, screen.y + bar_height, layers::OVERLAY),
        )
    });

    let scaffold = footprint_tiles
        .and_then(|tiles| art.and_then(|art| art.scaffold(tiles)))
        .map(|sprite| {
            commands
                .spawn((
                    Scaffold,
                    Sprite {
                        image: sprite.layers.base.clone(),
                        custom_size: Some(sprite.size),
                        ..default()
                    },
                    sprite.anchor,
                    Transform::from_translation(position + Vec3::Z * 0.0005),
                    if entity.construction.is_some() {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    },
                ))
                .id()
        });

    VisualLink {
        root,
        ring,
        bar,
        scaffold,
        bar_height,
        silhouette,
        owner: entity.owner,
        kind: entity.entity_type,
        // Drawn before its era's looks were loaded: an era of none, so it is
        // drawn again once they are, if they look any different.
        era: if art.is_some_and(|art| art.has_era(era)) {
            era
        } else {
            0
        },
        stand_in: entity.owner.is_some_and(|owner| !owner.is_neutral())
            && art.is_some_and(|art| !art.loaded_cultures().contains(&culture)),
        fades: matches!(
            entity.entity_type,
            EntityType::Unit(_) | EntityType::Building(_)
        ),
    }
}

/// Draw the part of a wonder higher on screen than its footprint's back
/// corner as children of its sprite, above the fog (see [`WonderTop`]).
/// Only the land behind the wonder lies under that part, and the wonder
/// hides it anyway.
fn spawn_wonder_top(
    commands: &mut Commands,
    sprite: &crate::render::ArtSprite,
    root: Entity,
    entity: &EntitySnapshot,
    grid: Vec2,
    tiles: u32,
    root_z: f32,
) {
    let half = tiles as f32 * 0.5;
    let Some((rect, size, bottom)) = sprite.above(half * iso::TILE_H) else {
        return;
    };
    // Higher on screen is further along +x and +z.
    let behind = grid + Vec2::splat(half + 1.0);
    let mut part = |image: Handle<Image>, color: Color, dz: f32| {
        let part = commands
            .spawn((
                WonderTop {
                    sim_id: entity.id,
                    behind,
                },
                Sprite {
                    image,
                    color,
                    rect: Some(rect),
                    custom_size: Some(size),
                    ..default()
                },
                Anchor::BOTTOM_CENTER,
                Transform::from_translation(bottom.extend(layers::ABOVE_FOG - root_z + dz)),
                Visibility::Hidden,
            ))
            .id();
        commands.entity(root).add_child(part);
    };
    part(sprite.layers.base.clone(), Color::WHITE, 0.0);
    // Not a `TeamLayer`, which is kept the size of its root's whole image.
    if let Some(team) = &sprite.layers.team {
        part(team.clone(), team_tint(entity.owner), 0.00001);
    }
}

/// Show each finished wonder's top over the fog while the land behind it is
/// out of the player's sight (see [`WonderTop`]).
pub(crate) fn show_wonder_tops(
    session: NonSend<SimSession>,
    fog: Option<Res<FogOfWar>>,
    mut tops: Query<(&WonderTop, &mut Visibility)>,
) {
    let Some(current) = session.current.as_ref() else {
        return;
    };
    for (top, mut visibility) in &mut tops {
        let finished = current
            .entities
            .binary_search_by_key(&top.sim_id.0, |entity| entity.id.0)
            .is_ok_and(|index| current.entities[index].construction.is_none());
        let fogged = fog
            .as_deref()
            .is_some_and(|fog| fog.at(top.behind.x, top.behind.y) != Knowledge::InSight);
        visibility.set_if_neq(if finished && fogged {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// Remove a visual and everything drawn with it. One that was in view
/// and `fades` is left to fade out instead of vanishing.
fn despawn_link(commands: &mut Commands, link: VisualLink, fade: bool) {
    if fade {
        commands
            .entity(link.root)
            .remove::<(SimVisual, CitizenVisual)>()
            .insert(Fading { left: FADE_SECONDS });
    } else {
        commands.entity(link.root).despawn();
    }
    commands.entity(link.ring).despawn();
    if let Some(scaffold) = link.scaffold {
        commands.entity(scaffold).despawn();
    }
    if let Some(bar) = link.bar {
        commands.entity(bar).despawn();
    }
    if let Some(silhouette) = link.silhouette {
        commands.entity(silhouette).despawn();
    }
}

/// Fade the dead out, then remove them.
pub(crate) fn fade_the_dead(
    mut commands: Commands,
    time: Res<Time>,
    mut fading: Query<(Entity, &mut Fading, &mut Sprite, Option<&Children>)>,
    mut layers: Query<&mut Sprite, Without<Fading>>,
) {
    for (entity, mut fade, mut sprite, children) in fading.iter_mut() {
        fade.left -= time.delta_secs();
        if fade.left <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let alpha = fade.left / FADE_SECONDS;
        sprite.color.set_alpha(alpha);
        for child in children.into_iter().flatten() {
            if let Ok(mut layer) = layers.get_mut(*child) {
                layer.color.set_alpha(alpha);
            }
        }
    }
}

/// Snapshot entities are sorted by id, so this is a binary search.
fn grid_of(snapshot: &shared::WorldSnapshot, id: EntityId) -> Option<Vec2> {
    let index = snapshot
        .entities
        .binary_search_by_key(&id.0, |entity| entity.id.0)
        .ok()?;
    let entity = &snapshot.entities[index];
    Some(Vec2::new(entity.position[0], entity.position[2]))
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

/// Width in world px of the square selection ring sprite for a building
/// `tiles` across: its line (at [`SQUARE_RING_LINE`] of the sprite's
/// half-width) runs a third of a tile outside the building's square.
fn square_ring_width(tiles: u32) -> f32 {
    (tiles as f32 + 0.35) * iso::TILE_W / SQUARE_RING_LINE
}

/// One depth order for every object: further back (higher x + z) draws first.
/// Where `kind` at `grid` draws: flat fields on the ground, everything else
/// by [`depth`].
fn object_depth(kind: EntityType, grid: Vec2) -> f32 {
    if kind == EntityType::Building(BuildingType::Farm) {
        layers::FIELDS - (grid.x + grid.y) * 1e-5
    } else {
        depth(grid)
    }
}

fn depth(grid: Vec2) -> f32 {
    layers::OBJECTS - (grid.x + grid.y) * layers::DEPTH_PER_TILE
}

/// Fallback selection ring width in world pixels, used when there is no art.
fn footprint_px(kind: EntityType) -> f32 {
    match kind {
        EntityType::Unit(_) => 40.0,
        EntityType::Building(BuildingType::TownCenter) => 200.0,
        EntityType::Building(_) => 140.0,
        EntityType::ResourceNode(ResourceType::Wood) => 56.0,
        EntityType::ResourceNode(ResourceType::Food) => 60.0,
        EntityType::ResourceNode(ResourceType::Stone) => 120.0,
        EntityType::ResourceNode(ResourceType::Oil) => 90.0,
        EntityType::ResourceNode(ResourceType::Gold | ResourceType::Knowledge) => 60.0,
    }
}

fn placeholder_color(owner: Option<PlayerId>) -> Color {
    match owner {
        Some(player) if !player.is_neutral() => {
            let [r, g, b] = team_rgb(owner);
            Color::srgb_u8(r, g, b)
        }
        _ => Color::srgb(0.6, 0.6, 0.62),
    }
}

/// Whether something can stand in front of a unit and hide it, so the unit's
/// silhouette shows through. Fields and fish are flat: nothing stands behind
/// them.
fn occludes(kind: EntityType) -> bool {
    match kind {
        EntityType::Building(building) => building != BuildingType::Farm,
        EntityType::ResourceNode(resource) => resource != ResourceType::Food,
        EntityType::Unit(_) => false,
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn only_things_that_stand_up_hide_units() {
        assert!(occludes(EntityType::Building(BuildingType::TownCenter)));
        assert!(occludes(EntityType::ResourceNode(ResourceType::Wood)));
        assert!(!occludes(EntityType::Building(BuildingType::Farm)));
        assert!(!occludes(EntityType::ResourceNode(ResourceType::Food)));
        assert!(!occludes(EntityType::Unit(UnitType::Citizen)));
    }
    use super::*;

    #[test]
    fn builders_saw_or_hammer_and_workers_gather() {
        // A crew at one site does both; a builder keeps to one there.
        let site = Some(EntityId::new(40));
        let crew: Vec<CitizenAnim> = (10..14)
            .map(|id| builder_anim(EntityId::new(id), site))
            .collect();
        assert!(crew.contains(&CitizenAnim::Saw) && crew.contains(&CitizenAnim::Hammer));
        assert_eq!(crew[0], builder_anim(EntityId::new(10), site));
        assert_ne!(crew[0], crew[1]);

        let state = |activity| shared::CitizenState {
            activity,
            building: site,
            facing: Some([5.0, 0.0]),
        };
        let mut direction = 3;
        let tasks = (CitizenAnim::Hammer, CitizenAnim::Mine);
        let building = state(CitizenActivity::Building);
        let anim = citizen_anim(Some(&building), &mut direction, Vec2::ZERO, 8, false, tasks);
        assert_eq!(anim, CitizenAnim::Hammer);
        // Turned to face the site.
        assert_eq!(direction, 0);
        let working = state(CitizenActivity::Working);
        let anim = citizen_anim(Some(&working), &mut direction, Vec2::ZERO, 8, false, tasks);
        assert_eq!(anim, CitizenAnim::Mine);
        let walking = state(CitizenActivity::ToSite);
        let anim = citizen_anim(Some(&walking), &mut direction, Vec2::ZERO, 8, true, tasks);
        assert_eq!(anim, CitizenAnim::Walk);
    }

    #[test]
    fn workers_chop_mine_sow_and_reap() {
        assert_eq!(work_anim(Some(ResourceType::Wood), None), CitizenAnim::Chop);
        assert_eq!(
            work_anim(Some(ResourceType::Stone), None),
            CitizenAnim::Mine
        );
        // A farm is sown while it grows and reaped when it is ripe.
        for stage in FarmStage::ALL {
            let expected = if stage == FarmStage::Ripe {
                CitizenAnim::Reap
            } else {
                CitizenAnim::Sow
            };
            assert_eq!(work_anim(Some(ResourceType::Food), Some(stage)), expected);
        }
        assert_eq!(work_anim(Some(ResourceType::Food), None), CitizenAnim::Sow);
    }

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
    fn pick_rect_covers_the_visible_sprite() {
        // A 100 x 200 sprite anchored at its bottom centre.
        let rect = sprite_pick_rect(Vec2::new(100.0, 200.0), Anchor::BOTTOM_CENTER);
        assert!(rect.contains(Vec2::new(0.0, 5.0)), "near the base");
        assert!(rect.contains(Vec2::new(0.0, 190.0)), "near the top");
        assert!(rect.contains(Vec2::new(35.0, 100.0)), "toward the side");
        assert!(!rect.contains(Vec2::new(0.0, -20.0)), "below the sprite");
        assert!(!rect.contains(Vec2::new(49.0, 100.0)), "the trimmed margin");
    }

    #[test]
    fn closer_objects_draw_in_front() {
        // Lower x + z is closer to the camera, so it must have the higher z.
        assert!(depth(Vec2::new(0.0, 0.0)) > depth(Vec2::new(1.0, 1.0)));
    }
}
