//! Snapshot presentation.
//!
//! Visual entities are keyed by sim id and follow interpolated grid positions.
//! Nothing in this module writes back into the simulation.

use std::collections::HashMap;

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
    layers, place_bars, spawn_doodads, spawn_terrain_chunks, team_rgb, ArtAssets, CitizenAnim,
    DoodadAssets, PlacementGhost, ShownBars, TerrainAssets, TerrainChunk, SQUARE_RING_LINE,
};
use crate::session::{SimSession, UnitLook};
use crate::sound::Cue;

mod arrivals;
mod casualties;
mod combat_motion;
mod construction;
mod destruction;
mod idle;
mod land_motion;
pub(crate) mod locomotion;
mod naval;
mod passage;
mod settlement;
pub(crate) mod siege;
mod strikes;
mod work_entry;
mod worksite;

pub(crate) use construction::interpolated as construction_progress;
use construction::{Site, Worksites};
pub(crate) use strikes::StrikeCount;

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
    /// Aircraft: in the air over whatever else is there.
    pub fn flies(&self) -> bool {
        self.kind == EntityType::Unit(shared::UnitType::Squadron)
    }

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
    /// Radians, 0 along +x. Shared by every clip, so a coarser idle sheet
    /// does not forget a fine walk heading.
    heading: f32,
    /// Continuous display angle while pivoting toward the accepted heading.
    turn_heading: f32,
    /// How many headings `direction` was chosen from.
    bins: usize,
    /// Cycle phase in turns. For feet, a plant is 0 or ½.
    gait: f32,
    /// Seconds already spent settling onto a plant. Zero when not settling.
    settle: f32,
    work_entry: work_entry::Entry,
    job: Option<worksite::Job>,
    clock: f32,
    last_grid: Vec2,
    /// A short outward step in the clear tile assigned by the garrison.
    doorstep: Vec2,
    /// A planted stance relative to the simulation position, in tiles.
    stance: Vec2,
    still_for: f32,
    /// Smoothed ground speed in tiles per second, for a walk that has no
    /// stride. A stride clip follows distance instead, and never this.
    pace: f32,
    culture: Culture,
    /// Keep the previous outfit until the promoted one has arrived.
    look: UnitLook,
    next_look: Option<UnitLook>,
    /// Nothing of its look is here yet, so it stays as it was last drawn.
    held: bool,
    attacks: strikes::Playback,
    reaction: combat_motion::Reaction,
}

impl CitizenVisual {
    /// Heading of the displayed row in radians, including a passenger's boat.
    pub(crate) fn displayed_heading(&self) -> f32 {
        locomotion::heading_from_index(self.direction, self.bins)
    }

    /// The sheets for this unit, while its culture's art is loaded.
    fn looks<'a>(&self, art: &'a ArtAssets) -> Option<&'a crate::render::CitizenArt> {
        art.unit(self.kind, self.culture, self.look)
    }

    /// A land unit can switch to a rowboat without changing its unit type.
    pub(crate) fn afloat(&self) -> bool {
        watercraft(self.kind) || self.anim == CitizenAnim::Row
    }

    /// Includes the earlier wooden engines as well as the heavy guns.
    fn vehicle(&self) -> bool {
        matches!(self.kind, UnitType::Catapult | UnitType::Trebuchet)
            || combat_motion::heavy_gun(self.kind, self.look)
    }

    /// The sheet the unit is drawn from, unless it is left as it was.
    pub(crate) fn sheet<'a>(&self, art: &'a ArtAssets) -> Option<&'a crate::render::SheetAnim> {
        let looks = self.looks(art).filter(|_| !self.held)?;
        Some(looks.shown(self.anim))
    }
}

/// Placement distinguishes nodes the new workplace would claim from
/// those already taken. Selecting a built workplace shows its own nodes.
const AVAILABLE_NODE_TINT: Color = Color::srgb(0.45, 1.0, 0.52);
const TAKEN_PEAK_TINT: Color = Color::srgb(1.0, 0.45, 0.4);
// Sprite tint multiplies the artwork. Boost red on green foliage so a
// claimed tree reads as red even against the darker evergreens.
const TAKEN_TREE_TINT: Color = Color::linear_rgb(1.8, 0.07, 0.09);
const SELECTED_NODE_TINT: Color = Color::srgb(1.0, 0.86, 0.5);

/// Ground speed, in tiles per second, that a walk without a stride was
/// rendered for. Faster units play it faster so their feet don't slide.
/// A clip that names its stride does not use this.
const WALK_CYCLE_SPEED: f32 = 2.0;

#[derive(Component)]
pub(crate) struct SelectionRing;

/// Everything that can change a building's root and its HUD after the
/// art/ownership checks. Include view state: a paused game can still be
/// hovered, selected, or viewed with different fog and bar settings.
#[derive(Clone, Copy, PartialEq)]
struct BuildingView {
    shown: Vec2,
    construction: Option<f32>,
    health: f32,
    revealed: bool,
    selected: bool,
    targeted: bool,
    show_bar: bool,
    hide_post: bool,
}

#[derive(Clone, Copy)]
struct VisualLink {
    root: Entity,
    ring: Entity,
    footprint: f32,
    /// How wide its health bar is, in world px, if it has one.
    bar: Option<f32>,
    /// Only visible, unfinished buildings have any active site layers.
    site: Site,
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
    /// Gates change orientation and fitting. Cities grow within an era.
    building_variant: Option<&'static str>,
    building_view: Option<BuildingView>,
}

impl VisualLink {
    /// Show how healthy it is, over where it stands on `screen`.
    fn show_bar(&self, bars: &mut ShownBars, screen: Vec2, ratio: f32) {
        if let Some(width) = self.bar {
            bars.show(screen + Vec2::Y * self.bar_height, width, ratio);
        }
    }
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
    pub(crate) siege: HashMap<EntityId, siege::Engine>,
    /// A wall root may be replaced as art loads, without a new snapshot.
    pub(crate) wall_revision: u64,
}

/// The sprite of one of the map's resource nodes: a tree, a peak, a fish
/// site or an oil seep. [`sync_nodes`] draws them, not
/// [`sync_presentation`].
#[derive(Component)]
pub(crate) struct NodeVisual;

/// The map's resource nodes, as drawn. They never move or change and no
/// snapshot carries them (`MatchInfo::nodes`), so each is drawn once when
/// the match starts and looked at again only when the fog has changed (to
/// show the ones just found) or when a workplace highlight changes.
#[derive(Resource, Default)]
pub struct NodeVisuals {
    roots: HashMap<EntityId, Entity>,
    /// The ones the player hasn't found yet, and where they are on the
    /// grid. Found once, a node stays in view.
    unseen: Vec<(Entity, Vec2)>,
    /// A node can change colour without leaving the highlighted set.
    tints: HashMap<EntityId, Color>,
    /// Whose fog they were last held against, and whether it was lifted
    /// (the debug window's "reveal all").
    viewer: Option<(PlayerId, bool)>,
}

impl VisualMap {
    /// The sprite an entity is drawn with, if it is drawn.
    pub fn root(&self, id: EntityId) -> Option<Entity> {
        self.entities.get(&id).map(|link| link.root)
    }

    pub(crate) fn footprint(&self, id: EntityId) -> Option<f32> {
        self.entities.get(&id).map(|link| link.footprint)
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
            .init_resource::<destruction::DamageArt>()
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
                    (
                        crate::aircraft::make_planes,
                        crate::aircraft::fly,
                        crate::aircraft::bring_down,
                    )
                        .chain(),
                    place_bars,
                    destruction::scorch,
                    crate::arrows::loose_arrows,
                    crate::arrows::fly_arrows,
                    destruction::collapse,
                    destruction::settle,
                    sync_nodes,
                    crate::rare_sites::sync_rare_sites,
                    show_wonder_tops,
                    crate::crops::grow_crops,
                    (
                        passage::finish,
                        worksite::shake,
                        worksite::finish,
                        sync_team_layers,
                    )
                        .chain(),
                    seat_scholars,
                    crate::aircraft::park,
                    update_silhouettes,
                    arrivals::rank_sheets,
                    casualties::animate,
                    fade_the_dead,
                )
                    .chain()
                    .after(crate::session::drive_sim)
                    // Sprites take their owner's culture when they spawn, so
                    // the first frame of a match must already know it.
                    .after(crate::game_state::update_cultures)
                    .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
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
        info.nodes(),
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
                asset_server: &asset_server,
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
    (mut map, mut nodes, mut bars): (ResMut<VisualMap>, ResMut<NodeVisuals>, ResMut<ShownBars>),
    mut placement: ResMut<BuildingPlacementState>,
    mut roster: ResMut<crate::session::MatchRoster>,
    visuals: Query<
        Entity,
        Or<(
            With<SimVisual>,
            With<destruction::Remains>,
            With<destruction::Falling>,
            With<TerrainChunk>,
            With<SelectionRing>,
            With<PlacementGhost>,
            With<crate::render::PlanMark>,
            With<Scaffold>,
            With<Silhouette>,
            With<Fading>,
            With<casualties::Casualty>,
            With<crate::arrows::Arrow>,
            With<crate::arrows::Effect>,
            With<crate::aircraft::Shot>,
            With<crate::aircraft::Wreck>,
        )>,
    >,
) {
    for entity in visuals.iter() {
        commands.entity(entity).despawn();
    }
    bars.clear(&mut commands);
    commands.remove_resource::<crate::render::CoastField>();
    map.entities.clear();
    map.siege.clear();
    *nodes = NodeVisuals::default();
    *placement = BuildingPlacementState::default();
    *session = SimSession::default();
    roster.seats.clear();
}

/// A seek or a load puts the same snapshot on both sides of the picture.
/// Any flight or fall still in progress belongs to the world we left.
pub(crate) fn snapshots_advanced(session: &SimSession) -> bool {
    session
        .previous
        .as_ref()
        .zip(session.current.as_ref())
        .is_some_and(|(before, now)| before.tick < now.tick)
}

/// Visual time for effects that can span simulation ticks and replay controls.
pub(crate) fn effect_step(state: &GameState, session: &SimSession, dt: f32) -> f32 {
    if *state != GameState::InGame {
        return 0.;
    }
    let Some(replay) = session.watching.as_ref() else {
        return dt;
    };
    if replay.paused || replay.jump_to.is_some() || replay.broken.is_some() {
        return 0.;
    }
    let speeds = crate::replay::SPEEDS;
    dt * speeds[replay.speed.min(speeds.len() - 1)]
}

/// Keeps [`sync_presentation`] within Bevy's system parameter limit.
#[derive(SystemParam)]
pub(crate) struct PresentationHud<'w, 's> {
    coast: Option<Res<'w, crate::render::CoastField>>,
    server: Option<Res<'w, AssetServer>>,
    staging: settlement::Staging<'w, 's>,
    motes: Query<'w, 's, (), With<worksite::Mote>>,
    in_view: Query<'w, 's, &'static ViewVisibility, With<CitizenVisual>>,
    settings: Res<'w, crate::settings::Settings>,
    input: Res<'w, crate::input::InputState>,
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
    mut hud: PresentationHud,
    mut map: ResMut<VisualMap>,
    mut roots: Query<(
        &mut SimVisual,
        &mut Transform,
        &mut Sprite,
        &mut Visibility,
        Option<(&mut CitizenVisual, &mut Anchor)>,
    )>,
    mut rings: Query<
        (&mut Transform, &mut Visibility, &mut Sprite),
        (With<SelectionRing>, Without<SimVisual>),
    >,
    mut bars: ResMut<ShownBars>,
    mut worksites: Worksites,
) {
    let Some(current) = session.current.as_ref() else {
        return;
    };
    let alpha = session.alpha.clamp(0.0, 1.0);
    let advanced = snapshots_advanced(&session);
    let battle = strikes::View {
        session: &session,
        current,
        fog: fog.as_deref(),
        viewer: selection.active_player,
    };
    // A weapon, its shot and the reaction all run on the same clock.
    let dt = effect_step(state.get(), &session, time.delta_secs());
    let mut motes = hud.motes.iter().len();
    let mut melee = Vec::new();
    for entity in &current.entities {
        let current_grid = Vec2::new(entity.position[0], entity.position[2]);
        let mut leaving = None;
        let shown = match entity.entity_type {
            EntityType::Building(b) if b.is_wall() => hud
                .curved_network
                .piece_drawn_pos(crate::render::walls::tile_of(entity))
                .unwrap_or(current_grid),
            EntityType::Unit(_) => {
                let previous = session
                    .previous
                    .as_ref()
                    .and_then(|s| entity_of(s, entity.id));
                let (grid, door) = passage::unit_grid(previous, current_grid, alpha);
                leaving = door;
                grid
            }
            _ => current_grid,
        };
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
        let look = match (entity.entity_type, session.info.as_ref()) {
            (EntityType::Unit(kind), Some(info)) => info.unit_look(entity.owner, kind),
            _ => UnitLook::Era(era),
        };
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
            let kind = hud.curved_network.gate_tower_kind(
                crate::render::walls::tile_of(e),
                e.owner,
                session.info.as_ref().map(|i| i.territory()),
            );
            let tier = e
                .gate_upgrades
                .iter()
                .map(|upgrade| upgrade.tier())
                .max()
                .unwrap_or(1);
            let fitted = !e.gate_upgrades.is_empty();
            crate::render::gate_tower_art(kind, tier, fitted)
        };
        let building_variant = match entity.entity_type {
            EntityType::Building(BuildingType::Gate) => Some(gate_name_for(entity)),
            EntityType::Building(BuildingType::MissileSilo) => crate::ui::launch_pad(
                &session,
                entity,
                art.as_deref(),
                revealed,
                &hud.staging.images,
            ),
            EntityType::Building(BuildingType::TownCenter) => session
                .info
                .as_ref()
                .map(|info| info.city_size(entity.id, entity.owner).art()),
            _ => None,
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
                || link.building_variant != building_variant
        };
        let old = map.entities.get(&entity.id);
        let replacing = old.is_some_and(redraw);
        // Only a live assignment, city redraw or interrupted transition
        // needs any extra work. Other units keep their normal animation.
        let staging = old
            .filter(|link| {
                (link.kind == EntityType::Unit(UnitType::Merchant)
                    && (!link.camped && entity.merchant.is_some() || hud.staging.active(link.root)))
                    || (link.kind == EntityType::Building(BuildingType::TownCenter)
                        && (replacing || hud.staging.active(link.root)))
            })
            .and_then(|link| {
                let (visual, .., actor) = roots.get_mut(link.root).ok()?;
                hud.staging.draw(
                    &mut commands,
                    &session,
                    art.as_deref()?,
                    entity,
                    link,
                    building_variant,
                    replacing,
                    revealed,
                    cultures.of(entity.owner),
                    era,
                    visual,
                    actor.map_or(0., |(actor, _)| actor.displayed_heading()),
                )
            });
        let mut season = 0.;
        if replacing && staging.is_none() {
            if let Some(link) = map.entities.remove(&entity.id) {
                if let Ok(field) = hud.staging.fields.get(link.root) {
                    season = field.progress;
                }
                despawn_link(&mut commands, entity.id, link, false, None);
            }
        }
        // During a drag, dim new picks and hide the rings a release would
        // drop. Shift keeps previous picks in the preview at full strength.
        let in_box = hud.input.dragging && hud.input.box_preview.contains(&entity.id);
        let selected = (!hud.input.dragging || in_box) && selection.selected.contains(&entity.id);
        let targeted = hud.input.routes.end_at(entity.id);
        let preview = !selected && in_box;
        let ring_tint = (revealed && (selected || preview || targeted)).then(|| {
            if targeted {
                Color::srgb(1., 0.28, 0.17)
            } else {
                Color::srgba(0.98, 0.86, 0.5, if preview { 0.48 } else { 0.95 })
            }
        });
        let ratio = health_ratio(entity);
        let show_bar = revealed
            && hud.settings.health_bars.shows(
                ratio,
                selected,
                hud.input.hovered == Some(entity.id),
            );
        let hide_post = entity.entity_type == EntityType::Building(BuildingType::Wall)
            && hud
                .curved_network
                .hide_wall_post(crate::render::walls::tile_of(entity), |far| {
                    fog.as_deref().is_none_or(|fog| {
                        fog.shows(selection.active_player, entity.owner, far.x, far.y)
                    })
                });
        let mut screen = grid_to_screen(shown.x, shown.y);
        let construction = revealed
            .then(|| construction_progress(&session, entity))
            .flatten();
        let building_view = || BuildingView {
            shown,
            construction,
            health: ratio,
            revealed,
            selected,
            targeted,
            show_bar,
            hide_post,
        };
        let throw = match (entity.entity_type, look) {
            (EntityType::Unit(kind), UnitLook::Era(tier))
                if siege::release(kind, tier).is_some() =>
            {
                let engine = map.siege.entry(entity.id).or_default();
                Some(engine.sample(&battle, entity, shown, revealed, dt))
            }
            (EntityType::Unit(UnitType::Catapult | UnitType::Trebuchet), _) => {
                map.siege.remove(&entity.id);
                None
            }
            _ => None,
        };
        let mut existing = map.entities.get_mut(&entity.id);
        if let Some(link) = existing.as_deref_mut() {
            // A new era that looks the same: nothing to draw again. But only
            // once its looks are loaded: until then the new era looks like
            // the old one because its art isn't there yet (an `age` cheat,
            // or a keyframe, jumps an era with no advance to load it ahead).
            let culture = cultures.of(entity.owner);
            if staging.is_none()
                && link.era != era
                && art.as_deref().is_some_and(|art| art.has_look(culture, era))
            {
                link.era = era;
            }
            if matches!(entity.entity_type, EntityType::Building(_)) {
                let view = building_view();
                if staging.is_none()
                    && link.building_view == Some(view)
                    && !(link.kind == EntityType::Building(BuildingType::TownCenter)
                        && hud.staging.active(link.root))
                {
                    // Cached meshes still need their bar submitted each frame.
                    if show_bar {
                        link.show_bar(&mut bars, screen, ratio);
                    }
                    continue;
                }
                link.building_view = Some(view);
            }
        }
        let mut z = object_depth(entity.entity_type, shown);
        let mut body_alpha = 1.;
        let mut site = Site::default();
        if let EntityType::Building(kind) = entity.entity_type {
            if kind.is_wall() {
                // Preserve the wall and gate fade. Those pieces never
                // take a scaffold and a hidden post still owns its ribbon.
                body_alpha = if hide_post {
                    0.
                } else {
                    entity.construction.map_or(1., |p| 0.3 + 0.5 * p)
                };
            } else {
                if let Some(old) = existing.as_ref() {
                    site = old.site;
                }
                let visible = construction.and_then(|p| {
                    let tiles = session.info.as_ref()?.building_def(kind)?.footprint;
                    Some((p, tiles, art.as_deref()?, kind == BuildingType::Farm))
                });
                let (alpha, waiting) =
                    worksites.draw(&mut commands, &mut site, screen.extend(z), visible);
                body_alpha = alpha;
                if let Some(old) = existing.as_deref_mut() {
                    old.site = site;
                    if waiting {
                        old.building_view = None;
                    }
                }
            }
        }
        let Some(link) = existing else {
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
            let mut link = spawn_visual(
                &mut commands,
                art.as_deref(),
                entity,
                shown,
                screen,
                tiles,
                culture,
                biome,
                waterside,
                era,
                look,
                building_variant,
                revealed,
                body_alpha,
                site,
                season,
                ring_tint,
                !advanced && session.watching() && current.tick > 0,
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
            }
            if show_bar {
                link.show_bar(&mut bars, screen, ratio);
            }
            if matches!(entity.entity_type, EntityType::Building(b) if b.is_wall()) {
                // Even a section lost on the next frame has a known finish.
                link.building_view = Some(building_view());
                map.wall_revision = map.wall_revision.wrapping_add(1);
            }
            map.entities.insert(entity.id, link);
            continue;
        };

        if let Ok((mut visual, mut transform, mut sprite, mut visibility, citizen)) =
            roots.get_mut(link.root)
        {
            let was_revealed = visual.revealed;
            if was_revealed != revealed {
                visual.revealed = revealed;
            }
            visibility.set_if_neq(shown_if(revealed));
            let mut foot_offset = Vec2::ZERO;
            if let (Some((mut citizen, anchor)), Some(art)) = (citizen, art.as_deref()) {
                // Promoted: the new tier's look, from the frame on that
                // there is any of it to draw.
                let promoted = (citizen.look != look).then_some(look);
                if citizen.next_look != promoted {
                    citizen.next_look = promoted;
                }
                if promoted.is_some()
                    && art
                        .unit(citizen.kind, citizen.culture, look)
                        .is_none_or(crate::render::CitizenArt::any_here)
                {
                    citizen.look = look;
                    citizen.next_look = None;
                    sprite.color = mount_tint(citizen.kind, era, entity.id);
                }
                let on_water = session
                    .info
                    .as_ref()
                    .is_some_and(|info| !info.map().is_land(shown.x, shown.y));
                let walking = if revealed && advanced && !on_water {
                    let start = leaving.filter(|_| !was_revealed);
                    passage::emerge(&mut citizen, start, shown, dt)
                } else {
                    if citizen.doorstep != Vec2::ZERO {
                        citizen.doorstep = Vec2::ZERO;
                    }
                    shown
                };
                let crossing = if revealed && was_revealed && advanced && dt > 0. {
                    passage::Crossing::begin(&citizen, &sprite, *anchor, art, shown, on_water, dt)
                } else {
                    None
                };
                // A fishing boat at its site faces the fish.
                let fish = entity
                    .fishing
                    .filter(|f| f.casting)
                    .and_then(|f| session.info.as_ref()?.node(f.node))
                    .map(|fish| Vec2::new(fish.position[0], fish.position[2]));
                let works = work_anim_at(current, session.info.as_ref(), &farm_stages, entity);
                let impact = animate_citizen(
                    &mut citizen,
                    (sprite.reborrow(), anchor),
                    art,
                    entity,
                    (walking, on_water, fish, &battle, revealed && advanced),
                    works,
                    throw,
                    dt,
                );
                if let Some(pose) = staging {
                    pose.turn(&mut citizen, sprite.reborrow(), art);
                }
                if let Some(crossing) =
                    crossing.filter(|_| !citizen.held && citizen.afloat() == on_water)
                {
                    crossing.show(
                        &mut commands,
                        link,
                        shown,
                        hud.coast.as_deref(),
                        hud.server.as_deref(),
                    );
                }
                if !revealed {
                    citizen.attacks.conceal();
                } else if let Some(target) = citizen.attacks.melee_contact(current.tick) {
                    melee.push(target);
                }
                citizen.react(transform.reborrow(), entity, art, revealed, advanced, dt);
                if citizen.kind == UnitType::Scout {
                    // Move the sprite and its shadow together. Keep the ring
                    // and health bar on the smoothly interpolated path.
                    let offset = citizen.stance + (walking - shown);
                    foot_offset = grid_to_screen(offset.x, offset.y);
                } else if citizen.stance != Vec2::ZERO || walking != shown {
                    let feet = walking + citizen.stance;
                    screen = grid_to_screen(feet.x, feet.y);
                    z = depth(feet);
                }
                if let Some(hit) = impact {
                    hit.show(&mut commands, &hud, &mut motes, link.root, &citizen, screen);
                }
            }
            let position = (screen + foot_offset).extend(z);
            if transform.translation != position {
                transform.translation = position;
            }
            if matches!(
                entity.entity_type,
                EntityType::Building(_) | EntityType::Unit(UnitType::Merchant)
            ) {
                let opacity = staging.map_or(body_alpha, |pose| pose.body);
                if sprite.color.alpha() != opacity {
                    sprite.color.set_alpha(opacity);
                }
                let blocks = building_occludes(entity.entity_type, body_alpha);
                if visual.occludes != blocks {
                    visual.occludes = blocks;
                }
            }
        }
        if show_bar {
            let mut drawn = *link;
            if let Some(pose) = staging {
                drawn.bar_height = pose.bar;
                drawn.bar = drawn.bar.map(|_| (pose.width * 0.7).clamp(28., 90.));
            }
            drawn.show_bar(&mut bars, screen, ratio);
        }
        if let Ok((mut transform, mut visibility, mut sprite)) = rings.get_mut(link.ring) {
            if let Some(tint) = ring_tint {
                if sprite.color != tint {
                    sprite.color = tint;
                }
                if link.kind == EntityType::Unit(UnitType::Merchant) {
                    let width = staging.map_or(link.footprint, |pose| pose.width);
                    let size = Vec2::new(width, width * 0.5);
                    if sprite.custom_size != Some(size) {
                        sprite.custom_size = Some(size);
                    }
                }
            }
            transform.translation = screen.extend(layers::GROUND_DECAL);
            visibility.set_if_neq(if ring_tint.is_some() {
                Visibility::Visible
            } else {
                Visibility::Hidden
            });
        }
    }

    // Sample every survivor's health before matching the blows. A sword
    // and an arrow can strike together in either entity order.
    for victim in melee {
        if let Some(root) = map.root(victim) {
            if let Ok((_, _, _, _, Some((mut actor, _)))) = roots.get_mut(root) {
                actor.melee_impact();
            }
        }
    }
    // Every current id now has a link. Only search for removals on frames
    // that actually have some; snapshots are in entity-id order.
    if map.entities.len() == current.entities.len() {
        return;
    }
    let stale: Vec<EntityId> = map
        .entities
        .keys()
        .copied()
        .filter(|id| current.entities.binary_search_by_key(id, |e| e.id).is_err())
        .collect();
    for id in stale {
        map.siege.remove(&id);
        if let Some(link) = map.entities.remove(&id) {
            let root = roots.get(link.root).ok();
            let seen = root.as_ref().is_some_and(|(visual, ..)| visual.revealed);
            // Replacing a snapshot (seek or load) isn't a battle. Neither is
            // walking out of sight or changing appearance at a promotion.
            let unit = matches!(link.kind, EntityType::Unit(_));
            let wall = matches!(link.kind, EntityType::Building(b) if b.is_wall());
            let fade = link.fades && seen && (advanced || (!unit && !wall));
            let casualty = if fade {
                root.and_then(|(_, transform, sprite, _, actor)| {
                    let (actor, anchor) = actor?;
                    casualties::Casualty::new(
                        actor,
                        art.as_deref()?,
                        transform,
                        sprite,
                        anchor,
                        link.owner,
                    )
                })
            } else {
                None
            };
            // Only the unpickable picture can wait for a killing stone.
            // The live map, ring and health bar lose this id immediately.
            // A wall must show the open path even while a stone is in flight.
            if fade && advanced && !wall {
                for engine in map.siege.values_mut() {
                    if engine.fired.as_ref().is_some_and(|(c, _)| c.target == id) {
                        engine.victim = Some(link.root);
                    }
                }
            }
            hud.staging.clear(&mut commands, link.root);
            despawn_link(&mut commands, id, link, fade, casualty);
        }
    }
}

/// Draw the map's resource nodes, once, and keep what little of them changes
/// up to date: which the player has found, and which workplaces highlight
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

    let mut tints = HashMap::new();
    if let Some(building) = placement.placing {
        let taken = if building == BuildingType::LumberCamp {
            TAKEN_TREE_TINT
        } else {
            TAKEN_PEAK_TINT
        };
        tints.extend(placement.claims.iter().map(|&id| (id, AVAILABLE_NODE_TINT)));
        tints.extend(placement.claimed_nearby.iter().map(|&id| (id, taken)));
    } else if !selection.selected.is_empty() {
        for entity in &current.entities {
            let Some(work) = &entity.workplace else {
                continue;
            };
            if selection.selected.contains(&entity.id) {
                tints.extend(work.nodes.iter().map(|&id| (id, SELECTED_NODE_TINT)));
            }
        }
    }
    if tints != drawn.tints {
        let changed = tints
            .iter()
            .filter(|(id, tint)| drawn.tints.get(*id) != Some(*tint))
            .map(|(&id, &tint)| (id, tint));
        let cleared = drawn
            .tints
            .keys()
            .filter(|id| !tints.contains_key(*id))
            .map(|&id| (id, Color::WHITE));
        for (id, tint) in changed.chain(cleared) {
            let root = drawn.roots.get(&id).copied();
            if let Some((_, mut sprite, _)) = root.and_then(|root| sprites.get_mut(root).ok()) {
                sprite.color = tint;
            }
        }
        drawn.tints = tints;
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

/// Ships and fishing boats sail, and hold still when they are not moving.
/// A fishing boat at its site casts nets instead.
fn watercraft(kind: UnitType) -> bool {
    matches!(
        kind,
        UnitType::FishingBoat | UnitType::Warship | UnitType::HeavyWarship
    )
}

/// Don't switch to walking and flip around for a one-step correction
/// in a crowd. Keep facing the same foe for up to three ticks (150 ms).
/// A new order, target change or deliberate ride away ends the pose.
fn attack_pose(
    contact: &mut Option<(EntityId, u64)>,
    combat: Option<shared::CombatState>,
    tick: u64,
    hold: bool,
) -> Option<EntityId> {
    if let Some(fight) = combat {
        if fight.in_range {
            *contact = Some((fight.target, tick));
            return Some(fight.target);
        }
        if hold
            && contact.is_some_and(|(id, last)| {
                id == fight.target && tick.checked_sub(last).is_some_and(|age| age <= 3)
            })
        {
            return Some(fight.target);
        }
    }
    *contact = None;
    None
}

/// Pick a unit's animation and facing from what the snapshot shows. `at`
/// is where it is drawn, whether that is on water, the fish site it is
/// netting (a fishing boat), and the battle in view. Only a visible unit
/// in advancing snapshots is live. `works` is its current job.
fn animate_citizen(
    citizen: &mut CitizenVisual,
    (sprite, anchor): (Mut<'_, Sprite>, Mut<'_, Anchor>),
    art: &ArtAssets,
    entity: &EntitySnapshot,
    (shown, on_water, fish, battle, live): (Vec2, bool, Option<Vec2>, &strikes::View<'_>, bool),
    works: CitizenAnim,
    throw: Option<strikes::Pose>,
    dt: f32,
) -> Option<worksite::Impact> {
    use shared::SignatureArt::{Churruca, Yamato};

    let previous_job = citizen.job.take();
    let looks = citizen.looks(art)?;
    let timing = if entity.combat.is_some() || citizen.attacks.active() {
        strikes::timing(citizen, looks.anim(CitizenAnim::Attack))
    } else {
        None
    };
    // Keep the ordinary strike counter current across promotion to guns.
    let ordinary = citizen
        .attacks
        .sample(battle, entity, citizen.kind, shown, on_water, timing);
    let mut pose = throw
        .filter(|_| !on_water && looks.anim(CitizenAnim::Attack).frames == siege::FRAMES)
        .unwrap_or(ordinary);
    if watercraft(citizen.kind) && looks.has(CitizenAnim::Attack) {
        pose = naval::broadside(
            citizen,
            looks.anim(CitizenAnim::Attack),
            battle,
            entity.id,
            shown,
            live,
            pose,
        );
    }
    let strikes::Pose {
        foe,
        struck,
        frame: attack_frame,
    } = pose;
    let directions = looks.directions;
    let step = shown - citizen.last_grid;
    citizen.last_grid = shown;
    let rowing = on_water && looks.has(CitizenAnim::Row);
    let opted = looks.shared_heading || rowing || watercraft(citizen.kind);
    let walk = opted.then(|| looks.anim(CitizenAnim::Walk));
    // Only a foot stride has a start pose and a settling step. A wheel
    // stops at any angle, and never turns on a crossing by boat.
    let stride = walk
        .filter(|sheet| !sheet.rolling)
        .and_then(|sheet| sheet.stride);
    let roll = walk
        .filter(|sheet| sheet.rolling && !on_water)
        .and_then(|sheet| sheet.stride);
    let sample = if opted {
        locomotion::classify_travel(step, dt)
    } else {
        locomotion::Travel::Still
    };
    let stepping = matches!(sample, locomotion::Travel::Moved { .. });
    let last_heading = citizen.heading;
    if opted {
        let turn = roll.and_then(|stride| {
            let reverse = foe.is_some_and(|target| step.dot(target - shown) < 0.);
            locomotion::roll(citizen.gait, stride, sample, reverse)
        });
        if let Some((phase, heading)) = turn {
            citizen.gait = phase;
            citizen.heading = locomotion::accept_heading(citizen.heading, heading);
        } else if let locomotion::Travel::Moved { heading, .. } = sample {
            citizen.heading = locomotion::accept_heading(citizen.heading, heading);
        } else if dt > 0.0 {
            if let (None, Some([x, z])) = (foe, entity.facing) {
                aim(citizen, Vec2::new(x, z));
            }
        }
    } else {
        if step.length_squared() > 1e-8 {
            citizen.still_for = 0.0;
            citizen.direction = direction_index(step, directions);
        } else {
            citizen.still_for += dt;
        }
        if let (false, None, Some([x, z])) = (citizen.still_for < 0.15, foe, entity.facing) {
            citizen.direction = direction_index(Vec2::new(x, z), directions);
        }
    }
    // Bridge small gaps between snapshots on clock-driven walks
    // and when deciding whether a skirmisher has come to a stop.
    let mounted = citizen.kind == UnitType::MountedArcher && !on_water;
    if rowing && !stepping && citizen.anim != CitizenAnim::Row {
        // A passenger first seen at rest starts with the oars up.
        citizen.still_for = 1.;
    } else if opted && (stride.is_none() || rowing || mounted) && dt > 0. {
        citizen.still_for = if stepping { 0. } else { citizen.still_for + dt };
    }
    // Only clock-driven walks use a smoothed speed.
    let clock_walk = walk.is_none_or(|sheet| sheet.stride.is_none());
    if clock_walk && dt > 0.0 {
        let observed = step.length() / dt;
        citizen.pace += (observed - citizen.pace) * (1.0 - (-dt * 8.0).exp());
    }
    let moving = citizen.still_for < 0.15;

    let firing =
        mounted && land_motion::mounted_firing(citizen, &pose, looks.anim(CitizenAnim::Attack), dt);
    let ride = if mounted && !firing && walk.is_some_and(|sheet| sheet.here) {
        foe.and_then(|enemy| land_motion::mounted_step(citizen, sample, step.dot(enemy - shown)))
    } else {
        None
    };
    let state = entity.citizen.as_ref();
    // Keep the armoured car braced through both muzzle flashes. Once it
    // starts reversing, keep the same wheel pose across brief gaps.
    let rolling = roll.is_some() && (stepping || moving && citizen.anim == CitizenAnim::Walk);
    let incoming = if stepping {
        citizen.heading
    } else {
        last_heading
    };
    let mut anim = match citizen.kind {
        _ if firing && !struck && citizen.look == UnitLook::Era(4) => {
            citizen.heading = last_heading;
            CitizenAnim::Attack
        }
        _ if rolling && !struck && !firing => CitizenAnim::Walk,
        // A citizen puts the work tool down to defend the town.
        // Only armed ships with their own clip fire afloat.
        _ if foe.is_some()
            && (!on_water || (watercraft(citizen.kind) && looks.has(CitizenAnim::Attack))) =>
        {
            if let Some(foe) = foe {
                if opted {
                    aim(citizen, foe - shown);
                } else {
                    citizen.direction = direction_index(foe - shown, directions);
                }
            }
            if ride.is_some() {
                CitizenAnim::Walk
            } else if looks.has(CitizenAnim::Attack) {
                CitizenAnim::Attack
            } else {
                CitizenAnim::Idle
            }
        }
        // Boats sail, and a fishing boat at its site casts its nets. A heavy
        // warship sails and idles like a warship.
        kind if watercraft(kind) => {
            if let Some(fish) = fish {
                if opted {
                    aim(citizen, fish - shown);
                } else {
                    citizen.direction = direction_index(fish - shown, directions);
                }
                CitizenAnim::Fish
            } else if moving {
                CitizenAnim::Sail
            } else {
                CitizenAnim::Idle
            }
        }
        // On the water, a land unit rows its little boat.
        _ if rowing => CitizenAnim::Row,
        _ => {
            let builds = builder_anim(entity.id, state.and_then(|c| c.building));
            if opted {
                if let Some(citizen_state) = state {
                    if matches!(
                        citizen_state.activity,
                        shared::CitizenActivity::Building | shared::CitizenActivity::Working
                    ) {
                        if let Some([x, z]) = citizen_state.facing {
                            aim(citizen, Vec2::new(x, z) - shown);
                        }
                    }
                }
                // The sheet's row is chosen from the shared heading afterwards.
                let mut ignored = 0;
                citizen_anim(
                    state,
                    &mut ignored,
                    shown,
                    directions,
                    if stride.is_some() { stepping } else { moving },
                    stride.is_some(),
                    (builds, works),
                )
            } else {
                citizen_anim(
                    state,
                    &mut citizen.direction,
                    shown,
                    directions,
                    moving,
                    false,
                    (builds, works),
                )
            }
        }
    };
    let observed = citizen.kind == UnitType::Citizen
        && citizen.work_entry.observe(
            live && !on_water
                && foe.is_none()
                && !citizen.held
                && sample != locomotion::Travel::Discontinuity
                && looks.anim(citizen.anim).here,
        );
    let mut ready = None;
    if let (Some(stride), Some(walk)) = (stride, walk) {
        let arrival = if observed {
            citizen.work_entry.approach(citizen.anim, anim, state)
        } else {
            None
        };
        if let Some(distance) = ride {
            citizen.gait = (citizen.gait + distance / stride).rem_euclid(1.);
            citizen.settle = 0.;
        } else if matches!(anim, CitizenAnim::Walk | CitizenAnim::Idle) || arrival.is_some() {
            // Depart from the foot that was down on the last stop.
            let tick = if stepping && citizen.anim != CitizenAnim::Walk {
                locomotion::start_stride(citizen.gait)
            } else {
                // A worker catching up after standing takes a longer step.
                let travel = if observed
                    && citizen.anim == CitizenAnim::Walk
                    && citizen.stance != Vec2::ZERO
                {
                    let released = work_entry::release(citizen.stance, dt);
                    locomotion::classify_travel(step + released - citizen.stance, dt)
                } else {
                    sample
                };
                locomotion::tick_stride(
                    citizen.gait,
                    citizen.settle,
                    travel,
                    dt,
                    walk.frames,
                    stride,
                )
            };
            citizen.gait = tick.phase;
            citizen.settle = tick.settle;
            let feet = match tick.gait {
                locomotion::Gait::Cycle | locomotion::Gait::Settle => CitizenAnim::Walk,
                locomotion::Gait::Rest => CitizenAnim::Idle,
                // A pause or a jump keeps the walk that was already playing.
                locomotion::Gait::Hold if citizen.anim == CitizenAnim::Walk => CitizenAnim::Walk,
                locomotion::Gait::Hold if arrival.is_some() => citizen.anim,
                locomotion::Gait::Hold => anim,
            };
            if arrival.is_some_and(|turn| {
                turn.face(entity.id, incoming, &mut citizen.heading, tick.gait, dt)
            }) {
                ready = work_entry::ready(anim, entity.id, citizen.look, looks);
            } else {
                anim = feet;
            }
        } else {
            citizen.settle = 0.0;
            // The walk is over. Remember which foot was down, and don't
            // finish a step after the unit has started something else.
            if citizen.anim == CitizenAnim::Walk {
                citizen.gait = locomotion::nearest_plant(citizen.gait);
            }
        }
    }

    let transition = if observed {
        work_transition(citizen.anim, anim, citizen.clock, dt, looks).or(ready)
    } else {
        None
    };
    let rising = matches!(anim, CitizenAnim::Idle | CitizenAnim::Walk)
        && matches!(
            transition,
            Some((CitizenAnim::Kneel | CitizenAnim::DrillKneel, _))
        );
    if rising {
        // Keep the knee and tool on the ground until the worker can step.
        // The order is already taking effect in the simulation.
        citizen.heading = last_heading;
        citizen.stance = (citizen.stance - step).clamp_length_max(0.5);
    }
    let (anim, fixed_clock) = if let Some((pose, clock)) = transition {
        (pose, Some(clock))
    } else if anim == CitizenAnim::Attack {
        combat_motion::gun_pose(citizen, looks, struck, live, dt)
    } else {
        (anim, None)
    };
    let sheet = looks.shown(anim);
    // A missing sheet can temporarily borrow another animation. Never run
    // the axe choreography on that stand-in, or on the later eras' saws.
    let axe = anim == CitizenAnim::Chop && sheet.frames == AXE_POSES;
    let cutting =
        axe && foe.is_none() && state.is_some_and(|c| c.activity == CitizenActivity::Working);
    let from_kneel = matches!(citizen.anim, CitizenAnim::Kneel | CitizenAnim::DrillKneel)
        && matches!(anim, CitizenAnim::Saw | CitizenAnim::Mine);
    let entered = anim != citizen.anim || (struck && anim == CitizenAnim::Attack);
    if entered {
        citizen.anim = anim;
        if from_kneel {
            // The end of the descent is the first pose of the work loop.
            citizen.clock = 0.0;
        } else if opted && (phased_beat(anim) || (anim == CitizenAnim::Walk && clock_walk)) {
            let frames = if cutting { AXE_CYCLE } else { sheet.frames };
            let period = frames as f32 / sheet.fps.max(f32::MIN_POSITIVE);
            citizen.clock = locomotion::beat_offset(entity.id.0, period);
        } else if anim == CitizenAnim::Attack && !struck && citizen.kind.is_land_military() {
            // Back in reach but still reloading. Hold the planted pose
            // instead of showing an extra swing or muzzle flash.
            citizen.clock = sheet.frames as f32 / sheet.fps.max(f32::MIN_POSITIVE);
        } else if !(anim == CitizenAnim::Walk && sheet.stride.is_some()) {
            citizen.clock = 0.0;
        }
    }
    // A rolling sheet may also stand in for a late attack sheet. Keep
    // the shot's clock, but never let it spin the wheels.
    let wheel = sheet
        .rolling
        .then(|| locomotion::rolling_frame(citizen.gait, sheet.frames));
    let before = citizen.clock;
    // A borrowed land clip must keep its own timing and anchor.
    let row = anim == CitizenAnim::Row && looks.anim(anim).here;
    let frame = if let Some(clock) = fixed_clock {
        citizen.clock = clock;
        wheel.unwrap_or_else(|| ((clock * sheet.fps) as usize).min(sheet.frames - 1))
    } else if let Some(frame) = wheel {
        frame
    } else if from_kneel {
        0
    } else if let Some(attack) =
        attack_frame.filter(|_| anim == CitizenAnim::Attack && looks.anim(CitizenAnim::Attack).here)
    {
        attack
    } else if anim == CitizenAnim::Idle
        && watercraft(citizen.kind)
        && !looks.anim(anim).here
        && looks.anim(CitizenAnim::Sail).here
    {
        // A ship may have only its sailing sheet while its idle downloads.
        sheet.frames * 3 / 4
    } else if row {
        naval::stroke(&mut citizen.clock, sheet, citizen.still_for, dt)
    } else if cutting {
        citizen.clock += dt;
        axe_pose((citizen.clock * sheet.fps) as usize)
    } else if anim == CitizenAnim::Walk && sheet.stride.is_some() {
        locomotion::frame_in_cycle(citizen.gait, sheet.frames)
    } else if let Some(distance) = ride {
        // The Armoured Car uses a clock clip. Run its wheel cycle at
        // the authored travel rate, wrapping in either direction.
        let period = sheet.frames as f32 / sheet.fps;
        citizen.clock = (citizen.clock + distance / WALK_CYCLE_SPEED).rem_euclid(period);
        (citizen.clock * sheet.fps) as usize % sheet.frames
    } else {
        citizen.clock += match anim {
            CitizenAnim::Walk => dt * (citizen.pace / WALK_CYCLE_SPEED).clamp(0.45, 3.0),
            _ => dt,
        };
        let played = (citizen.clock * sheet.fps) as usize;
        // One blow plays once and holds its last frame until the next.
        if anim == CitizenAnim::Attack {
            played.min(sheet.frames - 1)
        } else if anim == CitizenAnim::Idle && foe.is_none() && !on_water && looks.anim(anim).here {
            idle::frame(citizen, entity, sheet)
        } else {
            played % sheet.frames
        }
    };
    // A slow display can jump straight from pose one to three. Show
    // the second muzzle flash once without delaying the rest of the clip.
    let frame = if anim == CitizenAnim::Attack
        && !entered
        && live
        && looks.anim(anim).here
        && frame > 2
        && before * sheet.fps < 2.
        && matches!(
            (citizen.kind, citizen.look),
            (UnitType::MountedArcher, UnitLook::Era(4))
                | (_, UnitLook::Signature(Yamato | Churruca))
        ) {
        2
    } else {
        frame
    };
    if opted {
        // Never ease a weapon away from its target or rotate through an
        // unseen journey after a correction, seek or missing sheet.
        let pivot = live
            && !citizen.held
            && sheet.here
            && sample != locomotion::Travel::Discontinuity
            && foe.is_none()
            && !struck
            && matches!(anim, CitizenAnim::Walk | CitizenAnim::Idle)
            && (citizen.kind.is_land_military() || citizen.kind == UnitType::Scout);
        face_sheet(citizen, sheet.directions, dt, pivot);
    }
    if citizen.kind == UnitType::Scout {
        citizen.stance = if anim == CitizenAnim::Walk && citizen.settle == 0. && sheet.here {
            land_motion::scout_stance(citizen.gait, citizen.displayed_heading(), sheet)
        } else {
            Vec2::ZERO
        };
    } else if cutting && sheet.here {
        let stance = state
            .and_then(|c| c.facing)
            .map(|tree| axe_stance(Vec2::from(tree) - shown, citizen.displayed_heading()))
            .unwrap_or_default();
        citizen.stance = citizen.stance.move_towards(stance, 2.5 * dt);
    } else if !rising && citizen.stance != Vec2::ZERO {
        citizen.stance = work_entry::release(citizen.stance, dt);
    }
    // Rather the last frame of an old look than none of the new one.
    citizen.held = !sheet.here && art.can_draw_from(&sprite.image);
    if !citizen.held {
        let lift = if row {
            naval::lift(citizen.still_for, entity.id.0)
        } else {
            0.
        };
        show_frame(sprite, anchor, sheet, citizen.direction, frame, lift);
    }
    if !live || on_water || foe.is_some() || sample == locomotion::Travel::Discontinuity {
        return None;
    }
    let job = worksite::Job::shown(citizen, entity, looks, battle)?;
    citizen.job = Some(job);
    if previous_job != Some(job) || fixed_clock.is_some() || dt <= 0. {
        return None;
    }
    job.impact(
        (before * sheet.fps) as usize,
        (citizen.clock * sheet.fps) as usize,
    )
}

// tools/art/blender/woodcutting.py bakes both loops from the same contact
// pose. Play three full swings before the short clearing cut, offset per worker.
const SHOULDER: usize = 16;
const DOUBLE_CUT: usize = 24;
const AXE_POSES: usize = SHOULDER + DOUBLE_CUT;
const DOUBLE_START: usize = 3 * SHOULDER;
const AXE_CYCLE: usize = DOUBLE_START + DOUBLE_CUT;

/// Work slots are on a half-tile grid around a square obstacle. The baked
/// blade reaches 0.86 tiles forward and 0.08 to the side. Plant the feet
/// relative to the trunk and the actual eight-way pose, within one grid step.
fn axe_stance(tree: Vec2, heading: f32) -> Vec2 {
    let forward = Vec2::from_angle(heading);
    let mut reach = forward * 0.92 - forward.perp() * 0.08;
    if (forward.x + forward.y).abs() < 0.01 {
        // Side-on, keep the blade on the near side of the tree's foliage.
        reach = forward * 0.92 + Vec2::splat(0.05);
    }
    (tree - reach).clamp_length_max(0.5)
}

fn axe_pose(played: usize) -> usize {
    let phase = played % AXE_CYCLE;
    if phase < DOUBLE_START {
        phase % SHOULDER
    } else {
        SHOULDER + phase - DOUBLE_START
    }
}

/// Check crossings, not equality. A slow frame may skip the impact pose and
/// a fast one may draw it several times. The double take includes the low hit.
fn axe_impact(before: usize, after: usize) -> Option<Cue> {
    let phase = after % AXE_CYCLE;
    let since = if phase < DOUBLE_START {
        phase % SHOULDER
    } else {
        phase - DOUBLE_START
    };
    if after.saturating_sub(before) <= since {
        return None;
    }
    Some(if phase < DOUBLE_START {
        Cue::Chop
    } else {
        Cue::DoubleChop
    })
}

/// Point `citizen` at `v`, ignoring a wobble and a vector with no direction.
fn aim(citizen: &mut CitizenVisual, v: Vec2) {
    if let Some(heading) = locomotion::heading_of(v) {
        citizen.heading = locomotion::accept_heading(citizen.heading, heading);
    }
}

/// Quantise the shared heading into `directions` rows. A change of row
/// count snaps to the nearest new heading; the same count holds its sector
/// until the heading has crossed the boundary.
fn face_sheet(citizen: &mut CitizenVisual, directions: usize, dt: f32, pivot: bool) {
    let directions = directions.max(1);
    // A ship with a firing clip still aims its guns on the strike frame.
    let heading = if citizen.afloat() && citizen.anim != CitizenAnim::Attack {
        naval::turn(citizen.turn_heading, citizen.heading, directions, dt)
    } else if pivot {
        land_motion::turn(citizen, dt)
    } else {
        citizen.heading
    };
    citizen.turn_heading = heading;
    citizen.direction = if citizen.bins == directions {
        locomotion::direction_held(heading, directions, citizen.direction)
    } else if heading.is_finite() {
        // The angle, not the old row: an odd sixteenth survives a stop on
        // an eight-direction idle sheet.
        locomotion::direction_of(heading, directions)
    } else {
        locomotion::map_direction(citizen.direction, citizen.bins.max(1), directions)
    };
    citizen.bins = directions;
}

/// Draw one cell of `sheet`. The team layer and the silhouette copy this
/// sprite, so the three stay on the same cell.
/// Keep Bevy's change detection on the live unit until an assignment below.
/// Borrowing its sprite as `&mut Sprite` would mark even a held frame changed.
fn show_frame(
    mut sprite: impl std::ops::DerefMut<Target = Sprite>,
    mut anchor: impl std::ops::DerefMut<Target = Anchor>,
    sheet: &crate::render::SheetAnim,
    direction: usize,
    frame: usize,
    lift: f32,
) {
    if sprite.image != sheet.layers.base {
        sprite.image = sheet.layers.base.clone();
    }
    // Each animation's frames are their own size, with their own anchor.
    if sprite.custom_size != Some(sheet.size) {
        sprite.custom_size = Some(sheet.size);
    }
    let mut pivot = sheet.anchor;
    if lift != 0. {
        pivot.0.y -= lift / sheet.size.y;
    }
    if *anchor != pivot {
        *anchor = pivot;
    }
    let index = crate::render::atlas_index(direction, frame, sheet.frames, sheet.directions);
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

/// Vary the warmth and value of the baked coat. The team layer is independent.
fn mount_tint(kind: UnitType, era: u8, id: EntityId) -> Color {
    if era < 4 && matches!(kind, UnitType::Cavalry | UnitType::MountedArcher) {
        match (locomotion::beat_offset(id.0, 4.) as u8) % 4 {
            0 => Color::srgb(0.67, 0.65, 0.67),
            1 => Color::srgb(1.0, 0.86, 0.74),
            2 => Color::srgb(0.81, 0.84, 0.91),
            _ => Color::WHITE,
        }
    } else {
        Color::WHITE
    }
}

/// A fight, boarding order or new job interrupts standing up. A
/// cancelled descent retraces only the poses that were actually played.
fn work_transition(
    previous: CitizenAnim,
    requested: CitizenAnim,
    clock: f32,
    dt: f32,
    looks: &crate::render::CitizenArt,
) -> Option<(CitizenAnim, f32)> {
    use CitizenAnim::{DrillKneel, Idle, Kneel, Mine, Saw, Walk};
    if previous == requested {
        return None;
    }
    let clip = match (requested, previous) {
        (Saw, _) | (Idle | Walk, Saw | Kneel) => Kneel,
        (Mine, _) | (Idle | Walk, Mine | DrillKneel) => DrillKneel,
        _ => return None,
    };
    // Only the Industrial miner uses the kneeling drill. Skip missing
    // transitions rather than playing an unrelated fallback backwards.
    if !looks.has(clip) || !looks.anim(clip).here {
        return None;
    }
    let sheet = looks.anim(clip);
    let duration = sheet.frames as f32 / sheet.fps;
    let current = (previous == clip).then_some(clock);
    // On a move, get off the knee in a sixth of a second. A worker
    // stopping at the site can take the full third of a second.
    let dt = if requested == Walk { dt * 2. } else { dt };
    let time = kneel_time(current, matches!(requested, Idle | Walk), dt, duration)?;
    Some((clip, time))
}

fn kneel_time(current: Option<f32>, standing_up: bool, dt: f32, duration: f32) -> Option<f32> {
    if standing_up {
        let next = current.unwrap_or(duration) - dt;
        (next > 0.).then_some(next)
    } else {
        let next = current.map_or(0., |elapsed| elapsed + dt);
        (next < duration).then_some(next)
    }
}

/// Idle and work loops. Neighbours start at different points of the same
/// cycle. Movement and confirmed attacks choose their own start phase.
fn phased_beat(anim: CitizenAnim) -> bool {
    matches!(
        anim,
        CitizenAnim::Idle
            | CitizenAnim::Chop
            | CitizenAnim::Mine
            | CitizenAnim::Sow
            | CitizenAnim::Reap
            | CitizenAnim::Saw
            | CitizenAnim::Service
            | CitizenAnim::Hammer
    )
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

/// Pick the job from the resource. A farm also depends on its crop stage.
fn work_anim(resource: Option<ResourceType>, stage: Option<FarmStage>) -> CitizenAnim {
    match resource {
        Some(ResourceType::Food) if stage == Some(FarmStage::Ripe) => CitizenAnim::Reap,
        Some(ResourceType::Food) => CitizenAnim::Sow,
        Some(ResourceType::Stone | ResourceType::Gold) => CitizenAnim::Mine,
        Some(ResourceType::Oil) => CitizenAnim::Service,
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
/// `plant_when_still` makes a stride walk stand once travel has stopped,
/// instead of marching in place on the way to a site.
fn citizen_anim(
    state: Option<&shared::CitizenState>,
    direction: &mut usize,
    shown: Vec2,
    directions: usize,
    moving: bool,
    plant_when_still: bool,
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
        Some(CitizenActivity::ToSite | CitizenActivity::ToWork | CitizenActivity::ToShelter)
            if plant_when_still && !moving =>
        {
            CitizenAnim::Idle
        }
        Some(CitizenActivity::ToSite | CitizenActivity::ToWork | CitizenActivity::ToShelter) => {
            CitizenAnim::Walk
        }
        // Plain move orders: snapshots arrive at the sim rate, so a frame or
        // two without movement is normal while walking.
        Some(CitizenActivity::Idle) | None if moving => CitizenAnim::Walk,
        Some(CitizenActivity::Idle | CitizenActivity::Sheltered) | None => CitizenAnim::Idle,
    }
}

/// Facing index for a grid-space vector: 0 = +x, counter-clockwise toward +z,
/// in equal steps. Matches the order the art pipeline renders in.
fn direction_index(v: Vec2, directions: usize) -> usize {
    locomotion::direction_index(v, directions)
}

#[allow(clippy::too_many_arguments)]
fn spawn_visual(
    commands: &mut Commands,
    art: Option<&ArtAssets>,
    entity: &EntitySnapshot,
    grid: Vec2,
    screen: Vec2,
    footprint_tiles: Option<u32>,
    culture: Culture,
    biome: shared::Biome,
    waterside: Option<shared::Side>,
    era: u8,
    look: UnitLook,
    building_variant: Option<&'static str>,
    revealed: bool,
    body_alpha: f32,
    site: Site,
    season: f32,
    ring_tint: Option<Color>,
    after_seek: bool,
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
        // Its planes are put on by `aircraft::make_planes`.
        EntityType::Unit(_) if entity.air.is_some() => None,
        EntityType::Unit(unit) if !camped => {
            art.and_then(|art| Some((unit, art.unit(unit, culture, look)?)))
        }
        _ => None,
    };
    let farm = entity.entity_type == EntityType::Building(BuildingType::Farm);
    let static_art = art.and_then(|art| match (entity.entity_type, waterside) {
        (EntityType::Building(BuildingType::Dockyard), Some(side)) => {
            art.dockyard(side, culture, era)
        }
        (
            EntityType::Building(
                BuildingType::Gate | BuildingType::TownCenter | BuildingType::MissileSilo,
            ),
            _,
        ) => building_variant
            .and_then(|name| art.cultured_sprite(name, culture, era))
            .or_else(|| art.for_entity(entity.entity_type, entity.id, culture, biome, era)),
        (EntityType::Building(BuildingType::Wall), _) => {
            art.cultured_sprite("wall_post", culture, era)
        }
        // Without its gun, which turns (`render::activity`).
        (EntityType::Building(BuildingType::AntiAirGun), _) => {
            art.cultured_sprite("anti_air_gun_pit", culture, era)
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
        let sheet = looks.shown(CitizenAnim::Idle);
        let bins = sheet.directions.max(1);
        let facing = locomotion::map_direction(6, 8, bins);
        let heading = locomotion::heading_from_index(facing, bins);
        // Spawning in Idle never runs the normal clip-change branch.
        let clock = if looks.shared_heading {
            locomotion::beat_offset(entity.id.0, sheet.frames as f32 / sheet.fps)
        } else {
            0.0
        };
        let frame = if sheet.rolling {
            0
        } else {
            (clock * sheet.fps) as usize
        };
        footprint = looks.footprint;
        let root_sprite = Sprite {
            color: mount_tint(kind, era, entity.id),
            image: sheet.layers.base.clone(),
            texture_atlas: Some(TextureAtlas {
                layout: sheet.layout.clone(),
                index: crate::render::atlas_index(facing, frame, sheet.frames, bins),
            }),
            custom_size: Some(sheet.size),
            ..default()
        };
        let root = commands
            .spawn((
                SimVisual {
                    sim_id: entity.id,
                    kind: entity.entity_type,
                    revealed,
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
                    heading,
                    turn_heading: heading,
                    bins,
                    gait: if looks.anim(CitizenAnim::Walk).rolling {
                        0.
                    } else {
                        locomotion::lead_foot(entity.id.0)
                    },
                    settle: 0.0,
                    work_entry: default(),
                    job: None,
                    clock,
                    last_grid: grid,
                    doorstep: Vec2::ZERO,
                    stance: Vec2::ZERO,
                    still_for: 1.0,
                    pace: 0.0,
                    culture,
                    look,
                    next_look: None,
                    held: false,
                    attacks: strikes::Playback::new(entity.combat, after_seek),
                    reaction: combat_motion::Reaction::new(entity.health.filter(|_| revealed)),
                },
                root_sprite.clone(),
                sheet.anchor,
                Transform::from_translation(position),
            ))
            .id();
        with_team_layer(
            commands,
            root,
            &root_sprite,
            &sheet.layers.team,
            sheet.anchor,
        );
        if let Some(image) = sheet.layers.silhouette.clone() {
            silhouette = Some(
                commands
                    .spawn((
                        Silhouette {
                            unit: root,
                            detail: [None; 2],
                            tint: silhouette_tint(entity.owner),
                        },
                        Sprite {
                            image,
                            ..root_sprite.clone()
                        },
                        sheet.anchor,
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
        let root_sprite = Sprite {
            image: sprite.layers.base.clone(),
            custom_size: Some(size),
            color: Color::WHITE.with_alpha(body_alpha),
            ..default()
        };
        let spawned = commands.spawn((
            SimVisual {
                sim_id: entity.id,
                kind: entity.entity_type,
                revealed,
                // The subject itself, not its shadow, when the art says
                // where that is.
                pick: sprite
                    .pick
                    .unwrap_or_else(|| sprite_pick_rect(sprite.size, sprite.anchor)),
                occludes: building_occludes(entity.entity_type, body_alpha),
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
        if matches!(entity.entity_type, EntityType::Building(_)) {
            if let Some(tiles) = footprint_tiles {
                commands
                    .entity(root)
                    .insert(destruction::Structure::new(tiles));
            }
            if let Some(activity) = crate::render::activity::Activity::for_sprite(&root_sprite) {
                commands.entity(root).insert(activity);
            }
        }
        if entity.entity_type == EntityType::Building(BuildingType::University) {
            commands.entity(root).with_child((
                Classroom(0),
                Sprite::default(),
                Anchor::CENTER,
                Transform::from_xyz(0., 0., 0.00002),
                Visibility::Hidden,
            ));
        }
        if entity.entity_type == EntityType::Building(BuildingType::Airfield) {
            crate::aircraft::Apron::lay(commands, root, entity.owner);
        }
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
                .insert(FarmCrops::new(culture, era, season))
                .add_child(fade);
        }
        (root, top)
    } else if entity.air.is_some() {
        crate::aircraft::spawn_root(commands, entity, revealed, position)
    } else {
        // No art yet (soldiers): a team-coloured placeholder block.
        let size = Vec2::new(26.0, 44.0);
        let root = commands
            .spawn((
                SimVisual {
                    sim_id: entity.id,
                    kind: entity.entity_type,
                    revealed,
                    pick: sprite_pick_rect(size, Anchor::BOTTOM_CENTER),
                    occludes: false,
                },
                Sprite {
                    color: placeholder_color(entity.owner).with_alpha(body_alpha),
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
    let mut ring_sprite = match (square, art.and_then(|art| art.sprite("selection_ring"))) {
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
    let visibility = if let Some(tint) = ring_tint {
        ring_sprite.color = tint;
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    let ring = commands
        .spawn((
            SelectionRing,
            ring_sprite,
            Transform::from_translation(screen.extend(layers::GROUND_DECAL)),
            visibility,
        ))
        .id();

    VisualLink {
        root,
        ring,
        footprint,
        bar: entity.health.map(|_| (footprint * 0.7).clamp(28.0, 90.0)),
        site,
        bar_height: top + 6.0,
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
        // Aircraft fall (`aircraft::bring_down`).
        fades: entity.air.is_none()
            && matches!(
                entity.entity_type,
                EntityType::Unit(_) | EntityType::Building(_)
            ),
        building_variant,
        building_view: None,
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
fn despawn_link(
    commands: &mut Commands,
    id: EntityId,
    link: VisualLink,
    fade: bool,
    casualty: Option<casualties::Casualty>,
) {
    if fade {
        let mut root = commands.entity(link.root);
        root.remove::<(SimVisual, CitizenVisual)>();
        if let Some(unit) = casualty {
            root.insert(unit);
        } else if let Some(fall) = destruction::Falling::from_link(id, &link) {
            root.insert(fall);
        } else if matches!(link.kind, EntityType::Building(b) if b.is_wall()) {
            // A cancelled foundation leaves no post fading across the gap.
            root.despawn();
        } else {
            root.insert(Fading { left: FADE_SECONDS });
        }
    } else {
        commands.entity(link.root).despawn();
    }
    commands.entity(link.ring).despawn();
    for layer in link.site.entities() {
        if fade {
            commands.entity(layer).insert(Fading { left: FADE_SECONDS });
        } else {
            commands.entity(layer).despawn();
        }
    }
    if let Some(silhouette) = link.silhouette {
        commands.entity(silhouette).despawn();
    }
}

/// Decorative children of completed universities. They inherit fog and
/// never become selectable units. The simulation keeps the scholars inside.
#[derive(Component)]
pub(crate) struct Classroom(pub(crate) usize);

fn classroom_layer(building: &EntitySnapshot) -> Option<&'static str> {
    if building.construction.is_some() {
        return None;
    }
    let work = building.workplace.as_ref()?;
    let index = work.workers.min(work.slots).checked_sub(1)?;
    crate::render::CLASSROOMS.get(index as usize).copied()
}

fn seat_scholars(
    session: NonSend<SimSession>,
    art: Option<Res<ArtAssets>>,
    roots: Query<&SimVisual>,
    mut classes: Query<(
        &ChildOf,
        &mut Sprite,
        &mut Anchor,
        &mut Visibility,
        &mut Classroom,
    )>,
) {
    if classes.is_empty() {
        return;
    }
    let (Some(world), Some(art)) = (&session.current, art) else {
        return;
    };
    for (parent, mut sprite, mut anchor, mut visibility, mut class) in &mut classes {
        let look = (|| {
            let visual = roots.get(parent.parent()).ok()?;
            let i = world
                .entities
                .binary_search_by_key(&visual.sim_id.0, |e| e.id.0)
                .ok()?;
            let building = &world.entities[i];
            let layer = art.sprite(classroom_layer(building)?)?;
            let work = building.workplace.as_ref()?;
            Some((layer, work.workers.min(work.slots) as usize))
        })();
        if let Some((look, count)) = look {
            class.0 = count;
            if sprite.image != look.layers.base {
                sprite.image = look.layers.base.clone();
                sprite.custom_size = Some(look.size);
                *anchor = look.anchor;
            }
            visibility.set_if_neq(Visibility::Inherited);
        } else {
            class.0 = 0;
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

/// Fade the dead out, then remove them.
pub(crate) fn fade_the_dead(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    mut fading: Query<
        (Entity, &mut Fading, &mut Sprite, Option<&Children>),
        Without<crate::arrows::AwaitStone>,
    >,
    mut layers: Query<&mut Sprite, Without<Fading>>,
) {
    // Outside a replay, cancelled sites still clear with the menu open.
    let dt = if session.watching() {
        effect_step(state.get(), &session, time.delta_secs())
    } else {
        time.delta_secs()
    };
    let replaced = session.watching() && !snapshots_advanced(&session);
    for (entity, mut fade, mut sprite, children) in fading.iter_mut() {
        let remaining = fade.left;
        fade.left -= dt;
        if replaced || fade.left <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        // A cancelled site may already be translucent. Fade each layer
        // from its last opacity without flashing the finished building.
        let ratio = fade.left / remaining;
        let fade_layer = |sprite: &mut Sprite| {
            sprite.color.set_alpha(sprite.color.alpha() * ratio);
        };
        fade_layer(&mut sprite);
        for child in children.into_iter().flatten() {
            if let Ok(mut layer) = layers.get_mut(*child) {
                fade_layer(&mut layer);
            }
        }
    }
}

/// Snapshot entities are sorted by id, so this is a binary search.
pub(crate) fn entity_of(snapshot: &shared::WorldSnapshot, id: EntityId) -> Option<&EntitySnapshot> {
    let index = snapshot
        .entities
        .binary_search_by_key(&id.0, |entity| entity.id.0)
        .ok()?;
    Some(&snapshot.entities[index])
}

fn grid_of(snapshot: &shared::WorldSnapshot, id: EntityId) -> Option<Vec2> {
    let entity = entity_of(snapshot, id)?;
    Some(Vec2::new(entity.position[0], entity.position[2]))
}

fn health_ratio(entity: &EntitySnapshot) -> f32 {
    match entity.health {
        Some((current, max)) if max > 0 => current as f32 / max as f32,
        _ => 1.0,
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
/// (so the oil well built over a seep covers it), aircraft over everything,
/// and the rest by [`depth`].
fn object_depth(kind: EntityType, grid: Vec2) -> f32 {
    if kind == EntityType::Unit(UnitType::Squadron) {
        layers::AIRCRAFT - (grid.x + grid.y) * 1e-5
    } else if matches!(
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
        EntityType::Unit(UnitType::Squadron) => 110.0,
        EntityType::Unit(_) => 40.0,
        EntityType::Building(BuildingType::TownCenter) => 250.0,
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

/// The silhouette test samples the finished sprite. Do not outline a
/// unit through empty air above the foundation. Wall pieces keep their
/// original rule even where an opaque wall ribbon replaces a hidden post.
fn building_occludes(kind: EntityType, body_alpha: f32) -> bool {
    occludes(kind) && (body_alpha >= 0.5 || matches!(kind, EntityType::Building(b) if b.is_wall()))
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
    fn a_bump_keeps_the_attack_pose_but_a_new_target_or_order_drops_it() {
        let id = EntityId(5);
        let fighting = |target, in_range| {
            Some(shared::CombatState {
                target,
                strikes: 1,
                in_range,
            })
        };
        let mut contact = None;
        let mut pose = |combat, tick, hold| attack_pose(&mut contact, combat, tick, hold);
        assert_eq!(pose(fighting(id, false), 9, true), None);
        assert_eq!(pose(fighting(id, true), 10, true), Some(id));
        assert_eq!(pose(fighting(id, false), 13, true), Some(id));
        assert_eq!(pose(fighting(id, false), 14, true), None);
        assert_eq!(pose(fighting(id, true), 16, true), Some(id));
        assert_eq!(pose(fighting(EntityId(6), false), 17, true), None);
        assert_eq!(pose(fighting(id, true), 18, true), Some(id));
        assert_eq!(pose(None, 19, true), None);
        assert_eq!(pose(fighting(id, false), 20, true), None);
        assert_eq!(pose(fighting(id, true), 21, false), Some(id));
        assert_eq!(pose(fighting(id, false), 22, false), None);
    }

    #[test]
    fn classroom_follows_occupancy_and_clears_on_ungarrison() {
        let mut university = crate::dev_capture::scene_piece(
            EntityId(4),
            PlayerId::PLAYER_1,
            EntityType::Building(BuildingType::University),
            0.,
            0.,
        );
        assert_eq!(classroom_layer(&university), None);
        university.workplace = Some(shared::WorkplaceState {
            resource: ResourceType::Knowledge,
            workers: 0,
            slots: 6,
            city_boost: 0,
            nodes: Vec::new(),
        });
        for count in [0, 1, 2, 3, 4, 5, 6, 0, 2] {
            university.workplace.as_mut().unwrap().workers = count;
            let layer = classroom_layer(&university);
            if count == 0 {
                assert_eq!(layer, None);
            } else {
                assert_eq!(layer.unwrap(), format!("university_class_{count}_asian"));
            }
        }
        university.construction = Some(0.75);
        assert_eq!(classroom_layer(&university), None);
    }

    #[test]
    fn an_unchanged_frame_keeps_the_sprite_and_anchor_change_ticks() {
        let mut world = World::new();
        let id = world.spawn(Sprite::default()).id();
        let mut parts = world.query::<(&mut Sprite, &mut Anchor)>();
        let mut sheet = crate::render::SheetAnim {
            layers: crate::render::Layered {
                base: default(),
                team: None,
                silhouette: None,
            },
            layout: default(),
            frames: 6,
            fps: 6.,
            size: Vec2::splat(42.),
            anchor: Anchor(Vec2::new(0.1, -0.2)),
            directions: 8,
            stride: None,
            rolling: false,
            here: true,
        };
        let mut draw = |sheet: &crate::render::SheetAnim, row, frame| {
            world.clear_trackers();
            let (mut sprite, mut anchor) = parts.get_mut(&mut world, id).unwrap();
            show_frame(sprite.reborrow(), anchor.reborrow(), sheet, row, frame, 0.);
            (sprite.is_changed(), anchor.is_changed())
        };
        assert_eq!(draw(&sheet, 1, 0), (true, true));
        assert_eq!(draw(&sheet, 1, 0), (false, false));
        assert_eq!(draw(&sheet, 1, 1), (true, false));
        assert_eq!(draw(&sheet, 2, 1), (true, false));
        sheet.anchor = Anchor::CENTER;
        assert_eq!(draw(&sheet, 2, 1), (false, true));
        sheet.size *= 2.;
        assert_eq!(draw(&sheet, 2, 1), (true, false));
        sheet.layers.base = Assets::<Image>::default().reserve_handle();
        assert_eq!(draw(&sheet, 2, 1), (true, false));
        sheet.layout = Assets::<TextureAtlasLayout>::default().reserve_handle();
        assert_eq!(draw(&sheet, 2, 1), (true, false));
        assert_eq!(draw(&sheet, 2, 1), (false, false));
    }

    #[test]
    fn heavy_warships_sail_like_warships() {
        assert!(watercraft(UnitType::HeavyWarship));
        assert!(watercraft(UnitType::Warship));
        assert!(watercraft(UnitType::FishingBoat));
        assert!(!watercraft(UnitType::Catapult));
        assert!(!watercraft(UnitType::Infantry));
    }

    #[test]
    fn only_things_that_stand_up_hide_units() {
        assert!(occludes(EntityType::Building(BuildingType::TownCenter)));
        assert!(occludes(EntityType::ResourceNode(ResourceType::Wood)));
        assert!(!occludes(EntityType::Building(BuildingType::Farm)));
        assert!(!occludes(EntityType::ResourceNode(ResourceType::Food)));
        assert!(!occludes(EntityType::Unit(UnitType::Citizen)));
    }

    #[test]
    fn a_gate_is_drawn_again_when_its_fitting_or_orientation_changes() {
        use crate::render::curved_walls::GateTowerKind;
        use crate::render::gate_tower_art;

        let bare_x = gate_tower_art(GateTowerKind::X, 1, false);
        let bare_ew = gate_tower_art(GateTowerKind::Ew, 1, false);
        let armed_ew = gate_tower_art(GateTowerKind::Ew, 2, true);
        assert_ne!(bare_x, bare_ew);
        assert_ne!(bare_ew, armed_ew);
        assert_eq!(bare_ew, "gate_small_ew");
        assert_eq!(armed_ew, "gate_small_ew_w2");
    }

    use super::*;

    #[test]
    fn static_wall_keeps_its_mesh_and_still_responds_to_selection_and_damage() {
        use crate::render::curved_walls::*;
        let (mut world, _, _) = node_world();
        {
            let mut session = world.non_send_mut::<SimSession>();
            let snapshot = session.current.as_mut().unwrap();
            let mut wall = snapshot
                .entities
                .iter()
                .find(|e| e.entity_type == EntityType::Building(BuildingType::TownCenter))
                .unwrap()
                .clone();
            wall.entity_type = EntityType::Building(BuildingType::Wall);
            wall.health = Some((500, 500));
            wall.owner = Some(PlayerId(1));
            snapshot.entities = (1..=3)
                .map(|id| {
                    wall.id = EntityId(id);
                    wall.position = [id as f32, 0.0, 0.0];
                    wall.clone()
                })
                .collect();
        }
        world.init_resource::<Time>();
        world.insert_resource(State::new(GameState::InGame));
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<CurvedWallMaterial>>();
        world.init_resource::<ShownBars>();
        world.init_resource::<CurvedWallNetwork>();
        world.init_resource::<DrawnCurvedWalls>();
        world.init_resource::<VisualMap>();
        world.init_resource::<PlayerCultures>();
        world.init_resource::<FarmStages>();
        world.init_resource::<crate::settings::Settings>();
        world.init_resource::<crate::input::InputState>();
        let mut setup = Schedule::default();
        setup.add_systems(setup_curved_wall_art);
        setup.run(&mut world);
        let mut schedule = Schedule::default();
        schedule.add_systems(
            (
                sync_curved_wall_network,
                sync_presentation,
                sync_curved_walls,
            )
                .chain(),
        );
        schedule.run(&mut world);
        schedule.run(&mut world);
        let link = world.resource::<VisualMap>().entities[&EntityId(2)];
        let mut parts = world.query::<(
            Entity,
            &ChildOf,
            &Mesh2d,
            &MeshMaterial2d<CurvedWallMaterial>,
        )>();
        let before: Vec<_> = parts
            .iter(&world)
            .map(|(entity, parent, mesh, mat)| (entity, parent.parent(), mesh.0.id(), mat.0.id()))
            .collect();
        assert!(before.iter().any(|(_, parent, ..)| *parent == link.root));
        world.clear_trackers();
        schedule.run(&mut world);
        assert_eq!(
            world
                .query_filtered::<Entity, Changed<Transform>>()
                .iter(&world)
                .count(),
            0
        );
        assert_eq!(
            world.get::<Visibility>(link.ring),
            Some(&Visibility::Hidden)
        );
        assert!(world.resource_mut::<ShownBars>().seen().is_empty());
        let over = world.get::<Transform>(link.root).unwrap().translation;
        let over = over.truncate() + Vec2::Y * link.bar_height;
        assert!(link.bar_height > 6.0);
        world
            .resource_mut::<SelectionState>()
            .selected
            .push(EntityId(2));
        schedule.run(&mut world);
        assert_eq!(
            world.get::<Visibility>(link.ring),
            Some(&Visibility::Visible)
        );
        assert_eq!(world.resource_mut::<ShownBars>().seen(), [(over, 1.0)]);
        world.resource_mut::<SelectionState>().selected.clear();
        {
            let mut session = world.non_send_mut::<SimSession>();
            let snapshot = session.current.as_mut().unwrap();
            snapshot.tick += 1;
            snapshot.entities[1].health = Some((200, 500));
        }
        schedule.run(&mut world);
        assert_eq!(
            world.get::<Visibility>(link.ring),
            Some(&Visibility::Hidden)
        );
        assert_eq!(world.resource_mut::<ShownBars>().seen(), [(over, 0.4)]);
        // Nothing about it changes, and its bar is still there.
        schedule.run(&mut world);
        assert_eq!(world.resource_mut::<ShownBars>().seen(), [(over, 0.4)]);
        for (child, parent, mesh, material) in before {
            assert_eq!(world.get::<Mesh2d>(child).unwrap().0.id(), mesh);
            let after = world
                .get::<MeshMaterial2d<CurvedWallMaterial>>(child)
                .unwrap();
            assert_eq!(after.0.id() != material, parent == link.root);
        }
    }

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
        world.insert_non_send(session);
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
            let session = world.non_send::<SimSession>();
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
    fn workplace_previews_recolour_nodes_as_their_claims_change() {
        let (mut world, mut schedule, nodes) = node_world();
        let colour = |world: &World, id| {
            let root = world.resource::<NodeVisuals>().roots[&id];
            world.get::<Sprite>(root).unwrap().color
        };
        schedule.run(&mut world);
        assert_eq!(nodes_in_view(&mut world).0.len(), nodes.len());

        for (building, resource, taken) in [
            (
                BuildingType::LumberCamp,
                ResourceType::Wood,
                TAKEN_TREE_TINT,
            ),
            (BuildingType::Mine, ResourceType::Stone, TAKEN_PEAK_TINT),
        ] {
            let mut nearby = nodes.iter().filter(|node| node.resource == resource);
            let a = nearby.next().unwrap().id;
            let b = nearby.next().unwrap().id;
            {
                let mut placement = world.resource_mut::<BuildingPlacementState>();
                placement.placing = Some(building);
                placement.claims = vec![a, b];
            }
            schedule.run(&mut world);
            assert_eq!(colour(&world, a), AVAILABLE_NODE_TINT);

            // A neighbour claims one node while the cursor stays put.
            {
                let mut placement = world.resource_mut::<BuildingPlacementState>();
                placement.claims = vec![b];
                placement.claimed_nearby = vec![a];
            }
            schedule.run(&mut world);
            assert_eq!(colour(&world, a), taken);
            assert_eq!(colour(&world, b), AVAILABLE_NODE_TINT);

            world.insert_resource(BuildingPlacementState::default());
            schedule.run(&mut world);
            assert_eq!(colour(&world, a), Color::WHITE);
            assert_eq!(colour(&world, b), Color::WHITE);
        }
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
        let anim = citizen_anim(
            Some(&building),
            &mut direction,
            Vec2::ZERO,
            8,
            false,
            false,
            tasks,
        );
        assert_eq!(anim, CitizenAnim::Hammer);
        // Turned to face the site.
        assert_eq!(direction, 0);
        let working = state(CitizenActivity::Working);
        let anim = citizen_anim(
            Some(&working),
            &mut direction,
            Vec2::ZERO,
            8,
            false,
            false,
            tasks,
        );
        assert_eq!(anim, CitizenAnim::Mine);
        let walking = state(CitizenActivity::ToSite);
        let anim = citizen_anim(
            Some(&walking),
            &mut direction,
            Vec2::ZERO,
            8,
            true,
            false,
            tasks,
        );
        assert_eq!(anim, CitizenAnim::Walk);
        // A stride walk stands when the sprite has stopped. A clock walk
        // keeps walking: snapshots skip a frame on the way to a site.
        let anim = citizen_anim(
            Some(&walking),
            &mut direction,
            Vec2::ZERO,
            8,
            false,
            false,
            tasks,
        );
        assert_eq!(anim, CitizenAnim::Walk);
        let anim = citizen_anim(
            Some(&walking),
            &mut direction,
            Vec2::ZERO,
            8,
            false,
            true,
            tasks,
        );
        assert_eq!(anim, CitizenAnim::Idle);
    }

    #[test]
    fn woodcutters_reach_the_trunk_from_grid_slots() {
        for direction in 0..8 {
            let heading = locomotion::heading_from_index(direction, 8);
            let forward = Vec2::from_angle(heading);
            for distance in [0.6, 0.9, 1.06, 1.4] {
                let tree = forward * distance;
                let feet = axe_stance(tree, heading);
                assert!(feet.length() <= 0.501);
                let blade = feet + forward * 0.86 - forward.perp() * 0.08;
                assert!(blade.distance(tree) < 0.17);
                if matches!(direction, 3 | 7) {
                    assert!(depth(feet) > depth(tree));
                }
            }
        }
    }

    #[test]
    fn woodcutters_repeat_three_shoulders_then_clear_the_notch() {
        let cycle = (0..16).cycle().take(48).chain(16..40);
        assert!((0..72).map(axe_pose).eq(cycle));
        assert_eq!(axe_pose(72), 0);
        let impacts: Vec<_> = (1..=72)
            .filter_map(|f| axe_impact(f - 1, f).map(|cue| (f, cue)))
            .collect();
        assert_eq!(
            impacts,
            [
                (16, Cue::Chop),
                (32, Cue::Chop),
                (48, Cue::DoubleChop),
                (72, Cue::Chop)
            ]
        );
        assert_eq!(axe_impact(47, 49), Some(Cue::DoubleChop));
        assert_eq!(axe_impact(48, 48), None);
        assert_eq!(axe_impact(57, 58), None);
        assert_eq!(axe_impact(71, 74), Some(Cue::Chop));
    }

    #[test]
    fn workers_use_the_tools_for_their_resource() {
        assert_eq!(
            work_anim(Some(ResourceType::Oil), None),
            CitizenAnim::Service
        );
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
