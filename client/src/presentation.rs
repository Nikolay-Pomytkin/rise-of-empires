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
    BuildingType, CitizenActivity, Culture, EntityId, EntitySnapshot, EntityType, MapNode,
    PlayerId, ResourceType, UnitType,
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
    layers, spawn_doodads, spawn_terrain_chunks, team_rgb, update_fill, ArtAssets, CitizenAnim,
    DoodadAssets, HealthBar, HealthBarArt, HealthFill, PlacementGhost, TerrainAssets, TerrainChunk,
    SQUARE_RING_LINE,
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
    /// What it is drawn as. A unit that becomes another is drawn again, so
    /// this is always what the sim has.
    pub kind: EntityType,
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

fn unpickable_rect() -> Rect {
    Rect::from_corners(Vec2::new(1.0, 1.0), Vec2::ZERO)
}

/// Wing posts are not clickable; when the layout stops treating a tile as a
/// wing, its saved pick rect is put back (unit-tested).
#[cfg(test)]
pub(crate) fn wall_wing_pick(wing: bool, current: Rect, saved: &mut Option<Rect>) -> Rect {
    if wing {
        if saved.is_none() && current != unpickable_rect() {
            *saved = Some(current);
        }
        unpickable_rect()
    } else if let Some(restored) = saved.take() {
        restored
    } else {
        current
    }
}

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
    /// A merchant drawn as its camp: drawn again when it packs up or sets
    /// up.
    camped: bool,
    /// Gate still sprite drawn (`gate_small_*` or `gate_*`): drawn again when
    /// wings finish, its direction flips, or its fitting changes.
    gate_sprite: Option<&'static str>,
    /// Wall post still (`wall_post` or `wall_pier`): drawn again when the
    /// diagonal variant changes.
    wall_post: Option<&'static str>,
}

/// Whether a gate should be drawn again because its art name changed.
#[cfg(test)]
pub(crate) fn gate_redraw_needed(
    drawn: Option<&'static str>,
    entity: &EntitySnapshot,
    snapshot: &shared::WorldSnapshot,
    layout: &crate::render::walls::GatehouseLayout,
) -> bool {
    let Some(drawn) = drawn else {
        return false;
    };
    drawn != crate::render::walls::gate_sprite_name(entity, snapshot, layout)
}

pub(crate) fn wall_post_redraw_needed(
    drawn: Option<&'static str>,
    entity: &EntitySnapshot,
    snapshot: &shared::WorldSnapshot,
    layout: &crate::render::walls::GatehouseLayout,
    screen_diag: bool,
    variant: crate::render::walls::DiagonalWallVariant,
) -> bool {
    let name =
        crate::render::walls::wall_post_still_name(entity, snapshot, layout, screen_diag, variant);
    drawn != Some(name)
}

/// Whether `entity` is a merchant camped at a rare site, drawn as its camp.
fn camped(entity: &EntitySnapshot) -> bool {
    entity.merchant.is_some_and(|camp| camp.deployed)
}

/// A camped merchant's sprite, in its owner's culture and era where the art
/// has one ([`ArtAssets::cultured_sprite`]).
const CAMP_ART: &str = "merchant_camp";

/// The still sprite `entity` is drawn with in `era`, to tell whether a new
/// era changes how it looks: a building's (a gate's either way, as both
/// turns have the same looks), or a camped merchant's camp.
fn still_look<'a>(
    art: &'a ArtAssets,
    entity: &EntitySnapshot,
    culture: Culture,
    era: u8,
) -> Option<&'a crate::render::ArtSprite> {
    if camped(entity) {
        return art.cultured_sprite(CAMP_ART, culture, era);
    }
    let biome = shared::Biome::Temperate;
    art.for_entity(entity.entity_type, entity.id, culture, biome, era)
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

/// The sprite of one of the map's resource nodes: a tree, a peak, a fish
/// site or an oil seep. [`sync_nodes`] draws them, not
/// [`sync_presentation`].
#[derive(Component)]
pub(crate) struct NodeVisual;

/// The map's resource nodes, as drawn. They never move or change and no
/// snapshot carries them (`MatchInfo::nodes`), so each is drawn once when
/// the match starts and looked at again only when the fog has changed (to
/// show the ones just found) or when the trees a lumber camp works have.
#[derive(Resource, Default)]
pub struct NodeVisuals {
    roots: HashMap<EntityId, Entity>,
    /// The ones the player hasn't found yet, and where they are on the
    /// grid. Found once, a node stays in view.
    unseen: Vec<(Entity, Vec2)>,
    /// The ones tinted as worked.
    worked: HashSet<EntityId>,
    /// Whose fog they were last held against, and whether it was lifted
    /// (the debug window's "reveal all").
    viewer: Option<(PlayerId, bool)>,
}

impl VisualMap {
    /// The sprite an entity is drawn with, if it is drawn.
    pub fn root(&self, id: EntityId) -> Option<Entity> {
        self.entities.get(&id).map(|link| link.root)
    }

    /// Whether `root` is the sprite of something drawn now (not one gone,
    /// fading, or drawn again since).
    pub fn has_root(&self, root: Entity) -> bool {
        self.entities.values().any(|link| link.root == root)
    }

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
            .init_resource::<NodeVisuals>()
            .init_resource::<crate::rare_sites::RareVisuals>()
            .init_resource::<FarmStages>()
            .add_systems(
                OnEnter(GameState::InGame),
                spawn_terrain.after(crate::session::begin_match),
            )
            .add_systems(
                OnEnter(GameState::MainMenu),
                (
                    teardown_match,
                    teardown_fog,
                    crate::rare_sites::teardown_rare_sites,
                ),
            )
            .add_systems(
                OnEnter(GameState::PlayMenu),
                (
                    teardown_match,
                    teardown_fog,
                    crate::rare_sites::teardown_rare_sites,
                ),
            )
            .add_systems(
                OnEnter(GameState::Multiplayer),
                (
                    teardown_match,
                    teardown_fog,
                    crate::rare_sites::teardown_rare_sites,
                ),
            )
            .add_systems(
                OnEnter(GameState::GameSetup),
                (
                    teardown_match,
                    teardown_fog,
                    crate::rare_sites::teardown_rare_sites,
                ),
            )
            .add_systems(
                Update,
                (
                    sync_presentation,
                    sync_nodes,
                    crate::rare_sites::sync_rare_sites,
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
    mut fog_materials: ResMut<Assets<crate::fog::FogMaterial>>,
    mut images: ResMut<Assets<Image>>,
    settings: Res<crate::settings::Settings>,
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
        &mut fog_materials,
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
        settings.scenery,
    );
    // Ground details keep clear of what never moves: trees, peaks, seeps
    // and rare sites.
    let clear: Vec<(Vec2, f32)> = info
        .nodes()
        .iter()
        .map(|node| {
            let at = Vec2::new(node.position[0], node.position[2]);
            (at, crate::render::node_clearance(node.resource))
        })
        .chain(info.rares().iter().map(|site| {
            let (x, z) = site.at();
            (Vec2::new(x, z), crate::render::RARE_CLEARANCE)
        }))
        .collect();
    let doodads = art.as_deref().map_or(0, |art| {
        spawn_doodads(
            &mut commands,
            DoodadAssets {
                meshes: &mut meshes,
                materials: &mut materials,
            },
            &art.terrain,
            map,
            &clear,
            settings.scenery,
        )
    });
    info!(
        "Terrain built: {} tiles across in {chunks} chunk meshes, {doodads} ground details",
        map.half() * 2 + 1
    );
}

pub(crate) fn teardown_match(
    mut commands: Commands,
    mut session: NonSendMut<SimSession>,
    (mut map, mut nodes): (ResMut<VisualMap>, ResMut<NodeVisuals>),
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
    *nodes = NodeVisuals::default();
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

/// Keeps [`sync_presentation`] within Bevy's system parameter limit.
#[derive(SystemParam)]
pub(crate) struct PresentationHud<'w> {
    settings: Res<'w, crate::settings::Settings>,
    input: Res<'w, crate::input::InputState>,
    gate_layout: Res<'w, crate::render::walls::GatehouseLayout>,
    screen_diag: Res<'w, crate::render::walls::ScreenDiagonalWallSpans>,
    diagonal_style: Res<'w, crate::render::walls::DiagonalWallStyle>,
    curved_walls: Res<'w, crate::render::curved_walls::CurvedWalls>,
    curved_towers: Res<'w, crate::render::curved_walls::CurvedWallTowers>,
    curved_network: Res<'w, crate::render::curved_walls::CurvedWallNetwork>,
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
    // Each farm's season.
    farm_stages: Res<FarmStages>,
    hud: PresentationHud,
    mut map: ResMut<VisualMap>,
    mut roots: Query<(
        &mut SimVisual,
        &mut Transform,
        &mut Sprite,
        &mut Visibility,
        Option<(&mut CitizenVisual, &mut Anchor)>,
        Option<&crate::render::walls::GatehouseWingPost>,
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
    for entity in &current.entities {
        alive.insert(entity.id);
        let current_grid = Vec2::new(entity.position[0], entity.position[2]);
        let previous_grid = session
            .previous
            .as_ref()
            .and_then(|snapshot| grid_of(snapshot, entity.id))
            .unwrap_or(current_grid);
        let mut shown = previous_grid.lerp(current_grid, alpha);
        if hud.curved_walls.0
            && entity.construction.is_none()
            && entity.entity_type == EntityType::Building(BuildingType::Gate)
        {
            if let Some(tower_pos) = hud
                .curved_network
                .gate_tower_pos(crate::render::walls::tile_of(entity))
            {
                shown = tower_pos;
            }
        }
        let screen = grid_to_screen(shown.x, shown.y);
        let mut z = object_depth(entity.entity_type, shown);
        if matches!(entity.entity_type, EntityType::Building(BuildingType::Wall)) {
            z += crate::render::walls::gatehouse_post_depth_nudge(
                crate::render::walls::tile_of(entity),
                &hud.gate_layout,
            );
        }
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
                && (camped(entity) || !matches!(entity.entity_type, EntityType::Unit(_)))
                && art.as_deref().is_some_and(|art| {
                    let culture = cultures.of(entity.owner);
                    // Not before the era's looks are loaded for its owner's
                    // culture; and then anything drawn before they were,
                    // with whatever was there, is drawn again.
                    if !art.has_look(culture, era) {
                        return false;
                    }
                    if link.era == 0 {
                        return true;
                    }
                    let then = still_look(art, entity, culture, link.era);
                    let now = still_look(art, entity, culture, era);
                    !matches!((then, now), (Some(a), Some(b)) if std::ptr::eq(a, b))
                        && (then.is_some() || now.is_some())
                })
        };
        let gate_name_for = |e: &EntitySnapshot| -> &'static str {
            if hud.curved_walls.0 {
                let kind = hud.curved_network.gate_tower_kind(
                    crate::render::walls::tile_of(e),
                    e.owner,
                    session.info.as_ref().map(|i| i.territory()),
                    *hud.curved_towers,
                );
                let tier = e
                    .gate_upgrades
                    .iter()
                    .map(|upgrade| upgrade.tier())
                    .max()
                    .unwrap_or(1);
                let fitted = !e.gate_upgrades.is_empty();
                match kind {
                    crate::render::curved_walls::GateTowerKind::Ew => "gate_small_ew",
                    crate::render::curved_walls::GateTowerKind::Ns => "gate_small_ns",
                    crate::render::curved_walls::GateTowerKind::X => {
                        crate::render::gate_art(true, tier, fitted, false)
                    }
                    crate::render::curved_walls::GateTowerKind::Z => {
                        crate::render::gate_art(false, tier, fitted, false)
                    }
                }
            } else {
                crate::render::walls::gate_sprite_name(e, current, &hud.gate_layout)
            }
        };
        let redraw = |link: &VisualLink| {
            link.owner != entity.owner
                || link.kind != entity.entity_type
                || link.camped != camped(entity)
                || (link.stand_in
                    && art.as_deref().is_some_and(|art| {
                        art.loaded_cultures().contains(&cultures.of(entity.owner))
                    }))
                || new_look(link)
                || link
                    .gate_sprite
                    .is_some_and(|drawn| drawn != gate_name_for(entity))
                || (entity.entity_type == EntityType::Building(BuildingType::Wall)
                    && wall_post_redraw_needed(
                        link.wall_post,
                        entity,
                        current,
                        &hud.gate_layout,
                        hud.screen_diag.0 && !hud.curved_walls.0,
                        hud.diagonal_style.0,
                    ))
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
            let culture = cultures.of(entity.owner);
            if art.as_deref().is_some_and(|art| art.has_look(culture, era)) {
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
            // A dockyard turns its jetty toward the water, and a gate
            // across its wall (`PlusX` for a wall along x, `PlusZ` along z).
            let waterside = match (entity.entity_type, session.info.as_ref(), tiles) {
                (EntityType::Building(BuildingType::Dockyard), Some(info), Some(tiles)) => {
                    shared::coast_side(info.map(), tiles, current_grid.x, current_grid.y)
                }
                (EntityType::Building(BuildingType::Gate), ..) => Some(if hud.curved_walls.0 {
                    if hud.curved_network.gate_runs_along_x(
                        crate::render::walls::tile_of(entity),
                        entity.owner,
                        session.info.as_ref().map(|i| i.territory()),
                    ) {
                        shared::Side::PlusX
                    } else {
                        shared::Side::PlusZ
                    }
                } else if crate::render::walls::gate_runs_along_x(entity, current, &hud.gate_layout)
                {
                    shared::Side::PlusX
                } else {
                    shared::Side::PlusZ
                }),
                _ => None,
            };
            let gate_still = matches!(entity.entity_type, EntityType::Building(BuildingType::Gate))
                .then(|| gate_name_for(entity));
            let wall_still = matches!(entity.entity_type, EntityType::Building(BuildingType::Wall))
                .then(|| {
                    crate::render::walls::wall_post_still_name(
                        entity,
                        current,
                        &hud.gate_layout,
                        hud.screen_diag.0 && !hud.curved_walls.0,
                        hud.diagonal_style.0,
                    )
                });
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
                gate_still,
                wall_still,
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

        if let Ok((mut visual, mut transform, mut sprite, mut visibility, citizen, wing_post)) =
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
                    .and_then(|f| session.info.as_ref()?.node(f.node))
                    .map(|fish| Vec2::new(fish.position[0], fish.position[2]));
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
            // Unfinished buildings are faded, filling in as they go up.
            if matches!(entity.entity_type, EntityType::Building(_)) {
                let alpha = entity.construction.map_or(1.0, |p| 0.3 + 0.5 * p);
                let color = sprite.color.to_srgba();
                if (color.alpha - alpha).abs() > 0.004 {
                    sprite.color = Color::srgba(color.red, color.green, color.blue, alpha);
                }
            }
            if entity.entity_type == EntityType::Building(BuildingType::Wall) {
                let wing = if hud.curved_walls.0 {
                    hud.curved_network
                        .hide_wall_post(crate::render::walls::tile_of(entity))
                } else {
                    crate::render::walls::hide_wall_post(
                        crate::render::walls::tile_of(entity),
                        &hud.gate_layout,
                        current,
                        hud.screen_diag.0,
                        hud.diagonal_style.0,
                    )
                };
                visibility.set_if_neq(shown_if(revealed));
                if wing {
                    if wing_post.is_none() {
                        commands.entity(link.root).insert(
                            crate::render::walls::GatehouseWingPost {
                                saved_pick: visual.pick,
                            },
                        );
                    }
                    visual.pick = unpickable_rect();
                } else if let Some(mark) = wing_post {
                    visual.pick = mark.saved_pick;
                    commands
                        .entity(link.root)
                        .remove::<crate::render::walls::GatehouseWingPost>();
                }
                let c = sprite.color.to_srgba();
                if wing && c.alpha > 0.004 {
                    sprite.color = Color::srgba(c.red, c.green, c.blue, 0.0);
                } else if !wing && revealed && c.alpha < 0.996 {
                    let alpha = entity.construction.map_or(1.0, |p| 0.3 + 0.5 * p);
                    sprite.color = Color::srgba(c.red, c.green, c.blue, alpha);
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
                let hovered = hud.input.hovered == Some(entity.id);
                visibility.set_if_neq(shown_if(
                    revealed && hud.settings.health_bars.shows(ratio, selected, hovered),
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

/// Draw the map's resource nodes, once, and keep what little of them changes
/// up to date: which the player has found, and which a lumber camp works
/// (see [`NodeVisuals`]). On most frames this looks at no node at all.
#[allow(clippy::too_many_arguments)]
pub fn sync_nodes(
    mut commands: Commands,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    placement: Res<BuildingPlacementState>,
    art: Option<Res<ArtAssets>>,
    fog: Option<Res<FogOfWar>>,
    mut drawn: ResMut<NodeVisuals>,
    mut sprites: Query<(&mut SimVisual, &mut Sprite, &mut Visibility), With<NodeVisual>>,
) {
    let (Some(info), Some(current)) = (session.info.as_ref(), session.current.as_ref()) else {
        return;
    };
    let viewer = selection.active_player;
    let lifted = fog.as_deref().is_some_and(|fog| fog.revealed());
    // Resources are nobody's: in view once the land they stand on is found.
    let found = |at: Vec2| {
        fog.as_deref()
            .is_none_or(|fog| fog.shows(viewer, None, at.x, at.y))
    };
    let shown_if = |show: bool| {
        if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    let grid = |node: &MapNode| Vec2::new(node.position[0], node.position[2]);

    if drawn.roots.is_empty() {
        if info.nodes().is_empty() {
            return;
        }
        let drawn = &mut *drawn;
        for node in info.nodes() {
            let at = grid(node);
            // Trees and peaks dress for the climate they stand in.
            let biome = info.map().biome_at(at.x, at.y);
            let revealed = found(at);
            let root = spawn_node(&mut commands, art.as_deref(), node, biome, revealed);
            drawn.roots.insert(node.id, root);
            if !revealed {
                drawn.unseen.push((root, at));
            }
        }
        drawn.viewer = Some((viewer, lifted));
        // They can be looked up from the next frame on.
        return;
    }

    if drawn.viewer != Some((viewer, lifted)) {
        // Another player's fog, or the whole map shown or hidden again:
        // every node, afresh.
        let drawn = &mut *drawn;
        drawn.viewer = Some((viewer, lifted));
        drawn.unseen.clear();
        for node in info.nodes() {
            let Some(&root) = drawn.roots.get(&node.id) else {
                continue;
            };
            let at = grid(node);
            let revealed = found(at);
            if let Ok((mut visual, _, mut visibility)) = sprites.get_mut(root) {
                visual.revealed = revealed;
                visibility.set_if_neq(shown_if(revealed));
            }
            if !revealed {
                drawn.unseen.push((root, at));
            }
        }
    } else if !drawn.unseen.is_empty() && fog.as_ref().is_some_and(|fog| fog.is_changed()) {
        // The fog moves once a tick: only then can a node have been found.
        drawn.unseen.retain(|&(root, at)| {
            if !found(at) {
                return true;
            }
            let Ok((mut visual, _, mut visibility)) = sprites.get_mut(root) else {
                return true;
            };
            visual.revealed = true;
            visibility.set_if_neq(Visibility::Inherited);
            false
        });
    }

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
    if worked != drawn.worked {
        for id in worked.symmetric_difference(&drawn.worked) {
            let tint = if worked.contains(id) {
                WORKED_NODE_TINT
            } else {
                Color::WHITE
            };
            let root = drawn.roots.get(id).copied();
            if let Some((_, mut sprite, _)) = root.and_then(|root| sprites.get_mut(root).ok()) {
                sprite.color = tint;
            }
        }
        drawn.worked = worked;
    }
}

/// The sprite of a resource node: its art for the `biome` it stands in, or
/// a grey block while there is none. Hidden until the player finds it.
fn spawn_node(
    commands: &mut Commands,
    art: Option<&ArtAssets>,
    node: &MapNode,
    biome: shared::Biome,
    revealed: bool,
) -> Entity {
    let kind = EntityType::ResourceNode(node.resource);
    let grid = Vec2::new(node.position[0], node.position[2]);
    let position = grid_to_screen(grid.x, grid.y).extend(object_depth(kind, grid));
    let visibility = if revealed {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let visual = |pick: Rect| SimVisual {
        sim_id: node.id,
        kind,
        revealed,
        pick,
        occludes: occludes(kind),
    };
    match art.and_then(|art| art.for_entity(kind, node.id, Culture::default(), biome, 1)) {
        Some(sprite) => commands
            .spawn((
                // The subject itself, not its shadow, when the art says
                // where that is.
                visual(
                    sprite
                        .pick
                        .unwrap_or_else(|| sprite_pick_rect(sprite.size, sprite.anchor)),
                ),
                NodeVisual,
                Sprite {
                    image: sprite.layers.base.clone(),
                    custom_size: Some(sprite.size),
                    ..default()
                },
                sprite.anchor,
                Transform::from_translation(position),
                visibility,
            ))
            .id(),
        None => {
            let size = Vec2::new(26.0, 44.0);
            commands
                .spawn((
                    visual(sprite_pick_rect(size, Anchor::BOTTOM_CENTER)),
                    NodeVisual,
                    Sprite {
                        color: placeholder_color(None),
                        custom_size: Some(size),
                        ..default()
                    },
                    Anchor::BOTTOM_CENTER,
                    Transform::from_translation(position),
                    visibility,
                ))
                .id()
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
    // Standing on its spot in a formation: it faces the way it was given.
    if let (false, None, Some([x, z])) = (moving, foe, entity.facing) {
        citizen.direction = direction_index(Vec2::new(x, z), directions);
    }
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
        UnitType::FishingBoat | UnitType::Warship | UnitType::Transport => {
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

/// Opacity for a building sprite at spawn (matches the per-frame construction fade).
fn building_spawn_alpha(entity: &EntitySnapshot) -> f32 {
    if matches!(entity.entity_type, EntityType::Building(_)) {
        entity.construction.map_or(1.0, |p| 0.3 + 0.5 * p)
    } else {
        1.0
    }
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
    gate_still: Option<&'static str>,
    wall_still: Option<&'static str>,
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

    let camped = camped(entity);
    let unit_art = match entity.entity_type {
        EntityType::Unit(unit) if !camped => {
            art.and_then(|art| Some((unit, art.unit(unit, culture, era)?)))
        }
        _ => None,
    };
    let farm = entity.entity_type == EntityType::Building(BuildingType::Farm);
    let static_art = art.and_then(|art| match (entity.entity_type, waterside) {
        (EntityType::Building(BuildingType::Dockyard), Some(side)) => {
            art.dockyard(side, culture, era)
        }
        (EntityType::Building(BuildingType::Gate), Some(_side)) => {
            art.cultured_sprite(gate_still?, culture, era)
        }
        (EntityType::Building(BuildingType::Wall), _) => {
            art.cultured_sprite(wall_still.unwrap_or("wall_post"), culture, era)
        }
        _ if camped => art.cultured_sprite(CAMP_ART, culture, era),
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
                    kind: entity.entity_type,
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
        let size = sprite.size;
        let alpha = building_spawn_alpha(entity);
        let root_sprite = Sprite {
            image: sprite.layers.base.clone(),
            custom_size: Some(size),
            color: Color::srgba(1.0, 1.0, 1.0, alpha),
            ..default()
        };
        let spawned = commands.spawn((
            SimVisual {
                sim_id: entity.id,
                kind: entity.entity_type,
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
        ));
        let root = spawned.id();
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
                    kind: entity.entity_type,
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

    // A piece of wall goes up without scaffolding: it is too small for it.
    let wall = matches!(entity.entity_type, EntityType::Building(b) if b.is_wall());
    let scaffold = footprint_tiles
        .filter(|_| !wall)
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
        camped,
        // Drawn before its era's looks were loaded: an era of none, so it is
        // drawn again once they are, if they look any different.
        era: if art.is_some_and(|art| art.has_look(culture, era)) {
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
        gate_sprite: gate_still,
        wall_post: wall_still,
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
/// Where `kind` at `grid` draws: flat fields and oil seeps on the ground
/// (so the oil well built over a seep covers it), everything else by
/// [`depth`].
fn object_depth(kind: EntityType, grid: Vec2) -> f32 {
    if matches!(
        kind,
        EntityType::Building(BuildingType::Farm) | EntityType::ResourceNode(ResourceType::Oil)
    ) {
        layers::FIELDS - (grid.x + grid.y) * 1e-5
    } else {
        depth(grid)
    }
}

pub(crate) fn depth(grid: Vec2) -> f32 {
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

    #[test]
    fn a_gate_is_drawn_again_when_its_sprite_name_changes() {
        use crate::render::walls::{build_gatehouse_layout, gate_sprite_name};
        use shared::{EntityId, EntitySnapshot, EntityType, PlayerId};

        fn wall(id: u64, x: i32, z: i32) -> EntitySnapshot {
            let mut e = shared::MapNode {
                id: EntityId::new(id),
                resource: ResourceType::Wood,
                position: [x as f32, 0.0, z as f32],
            }
            .entity();
            e.entity_type = EntityType::Building(BuildingType::Wall);
            e.owner = Some(PlayerId::PLAYER_1);
            e.construction = None;
            e
        }
        let mut gate = wall(2, 1, 0);
        gate.entity_type = EntityType::Building(BuildingType::Gate);
        let early: shared::WorldSnapshot = {
            let mut snapshot = shared::WorldSnapshot::new(1);
            snapshot.entities = vec![gate.clone()];
            snapshot
        };
        let late: shared::WorldSnapshot = {
            let mut snapshot = shared::WorldSnapshot::new(2);
            snapshot.entities = vec![wall(1, 0, 0), gate.clone(), wall(3, 2, 0)];
            snapshot
        };
        let early_layout = build_gatehouse_layout(&early);
        let late_layout = build_gatehouse_layout(&late);
        let small = gate_sprite_name(&gate, &early, &early_layout);
        let gatehouse = gate_sprite_name(&gate, &late, &late_layout);
        assert_ne!(small, gatehouse);
        assert!(small.contains("small"));
        assert!(!gatehouse.contains("small"));
        assert!(gate_redraw_needed(Some(small), &gate, &late, &late_layout));
        assert!(!gate_redraw_needed(
            Some(gatehouse),
            &gate,
            &late,
            &late_layout
        ));
    }

    use super::*;

    /// A world with a match just started in it, and `sync_nodes` to run.
    fn node_world() -> (World, Schedule, Vec<MapNode>) {
        let mut session = SimSession::default();
        session.start_skirmish(
            crate::session::DEFAULT_TICK_RATE,
            crate::session::DEFAULT_SEED,
            &shared::SkirmishSetup::default(),
        );
        let nodes = session.info.as_ref().unwrap().nodes().to_vec();
        let mut world = World::new();
        world.insert_non_send_resource(session);
        world.init_resource::<SelectionState>();
        world.init_resource::<BuildingPlacementState>();
        world.init_resource::<NodeVisuals>();
        let mut schedule = Schedule::default();
        schedule.add_systems(sync_nodes);
        (world, schedule, nodes)
    }

    /// The nodes drawn and in view, in id order, and how many are drawn.
    fn nodes_in_view(world: &mut World) -> (Vec<EntityId>, usize) {
        let mut query = world.query_filtered::<(&SimVisual, &Visibility), With<NodeVisual>>();
        let mut drawn = 0;
        let mut seen = Vec::new();
        for (visual, visibility) in query.iter(world) {
            drawn += 1;
            // The sprite and what picking goes by agree.
            assert_eq!(visual.revealed, *visibility != Visibility::Hidden);
            if visual.revealed {
                seen.push(visual.sim_id);
            }
        }
        seen.sort_unstable();
        (seen, drawn)
    }

    fn grid_of_node(node: &MapNode) -> Vec2 {
        Vec2::new(node.position[0], node.position[2])
    }

    #[test]
    fn the_maps_nodes_are_drawn_once_and_shown_as_they_are_found() {
        let (mut world, mut schedule, nodes) = node_world();
        assert!(nodes.len() > 500, "{}", nodes.len());
        let half = {
            let session = world.non_send_resource::<SimSession>();
            session.info.as_ref().unwrap().map().half()
        };
        // The player has seen round one tree, and nothing else.
        let tree = nodes
            .iter()
            .find(|node| node.resource == ResourceType::Wood)
            .unwrap();
        let mut fog = FogOfWar::new(half, Handle::default(), Handle::default());
        fog.restamp(&[(grid_of_node(tree), 3.0)]);
        world.insert_resource(fog);

        schedule.run(&mut world);
        let (seen, drawn) = nodes_in_view(&mut world);
        assert_eq!(drawn, nodes.len());
        assert!(seen.contains(&tree.id));
        assert!(seen.len() < 40, "{} in view", seen.len());
        for id in &seen {
            let node = nodes.iter().find(|node| node.id == *id).unwrap();
            assert!(grid_of_node(node).distance(grid_of_node(tree)) < 6.0);
        }

        // Nothing is drawn twice, and nothing shows up by itself.
        schedule.run(&mut world);
        assert_eq!(nodes_in_view(&mut world), (seen.clone(), nodes.len()));

        // Someone walks far off: what they find comes into view, and what
        // was found before stays.
        let far = nodes
            .iter()
            .rev()
            .find(|node| grid_of_node(node).distance(grid_of_node(tree)) > 60.0)
            .unwrap();
        world
            .resource_mut::<FogOfWar>()
            .restamp(&[(grid_of_node(far), 3.0)]);
        schedule.run(&mut world);
        let (found, _) = nodes_in_view(&mut world);
        assert!(found.contains(&far.id) && found.contains(&tree.id));
        assert!(found.len() > seen.len() && found.len() < 80);

        // The debug window lifts the fog: everything. And puts it back.
        world.resource_mut::<FogOfWar>().reveal_all = true;
        schedule.run(&mut world);
        assert_eq!(nodes_in_view(&mut world).0.len(), nodes.len());
        world.resource_mut::<FogOfWar>().reveal_all = false;
        schedule.run(&mut world);
        assert_eq!(nodes_in_view(&mut world).0, found);
    }

    #[test]
    fn trees_a_lumber_camp_would_claim_are_tinted_while_it_is_placed() {
        let (mut world, mut schedule, nodes) = node_world();
        let tree = nodes
            .iter()
            .find(|node| node.resource == ResourceType::Wood)
            .unwrap()
            .id;
        // No fog: every node in view.
        schedule.run(&mut world);
        assert_eq!(nodes_in_view(&mut world).0.len(), nodes.len());
        let colour = |world: &mut World| {
            let mut query = world.query_filtered::<(&SimVisual, &Sprite), With<NodeVisual>>();
            let (_, sprite) = query
                .iter(world)
                .find(|(visual, _)| visual.sim_id == tree)
                .unwrap();
            sprite.color
        };
        let plain = colour(&mut world);

        world.resource_mut::<BuildingPlacementState>().claims = vec![tree];
        schedule.run(&mut world);
        assert_eq!(colour(&mut world), WORKED_NODE_TINT);

        world
            .resource_mut::<BuildingPlacementState>()
            .claims
            .clear();
        schedule.run(&mut world);
        assert_eq!(colour(&mut world), Color::WHITE);
        // (Without art a node is a grey block, until its tint is put back.)
        assert_ne!(plain, WORKED_NODE_TINT);
    }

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
    fn wing_pick_is_restored_when_the_piece_stops_being_a_wing() {
        let normal = Rect::new(-10.0, 0.0, 10.0, 40.0);
        let mut saved = None;
        assert_eq!(wall_wing_pick(true, normal, &mut saved), unpickable_rect());
        assert_eq!(saved, Some(normal));
        assert_eq!(wall_wing_pick(false, unpickable_rect(), &mut saved), normal);
        assert!(saved.is_none());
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
