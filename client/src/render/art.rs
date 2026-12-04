//! Generated art: the manifest written by `tools/art/post.py` and the
//! texture handles it points at.
//!
//! The manifest (`assets/data/art.roe`) is embedded at compile time; images
//! load through Bevy's asset server so the browser fetches them over HTTP.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};

use bevy::asset::{LoadState, RenderAssetUsages, UntypedAssetId};
use bevy::ecs::system::NonSend;
use bevy::image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::sprite::Anchor;
use serde::Deserialize;
use shared::{
    Biome, BuildingType, Culture, EntityId, EntityType, PlayerId, ResourceType, Side, UnitType,
};

const MANIFEST: &str = include_str!("../../assets/data/art.roe");

#[derive(Deserialize)]
struct SpriteDef {
    path: String,
    size: (u32, u32),
    anchor: (f32, f32),
    /// Width of the ground contact in texture pixels (selection ring size).
    footprint: f32,
    /// The subject's own bounds in the image, its shadow left out, as
    /// (left, bottom, right, top) in texture pixels from the left and from
    /// the bottom: what a click picks.
    #[serde(default)]
    pick: Option<(f32, f32, f32, f32)>,
    /// Texture pixels per world pixel, where this sprite has fewer than the
    /// manifest's (the wonders, kept smaller to save texture memory).
    #[serde(default)]
    density: Option<f32>,
}

/// One animation's sheet: its frames, their size (each animation is
/// cropped to its own bounds) and where the ground point is in them.
#[derive(Deserialize)]
struct AnimDef {
    frames: u32,
    fps: f32,
    frame: (u32, u32),
    anchor: (f32, f32),
}

#[derive(Deserialize)]
struct CitizenDef {
    sheet: String,
    /// Whether each sheet has a `silhouette` layer (drawn when the citizen
    /// is behind something).
    #[serde(default)]
    silhouette: bool,
    /// Texture pixels per world pixel for these sheets, where it isn't the
    /// manifest's: a big unit's frames are shrunk to keep its sheets within
    /// the texture size WebGL2 guarantees.
    #[serde(default)]
    density: Option<f32>,
    footprint: f32,
    directions: u32,
    animations: HashMap<String, AnimDef>,
}

#[derive(Deserialize)]
struct TerrainDef {
    /// One seamless square texture per terrain layer (`grass`, `sand`,
    /// `water`), and optionally per layer in another biome
    /// (`grass_winter`, `water_desert`; see [`terrain_name`]).
    layers: HashMap<String, String>,
    /// Each texture repeats every `tiles` tiles along both grid axes.
    tiles: u32,
}

#[derive(Deserialize)]
struct Manifest {
    density: f32,
    sprites: HashMap<String, SpriteDef>,
    citizen: CitizenDef,
    /// Citizen looks for the other cultures, by `Culture::key`.
    #[serde(default)]
    citizens: HashMap<String, CitizenDef>,
    /// Other animated units, by name (`fishing_boat`, `scholar_asian`).
    #[serde(default)]
    units: HashMap<String, CitizenDef>,
    terrain: TerrainDef,
    /// HUD portrait per subject; `{layer}` in a path means a base image and
    /// a team layer.
    #[serde(default)]
    portraits: HashMap<String, String>,
}

/// An image, and for art in a player's colour, a team layer to draw over it
/// tinted with that colour: grey shading where the team colour goes,
/// transparent elsewhere. A `{layer}` in a manifest path names the files
/// (`_base`, `_team`, and for citizens `_silhouette`).
#[derive(Clone)]
pub struct Layered {
    pub base: Handle<Image>,
    pub team: Option<Handle<Image>>,
    /// A flat cut-out of the image, light inside with a dark rim, tinted
    /// with the owner's colour to show a unit behind a building or tree.
    pub silhouette: Option<Handle<Image>>,
}

impl Layered {
    /// Every layer's image.
    fn ids(&self) -> impl Iterator<Item = UntypedAssetId> + '_ {
        std::iter::once(&self.base)
            .chain(&self.team)
            .chain(&self.silhouette)
            .map(|handle| handle.id().untyped())
    }
}

/// One static sprite.
pub struct ArtSprite {
    pub layers: Layered,
    /// Size in world pixels.
    pub size: Vec2,
    pub anchor: Anchor,
    /// Ground contact width in world pixels.
    pub footprint: f32,
    /// What a click picks, relative to the ground anchor in world pixels (y
    /// up): the subject without its shadow, when the manifest gives it.
    pub pick: Option<Rect>,
    /// Size of the image in texture pixels.
    pub texels: Vec2,
}

impl ArtSprite {
    /// Height of the image above its ground anchor, in world pixels.
    pub fn top(&self) -> f32 {
        self.size.y * (0.5 - self.anchor.0.y)
    }

    /// The part of the image higher than `height` world pixels above its
    /// ground anchor, in whole texture rows: the texture rect to draw, its
    /// size in world pixels and where its bottom centre is from the anchor.
    /// `None` when nothing is that high.
    pub fn above(&self, height: f32) -> Option<(Rect, Vec2, Vec2)> {
        let per_px = self.texels.y / self.size.y;
        let rows = ((self.top() - height) * per_px).floor().min(self.texels.y);
        if rows < 1.0 {
            return None;
        }
        let size = Vec2::new(self.size.x, rows / per_px);
        Some((
            Rect::new(0.0, 0.0, self.texels.x, rows),
            size,
            Vec2::new(-self.anchor.0.x * self.size.x, self.top() - size.y),
        ))
    }
}

/// Animations a unit sheet may have. Citizens idle, walk (a jog), work
/// (`Chop` wood, `Mine` stone, `Sow` a growing field and `Reap` a ripe one),
/// build (kneeling to `Saw` or standing to `Hammer`) and `Row` in a boat on
/// the water; boats `Sail` and fishing boats `Fish`. A sheet without one
/// plays `Idle` instead.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum CitizenAnim {
    Idle,
    Walk,
    Chop,
    Mine,
    Sow,
    Reap,
    Saw,
    Hammer,
    Row,
    Sail,
    Fish,
    /// A soldier striking: one loop is one blow.
    Attack,
}

impl CitizenAnim {
    const ALL: [CitizenAnim; 12] = [
        CitizenAnim::Idle,
        CitizenAnim::Walk,
        CitizenAnim::Chop,
        CitizenAnim::Mine,
        CitizenAnim::Sow,
        CitizenAnim::Reap,
        CitizenAnim::Saw,
        CitizenAnim::Hammer,
        CitizenAnim::Row,
        CitizenAnim::Sail,
        CitizenAnim::Fish,
        CitizenAnim::Attack,
    ];
    /// What every citizen sheet must have.
    const CITIZEN: [CitizenAnim; 8] = [
        CitizenAnim::Idle,
        CitizenAnim::Walk,
        CitizenAnim::Chop,
        CitizenAnim::Mine,
        CitizenAnim::Sow,
        CitizenAnim::Reap,
        CitizenAnim::Saw,
        CitizenAnim::Hammer,
    ];

    fn key(self) -> &'static str {
        match self {
            CitizenAnim::Idle => "idle",
            CitizenAnim::Walk => "walk",
            CitizenAnim::Chop => "chop",
            CitizenAnim::Mine => "mine",
            CitizenAnim::Sow => "sow",
            CitizenAnim::Reap => "reap",
            CitizenAnim::Saw => "saw",
            CitizenAnim::Hammer => "hammer",
            CitizenAnim::Row => "row",
            CitizenAnim::Sail => "sail",
            CitizenAnim::Fish => "fish",
            CitizenAnim::Attack => "attack",
        }
    }
}

pub struct SheetAnim {
    pub layers: Layered,
    pub layout: Handle<TextureAtlasLayout>,
    pub frames: usize,
    pub fps: f32,
    /// A frame's size in world px, and the ground point in it: each
    /// animation's frames are cropped to their own bounds.
    pub size: Vec2,
    pub anchor: Anchor,
}

/// An animated unit's sheets: citizens, boats, scholars.
pub struct CitizenArt {
    /// By animation; `Idle` is always there.
    anims: HashMap<CitizenAnim, SheetAnim>,
    pub directions: usize,
    /// The idle frame's size and anchor: the unit standing (its click box
    /// and the height of its health bar).
    pub size: Vec2,
    pub anchor: Anchor,
    /// Ground contact width in world pixels.
    pub footprint: f32,
}

impl CitizenArt {
    /// The sheet for `anim`, or the idle one if this unit has no such
    /// animation.
    pub fn anim(&self, anim: CitizenAnim) -> &SheetAnim {
        self.anims
            .get(&anim)
            .or_else(|| self.anims.get(&CitizenAnim::Idle))
            .expect("every unit sheet has an idle animation")
    }

    pub fn has(&self, anim: CitizenAnim) -> bool {
        self.anims.contains_key(&anim)
    }
}

/// Terrain layers. Water is near-white and tinted per vertex by depth.
/// Each layer has a texture per [`Biome`], or a stand-in for one (see
/// `render::terrain`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TerrainLayer {
    Grass,
    Sand,
    Water,
}

impl TerrainLayer {
    pub const ALL: [TerrainLayer; 3] =
        [TerrainLayer::Grass, TerrainLayer::Sand, TerrainLayer::Water];

    fn key(self) -> &'static str {
        match self {
            TerrainLayer::Grass => "grass",
            TerrainLayer::Sand => "sand",
            TerrainLayer::Water => "water",
        }
    }
}

pub struct TerrainArt {
    /// By manifest name ([`terrain_name`]): every layer's temperate
    /// texture, and whichever biome textures the manifest has.
    images: HashMap<String, Handle<Image>>,
    /// Each texture repeats every `tiles` tiles along both grid axes.
    pub tiles: f32,
}

impl TerrainArt {
    /// A layer's temperate texture (always in the manifest).
    pub fn image(&self, layer: TerrainLayer) -> Handle<Image> {
        self.images[layer.key()].clone()
    }

    /// A layer's own texture in `biome`, if the manifest has one.
    pub fn biome_image(&self, layer: TerrainLayer, biome: Biome) -> Option<Handle<Image>> {
        self.images.get(&terrain_name(layer, biome)).cloned()
    }

    /// Texture coordinate of a grid position. The sampler repeats, so the
    /// texture tiles across the whole map.
    pub fn uv(&self, grid: Vec2) -> Vec2 {
        grid / self.tiles
    }
}

/// The art, as the client has it loaded. Everything every match needs
/// (terrain, trees, rock, units that look alike in every culture,
/// portraits) loads at startup; each culture's buildings and citizens load
/// only while a match has a player of that culture ([`load_match_cultures`]),
/// as they are most of the art and a match seldom has every culture.
#[derive(Resource)]
pub struct ArtAssets {
    sprites: HashMap<String, ArtSprite>,
    /// Citizens in each loaded culture's dress.
    citizens: HashMap<Culture, CitizenArt>,
    /// Other animated units, by manifest name.
    units: HashMap<String, CitizenArt>,
    pub terrain: TerrainArt,
    portraits: HashMap<String, Layered>,
    /// What each culture's art is made from, to load it when it's needed.
    cultures: HashMap<Culture, CultureDefs>,
    density: f32,
    /// The cultures loaded, in [`Culture::ALL`] order, and the images of
    /// theirs still on their way.
    loaded: Vec<Culture>,
    pending: HashMap<Culture, Vec<UntypedAssetId>>,
}

/// A culture's art in the manifest: its sprites (buildings, a farm's
/// stages, dockyards) and its citizens.
#[derive(Default)]
struct CultureDefs {
    sprites: Vec<(String, SpriteDef)>,
    citizen: Option<CitizenDef>,
}

/// Which culture a sprite in the manifest belongs to, if any: one ending in
/// another culture's key is that culture's (`barracks_asian`); one that has
/// such a variant is the European look (`barracks`); the rest (trees,
/// peaks, scaffolding) belong to every match.
fn culture_of(name: &str, has: impl Fn(&str) -> bool) -> Option<Culture> {
    let others = Culture::ALL.into_iter().filter(|&c| c != Culture::European);
    for culture in others.clone() {
        if name.ends_with(&format!("_{}", culture.key())) {
            return Some(culture);
        }
    }
    others
        .into_iter()
        .any(|culture| has(&cultured(name, culture)))
        .then_some(Culture::European)
}

impl ArtAssets {
    /// The cultures whose art is loaded.
    pub fn loaded_cultures(&self) -> &[Culture] {
        &self.loaded
    }

    /// Load the art of `wanted` cultures that isn't loaded, and let go of
    /// the cultures not wanted (their images are freed once nothing draws
    /// them). The handles exist at once; the images arrive over the next
    /// frames ([`ArtAssets::cultures_ready`]).
    pub fn load_cultures(
        &mut self,
        wanted: &[Culture],
        asset_server: &AssetServer,
        layouts: &mut Assets<TextureAtlasLayout>,
    ) {
        for culture in self.loaded.clone() {
            if wanted.contains(&culture) {
                continue;
            }
            if let Some(defs) = self.cultures.get(&culture) {
                for (name, _) in &defs.sprites {
                    self.sprites.remove(name);
                }
            }
            self.citizens.remove(&culture);
            self.pending.remove(&culture);
        }
        for culture in Culture::ALL {
            if !wanted.contains(&culture) || self.loaded.contains(&culture) {
                continue;
            }
            let Some(defs) = self.cultures.get(&culture) else {
                continue;
            };
            let mut images = Vec::new();
            for (name, def) in &defs.sprites {
                let sprite = sprite_art(asset_server, def, self.density);
                images.extend(sprite.layers.ids());
                self.sprites.insert(name.clone(), sprite);
            }
            if let Some(def) = &defs.citizen {
                let citizen = citizen_art(asset_server, layouts, def, self.density);
                images.extend(citizen.anims.values().flat_map(|sheet| sheet.layers.ids()));
                self.citizens.insert(culture, citizen);
            }
            self.pending.insert(culture, images);
        }
        self.loaded = Culture::ALL
            .into_iter()
            .filter(|culture| wanted.contains(culture))
            .collect();
    }

    /// Whether every image of the loaded cultures has arrived (or failed to,
    /// so a missing file can't hold a match up for ever).
    pub fn cultures_ready(&mut self, asset_server: &AssetServer) -> bool {
        for images in self.pending.values_mut() {
            images.retain(|&id| {
                !matches!(
                    asset_server.load_state(id),
                    LoadState::Loaded | LoadState::Failed(_)
                )
            });
        }
        self.pending.values().all(Vec::is_empty)
    }

    pub fn sprite(&self, name: &str) -> Option<&ArtSprite> {
        self.sprites.get(name)
    }

    /// Static sprite for a building or resource node, if one exists.
    /// Citizens in a culture's dress, if that culture is loaded.
    pub fn citizen_for(&self, culture: Culture) -> Option<&CitizenArt> {
        self.citizens.get(&culture)
    }

    /// The animated sheets for a unit type in a culture's look, if it has
    /// any (scholars are never drawn). A unit with one look for every
    /// culture (the scout and the soldiers) has it under its plain name.
    pub fn unit(&self, unit: UnitType, culture: Culture) -> Option<&CitizenArt> {
        let name = match unit {
            UnitType::Citizen => return self.citizen_for(culture),
            // Scholars work inside their university, never on the map.
            UnitType::Scholar => return None,
            UnitType::FishingBoat => "fishing_boat",
            UnitType::Warship => "warship",
            UnitType::Scout => "scout",
            UnitType::Infantry => "infantry",
            UnitType::Archer => "archer",
            UnitType::Cavalry => "cavalry",
            UnitType::MountedArcher => "mounted_archer",
            UnitType::Catapult => "catapult",
            UnitType::Trebuchet => "trebuchet",
        };
        self.units
            .get(&cultured(name, culture))
            .or_else(|| self.units.get(name))
    }

    /// A dockyard's sprite, turned so its jetty points at the water on
    /// `side`.
    pub fn dockyard(&self, side: Side, culture: Culture) -> Option<&ArtSprite> {
        let name = dockyard_art(side);
        self.sprites
            .get(&cultured(name, culture))
            .or_else(|| self.sprites.get(name))
    }

    /// Static sprite for a building or resource node, in a culture's style
    /// where the building has one. Trees and mountains take the look of the
    /// `biome` they stand in (`tree_1_winter`) where the art has it.
    pub fn for_entity(
        &self,
        kind: EntityType,
        id: EntityId,
        culture: Culture,
        biome: Biome,
    ) -> Option<&ArtSprite> {
        if let EntityType::Building(building) = kind {
            if let Some(sprite) = self.sprites.get(&cultured(building_art(building), culture)) {
                return Some(sprite);
            }
        }
        const TREES: [&str; 3] = ["tree_0", "tree_1", "tree_2"];
        // Peaks of a mountain; neighbours differ, so a range reads as one.
        const PEAKS: [&str; 3] = ["mountain_0", "mountain_1", "mountain_2"];
        let name = match kind {
            EntityType::Building(building) => building_art(building),
            EntityType::ResourceNode(ResourceType::Wood) => TREES[(id.0 % 3) as usize],
            EntityType::ResourceNode(ResourceType::Stone) => PEAKS[(id.0 % 3) as usize],
            // Food nodes on the map are fish sites.
            EntityType::ResourceNode(ResourceType::Food) => "fish",
            EntityType::ResourceNode(ResourceType::Gold | ResourceType::Knowledge) => return None,
            EntityType::Unit(_) => return None,
        };
        match kind {
            EntityType::ResourceNode(ResourceType::Wood | ResourceType::Stone) => {
                biome_variant(&self.sprites, name, biome)
            }
            _ => self.sprites.get(name),
        }
    }

    /// A static sprite by name in a culture's style, or the plain one.
    pub fn cultured_sprite(&self, name: &str, culture: Culture) -> Option<&ArtSprite> {
        self.sprites
            .get(&cultured(name, culture))
            .or_else(|| self.sprites.get(name))
    }

    /// Construction scaffolding for a building of `footprint` tiles.
    pub fn scaffold(&self, footprint: u32) -> Option<&ArtSprite> {
        self.sprites.get(&format!(
            "scaffold_{}",
            footprint.clamp(2, shared::MAX_FOOTPRINT)
        ))
    }

    /// HUD portrait for an entity, if one exists: draw its base, then its
    /// team layer (if any) tinted with the owner's colour.
    pub fn portrait(&self, kind: EntityType, culture: Culture) -> Option<Layered> {
        let name = match kind {
            EntityType::Unit(UnitType::Citizen) => "citizen",
            EntityType::Unit(UnitType::FishingBoat) => "fishing_boat",
            EntityType::Unit(UnitType::Warship) => "warship",
            EntityType::Unit(UnitType::Scholar) => "scholar",
            EntityType::Unit(UnitType::Scout) => "scout",
            EntityType::Unit(UnitType::Infantry) => "infantry",
            EntityType::Unit(UnitType::Archer) => "archer",
            EntityType::Unit(UnitType::Cavalry) => "cavalry",
            EntityType::Unit(UnitType::MountedArcher) => "mounted_archer",
            EntityType::Unit(UnitType::Catapult) => "catapult",
            EntityType::Unit(UnitType::Trebuchet) => "trebuchet",
            // Portraits are named for the building itself, not its turns.
            EntityType::Building(BuildingType::Dockyard) => "dockyard",
            EntityType::Building(building) => building_art(building),
            EntityType::ResourceNode(ResourceType::Wood) => "tree",
            EntityType::ResourceNode(ResourceType::Stone) => "mountain",
            EntityType::ResourceNode(ResourceType::Food) => "fish",
            EntityType::ResourceNode(ResourceType::Gold | ResourceType::Knowledge) => return None,
        };
        self.portraits
            .get(&cultured(name, culture))
            .or_else(|| self.portraits.get(name))
            .cloned()
    }

    /// A leader's portrait (`leader_<id>` in the manifest), if one exists.
    pub fn leader_portrait(&self, leader: &shared::LeaderId) -> Option<Handle<Image>> {
        self.portraits
            .get(&format!("leader_{}", leader.0))
            .map(|layers| layers.base.clone())
    }
}

/// Manifest name of a terrain layer's texture in a biome: `grass`,
/// `grass_winter`, `water_desert`.
pub fn terrain_name(layer: TerrainLayer, biome: Biome) -> String {
    in_biome(layer.key(), biome)
}

/// Art name for a biome's version of `name`: temperate art has no suffix
/// (`tree_0`, `tree_0_winter`, `mountain_2_desert`).
fn in_biome(name: &str, biome: Biome) -> String {
    match biome {
        Biome::Temperate => name.to_owned(),
        _ => format!("{name}_{}", biome.key()),
    }
}

/// `name` in `biome`'s look if `art` has it, else the plain one.
fn biome_variant<'a, T>(art: &'a HashMap<String, T>, name: &str, biome: Biome) -> Option<&'a T> {
    art.get(&in_biome(name, biome)).or_else(|| art.get(name))
}

/// Art name for a culture's version of `name`: European art has no suffix.
fn cultured(name: &str, culture: Culture) -> String {
    match culture {
        Culture::European => name.to_owned(),
        _ => format!("{name}_{}", culture.key()),
    }
}

/// A farm's field through its season, in order (`crate::crops`): each
/// stage's sprite. The ripe field is the farm's own sprite, the one its
/// portrait, the build menu and placement show. Every stage of a culture's
/// farm shares one frame, so they swap in place.
pub const FARM_STAGE_ART: [&str; 5] = [
    "farm_tilled",
    "farm_sprouting",
    "farm_growing",
    "farm",
    "farm_harvested",
];

/// Sprite and portrait name for a building type.
pub fn building_art(building: BuildingType) -> &'static str {
    match building {
        BuildingType::TownCenter => "town_center",
        BuildingType::Barracks => "barracks",
        BuildingType::Farm => "farm",
        BuildingType::LumberCamp => "lumber_camp",
        BuildingType::Mine => "mine",
        BuildingType::Library => "library",
        BuildingType::Granary => "granary",
        BuildingType::LumberMill => "lumber_mill",
        BuildingType::Smelter => "smelter",
        // The sprite with its jetty toward +x; see [`dockyard_art`].
        BuildingType::Dockyard => "dockyard_px",
        BuildingType::University => "university",
        BuildingType::Stable => "stable",
        BuildingType::SiegeFactory => "siege_factory",
        // Wonders: one look for every culture.
        BuildingType::HangingGardens => "hanging_gardens",
        BuildingType::GreatLibrary => "great_library",
        BuildingType::Colossus => "colossus",
        BuildingType::GreatPyramid => "great_pyramid",
        BuildingType::TerracottaArmy => "terracotta_army",
        BuildingType::GreatWall => "great_wall",
        BuildingType::HagiaSophia => "hagia_sophia",
    }
}

/// Sprite name for a dockyard whose waterside faces `side`.
pub fn dockyard_art(side: Side) -> &'static str {
    match side {
        Side::PlusX => "dockyard_px",
        Side::PlusZ => "dockyard_pz",
        Side::MinusX => "dockyard_nx",
        Side::MinusZ => "dockyard_nz",
    }
}

/// Player index for an owner: player 1 is 0, player 2 is 1.
fn team_index(owner: Option<PlayerId>) -> usize {
    owner.map_or(0, |player| usize::from(player.0.saturating_sub(1)))
}

/// A colour for each of the eight players in a full match, for minimap dots,
/// HUD swatches, and units that have no sprite yet. The first two are
/// brighter versions of the sprite team colours, so they read on grass.
pub const TEAM_RGB: [[u8; 3]; 8] = [
    [92, 146, 240],  // blue
    [232, 88, 70],   // red
    [240, 204, 84],  // yellow
    [176, 118, 236], // purple
    [72, 204, 206],  // teal
    [244, 152, 62],  // orange
    [242, 136, 190], // pink
    [226, 226, 214], // white
];

/// Where the `selection_square` sprite's line runs, as a share of its
/// half-width (`SQUARE_LINE` in tools/art/post.py).
pub const SQUARE_RING_LINE: f32 = 0.9;

/// Names of the [`TEAM_RGB`] colours, for the colour picker.
pub const TEAM_NAMES: [&str; 8] = [
    "Blue", "Red", "Yellow", "Purple", "Teal", "Orange", "Pink", "White",
];

/// Which [`TEAM_RGB`] colour each player (by index, player 1 first) wears
/// this match. Set once as a match starts ([`set_player_colors`]); read from
/// everywhere a player's colour is drawn. Presentation only.
static PLAYER_COLORS: [AtomicU8; 8] = [
    AtomicU8::new(0),
    AtomicU8::new(1),
    AtomicU8::new(2),
    AtomicU8::new(3),
    AtomicU8::new(4),
    AtomicU8::new(5),
    AtomicU8::new(6),
    AtomicU8::new(7),
];

/// The colours for a match where player 1 chose `chosen`: theirs, then the
/// rest of the palette in order for everyone else.
pub fn match_colors(chosen: u8) -> [u8; 8] {
    let chosen = chosen.min(TEAM_RGB.len() as u8 - 1);
    let mut colors = [chosen; 8];
    let others = (0..TEAM_RGB.len() as u8).filter(|&c| c != chosen);
    for (slot, color) in colors.iter_mut().skip(1).zip(others) {
        *slot = color;
    }
    colors
}

/// Use `colors` (from [`match_colors`]) for the players of this match.
pub fn set_player_colors(colors: [u8; 8]) {
    for (slot, color) in PLAYER_COLORS.iter().zip(colors) {
        slot.store(color, Ordering::Relaxed);
    }
}

/// The team colour of an owner, as sRGB bytes.
pub fn team_rgb(owner: Option<PlayerId>) -> [u8; 3] {
    let player = team_index(owner).min(PLAYER_COLORS.len() - 1);
    let color = PLAYER_COLORS[player].load(Ordering::Relaxed);
    TEAM_RGB[usize::from(color).min(TEAM_RGB.len() - 1)]
}

/// A manifest pick box (texture pixels from the left and bottom) relative to
/// the sprite's ground anchor, in world pixels.
fn pick_rect(pick: (f32, f32, f32, f32), anchor: (f32, f32), density: f32) -> Rect {
    let (x0, y0, x1, y1) = pick;
    Rect::new(
        (x0 - anchor.0) / density,
        (y0 - anchor.1) / density,
        (x1 - anchor.0) / density,
        (y1 - anchor.1) / density,
    )
}

fn anchor(size: (u32, u32), anchor: (f32, f32)) -> Anchor {
    Anchor(Vec2::new(
        anchor.0 / size.0 as f32 - 0.5,
        anchor.1 / size.1 as f32 - 0.5,
    ))
}

/// Reject manifests the loader can't use, instead of panicking on them.
fn validate(manifest: &Manifest) -> Result<(), String> {
    if manifest.density <= 0.0 {
        return Err("density must be positive".into());
    }
    if let Some((name, _)) = manifest
        .sprites
        .iter()
        .find(|(_, def)| def.density.is_some_and(|density| density <= 0.0))
    {
        return Err(format!("sprite {name} has no density"));
    }
    for c in std::iter::once(&manifest.citizen).chain(manifest.citizens.values()) {
        for anim in CitizenAnim::CITIZEN {
            if !c.animations.contains_key(anim.key()) {
                return Err(format!("missing citizen animation {}", anim.key()));
            }
        }
    }
    let sheets = std::iter::once(&manifest.citizen)
        .chain(manifest.citizens.values())
        .chain(manifest.units.values());
    for c in sheets {
        if c.directions == 0
            || c.animations
                .values()
                .any(|a| a.frame.0 == 0 || a.frame.1 == 0)
        {
            return Err(format!(
                "unit sheet {} has no frames or directions",
                c.sheet
            ));
        }
        if c.density.is_some_and(|density| density <= 0.0) {
            return Err(format!("unit sheet {} has no density", c.sheet));
        }
        if !c.animations.contains_key(CitizenAnim::Idle.key()) {
            return Err(format!("unit sheet {} has no idle animation", c.sheet));
        }
        for (name, def) in &c.animations {
            if def.frames == 0 || def.fps <= 0.0 {
                return Err(format!("animation {name} of {} is empty", c.sheet));
            }
        }
    }
    if manifest.terrain.tiles == 0 {
        return Err("terrain atlas has no tiles".into());
    }
    for layer in TerrainLayer::ALL {
        if !manifest.terrain.layers.contains_key(layer.key()) {
            return Err(format!("missing terrain layer {}", layer.key()));
        }
    }
    Ok(())
}

/// The files behind a manifest path: `{layer}` becomes `base` and `team`
/// (and `silhouette` if asked for); a path without it is one shared image.
fn layer_paths(path: &str, silhouette: bool) -> (String, Option<String>, Option<String>) {
    if path.contains("{layer}") {
        let at = |layer: &str| path.replace("{layer}", layer);
        (
            at("base"),
            Some(at("team")),
            silhouette.then(|| at("silhouette")),
        )
    } else {
        (path.to_owned(), None, None)
    }
}

pub fn load_art_assets(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
    let manifest: Manifest = match ron::from_str(MANIFEST) {
        Ok(manifest) => manifest,
        Err(err) => {
            error!("Failed to parse assets/data/art.roe: {err}");
            return;
        }
    };
    if let Err(err) = validate(&manifest) {
        error!("Unusable assets/data/art.roe: {err}");
        return;
    }
    let density = manifest.density;
    let load = |path: &str| load_layers(&asset_server, path, false, false);

    // Each culture's sprites wait for a match that needs them; the rest
    // load now.
    let mut cultures: HashMap<Culture, CultureDefs> = HashMap::new();
    let mut sprites = HashMap::new();
    let names: std::collections::HashSet<String> = manifest.sprites.keys().cloned().collect();
    let mut manifest = manifest;
    for (name, def) in std::mem::take(&mut manifest.sprites) {
        match culture_of(&name, |n| names.contains(n)) {
            Some(culture) => cultures
                .entry(culture)
                .or_default()
                .sprites
                .push((name, def)),
            None => {
                sprites.insert(name, sprite_art(&asset_server, &def, density));
            }
        }
    }
    cultures.entry(Culture::European).or_default().citizen = Some(manifest.citizen);
    for (key, def) in manifest.citizens {
        if let Some(culture) = Culture::ALL.into_iter().find(|c| c.key() == key) {
            cultures.entry(culture).or_default().citizen = Some(def);
        }
    }
    let units = manifest
        .units
        .iter()
        .map(|(name, def)| {
            let art = citizen_art(&asset_server, &mut layouts, def, density);
            (name.clone(), art)
        })
        .collect();

    let t = &manifest.terrain;
    // Every layer in every biome the manifest has a texture for; the rest
    // are drawn with stand-ins.
    let names = TerrainLayer::ALL
        .iter()
        .flat_map(|&layer| Biome::ALL.map(|biome| terrain_name(layer, biome)));
    let terrain = TerrainArt {
        images: names
            .filter_map(|name| {
                let path = t.layers.get(&name)?.clone();
                let image =
                    asset_server.load_with_settings(path, |settings: &mut ImageLoaderSettings| {
                        settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                            address_mode_u: ImageAddressMode::Repeat,
                            address_mode_v: ImageAddressMode::Repeat,
                            ..ImageSamplerDescriptor::linear()
                        });
                    });
                Some((name, image))
            })
            .collect(),
        tiles: t.tiles as f32,
    };

    let portraits = manifest
        .portraits
        .iter()
        .map(|(name, path)| (name.clone(), load(path)))
        .collect();

    info!(
        "Loaded art manifest: {} sprites now, the rest with each culture",
        sprites.len()
    );
    commands.insert_resource(ArtAssets {
        sprites,
        citizens: HashMap::new(),
        units,
        terrain,
        portraits,
        cultures,
        density,
        loaded: Vec::new(),
        pending: HashMap::new(),
    });
}

/// Whether the match's art is still arriving. A match the client runs
/// waits for it (`session::drive_sim`), so nobody plays with half the map
/// unseen; one a server runs goes on, and its sprites appear as they load.
#[derive(Resource, Default)]
pub struct MatchArtLoading(pub bool);

pub fn reset_art_loading(mut loading: ResMut<MatchArtLoading>) {
    loading.0 = false;
}

/// The cultures of a match's players, each once, in [`Culture::ALL`] order.
fn match_cultures(players: impl IntoIterator<Item = Culture>) -> Vec<Culture> {
    let players: Vec<Culture> = players.into_iter().collect();
    Culture::ALL
        .into_iter()
        .filter(|culture| players.contains(culture))
        .collect()
}

/// Load the art of the cultures in the match, and let go of the others,
/// before anything of theirs is drawn; then watch it arrive.
pub fn load_match_cultures(
    session: NonSend<crate::session::SimSession>,
    cultures: Res<crate::game_state::PlayerCultures>,
    asset_server: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
    art: Option<ResMut<ArtAssets>>,
    mut loading: ResMut<MatchArtLoading>,
) {
    let (Some(mut art), Some(snapshot)) = (art, session.current.as_ref()) else {
        return;
    };
    let wanted = match_cultures(
        snapshot
            .players
            .iter()
            .filter(|player| !player.id.is_neutral())
            .map(|player| cultures.of(Some(player.id))),
    );
    if art.loaded_cultures() != wanted.as_slice() {
        art.load_cultures(&wanted, &asset_server, &mut layouts);
    }
    // Only bookkeeping: nothing drawn changes, so don't mark the art changed.
    let ready = art.bypass_change_detection().cultures_ready(&asset_server);
    if loading.0 == ready {
        loading.0 = !ready;
    }
}

/// An image's layers (`{layer}` in `path`). Unit sheets are only ever
/// drawn, never read on the CPU (units are picked by box, not by pixel), so
/// once on the GPU their copies in main memory are dropped (`drawn_only`):
/// there are dozens of them, megabytes each.
fn load_layers(
    asset_server: &AssetServer,
    path: &str,
    silhouette: bool,
    drawn_only: bool,
) -> Layered {
    let (base, team, outline) = layer_paths(path, silhouette);
    let load = |path: String| -> Handle<Image> {
        if drawn_only {
            asset_server.load_with_settings(path, |settings: &mut ImageLoaderSettings| {
                settings.asset_usage = RenderAssetUsages::RENDER_WORLD;
            })
        } else {
            asset_server.load(path)
        }
    };
    Layered {
        base: load(base),
        team: team.map(load),
        silhouette: outline.map(load),
    }
}

fn sprite_art(asset_server: &AssetServer, def: &SpriteDef, density: f32) -> ArtSprite {
    let density = def.density.unwrap_or(density);
    ArtSprite {
        layers: load_layers(asset_server, &def.path, false, false),
        size: Vec2::new(def.size.0 as f32, def.size.1 as f32) / density,
        anchor: anchor(def.size, def.anchor),
        footprint: def.footprint / density,
        pick: def.pick.map(|pick| pick_rect(pick, def.anchor, density)),
        texels: Vec2::new(def.size.0 as f32, def.size.1 as f32),
    }
}

fn citizen_art(
    asset_server: &AssetServer,
    layouts: &mut Assets<TextureAtlasLayout>,
    c: &CitizenDef,
    density: f32,
) -> CitizenArt {
    let density = c.density.unwrap_or(density);
    let anims: HashMap<CitizenAnim, SheetAnim> = CitizenAnim::ALL
        .iter()
        .filter_map(|&anim| Some((anim, c.animations.get(anim.key())?)))
        .map(|(anim, def)| {
            let layout = TextureAtlasLayout::from_grid(
                UVec2::new(def.frame.0, def.frame.1),
                def.frames,
                c.directions,
                None,
                None,
            );
            let path = c.sheet.replace("{anim}", anim.key());
            let sheet = SheetAnim {
                layers: load_layers(asset_server, &path, c.silhouette, true),
                layout: layouts.add(layout),
                frames: def.frames as usize,
                fps: def.fps,
                size: Vec2::new(def.frame.0 as f32, def.frame.1 as f32) / density,
                anchor: anchor(def.frame, def.anchor),
            };
            (anim, sheet)
        })
        .collect();
    let idle = &anims[&CitizenAnim::Idle];
    let (size, idle_anchor) = (idle.size, idle.anchor);
    CitizenArt {
        anims,
        directions: c.directions as usize,
        size,
        anchor: idle_anchor,
        footprint: c.footprint / density,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pick_box_is_measured_from_the_ground_anchor() {
        // A subject 20 px wide and 40 tall, standing at the anchor, in a
        // texture at 2 pixels per world pixel.
        let rect = pick_rect((10.0, 5.0, 30.0, 45.0), (20.0, 5.0), 2.0);
        assert_eq!(rect, Rect::new(-5.0, 0.0, 5.0, 20.0));
    }

    #[test]
    fn a_sprites_top_is_cut_on_whole_texture_rows() {
        // 100 by 200 world px at 2 texture pixels each, its ground anchor a
        // little right of centre and 40 px up: the top is 160 px above it.
        let sprite = ArtSprite {
            layers: Layered {
                base: Handle::default(),
                team: None,
                silhouette: None,
            },
            size: Vec2::new(100.0, 200.0),
            anchor: Anchor(Vec2::new(0.1, -0.3)),
            footprint: 80.0,
            pick: None,
            texels: Vec2::new(200.0, 400.0),
        };
        let (rect, size, bottom) = sprite.above(60.25).unwrap();
        // 99.75 px kept is 199.5 rows: 199 of them.
        assert_eq!(rect, Rect::new(0.0, 0.0, 200.0, 199.0));
        assert_eq!(size, Vec2::new(100.0, 99.5));
        assert_eq!(bottom, Vec2::new(-10.0, 60.5));
        assert!(sprite.above(160.0).is_none());
        assert_eq!(sprite.above(-100.0).unwrap().0.height(), 400.0);
    }

    #[test]
    fn every_farm_has_every_stage_of_its_season_in_one_frame() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        for culture in Culture::ALL {
            let farm = &manifest.sprites[&cultured("farm", culture)];
            for stage in FARM_STAGE_ART {
                let name = cultured(stage, culture);
                let sprite = manifest
                    .sprites
                    .get(&name)
                    .unwrap_or_else(|| panic!("missing sprite {name}"));
                assert_eq!(sprite.size, farm.size, "{name}");
                assert_eq!(sprite.anchor, farm.anchor, "{name}");
                assert!(sprite.path.contains("{layer}"), "{name} has no team layer");
            }
        }
    }

    #[test]
    fn manifest_parses_and_lists_every_animation() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        validate(&manifest).expect("art.roe is usable");
        // Every building type has a sprite and a portrait; a dockyard has a
        // sprite for each way it can face the water.
        let portrait_of = |building: BuildingType| match building {
            BuildingType::Dockyard => "dockyard",
            _ => building_art(building),
        };
        for building in BuildingType::ALL {
            let name = building_art(building);
            assert!(manifest.sprites.contains_key(name), "missing sprite {name}");
            let portrait = portrait_of(building);
            assert!(
                manifest.portraits.contains_key(portrait),
                "missing portrait {portrait}"
            );
        }
        for side in Side::ALL {
            for culture in Culture::ALL {
                let name = cultured(dockyard_art(side), culture);
                assert!(
                    manifest.sprites.contains_key(&name),
                    "missing sprite {name}"
                );
            }
        }
        // Wonders (6 tiles) go up inside their own size of scaffold.
        let data = sim::GameData::embedded();
        for def in &data.building_defs.buildings {
            let name = format!("scaffold_{}", def.footprint.clamp(2, shared::MAX_FOOTPRINT));
            assert!(
                manifest.sprites.contains_key(&name),
                "missing sprite {name}"
            );
        }
        for name in [
            "tree_0",
            "tree_1",
            "tree_2",
            "mountain_0",
            "mountain_1",
            "mountain_2",
            "selection_ring",
            "selection_square",
            "scaffold_2",
            "scaffold_3",
            "scaffold_4",
            "fish",
        ] {
            assert!(manifest.sprites.contains_key(name), "missing sprite {name}");
        }
        // Boats have sheets, and citizens row on the water. Scholars, never
        // on the map, have only portraits.
        for name in ["fishing_boat", "warship"] {
            assert!(manifest.units.contains_key(name), "no {name} sheets");
            assert!(
                manifest.portraits.contains_key(name),
                "missing portrait {name}"
            );
        }
        assert!(manifest.units["fishing_boat"]
            .animations
            .contains_key("fish"));
        // The scout and the soldiers have sheets and a portrait, one look
        // for every culture. They walk, and row on the water like a citizen.
        for name in ["scout", "infantry", "archer", "cavalry", "mounted_archer"] {
            let sheets = manifest
                .units
                .get(name)
                .unwrap_or_else(|| panic!("no {name} sheets"));
            for anim in ["idle", "walk", "row"] {
                assert!(sheets.animations.contains_key(anim), "{name} can't {anim}");
            }
            assert!(
                manifest.portraits.contains_key(name),
                "missing portrait {name}"
            );
        }
        for sheet in std::iter::once(&manifest.citizen).chain(manifest.citizens.values()) {
            // They row on the water, work four ways and build two.
            for anim in ["row", "chop", "mine", "sow", "reap", "saw", "hammer"] {
                assert!(
                    sheet.animations.contains_key(anim),
                    "{} can't {anim}",
                    sheet.sheet
                );
            }
        }
        // Every culture has its own buildings, citizens and portraits; a
        // wonder has one look for all of them.
        let data = sim::GameData::embedded();
        let wonder = |building| {
            data.building_defs
                .for_type(building)
                .is_some_and(|def| def.is_wonder())
        };
        for culture in Culture::ALL {
            for building in BuildingType::ALL.into_iter().filter(|&b| !wonder(b)) {
                let name = cultured(building_art(building), culture);
                assert!(
                    manifest.sprites.contains_key(&name),
                    "missing sprite {name}"
                );
                let portrait = cultured(portrait_of(building), culture);
                assert!(
                    manifest.portraits.contains_key(&portrait),
                    "missing portrait {portrait}"
                );
            }
            let scholar = cultured("scholar", culture);
            assert!(
                manifest.portraits.contains_key(&scholar),
                "missing portrait {scholar}"
            );
            let citizen = cultured("citizen", culture);
            assert!(
                manifest.portraits.contains_key(&citizen),
                "missing {citizen}"
            );
            if culture != Culture::European {
                assert!(
                    manifest.citizens.contains_key(culture.key()),
                    "no {citizen} sheets"
                );
            }
        }
        for name in ["citizen", "tree", "mountain"] {
            assert!(
                manifest.portraits.contains_key(name),
                "missing portrait {name}"
            );
        }
    }

    #[test]
    fn manifest_images_exist_on_disk() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/");
        let all = |(base, team, silhouette): (String, Option<String>, Option<String>)| {
            std::iter::once(base).chain(team).chain(silhouette)
        };
        let mut paths: Vec<String> = manifest
            .sprites
            .values()
            .flat_map(|def| all(layer_paths(&def.path, false)))
            .collect();
        for citizen in std::iter::once(&manifest.citizen).chain(manifest.citizens.values()) {
            // Citizens are drawn in their owner's colour, and outlined when
            // they are behind something.
            assert!(citizen.sheet.contains("{layer}") && citizen.silhouette);
        }
        let sheets = std::iter::once(&manifest.citizen)
            .chain(manifest.citizens.values())
            .chain(manifest.units.values());
        for unit in sheets {
            for anim in unit.animations.keys() {
                let sheet = unit.sheet.replace("{anim}", anim);
                paths.extend(all(layer_paths(&sheet, unit.silhouette)));
            }
        }
        paths.extend(manifest.terrain.layers.values().cloned());
        for path in manifest.portraits.values() {
            paths.extend(all(layer_paths(path, false)));
        }
        for path in paths {
            assert!(
                std::path::Path::new(&format!("{root}{path}")).exists(),
                "missing {path}"
            );
        }
    }

    /// The largest texture side WebGL2 guarantees (`MAX_TEXTURE_SIZE`).
    const MAX_TEXTURE: u32 = 2048;

    #[test]
    fn every_unit_sheet_fits_a_webgl2_texture() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let sheets = std::iter::once(&manifest.citizen)
            .chain(manifest.citizens.values())
            .chain(manifest.units.values());
        for unit in sheets {
            for (anim, def) in &unit.animations {
                let (w, h) = (def.frame.0 * def.frames, def.frame.1 * unit.directions);
                assert!(
                    w <= MAX_TEXTURE && h <= MAX_TEXTURE,
                    "{} ({anim}) is {w}x{h}",
                    unit.sheet
                );
            }
        }
    }

    #[test]
    fn every_leader_has_a_portrait() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let empires = sim::load_empire_data();
        for empire in empires.empires.values() {
            for leader in &empire.leaders {
                let name = format!("leader_{}", leader.id.0);
                assert!(
                    manifest.portraits.contains_key(&name),
                    "{} has no portrait; add them to tools/art/blender/leaders.py",
                    leader.id.0
                );
            }
        }
    }

    #[test]
    fn each_cultures_art_is_told_apart_from_what_every_match_needs() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let has = |name: &str| manifest.sprites.contains_key(name);
        // Every building, and every stage of a farm, belongs to its culture,
        // but a wonder looks the same to every culture, so it loads for every
        // match.
        let data = sim::GameData::embedded();
        for building in BuildingType::ALL {
            let def = data.building_defs.for_type(building).expect("defined");
            if def.is_wonder() {
                let name = building_art(building);
                assert!(has(name), "{name} missing from the manifest");
                assert_eq!(culture_of(name, has), None, "{name}");
            }
        }
        for culture in Culture::ALL {
            let cultured_buildings = BuildingType::ALL.into_iter().filter(|&b| {
                !data
                    .building_defs
                    .for_type(b)
                    .is_some_and(|def| def.is_wonder())
            });
            for building in cultured_buildings {
                let name = cultured(building_art(building), culture);
                assert_eq!(culture_of(&name, has), Some(culture), "{name}");
            }
            for stage in FARM_STAGE_ART {
                let name = cultured(stage, culture);
                assert_eq!(culture_of(&name, has), Some(culture), "{name}");
            }
        }
        // Trees, peaks (in any biome) and scaffolding belong to every match.
        for name in ["tree_0", "tree_1_winter", "mountain_2_desert", "scaffold_3"] {
            assert!(has(name), "{name} missing from the manifest");
            assert_eq!(culture_of(name, has), None, "{name}");
        }
    }

    #[test]
    fn a_match_loads_each_of_its_players_cultures_once() {
        use Culture::*;
        assert_eq!(match_cultures([Asian, European, Asian]), [European, Asian]);
        assert_eq!(match_cultures([Mediterranean]), [Mediterranean]);
        assert!(match_cultures([]).is_empty());
    }

    #[test]
    fn validate_rejects_unusable_manifests() {
        let mut manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        manifest.citizen.animations.remove("chop");
        assert!(validate(&manifest).is_err());

        let mut manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        manifest.citizen.directions = 0;
        assert!(validate(&manifest).is_err());

        let mut manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        manifest.citizen.animations.get_mut("walk").unwrap().frame = (0, 40);
        assert!(validate(&manifest).is_err());
    }

    #[test]
    fn biome_art_falls_back_to_the_plain_look() {
        let sprites: HashMap<String, u8> = [("tree_0", 0), ("tree_0_winter", 1), ("mountain_1", 2)]
            .into_iter()
            .map(|(name, i)| (name.to_owned(), i))
            .collect();
        assert_eq!(biome_variant(&sprites, "tree_0", Biome::Winter), Some(&1));
        assert_eq!(
            biome_variant(&sprites, "tree_0", Biome::Temperate),
            Some(&0)
        );
        // No desert tree yet: the plain one.
        assert_eq!(biome_variant(&sprites, "tree_0", Biome::Desert), Some(&0));
        assert_eq!(
            biome_variant(&sprites, "mountain_1", Biome::Winter),
            Some(&2)
        );
        assert_eq!(biome_variant(&sprites, "mountain_0", Biome::Winter), None);
        assert_eq!(terrain_name(TerrainLayer::Grass, Biome::Temperate), "grass");
        assert_eq!(
            terrain_name(TerrainLayer::Sand, Biome::Winter),
            "sand_winter"
        );
        assert_eq!(
            terrain_name(TerrainLayer::Water, Biome::Desert),
            "water_desert"
        );
    }

    #[test]
    fn terrain_has_a_texture_per_biome_only_where_the_manifest_does() {
        let mut images = Assets::<Image>::default();
        let mut add = |name: &str| (name.to_owned(), images.add(Image::default()));
        let art = TerrainArt {
            images: [add("grass"), add("sand"), add("water"), add("grass_winter")]
                .into_iter()
                .collect(),
            tiles: 12.0,
        };
        assert_eq!(
            art.biome_image(TerrainLayer::Grass, Biome::Winter),
            Some(art.images["grass_winter"].clone())
        );
        assert_eq!(art.biome_image(TerrainLayer::Grass, Biome::Desert), None);
        assert_eq!(art.biome_image(TerrainLayer::Water, Biome::Winter), None);
        assert_eq!(
            art.biome_image(TerrainLayer::Sand, Biome::Temperate),
            Some(art.image(TerrainLayer::Sand))
        );
    }

    #[test]
    fn terrain_uv_repeats_every_tiles() {
        let art = TerrainArt {
            images: HashMap::new(),
            tiles: 12.0,
        };
        assert_eq!(art.uv(Vec2::ZERO), Vec2::ZERO);
        assert_eq!(art.uv(Vec2::new(12.0, -6.0)), Vec2::new(1.0, -0.5));
    }
}
