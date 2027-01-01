//! Generated art: the manifest written by `tools/art/post.py` and the
//! texture handles it points at.
//!
//! The manifest (`assets/data/art.roe`) is embedded at compile time; images
//! load through Bevy's asset server so the browser fetches them over HTTP.

#[cfg(any(target_arch = "wasm32", test))]
mod ahead;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::LazyLock;
use std::time::Duration;

use bevy::asset::{LoadState, RenderAssetUsages, UntypedAssetId};
use bevy::ecs::system::NonSend;
use bevy::image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::sprite::Anchor;
use serde::Deserialize;
use shared::{
    Biome, BuildingType, Culture, EntityId, EntityType, PlayerId, ResourceType, Side, UnitType,
};

use super::pictures::COVER;
use super::sheets::{Picture, Sheets, Wanted};

mod wardrobe;

use crate::session::UnitLook;
use wardrobe::Wardrobe;

const MANIFEST: &str = include_str!("../../assets/data/art.roe");

#[derive(Deserialize, Clone)]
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
#[derive(Deserialize, Clone)]
struct AnimDef {
    frames: u32,
    /// Physical cells across the texture. Long clips wrap in heading-major
    /// order, so the same linear atlas index still selects each pose.
    #[serde(default)]
    columns: Option<u32>,
    fps: f32,
    frame: (u32, u32),
    anchor: (f32, f32),
    /// A sheet of its own, when this animation is not `{anim}` in the
    /// unit's sheet (the cargo ship shared by earlier siege engines).
    #[serde(default)]
    sheet: Option<String>,
    /// Texture pixels per world pixel for that sheet, when it isn't the
    /// unit's.
    #[serde(default)]
    density: Option<f32>,
    /// Headings in this clip, when it isn't the look's `directions`.
    /// Old manifests omit it. RON writes `Some(16)`.
    #[serde(default)]
    directions: Option<u32>,
    /// Tiles of displayed travel that play one cycle. Absent clips advance
    /// on a clock, as before. RON writes `Some(2.25)`.
    #[serde(default)]
    stride: Option<f32>,
    /// A distance cycle with no planted foot. Can also play in reverse.
    #[serde(default)]
    rolling: bool,
}

#[derive(Deserialize, Clone)]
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

/// One climate's ground details (`render::doodads`): small things lying on
/// the ground, packed into one image.
#[derive(Deserialize, Clone)]
pub struct DoodadDef {
    path: String,
    /// The image's size in texture pixels.
    size: (u32, u32),
    /// Texture pixels per world pixel.
    density: f32,
    items: Vec<DoodadItemDef>,
}

#[derive(Deserialize, Clone)]
struct DoodadItemDef {
    /// (x, y, width, height) in texture pixels, from the image's top left.
    rect: (u32, u32, u32, u32),
    /// Where the item meets the ground, in texture pixels from the left and
    /// from the bottom of its rect.
    anchor: (f32, f32),
}

/// One climate's ground details, loaded.
pub struct DoodadArt {
    pub image: Handle<Image>,
    pub items: Vec<DoodadItem>,
}

/// One ground detail in its image.
pub struct DoodadItem {
    /// Its texture coordinates in the image: (left, top) and (right,
    /// bottom), from 0 to 1.
    pub uv: [Vec2; 2],
    /// Its size in world pixels.
    pub size: Vec2,
    /// Where it meets the ground, in world pixels from its bottom left.
    pub anchor: Vec2,
}

impl DoodadArt {
    fn new(def: &DoodadDef, image: Handle<Image>) -> Self {
        let texels = Vec2::new(def.size.0 as f32, def.size.1 as f32);
        let items = def
            .items
            .iter()
            .map(|item| {
                let (x, y, w, h) = item.rect;
                let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
                DoodadItem {
                    uv: [Vec2::new(x, y) / texels, Vec2::new(x + w, y + h) / texels],
                    size: Vec2::new(w, h) / def.density,
                    anchor: Vec2::new(item.anchor.0, item.anchor.1) / def.density,
                }
            })
            .collect();
        Self { image, items }
    }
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
    /// Ground details per climate, by `Biome::key` (`render::doodads`).
    #[serde(default)]
    doodads: HashMap<String, DoodadDef>,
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
    /// Wait for team paint during the fade. A failed mask should not
    /// prevent a loaded base from replacing the old sprite indefinitely.
    pub(crate) fn ready(&self, images: &Assets<Image>, server: Option<&AssetServer>) -> bool {
        images.contains(self.layers.base.id())
            && self.layers.team.as_ref().is_none_or(|h| {
                images.contains(h.id()) || server.is_some_and(|s| s.load_state(h.id()).is_failed())
            })
    }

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
/// the water; boats `Sail` and fishing boats `Fish`; an aircraft's are poses
/// more than steps in time, and `crate::aircraft` picks the frame. A sheet
/// without one plays `Idle` instead.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum CitizenAnim {
    Idle,
    Walk,
    Chop,
    Mine,
    Sow,
    Reap,
    Saw,
    Kneel,
    DrillKneel,
    Service,
    Hammer,
    Row,
    Sail,
    Fish,
    /// A soldier striking: one loop is one blow.
    Attack,
    /// An aircraft flying level, and leaning into a turn to its left or its
    /// right.
    Fly,
    Left,
    Right,
    /// One coming down out of control, and what is left of it.
    Spin,
    Wreck,
}

impl CitizenAnim {
    /// A new town can put its citizens straight to work building.
    const FIRST_ORDERS: [Self; 5] = [Self::Idle, Self::Walk, Self::Kneel, Self::Saw, Self::Hammer];

    const ALL: [CitizenAnim; 20] = [
        CitizenAnim::Idle,
        CitizenAnim::Walk,
        CitizenAnim::Chop,
        CitizenAnim::Mine,
        CitizenAnim::Sow,
        CitizenAnim::Reap,
        CitizenAnim::Saw,
        CitizenAnim::Kneel,
        CitizenAnim::DrillKneel,
        CitizenAnim::Service,
        CitizenAnim::Hammer,
        CitizenAnim::Row,
        CitizenAnim::Sail,
        CitizenAnim::Fish,
        CitizenAnim::Attack,
        CitizenAnim::Fly,
        CitizenAnim::Left,
        CitizenAnim::Right,
        CitizenAnim::Spin,
        CitizenAnim::Wreck,
    ];
    /// What every citizen sheet must have.
    const CITIZEN: [CitizenAnim; 10] = [
        CitizenAnim::Idle,
        CitizenAnim::Walk,
        CitizenAnim::Attack,
        CitizenAnim::Chop,
        CitizenAnim::Mine,
        CitizenAnim::Sow,
        CitizenAnim::Reap,
        CitizenAnim::Saw,
        CitizenAnim::Kneel,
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
            CitizenAnim::Kneel => "kneel",
            CitizenAnim::DrillKneel => "drill_kneel",
            CitizenAnim::Service => "service",
            CitizenAnim::Hammer => "hammer",
            CitizenAnim::Row => "row",
            CitizenAnim::Sail => "sail",
            CitizenAnim::Fish => "fish",
            CitizenAnim::Attack => "attack",
            CitizenAnim::Fly => "fly",
            CitizenAnim::Left => "left",
            CitizenAnim::Right => "right",
            CitizenAnim::Spin => "spin",
            CitizenAnim::Wreck => "wreck",
        }
    }
}

#[derive(Clone)]
pub struct SheetAnim {
    pub layers: Layered,
    pub layout: Handle<TextureAtlasLayout>,
    pub frames: usize,
    pub fps: f32,
    /// A frame's size in world px, and the ground point in it: each
    /// animation's frames are cropped to their own bounds.
    pub size: Vec2,
    pub anchor: Anchor,
    /// Heading count, independent of the texture's physical row count.
    pub directions: usize,
    /// Tiles of displayed travel per cycle, when the clip is driven by
    /// distance. `None` keeps the clock.
    pub stride: Option<f32>,
    /// Wheels and tracks stop at their current phase instead of stepping
    /// to a footfall.
    pub rolling: bool,
    /// Whether its sheet has come. That can take a while ([`Sheets`]), and
    /// another clip stands in for it until then ([`CitizenArt::shown`]).
    pub here: bool,
}

/// An animated unit's sheets: citizens, boats, scholars.
pub struct CitizenArt {
    /// One-shot ground animation, no occlusion layer or sim commands.
    pub fall: Option<SheetAnim>,
    /// By animation; `Idle` is always there.
    anims: HashMap<CitizenAnim, SheetAnim>,
    /// A shared angle is needed when clips use different row counts.
    /// Cache this once for the look rather than scanning clips per sprite.
    pub shared_heading: bool,
    pub directions: usize,
    /// The idle frame's size and anchor: the unit standing (its click box
    /// and the height of its health bar).
    pub size: Vec2,
    pub anchor: Anchor,
    /// Ground contact width in world pixels.
    pub footprint: f32,
    /// Decoded size of all its sheets in full colour, in bytes.
    bytes: u64,
}

impl CitizenArt {
    fn sheets(&self) -> impl Iterator<Item = &SheetAnim> {
        self.anims.values().chain(&self.fall)
    }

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

    /// The sheet to draw for `anim`: its own, or, while that is on its way,
    /// the first of the others that is here (standing and walking before any
    /// work). If none is, its own again, to be drawn as soon as it comes.
    pub fn shown(&self, anim: CitizenAnim) -> &SheetAnim {
        let own = self.anim(anim);
        if own.here {
            return own;
        }
        CitizenAnim::ALL
            .iter()
            .filter_map(|anim| self.anims.get(anim))
            .find(|sheet| sheet.here)
            .unwrap_or(own)
    }

    /// Whether this look can replace the one still being drawn. A plane
    /// in the air can use level flight for a turn, never its parked pose.
    pub fn any_here(&self) -> bool {
        if let Some(fly) = self.anims.get(&CitizenAnim::Fly) {
            return fly.here;
        }
        self.anims.values().any(|sheet| sheet.here)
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
    /// Ground details of the climates loaded, where the manifest has them.
    pub doodads: HashMap<Biome, DoodadArt>,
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

/// Keep HUD images and off-screen scenery out of the browser's initial
/// request queue. Reading the entry starts Bevy's usual asynchronous load
/// once. Desktop keeps its existing prefetch behaviour.
pub(crate) type ArtEntry<T> = LazyLock<T, Box<dyn FnOnce() -> T + Send + Sync>>;

pub(crate) fn art_entry<T>(load: impl FnOnce() -> T + Send + Sync + 'static) -> ArtEntry<T> {
    let entry: ArtEntry<T> = LazyLock::new(Box::new(load));
    if !cfg!(target_arch = "wasm32") {
        LazyLock::force(&entry);
    }
    entry
}

fn is_signature_portrait(name: &str) -> bool {
    shared::SignatureArt::ALL
        .iter()
        .any(|model| model.key() == name)
}

fn portrait_entry(server: &AssetServer, name: &str, path: &str) -> ArtEntry<Layered> {
    let server = server.clone();
    let path = path.to_owned();
    let load = move || load_layers(&server, &path, Kept::Mask);
    // Even on desktop, most signatures will never appear on a card.
    if is_signature_portrait(name) {
        LazyLock::new(Box::new(load))
    } else {
        art_entry(load)
    }
}

fn sprite_entry(server: &AssetServer, def: &SpriteDef, density: f32) -> ArtEntry<ArtSprite> {
    let server = server.clone();
    let def = def.clone();
    art_entry(move || sprite_art(&server, &def, density))
}

/// Art available to the client. On the web, common sprites and HUD
/// portraits are requested when first drawn. Match-specific art includes
/// - each culture's buildings and citizens, while a match has a player of
///   that culture ([`load_match_cultures`]);
/// - terrain, trees and peaks, for the climates on the match's map
///   ([`ArtAssets::load_biomes`]);
/// - a unit's idle sheets at its trainer, the rest once queued locally
///   or on the map, and a wonder once on the map or being placed
///   ([`load_needed_art`]); they are let go a while after nothing needs
///   them.
#[derive(Resource)]
pub struct ArtAssets {
    sprites: HashMap<String, ArtEntry<ArtSprite>>,
    /// Building looks to prefetch after the starting city and map arrive.
    after_opening: Vec<String>,
    /// The sheets loaded for citizens (what the loaded cultures wear in the
    /// eras in play) and for other animated units (as they are needed).
    wardrobe: Wardrobe,
    pub terrain: TerrainArt,
    portraits: HashMap<String, ArtEntry<Layered>>,
    /// Everything in the manifest, by when it loads.
    catalog: Catalog,
    density: f32,
    /// The cultures loaded, in [`Culture::ALL`] order.
    loaded: Vec<Culture>,
    /// The climates loaded, in [`Biome::ALL`] order.
    biomes: Vec<Biome>,
    /// Images of the loaded cultures and climates still on their way (a
    /// match waits for them).
    pending: HashMap<Group, Vec<UntypedAssetId>>,
    /// Units and wonders loaded on demand, by manifest name.
    on_demand: HashMap<String, LastUse>,
    /// What each era's art adds to a sprite's name (era 1 first): `None`
    /// for the era the plain art is ([`sim::EraDef::art`]).
    era_keys: Vec<Option<String>>,
    /// The culture-and-era pairs whose looks are loaded: each culture in
    /// the eras its own players are in, or advancing into
    /// ([`sorted_pairs`]). Empty until a match says.
    pairs: Vec<(Culture, u8)>,
    /// The eras of those pairs, for the portraits of an era's looks.
    eras: Vec<u8>,
    /// Eras whose unit portraits stay loaded besides those: the tiers
    /// players' units are drawn in (a Fusilier's after every player has
    /// moved on to the Modern era).
    unit_eras: Vec<u8>,
    /// The unit sheets, which come in the order they are wanted in.
    sheets: Sheets,
    /// The sheets a match waits for before it opens: those that the units in
    /// view are drawn from ([`Self::rank_sheets`]).
    in_view: Vec<UntypedAssetId>,
    /// Whether the match's units have been placed, so that it is known which
    /// are in view.
    placed: bool,
    /// The culture whose art the match waits for: the local player's.
    local: Culture,
}

/// The two smallest sites cover the first farms, mines, camps and halls.
/// Start with the foundation and frame. The full scaffold can come later.
const FIRST_SITES: [u32; 2] = [2, 3];
/// How much longer to wait for scaffolding once the town is playable.
const SITE_GRACE: Duration = Duration::from_millis(500);

/// Avoid formatting the keys every frame while a stage is arriving.
fn scaffold_keys(footprint: u32) -> [&'static str; 3] {
    const KEYS: [[&str; 3]; shared::MAX_FOOTPRINT as usize - 1] = [
        ["scaffold_foundation_2", "scaffold_frame_2", "scaffold_2"],
        ["scaffold_foundation_3", "scaffold_frame_3", "scaffold_3"],
        ["scaffold_foundation_4", "scaffold_frame_4", "scaffold_4"],
        ["scaffold_foundation_5", "scaffold_frame_5", "scaffold_5"],
        ["scaffold_foundation_6", "scaffold_frame_6", "scaffold_6"],
    ];
    KEYS[(footprint.clamp(2, shared::MAX_FOOTPRINT) - 2) as usize]
}

/// When a piece of art loads.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Group {
    /// At startup, for good.
    Always,
    /// A visible construction site, or a first foundation in a web skirmish.
    Worksite,
    /// With a match that has a player of this culture, in the eras whose
    /// look it is.
    Culture(Culture),
    /// An era's look that every culture draws (no culture has one of its
    /// own in that era: `barracks_industrial`, or something with one
    /// look for every culture, as a wall's pieces and a merchant's camp:
    /// `wall_post_industrial`), with a match that has a player in that era.
    Shared,
    /// With a match whose map has this climate.
    Biome(Biome),
    /// When a match has one, or one is being placed.
    Wonder,
}

impl Group {
    /// Whether a match of a player of `local` waits for this art. A rival's
    /// culture comes while the match goes on.
    fn holds_a_match(&self, local: Culture) -> bool {
        !matches!(self, Group::Culture(culture) if *culture != local)
    }
}

/// The manifest sorted by when each piece loads.
#[derive(Default)]
struct Catalog {
    /// Sprites that load at startup.
    always: Vec<(String, SpriteDef)>,
    /// One set of stages per footprint, shared by every era and culture.
    worksites: Vec<(String, SpriteDef)>,
    /// Sprites with a look per culture or per era (buildings, a farm's
    /// stages, dockyards), by manifest name: they load as the cultures and
    /// eras in a match draw them.
    looks: HashMap<String, SpriteDef>,
    /// Their names without a culture or an era (`barracks`, `farm_tilled`,
    /// `dockyard_px`), sorted.
    bases: Vec<String>,
    /// Citizen sheets, by manifest name (`citizen`, `citizen_asian`,
    /// `citizen_industrial`).
    citizens: HashMap<String, CitizenDef>,
    biomes: HashMap<Biome, BiomeDefs>,
    wonders: HashMap<String, SpriteDef>,
    /// Animated units other than citizens, by manifest name.
    units: HashMap<String, CitizenDef>,
    /// Portraits of an era's look (`barracks_industrial`), by name, with
    /// their manifest paths: they load while their era is in play.
    era_portraits: HashMap<String, String>,
    /// Plain names in an era (`town_center_ancient`) that are the European
    /// look only, because another culture has one of its own in that era
    /// (`town_center_asian_ancient`). Every other plain name in an era is a
    /// look all cultures share.
    own_era_looks: HashSet<String>,
    /// Which group each sprite in the manifest is in.
    groups: HashMap<String, Group>,
}

/// A climate's art in the manifest: its terrain textures (by
/// [`terrain_name`]) and its trees and peaks.
#[derive(Default)]
struct BiomeDefs {
    terrain: Vec<(String, String)>,
    doodads: Option<DoodadDef>,
    sprites: Vec<(String, SpriteDef)>,
}

impl Catalog {
    /// Sort the manifest's art. `wonders` are the wonders' sprite names.
    /// Portraits are left out: those of an era's look go in
    /// `era_portraits`, the rest load at startup ([`load_art_assets`]).
    fn new(manifest: Manifest, wonders: &[&str], eras: &[Option<String>]) -> Catalog {
        let mut catalog = Catalog::default();
        let names: HashSet<String> = manifest.sprites.keys().cloned().collect();
        let has = |name: &str| names.contains(name);
        let citizens: Vec<(String, CitizenDef)> =
            std::iter::once(("citizen".to_owned(), manifest.citizen))
                .chain(
                    manifest
                        .citizens
                        .into_iter()
                        .map(|(key, def)| (format!("citizen_{key}"), def)),
                )
                .collect();
        catalog.own_era_looks = own_era_looks(
            names
                .iter()
                .chain(manifest.units.keys())
                .chain(manifest.portraits.keys())
                .chain(citizens.iter().map(|(name, _)| name)),
            eras,
        );
        let mut bases = HashSet::new();
        for (name, def) in manifest.sprites {
            let group = group_of(&name, has, wonders, eras, &catalog.own_era_looks);
            catalog.groups.insert(name.clone(), group);
            match group {
                Group::Always => catalog.always.push((name, def)),
                Group::Worksite => catalog.worksites.push((name, def)),
                Group::Culture(_) | Group::Shared => {
                    // Seated groups share all universities' bench coordinates.
                    // They follow the university, not ordinary culture fallback.
                    if !CLASSROOMS.contains(&name.as_str()) {
                        bases.insert(base_of(&name, eras).to_owned());
                    }
                    catalog.looks.insert(name, def);
                }
                Group::Biome(biome) => catalog
                    .biomes
                    .entry(biome)
                    .or_default()
                    .sprites
                    .push((name, def)),
                Group::Wonder => {
                    catalog.wonders.insert(name, def);
                }
            }
        }
        catalog.bases = bases.into_iter().collect();
        catalog.bases.sort();
        catalog.citizens = citizens.into_iter().collect();
        catalog.era_portraits = manifest
            .portraits
            .into_iter()
            .filter(|(name, _)| era_of_name(name, eras).is_some())
            .collect();
        for layer in TerrainLayer::ALL {
            for biome in Biome::ALL {
                let name = terrain_name(layer, biome);
                if let Some(path) = manifest.terrain.layers.get(&name) {
                    catalog
                        .biomes
                        .entry(biome)
                        .or_default()
                        .terrain
                        .push((name, path.clone()));
                }
            }
        }
        for biome in Biome::ALL {
            if let Some(def) = manifest.doodads.get(biome.key()) {
                catalog.biomes.entry(biome).or_default().doodads = Some(def.clone());
            }
        }
        catalog.units = manifest.units;
        catalog
    }

    /// The manifest name of what `need` is drawn with, if the manifest has
    /// it: a unit's look in its culture, or its one look for every culture.
    fn need_name(&self, need: Need, eras: &[Option<String>]) -> Option<String> {
        match need {
            Need::Unit(_, _, UnitLook::Signature(key))
            | Need::Trainable(_, _, UnitLook::Signature(key)) => self
                .units
                .get_key_value(key.key())
                .map(|(name, _)| name.clone()),
            Need::Unit(unit, culture, UnitLook::Era(era))
            | Need::Trainable(unit, culture, UnitLook::Era(era)) => {
                let name = unit_art(unit)?;
                looks(name, culture, era_key(eras, era), &self.own_era_looks)
                    .into_iter()
                    .find(|name| self.units.contains_key(name))
            }
            Need::Wonder(building) => {
                let name = building_art(building);
                self.wonders.contains_key(name).then(|| name.to_owned())
            }
        }
    }
}

/// Which culture a sprite in the manifest belongs to, if any: one ending in
/// another culture's key is that culture's (`barracks_asian`); one that has
/// such a variant is the European look (`barracks`); the rest (trees,
/// peaks, scaffolding, wonders) look alike in every culture.
fn culture_of(name: &str, has: impl Fn(&str) -> bool, eras: &[Option<String>]) -> Option<Culture> {
    // An era's look belongs where the plain one does.
    let name = without_era(name, eras);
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

/// Which climate a sprite in the manifest is drawn in, if it has looks per
/// climate: one ending in a climate's key is that climate's
/// (`tree_0_winter`); one that has such a variant is the temperate look
/// (`tree_0`), which also stands in where a climate has none.
fn biome_of(name: &str, has: impl Fn(&str) -> bool, eras: &[Option<String>]) -> Option<Biome> {
    let name = without_era(name, eras);
    let others = Biome::ALL.into_iter().filter(|&b| b != Biome::Temperate);
    for biome in others.clone() {
        if name.ends_with(&format!("_{}", biome.key())) {
            return Some(biome);
        }
    }
    others
        .into_iter()
        .any(|biome| has(&in_biome(name, biome)))
        .then_some(Biome::Temperate)
}

/// When a sprite in the manifest loads. `own` are the plain names in an
/// era that are the European look only ([`own_era_looks`]).
fn group_of(
    name: &str,
    has: impl Fn(&str) -> bool,
    wonders: &[&str],
    eras: &[Option<String>],
    own: &HashSet<String>,
) -> Group {
    // A single shared look, including when captured by an earlier empire.
    if name == building_art(BuildingType::MissileSilo) {
        return Group::Shared;
    }
    if name.starts_with("scaffold_") {
        return Group::Worksite;
    }
    if wonders.contains(&without_era(name, eras)) {
        return Group::Wonder;
    }
    // Major cities first appear in Industrial. Their European key has
    // regional siblings in that era but no medieval sprite to look up.
    if own.contains(name) {
        return Group::Culture(Culture::European);
    }
    if let Some(culture) = culture_of(name, &has, eras) {
        return if culture == Culture::European && era_of_name(name, eras).is_some() {
            Group::Shared
        } else {
            Group::Culture(culture)
        };
    }
    // An era's look of something every culture draws alike (a wall's
    // pieces, a merchant's camp) loads with its era too; only the plain
    // look loads at startup.
    if era_of_name(name, eras).is_some() {
        return Group::Shared;
    }
    // Fitted gate tiers load with the match, like era wall looks (not at
    // startup with the plain gate towers and posts).
    if name.starts_with("gate_") && name.contains("_w") {
        return Group::Shared;
    }
    match biome_of(name, &has, eras) {
        Some(biome) => Group::Biome(biome),
        None => Group::Always,
    }
}

/// The era (from 1) a sprite name is the look of, if it ends in an era's
/// key (`town_center_asian_industrial`).
fn era_of_name(name: &str, eras: &[Option<String>]) -> Option<u8> {
    eras.iter().enumerate().find_map(|(index, key)| {
        let key = key.as_deref()?;
        let era = u8::try_from(index + 1).ok()?;
        name.strip_suffix(key)?.ends_with('_').then_some(era)
    })
}

/// `name` without its era key, if it has one.
fn without_era<'a>(name: &'a str, eras: &[Option<String>]) -> &'a str {
    eras.iter()
        .flatten()
        .find_map(|key| name.strip_suffix(key.as_str())?.strip_suffix('_'))
        .unwrap_or(name)
}

/// What era `era`'s art adds to a name, if it has a look of its own.
fn era_key(eras: &[Option<String>], era: u8) -> Option<&str> {
    eras.get(usize::from(era).checked_sub(1)?)?.as_deref()
}

/// Which of the era portraits `names` to keep loaded: those of the eras in
/// play (`eras`), and of the eras units are drawn in (`unit_eras`).
fn portraits_wanted<'a>(
    names: impl Iterator<Item = &'a String>,
    keys: &[Option<String>],
    eras: &[u8],
    unit_eras: &[u8],
) -> Vec<String> {
    names
        .filter(|name| {
            era_of_name(name, keys)
                .is_some_and(|era| eras.contains(&era) || unit_eras.contains(&era))
        })
        .cloned()
        .collect()
}

/// `name` without its era key or its culture's key (`town_center_asian_industrial`
/// is `town_center`): what it is a look of.
fn base_of<'a>(name: &'a str, eras: &[Option<String>]) -> &'a str {
    let name = without_era(name, eras);
    Culture::ALL
        .into_iter()
        .filter(|&culture| culture != Culture::European)
        .find_map(|culture| {
            name.strip_suffix(culture.key())
                .and_then(|rest| rest.strip_suffix('_'))
        })
        .unwrap_or(name)
}

/// The plain names in an era that are the European look only, because
/// some other culture has a look of its own in that era: of
/// `town_center_asian_ancient`, `town_center_ancient`. `names` is
/// everything in the manifest. Any other plain name in an era is a look
/// every culture shares (`barracks_industrial`), so it comes before a
/// culture's look from another era ([`looks`]).
fn own_era_looks<'a>(
    names: impl IntoIterator<Item = &'a String>,
    eras: &[Option<String>],
) -> HashSet<String> {
    let mut own = HashSet::new();
    for name in names {
        let Some(key) = era_of_name(name, eras).and_then(|era| era_key(eras, era)) else {
            continue;
        };
        let in_culture = without_era(name, eras);
        let base = base_of(name, eras);
        if base != in_culture {
            own.insert(format!("{base}_{key}"));
        }
    }
    own
}

/// The names to try for `name` in `culture` and an era with `era` key,
/// best first: the culture's look in that era, the look every culture
/// shares in that era (a plain name in the era that isn't in `own`, see
/// [`own_era_looks`]), the culture's plain look, and the plain look. So an
/// era looks like that era wherever it has art, and a culture keeps its own
/// look where the era has none of its own for it.
fn looks(name: &str, culture: Culture, era: Option<&str>, own: &HashSet<String>) -> Vec<String> {
    let in_culture = cultured(name, culture);
    let mut names = Vec::with_capacity(4);
    if let Some(era) = era {
        names.push(format!("{in_culture}_{era}"));
        let shared = format!("{name}_{era}");
        if culture != Culture::European && !own.contains(&shared) {
            names.push(shared);
        }
    }
    names.push(in_culture);
    if culture != Culture::European {
        names.push(name.to_owned());
    }
    names
}

/// One cropped overlay for each nonzero scholar count. The empty
/// benches are part of the building itself. The files keep the suffix of
/// the original river-city study, but every college uses the same layout.
pub(crate) const CLASSROOMS: [&str; 6] = [
    "university_class_1_asian",
    "university_class_2_asian",
    "university_class_3_asian",
    "university_class_4_asian",
    "university_class_5_asian",
    "university_class_6_asian",
];

/// The best look of each pair ([`looks`]) for each of `bases`. Keep every
/// name in use, but list only the cultures that need to start waiting for
/// it. A pair in `previous` already has its pictures or its own wait.
fn wanted_looks(
    previous: &[(Culture, u8)],
    bases: &[String],
    pairs: &[(Culture, u8)],
    keys: &[Option<String>],
    own: &HashSet<String>,
    has: impl Fn(&str) -> bool,
) -> BTreeMap<String, Vec<Culture>> {
    let mut wanted: BTreeMap<String, Vec<Culture>> = BTreeMap::new();
    for &(culture, era) in pairs {
        let added = !previous.contains(&(culture, era));
        for base in bases {
            // Do not load a future medieval city as an ancient fallback.
            if base == crate::cities::CitySize::Large.art() && era_key(keys, era) == Some("ancient")
            {
                continue;
            }
            let best = looks(base, culture, era_key(keys, era), own)
                .into_iter()
                .find(|name| has(name));
            if let Some(name) = best {
                let mut include = |name: String| {
                    let drawn_by = wanted.entry(name).or_default();
                    if added && !drawn_by.contains(&culture) {
                        drawn_by.push(culture);
                    }
                };
                include(name);
                if base == "university" {
                    for layer in CLASSROOMS.into_iter().filter(|name| has(name)) {
                        include(layer.to_owned());
                    }
                }
            }
        }
    }
    wanted
}

/// `pairs` of a culture and an era, each once, in [`Culture::ALL`] order
/// and then by era.
fn sorted_pairs(pairs: impl IntoIterator<Item = (Culture, u8)>) -> Vec<(Culture, u8)> {
    let place = |culture: Culture| Culture::ALL.iter().position(|c| *c == culture);
    let mut pairs: Vec<(Culture, u8)> = pairs.into_iter().collect();
    pairs.sort_unstable_by_key(|&(culture, era)| (place(culture), era));
    pairs.dedup();
    pairs
}

/// Stop waiting for `dropped` images: a handle let go of never arrives,
/// and a match waiting for it would wait for ever.
fn forget_pending(
    pending: &mut HashMap<Group, Vec<UntypedAssetId>>,
    dropped: &HashSet<UntypedAssetId>,
) {
    for images in pending.values_mut() {
        images.retain(|id| !dropped.contains(id));
    }
}

/// Something a match needs drawn that is loaded only when it does.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Need {
    /// A unit on the map or in a local queue, in the culture and era it wears.
    Unit(UnitType, Culture, UnitLook),
    /// A building can train this unit. Its idle pose is enough for now.
    Trainable(UnitType, Culture, UnitLook),
    /// A wonder (one look for every culture).
    Wonder(BuildingType),
}

/// How long art nobody needs is kept, in seconds, so a unit trained again
/// soon after the last one died isn't fetched again.
const LINGER_SECONDS: f64 = 60.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Clips {
    Idle,
    All,
}

/// What holds a match while its art comes in. On the web a town with no
/// other buildings can let those come later. Only a new local skirmish
/// can also count on its workers starting at home.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StartArt {
    All,
    Town,
    FirstOrders,
}

impl StartArt {
    fn for_match(
        web: bool,
        session: &crate::session::SimSession,
        snapshot: &shared::WorldSnapshot,
        tutorial: bool,
    ) -> Self {
        if !web || snapshot.tick != 0 || snapshot.entities.iter().any(|e| {
            matches!(e.entity_type, EntityType::Building(kind) if kind != BuildingType::TownCenter)
        }) {
            Self::All
        } else if session.remote || session.loaded || session.prepared || session.watching() || tutorial {
            Self::Town
        } else {
            Self::FirstOrders
        }
    }
}

/// Seconds of real time. A trainer keeps the idle pose warm without
/// extending the lifetime of a departed unit's other clips.
struct LastUse {
    needed: f64,
    full: Option<f64>,
    /// Set by a live unit or queue, or by a look still being drawn
    /// while the next era's sheets arrive. Consumed once per frame.
    wants_full: bool,
}

/// What a unit the player can see is drawn from ([`ArtAssets::rank_sheets`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Drawn {
    pub kind: UnitType,
    pub culture: Culture,
    pub look: UnitLook,
    pub anim: CitizenAnim,
    pub in_view: bool,
    /// Its silhouette shows, as something hides it.
    pub behind: bool,
    /// It is drawn in the look it had before this one until this one comes.
    pub stands_in: bool,
}

/// Texture memory of the art loaded, by kind, for the debug readout.
pub struct ArtMemory {
    pub label: &'static str,
    pub images: usize,
    /// Decoded size, in bytes (4 a texel, and 1 of an 8-bit unit sheet), of
    /// the images that have arrived or whose size the manifest gives.
    pub bytes: u64,
}

impl ArtAssets {
    /// The cultures whose art is loaded.
    pub fn loaded_cultures(&self) -> &[Culture] {
        &self.loaded
    }

    /// Load what is drawn in `pairs` that isn't loaded: a culture, and an
    /// era (from 1) a player of that culture is in or advancing into. And
    /// let go of what none of them draws any more (its images are freed
    /// once nothing draws them). That is each building's best look
    /// ([`looks`]) and the citizens' dress for each pair, and the portraits
    /// of the pairs' eras and of `unit_eras`. A culture is loaded only in
    /// its own players' eras: with a rival three eras ahead, neither's
    /// buildings load in the other's era. The handles exist at once; the
    /// images arrive over the next frames ([`ArtAssets::check_match_art`]).
    /// Returns whether anything changed.
    pub(crate) fn load_looks(
        &mut self,
        pairs: &[(Culture, u8)],
        unit_eras: &[u8],
        start: StartArt,
        asset_server: &AssetServer,
        layouts: &mut Assets<TextureAtlasLayout>,
    ) -> bool {
        let sorted = |eras: &mut Vec<u8>| {
            eras.sort_unstable();
            eras.dedup();
        };
        let pairs = sorted_pairs(pairs.iter().copied());
        let mut unit_eras = unit_eras.to_vec();
        sorted(&mut unit_eras);
        // An empty list means the menu is letting go of the last match.
        // The list may already be empty from resetting its opening wait.
        if !pairs.is_empty() && self.pairs == pairs && self.unit_eras == unit_eras {
            return false;
        }
        self.loaded = Culture::ALL
            .into_iter()
            .filter(|culture| pairs.iter().any(|(c, _)| c == culture))
            .collect();
        self.eras = pairs.iter().map(|&(_, era)| era).collect();
        sorted(&mut self.eras);
        // A new rival or a change of unit tiers mustn't hold up play on
        // jobs or buildings we deliberately put off for the local player.
        // A new match always begins with an empty list, even on a restore.
        let previous = std::mem::replace(&mut self.pairs, pairs);
        self.unit_eras = unit_eras;
        let catalog = &self.catalog;
        let sprites = wanted_looks(
            &previous,
            &catalog.bases,
            &self.pairs,
            &self.era_keys,
            &catalog.own_era_looks,
            |name| catalog.looks.contains_key(name),
        );
        let citizens = wanted_looks(
            &previous,
            &["citizen".to_owned()],
            &self.pairs,
            &self.era_keys,
            &catalog.own_era_looks,
            |name| catalog.citizens.contains_key(name),
        );
        let portraits = portraits_wanted(
            catalog.era_portraits.keys(),
            &self.era_keys,
            &self.eras,
            &self.unit_eras,
        );

        // Let go of what nobody draws now, and stop waiting for it.
        let mut dropped: HashSet<UntypedAssetId> = HashSet::new();
        let unwanted: Vec<String> = self
            .sprites
            .keys()
            .filter(|name| catalog.looks.contains_key(*name) && !sprites.contains_key(*name))
            .cloned()
            .collect();
        for name in unwanted {
            if let Some(sprite) = self.sprites.remove(&name) {
                if let Some(loaded) = LazyLock::get(&sprite) {
                    dropped.extend(loaded.layers.ids());
                }
            }
        }
        for name in catalog.citizens.keys() {
            if citizens.contains_key(name) {
                continue;
            }
            if let Some(art) = self.wardrobe.let_go(name) {
                dropped.extend(art.sheets().flat_map(|sheet| sheet.layers.ids()));
            }
        }
        self.portraits.retain(|name, _| {
            !catalog.era_portraits.contains_key(name) || portraits.contains(name)
        });
        let loaded = &self.loaded;
        self.pending
            .retain(|group, _| !matches!(group, Group::Culture(c) if !loaded.contains(c)));
        forget_pending(&mut self.pending, &dropped);
        self.in_view.retain(|id| !dropped.contains(id));

        // Load what is missing. A match waits for what its cultures draw,
        // looks every culture shares included.
        self.after_opening.retain(|name| sprites.contains_key(name));
        for (name, drawn_by) in sprites {
            if drawn_by.is_empty() {
                continue;
            }
            let sprite = self
                .sprites
                .entry(name.clone())
                .or_insert_with(|| sprite_entry(asset_server, &catalog.looks[&name], self.density));
            if start != StartArt::All
                && base_of(&name, &self.era_keys) != building_art(BuildingType::TownCenter)
            {
                if !self.after_opening.contains(&name) {
                    self.after_opening.push(name);
                }
                continue;
            }
            let images: Vec<UntypedAssetId> = sprite.layers.ids().collect();
            for culture in drawn_by {
                self.pending
                    .entry(Group::Culture(culture))
                    .or_default()
                    .extend(images.iter().copied());
            }
        }
        let mut stagger = HashSet::new();
        for (name, drawn_by) in citizens {
            if drawn_by.is_empty() {
                continue;
            }
            let load = || {
                let def = &catalog.citizens[&name];
                citizen_art(
                    &mut self.sheets,
                    layouts,
                    def,
                    self.density,
                    Clips::All,
                    None,
                )
            };
            let Some(art) = self.wardrobe.load(&name, load) else {
                continue;
            };
            let images: Vec<UntypedAssetId> = if start == StartArt::FirstOrders {
                stagger.extend(art.sheets().flat_map(|sheet| sheet.layers.ids()));
                CitizenAnim::FIRST_ORDERS
                    .into_iter()
                    .flat_map(|anim| art.anim(anim).layers.ids())
                    .collect()
            } else {
                art.sheets().flat_map(|sheet| sheet.layers.ids()).collect()
            };
            for culture in drawn_by {
                self.pending
                    .entry(Group::Culture(culture))
                    .or_default()
                    .extend(images.iter().copied());
            }
        }
        if start == StartArt::FirstOrders {
            self.sheets
                .stagger_opening(|id| stagger.contains(&id.untyped()));
            let mut sites = Vec::new();
            for tiles in FIRST_SITES {
                for stage in 0..2 {
                    if let Some(sprite) = self.scaffold(tiles, stage, true) {
                        sites.extend(sprite.layers.ids());
                    }
                }
            }
            self.pending.insert(Group::Worksite, sites);
        }
        for name in portraits {
            if !self.portraits.contains_key(&name) {
                let layers = portrait_entry(asset_server, &name, &catalog.era_portraits[&name]);
                self.portraits.insert(name, layers);
            }
        }
        true
    }

    /// Whether `culture`'s looks in `era` are loaded (a player of that
    /// culture is in the era or advancing into it, as of the last
    /// [`Self::load_looks`]). Until then a building is drawn in whatever
    /// look is there, and must be drawn again once they are.
    pub fn has_look(&self, culture: Culture, era: u8) -> bool {
        self.pairs.contains(&(culture, era))
    }

    /// What era `era`'s art adds to a name, if it has a look of its own.
    pub fn era_key(&self, era: u8) -> Option<&str> {
        era_key(&self.era_keys, era)
    }

    /// Load the terrain textures, trees and peaks of the climates a map has
    /// (and the temperate ones, which stand in where a climate has no look
    /// of its own), and let go of the rest. Call it before the terrain and
    /// the map's trees are drawn.
    pub fn load_biomes(&mut self, on_map: &[Biome], asset_server: &AssetServer) {
        let wanted: Vec<Biome> = Biome::ALL
            .into_iter()
            .filter(|&biome| biome == Biome::Temperate || on_map.contains(&biome))
            .collect();
        if self.biomes == wanted {
            return;
        }
        for biome in self.biomes.clone() {
            if wanted.contains(&biome) {
                continue;
            }
            if let Some(defs) = self.catalog.biomes.get(&biome) {
                for (name, _) in &defs.sprites {
                    self.sprites.remove(name);
                }
                for (name, _) in &defs.terrain {
                    self.terrain.images.remove(name);
                }
                self.terrain.doodads.remove(&biome);
            }
            self.pending.remove(&Group::Biome(biome));
        }
        for &biome in &wanted {
            if self.biomes.contains(&biome) {
                continue;
            }
            let Some(defs) = self.catalog.biomes.get(&biome) else {
                continue;
            };
            let mut images = Vec::new();
            for (name, def) in &defs.sprites {
                let sprite = sprite_entry(asset_server, def, self.density);
                images.extend(sprite.layers.ids());
                self.sprites.insert(name.clone(), sprite);
            }
            for (name, path) in &defs.terrain {
                let image =
                    load_terrain(asset_server, path, name.split('_').next() == Some("water"));
                images.push(image.id().untyped());
                self.terrain.images.insert(name.clone(), image);
            }
            if let Some(def) = &defs.doodads {
                let image: Handle<Image> = asset_server.load(def.path.clone());
                images.push(image.id().untyped());
                self.terrain
                    .doodads
                    .insert(biome, DoodadArt::new(def, image));
            }
            self.pending.insert(Group::Biome(biome), images);
        }
        self.biomes = wanted;
    }

    /// Count just the local and shared requests that hold the simulation.
    /// Settled includes failures, so a missing file cannot block a match.
    fn check_match_art(
        &mut self,
        asset_server: &AssetServer,
        local: Culture,
        loading: &mut MatchArtLoading,
        now: Duration,
    ) {
        let sheets = &self.sheets;
        let waiting = |id: UntypedAssetId| {
            let image = id.try_typed::<Image>().ok();
            match image.and_then(|image| sheets.picture(image)) {
                Some(picture) => *picture == Picture::Coming,
                None => !matches!(
                    asset_server.load_state(id),
                    LoadState::Loaded | LoadState::Failed(_)
                ),
            }
        };
        // Units are placed, and looked for in view, at the end of a match's
        // first frame. It isn't open before that.
        let unplaced = usize::from(loading.opening() && !self.placed);
        let mut requests = unplaced;
        let mut pending = unplaced;
        let mut settle = |images: &mut Vec<UntypedAssetId>, held_for: bool| {
            let before = images.len();
            images.retain(|&id| waiting(id));
            if held_for {
                requests += before;
                pending += images.len();
            }
        };
        self.local = local;
        for (group, images) in &mut self.pending {
            settle(images, group.holds_a_match(local));
        }
        settle(&mut self.in_view, true);
        // The player may never place a building. If only its scaffolding
        // is late, stop waiting but keep the sprite handles downloading.
        if pending > 0
            && self
                .pending
                .get(&Group::Worksite)
                .is_some_and(|sites| sites.len() == pending)
        {
            let since = *loading.sites_since.get_or_insert(now);
            if loading.opened || now.saturating_sub(since) >= SITE_GRACE {
                self.pending.remove(&Group::Worksite);
                pending = 0;
            }
        }
        loading.observe(requests, pending);
        if !loading.waiting() && !self.after_opening.is_empty() && !sheets.jobs_queued() {
            // Keep bandwidth available for the next command. Prefetch in
            // manifest name order, independently of enemies under fog.
            // Placement can request any building ahead of this queue.
            let mut in_flight = 0;
            self.after_opening.retain(|name| {
                if in_flight >= 3 {
                    return true;
                }
                let Some(sprite) = self.sprites.get(name) else {
                    return false;
                };
                if sprite.layers.ids().any(waiting) {
                    in_flight += 1;
                    return true;
                }
                false
            });
        }
    }

    /// Cultures and eras can share a look. A unit in any of them takes
    /// precedence over every trainer, regardless of snapshot order.
    fn needed(&self, needs: &HashSet<Need>) -> HashMap<String, Clips> {
        let mut names = HashMap::with_capacity(needs.len());
        for &need in needs {
            let Some(name) = self.catalog.need_name(need, &self.era_keys) else {
                continue;
            };
            if matches!(need, Need::Trainable(..)) {
                names.entry(name).or_insert(Clips::Idle);
            } else {
                names.insert(name, Clips::All);
            }
        }
        names
    }

    /// Load what `needs` asks for, for a test that shows it.
    #[cfg(test)]
    pub(crate) fn load_now(
        &mut self,
        needs: &std::collections::HashSet<Need>,
        asset_server: &AssetServer,
        layouts: &mut Assets<TextureAtlasLayout>,
    ) {
        let needed = self.needed(needs);
        self.load_needs(&needed, 0.0, asset_server, layouts);
    }

    /// Load what of `needed` ([`Self::needed`]) isn't loaded, and let go of
    /// units and wonders nothing has needed for [`LINGER_SECONDS`]. `now` is
    /// in seconds of real time. Returns whether anything was loaded or let go.
    fn load_needs(
        &mut self,
        needed: &HashMap<String, Clips>,
        now: f64,
        asset_server: &AssetServer,
        layouts: &mut Assets<TextureAtlasLayout>,
    ) -> bool {
        let mut changed = false;
        let mut dress = |wardrobe: &mut Wardrobe, name: &str, clips| {
            let def = &self.catalog.units[name];
            let previous = wardrobe.let_go(name);
            wardrobe.load(name, || {
                citizen_art(
                    &mut self.sheets,
                    layouts,
                    def,
                    self.density,
                    clips,
                    previous,
                )
            });
        };
        for (name, &clips) in needed {
            if let Some(last) = self.on_demand.get_mut(name) {
                last.needed = now;
                last.wants_full |= clips == Clips::All;
                continue;
            }
            self.on_demand.insert(
                name.clone(),
                LastUse {
                    needed: now,
                    full: (clips == Clips::All).then_some(now),
                    wants_full: false,
                },
            );
            if let Some(def) = self.catalog.wonders.get(name) {
                let sprite = sprite_entry(asset_server, def, self.density);
                LazyLock::force(&sprite);
                self.sprites.insert(name.clone(), sprite);
            } else {
                dress(&mut self.wardrobe, name, clips);
            }
            changed = true;
        }
        // Give every new user a handle before dropping any old ones. Two
        // looks can trade the same rowing sheet in a single frame.
        for (name, last) in &mut self.on_demand {
            if std::mem::take(&mut last.wants_full) {
                last.needed = now;
                if last.full.replace(now).is_none() {
                    dress(&mut self.wardrobe, name, Clips::All);
                    changed = true;
                }
            }
        }
        // Never drop a handle the opening view is still waiting for.
        if !self.in_view.is_empty() {
            return changed;
        }
        self.on_demand.retain(|name, last| {
            if now - last.needed > LINGER_SECONDS {
                self.wardrobe.let_go(name);
                self.sprites.remove(name);
                changed = true;
                return false;
            }
            if last.full.is_some_and(|at| now - at > LINGER_SECONDS) {
                last.full = None;
                dress(&mut self.wardrobe, name, Clips::Idle);
                changed = true;
            }
            true
        });
        changed
    }

    /// Let go of every unit and wonder loaded on demand.
    fn let_go_of_needs(&mut self) {
        for (name, _) in self.on_demand.drain() {
            self.wardrobe.let_go(&name);
            self.sprites.remove(&name);
        }
    }

    pub(super) fn sheets(&self) -> &Sheets {
        &self.sheets
    }

    pub(super) fn sheets_mut(&mut self) -> &mut Sheets {
        &mut self.sheets
    }

    /// Have a clip come, all of it but its silhouette.
    #[cfg(test)]
    pub(crate) fn arrive(&mut self, layers: &Layered) {
        for image in std::iter::once(&layers.base).chain(&layers.team) {
            self.sheets.arrive(image.id());
        }
        self.note_sheets_here();
    }

    /// Whether a clip is among those to come first.
    #[cfg(test)]
    pub(crate) fn wanted_now(&self, layers: &Layered) -> bool {
        let mut images = std::iter::once(&layers.base).chain(&layers.team);
        images.all(|image| self.sheets.wanted(image.id()) == Some(super::sheets::Wanted::Now))
    }

    /// Whether it matters what the player can see: unit sheets are on their
    /// way, or a match that is `opening` has yet to be told
    /// ([`Self::rank_sheets`]).
    pub fn ranks_sheets(&self, opening: bool) -> bool {
        !self.sheets.all_here() || (opening && !self.placed)
    }

    /// Ask for the next job when choosing a site. Waiting for the first
    /// frame of work can leave the builder standing on a finished farm.
    fn expect_work_at(&mut self, site: BuildingType, culture: Culture, era: u8) {
        if !self.sheets.jobs_queued() {
            return;
        }
        let job = match site {
            BuildingType::Farm => CitizenAnim::Sow,
            BuildingType::LumberCamp => CitizenAnim::Chop,
            BuildingType::Mine => CitizenAnim::Mine,
            BuildingType::OilWell => CitizenAnim::Service,
            BuildingType::Dockyard => CitizenAnim::Row,
            _ => return,
        };
        if let Some(look) = self.wardrobe.worn(UnitType::Citizen, culture, era) {
            for pose in std::iter::once(job)
                .chain((job == CitizenAnim::Mine).then_some(CitizenAnim::DrillKneel))
            {
                if look.has(pose) {
                    let layers = &look.anim(pose).layers;
                    self.sheets
                        .expect_job(layers.base.id(), layers.team.as_ref().map(Handle::id));
                }
            }
        }
    }

    /// Three workers can finish a field in under four seconds. Give its
    /// first crop and sowing pose a head start without holding the clock.
    fn first_farm(&mut self, culture: Culture, era: u8) {
        self.expect_work_at(BuildingType::Farm, culture, era);
        self.cultured_sprite(crate::crops::FarmStage::Tilled.art(), culture, era);
    }

    /// Whether `image` is a unit sheet that has come.
    pub fn can_draw_from(&self, image: &Handle<Image>) -> bool {
        let sheet = self.sheets.picture(image.id());
        matches!(sheet, Some(Picture::Indexed(_) | Picture::FullColour))
    }

    /// Take note of the sheets that have come ([`SheetAnim::here`]).
    pub(super) fn note_sheets_here(&mut self) {
        for look in self.wardrobe.loaded_mut() {
            for sheet in look.anims.values_mut().chain(&mut look.fall) {
                sheet.here = can_draw(&sheet.layers, &self.sheets);
            }
        }
    }

    /// Put the sheets on their way in order: those that the units in view
    /// are drawn from first, then those that the match waits for, those that
    /// the other units the player can see are drawn from, and whatever else
    /// the ones in view may turn to. `drawn` says what the units the player
    /// can see are doing. While the match is `opening` it waits for those in
    /// view.
    pub fn rank_sheets(&mut self, drawn: &HashSet<Drawn>, opening: bool) {
        let mut wanted: HashMap<UntypedAssetId, Wanted> = HashMap::new();
        let mut want = |id: UntypedAssetId, soon: Wanted| {
            let known = wanted.entry(id).or_insert(soon);
            *known = soon.min(*known);
        };
        // A trainer alone comes after even the offscreen, queued and
        // recently used sheets. A real use of the same image always wins.
        for (name, look) in self.wardrobe.loaded() {
            if self
                .on_demand
                .get(name)
                .is_some_and(|last| last.full.is_none())
            {
                for id in look.anim(CitizenAnim::Idle).layers.ids() {
                    want(id, Wanted::Prewarm);
                }
            }
        }
        let groups = self.pending.iter();
        let held_for = groups.filter(|(group, _)| group.holds_a_match(self.local));
        for &id in held_for.flat_map(|(_, ids)| ids).chain(&self.in_view) {
            want(id, Wanted::First);
        }
        for unit in drawn {
            let Some((name, look)) = self.wardrobe.worn_look(unit.kind, unit.culture, unit.look)
            else {
                continue;
            };
            if let Some(last) = self.on_demand.get_mut(name) {
                last.wants_full = true;
            }
            let now = &look.anim(unit.anim).layers;
            let soon = match (unit.in_view, unit.stands_in) {
                (true, false) => Wanted::Now,
                _ => Wanted::Next,
            };
            for image in std::iter::once(&now.base).chain(&now.team) {
                want(image.id().untyped(), soon);
            }
            if let (true, Some(image)) = (unit.behind, &now.silhouette) {
                want(image.id().untyped(), Wanted::Now);
            }
            if unit.in_view {
                for id in look.sheets().flat_map(|sheet| sheet.layers.ids()) {
                    want(id, Wanted::Soon);
                }
            }
        }
        let sheets = &mut self.sheets;
        sheets.rank(|id| wanted.get(&id.untyped()).copied().unwrap_or_default());
        self.placed = true;
        if opening {
            let missing = wanted.iter().filter_map(|(&id, &soon)| {
                let sheet = id.try_typed::<Image>().ok()?;
                (soon == Wanted::Now && sheets.awaits(sheet)).then_some(id)
            });
            let known: HashSet<UntypedAssetId> = self.in_view.iter().copied().collect();
            let missing: Vec<_> = missing.filter(|id| !known.contains(id)).collect();
            self.in_view.extend(missing);
        }
    }

    /// The texture memory of what is loaded, by kind. Sizes come from the
    /// manifest where it gives them, and from the image once it has arrived
    /// otherwise (terrain and portraits).
    pub fn memory(&self, images: &Assets<Image>) -> Vec<ArtMemory> {
        let arrived = |handle: &Handle<Image>| {
            images.get(handle).map_or(0, |image| {
                u64::from(image.width()) * u64::from(image.height()) * 4
            })
        };
        let mut sprite_rows: Vec<ArtMemory> = [
            "Buildings and fields",
            "Shared era looks",
            "Trees and peaks",
            "Wonders",
            "Other sprites",
        ]
        .into_iter()
        .map(|label| ArtMemory {
            label,
            images: 0,
            bytes: 0,
        })
        .collect();
        for (name, sprite) in &self.sprites {
            let Some(sprite) = LazyLock::get(sprite) else {
                continue;
            };
            let row = match self.catalog.groups.get(name) {
                Some(Group::Culture(_)) => 0,
                Some(Group::Shared) => 1,
                Some(Group::Biome(_)) => 2,
                Some(Group::Wonder) => 3,
                _ => 4,
            };
            let layers = sprite.layers.ids().count();
            sprite_rows[row].images += layers;
            sprite_rows[row].bytes +=
                (sprite.texels.x * sprite.texels.y) as u64 * 4 * layers as u64;
        }
        // Those that players get are a byte a texel.
        let held = |art: &CitizenArt| {
            let indexed = |sheet: &SheetAnim| {
                let picture = self.sheets.picture(sheet.layers.base.id());
                matches!(picture, Some(Picture::Indexed(_)))
            };
            if art.sheets().any(indexed) {
                art.bytes / 4
            } else {
                art.bytes
            }
        };
        let sheets = |arts: &mut dyn Iterator<Item = &CitizenArt>| {
            arts.fold((0, 0), |(images, bytes), art| {
                (
                    images + art.sheets().map(|a| a.layers.ids().count()).sum::<usize>(),
                    bytes + held(art),
                )
            })
        };
        let (citizens, units): (Vec<_>, Vec<_>) = self
            .wardrobe
            .loaded()
            .partition(|(name, _)| self.catalog.citizens.contains_key(*name));
        let (citizen_images, citizen_bytes) = sheets(&mut citizens.iter().map(|(_, art)| *art));
        let (unit_images, unit_bytes) = sheets(&mut units.iter().map(|(_, art)| *art));
        let mut rows = vec![
            ArtMemory {
                label: "Citizens",
                images: citizen_images,
                bytes: citizen_bytes,
            },
            ArtMemory {
                label: "Other units",
                images: unit_images,
                bytes: unit_bytes,
            },
            ArtMemory {
                label: "Terrain",
                images: self.terrain.images.len(),
                bytes: self.terrain.images.values().map(arrived).sum(),
            },
            ArtMemory {
                label: "Portraits",
                images: self
                    .portraits
                    .values()
                    .filter_map(LazyLock::get)
                    .map(|p| p.ids().count())
                    .sum(),
                bytes: self
                    .portraits
                    .values()
                    .filter_map(LazyLock::get)
                    .flat_map(|p| std::iter::once(&p.base).chain(&p.team))
                    .map(arrived)
                    .sum(),
            },
        ];
        rows.splice(0..0, sprite_rows);
        rows
    }

    pub fn sprite(&self, name: &str) -> Option<&ArtSprite> {
        self.sprites.get(name).map(LazyLock::force)
    }

    /// The animated sheets for a unit type in a culture's look, if it has
    /// any (scholars are never drawn). A unit with one look for every
    /// culture (the scout and the soldiers) has it under its plain name, and
    /// citizens wear their culture's dress.
    ///
    /// Signature units use the exact sheet selected by the owner and tier.
    pub fn unit(
        &self,
        unit: UnitType,
        culture: Culture,
        look: impl Into<UnitLook>,
    ) -> Option<&CitizenArt> {
        self.wardrobe.worn(unit, culture, look)
    }

    /// A dockyard's sprite, turned so its jetty points at the water on
    /// `side`.
    pub fn dockyard(&self, side: Side, culture: Culture, era: u8) -> Option<&ArtSprite> {
        self.cultured_sprite(dockyard_art(side), culture, era)
    }

    /// Static sprite for a building or resource node, in a culture's style
    /// and its owner's `era` where the building has them. Trees and
    /// mountains take the look of the `biome` they stand in (`tree_1_winter`)
    /// where the art has it.
    pub fn for_entity(
        &self,
        kind: EntityType,
        id: EntityId,
        culture: Culture,
        biome: Biome,
        era: u8,
    ) -> Option<&ArtSprite> {
        if let EntityType::Building(building) = kind {
            if let Some(sprite) = self.cultured_sprite(building_art(building), culture, era) {
                return Some(sprite);
            }
        }
        const TREES: [&str; 6] = ["tree_0", "tree_1", "tree_2", "tree_3", "tree_4", "tree_5"];
        // Peaks of a mountain; neighbours differ, so a range reads as one.
        const PEAKS: [&str; 3] = ["mountain_0", "mountain_1", "mountain_2"];
        let name = match kind {
            EntityType::Building(building) => building_art(building),
            EntityType::ResourceNode(ResourceType::Wood) => TREES[id.0 as usize % TREES.len()],
            EntityType::ResourceNode(ResourceType::Stone) => PEAKS[(id.0 % 3) as usize],
            // Food nodes on the map are fish sites.
            EntityType::ResourceNode(ResourceType::Food) => "fish",
            EntityType::ResourceNode(ResourceType::Oil) => "oil_seep",
            EntityType::ResourceNode(ResourceType::Gold | ResourceType::Knowledge) => return None,
            EntityType::Unit(_) => return None,
        };
        match kind {
            EntityType::ResourceNode(ResourceType::Wood | ResourceType::Stone) => {
                biome_variant(&self.sprites, name, biome).map(LazyLock::force)
            }
            _ => self.sprite(name),
        }
    }

    /// A static sprite by name in a culture's style and an era's, falling
    /// back to the plain one ([`looks`]).
    pub fn cultured_sprite(&self, name: &str, culture: Culture, era: u8) -> Option<&ArtSprite> {
        looks(
            name,
            culture,
            self.era_key(era),
            &self.catalog.own_era_looks,
        )
        .iter()
        .find_map(|name| self.sprite(name))
    }

    /// The site's foundation, frame and full scaffold, in that order.
    /// Looking up a layer starts its download only if requested. A late
    /// image can then fall back to an earlier one already in memory.
    pub(crate) fn scaffold(
        &self,
        footprint: u32,
        stage: usize,
        request: bool,
    ) -> Option<&ArtSprite> {
        let key = scaffold_keys(footprint)[stage];
        let entry = self.sprites.get(key)?;
        if request {
            Some(LazyLock::force(entry))
        } else {
            LazyLock::get(entry)
        }
    }

    /// HUD portrait for an entity, if one exists: draw its base, then its
    /// team layer (if any) tinted with the owner's colour.
    pub fn portrait(&self, kind: EntityType, culture: Culture, era: u8) -> Option<Layered> {
        let name = match kind {
            EntityType::Unit(UnitType::Citizen) => "citizen",
            EntityType::Unit(UnitType::FishingBoat) => "fishing_boat",
            EntityType::Unit(UnitType::Warship) => "warship",
            EntityType::Unit(UnitType::HeavyWarship) => "heavy_warship",
            EntityType::Unit(UnitType::Scholar) => "scholar",
            EntityType::Unit(UnitType::Scout) => "scout",
            EntityType::Unit(UnitType::Infantry) => "infantry",
            EntityType::Unit(UnitType::Archer) => "archer",
            EntityType::Unit(UnitType::Cavalry) => "cavalry",
            EntityType::Unit(UnitType::MountedArcher) => "mounted_archer",
            EntityType::Unit(UnitType::Catapult) => "catapult",
            EntityType::Unit(UnitType::Trebuchet) => "trebuchet",
            EntityType::Unit(UnitType::Caravan) => "caravan",
            EntityType::Unit(UnitType::Merchant) => "merchant",
            EntityType::Unit(UnitType::Squadron) => "squadron",
            // Portraits are named for the building itself, not its turns.
            EntityType::Building(BuildingType::Dockyard) => "dockyard",
            EntityType::Building(BuildingType::Wall) => "wall",
            EntityType::Building(BuildingType::Gate) => "gate",
            EntityType::Building(building) => building_art(building),
            EntityType::ResourceNode(ResourceType::Wood) => "tree",
            EntityType::ResourceNode(ResourceType::Stone) => "mountain",
            EntityType::ResourceNode(ResourceType::Food) => "fish",
            EntityType::ResourceNode(ResourceType::Oil) => "oil_seep",
            EntityType::ResourceNode(ResourceType::Gold | ResourceType::Knowledge) => return None,
        };
        self.cultured_portrait(name, culture, era)
    }

    /// Includes the separately tinted team layer for a signature unit.
    pub fn signature_portrait(&self, key: shared::SignatureArt) -> Option<&Layered> {
        self.portraits.get(key.key()).map(LazyLock::force)
    }

    pub fn cultured_portrait(&self, name: &str, culture: Culture, era: u8) -> Option<Layered> {
        looks(
            name,
            culture,
            self.era_key(era),
            &self.catalog.own_era_looks,
        )
        .iter()
        .find_map(|name| self.portraits.get(name).map(LazyLock::force))
        .cloned()
    }

    /// A portrait by its name in the manifest (a rare's, `rare_horses`), if
    /// it is loaded: its base layer only.
    pub fn named_portrait(&self, name: &str) -> Option<Handle<Image>> {
        self.portraits.get(name).map(|layers| layers.base.clone())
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

/// A farm that keeps pigs (`crate::crops::keeps_pigs`): its pen, all year,
/// in the same frame as the farm's stages.
pub const FARM_PIGS_ART: &str = "farm_pigs";

/// Manifest name of a unit's sheets, for units other than citizens (whose
/// sheets come with their culture). Scholars work inside their university,
/// never on the map, so they have none.
fn unit_art(unit: UnitType) -> Option<&'static str> {
    Some(match unit {
        UnitType::Citizen | UnitType::Scholar => return None,
        // Only by its tier's era: `squadron_industrial`, `squadron_modern`.
        UnitType::Squadron => "squadron",
        UnitType::FishingBoat => "fishing_boat",
        UnitType::Warship => "warship",
        UnitType::HeavyWarship => "heavy_warship",
        UnitType::Scout => "scout",
        UnitType::Infantry => "infantry",
        UnitType::Archer => "archer",
        UnitType::Cavalry => "cavalry",
        UnitType::MountedArcher => "mounted_archer",
        UnitType::Catapult => "catapult",
        UnitType::Trebuchet => "trebuchet",
        UnitType::Caravan => "caravan",
        UnitType::Merchant => "merchant",
    })
}

/// Sprite and portrait name for a building type.
pub fn building_art(building: BuildingType) -> &'static str {
    match building {
        BuildingType::TownCenter => crate::cities::CitySize::Small.art(),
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
        BuildingType::TajMahal => "taj_mahal",
        BuildingType::GrandBazaar => "grand_bazaar",
        BuildingType::RoyalObservatory => "royal_observatory",
        BuildingType::Versailles => "versailles",
        BuildingType::EiffelTower => "eiffel_tower",
        BuildingType::StatueOfLiberty => "statue_of_liberty",
        BuildingType::HooverDam => "hoover_dam",
        BuildingType::Kremlin => "kremlin",
        BuildingType::HadronCollider => "hadron_collider",
        BuildingType::Cosmodrome => "cosmodrome",
        BuildingType::OilWell => "oil_well",
        BuildingType::Castle => "castle",
        BuildingType::Market => "market",
        BuildingType::Temple => "temple",
        BuildingType::Refinery => "refinery",
        // Walls: one look for every culture (and one for each era with its
        // own: `wall_post_industrial`). Free ends and junctions draw a post,
        // `render::curved_walls` draws the smooth ribbon between pieces, and
        // a gate is a one-tile tower aligned with the curve ([`gate_tower_art`]).
        BuildingType::Wall => "wall_post",
        BuildingType::Gate => "gate_small_x",
        BuildingType::Airfield => "airfield",
        BuildingType::AntiAirGun => "anti_air_gun",
        BuildingType::MissileSilo => "missile_silo",
    }
}

/// Sprite name for a one-tile curved-wall gate tower (`gate_small_{x,z,ew}`).
/// Bare gates use the plain sprite; fitted gates use `w{tier}` (weapon tier).
pub fn gate_tower_art(
    kind: super::curved_walls::GateTowerKind,
    weapon_tier: u8,
    fitted: bool,
) -> &'static str {
    use super::curved_walls::GateTowerKind;
    if !fitted {
        return match kind {
            GateTowerKind::X => "gate_small_x",
            GateTowerKind::Z => "gate_small_z",
            GateTowerKind::Ew => "gate_small_ew",
        };
    }
    let tier = weapon_tier.clamp(1, 4);
    match (tier, kind) {
        (1, GateTowerKind::X) => "gate_small_x_w1",
        (1, GateTowerKind::Z) => "gate_small_z_w1",
        (1, GateTowerKind::Ew) => "gate_small_ew_w1",
        (2, GateTowerKind::X) => "gate_small_x_w2",
        (2, GateTowerKind::Z) => "gate_small_z_w2",
        (2, GateTowerKind::Ew) => "gate_small_ew_w2",
        (3, GateTowerKind::X) => "gate_small_x_w3",
        (3, GateTowerKind::Z) => "gate_small_z_w3",
        (3, GateTowerKind::Ew) => "gate_small_ew_w3",
        (_, GateTowerKind::X) => "gate_small_x_w4",
        (_, GateTowerKind::Z) => "gate_small_z_w4",
        (_, GateTowerKind::Ew) => "gate_small_ew_w4",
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

/// The colour `player` has in this match, as an index into [`TEAM_RGB`]:
/// what a save keeps, to give [`match_colors`] again.
pub fn player_color(player: PlayerId) -> u8 {
    let slot = team_index(Some(player)).min(PLAYER_COLORS.len() - 1);
    PLAYER_COLORS[slot].load(Ordering::Relaxed)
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

/// The project’s texture size limit for browser compatibility.
const MAX_TEXTURE: u32 = 2048;

/// Headings in `def`: its own, or the look's when the manifest omits them.
fn resolved_directions(def: &AnimDef, look_directions: u32) -> u32 {
    def.directions.unwrap_or(look_directions)
}

/// Most clips have one row per heading. Wrapped grids still have no gaps.
fn clip_grid(def: &AnimDef, look_directions: u32) -> Result<(u32, u32), String> {
    let columns = def.columns.unwrap_or(def.frames);
    let cells = def
        .frames
        .checked_mul(resolved_directions(def, look_directions))
        .ok_or_else(|| "has too many frames".to_owned())?;
    if columns == 0 || cells == 0 || !cells.is_multiple_of(columns) {
        return Err("does not fill complete atlas rows".into());
    }
    Ok((columns, cells / columns))
}

/// Sheet size in texture pixels, using the same grid as the atlas.
fn clip_extent(def: &AnimDef, look_directions: u32) -> Result<(u32, u32), String> {
    let (columns, rows) = clip_grid(def, look_directions)?;
    if def.frame.0 == 0 || def.frame.1 == 0 {
        return Err("is empty".into());
    }
    if !def.fps.is_finite() || def.fps <= 0.0 {
        return Err("has no frame rate".into());
    }
    if let Some(stride) = def.stride {
        if !stride.is_finite() || stride <= 0.0 {
            return Err("has no stride".into());
        }
    }
    let width = def
        .frame
        .0
        .checked_mul(columns)
        .ok_or_else(|| "does not fit a sheet".to_owned())?;
    let height = def
        .frame
        .1
        .checked_mul(rows)
        .ok_or_else(|| "does not fit a sheet".to_owned())?;
    if width > MAX_TEXTURE || height > MAX_TEXTURE {
        return Err(format!("is {width}x{height}, past {MAX_TEXTURE}"));
    }
    Ok((width, height))
}

/// Decoded RGBA bytes of one clip, counting the team and silhouette layers
/// when the sheet has them.
fn clip_bytes(def: &AnimDef, look_directions: u32, team: bool, silhouette: bool) -> u64 {
    let rows = u64::from(resolved_directions(def, look_directions));
    let texels = u64::from(def.frame.0)
        .saturating_mul(u64::from(def.frames))
        .saturating_mul(u64::from(def.frame.1))
        .saturating_mul(rows);
    let layers = 1 + u64::from(team) + u64::from(silhouette);
    texels.saturating_mul(4 * layers)
}

/// Direction-major even when a heading wraps across physical rows.
pub(crate) fn atlas_index(
    direction: usize,
    frame: usize,
    frames: usize,
    directions: usize,
) -> usize {
    let frames = frames.max(1);
    let directions = directions.max(1);
    (direction % directions) * frames + frame % frames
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
            if def.rolling && (name != CitizenAnim::Walk.key() || def.stride.is_none()) {
                return Err(format!(
                    "rolling animation {name} of {} needs a walk with a stride",
                    c.sheet
                ));
            }
            if let Err(err) = clip_extent(def, c.directions) {
                return Err(format!("animation {name} of {} {err}", c.sheet));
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
    for (biome, def) in &manifest.doodads {
        if !Biome::ALL.iter().any(|b| b.key() == biome) {
            return Err(format!("ground details for unknown climate {biome}"));
        }
        let (w, h) = def.size;
        let outside = |item: &DoodadItemDef| {
            let (x, y, iw, ih) = item.rect;
            iw == 0 || ih == 0 || x + iw > w || y + ih > h
        };
        if def.density <= 0.0 || def.items.is_empty() || def.items.iter().any(outside) {
            return Err(format!("unusable ground details for {biome}"));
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
    images: Res<Assets<Image>>,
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
    let tiles = manifest.terrain.tiles as f32;
    let era_keys = era_keys();
    // Portraits of an era's look load with the era (`load_looks`).
    let portraits = manifest
        .portraits
        .iter()
        .filter(|(name, _)| era_of_name(name, &era_keys).is_none())
        .map(|(name, path)| (name.clone(), portrait_entry(&asset_server, name, path)))
        .collect();
    let catalog = Catalog::new(manifest, &wonder_names(), &era_keys);
    let wardrobe = Wardrobe::new(
        catalog.citizens.keys().chain(catalog.units.keys()),
        &era_keys,
        &catalog.own_era_looks,
    );
    let mut sprites: HashMap<_, _> = catalog
        .always
        .iter()
        .map(|(name, def)| (name.clone(), sprite_entry(&asset_server, def, density)))
        .collect();
    // Only the common opening sites and actual placements, never a
    // construction hidden by fog, may ask for these before they are seen.
    for (name, def) in catalog.worksites.iter().cloned() {
        let server = asset_server.clone();
        let load = move || sprite_art(&server, &def, density);
        sprites.insert(name, LazyLock::new(Box::new(load)));
    }

    info!("Loaded art manifest: {} shared sprites", sprites.len());
    let mut art = ArtAssets {
        sprites,
        after_opening: Vec::new(),
        wardrobe,
        terrain: TerrainArt {
            images: HashMap::new(),
            tiles,
            doodads: HashMap::new(),
        },
        portraits,
        catalog,
        density,
        loaded: Vec::new(),
        biomes: Vec::new(),
        pending: HashMap::new(),
        on_demand: HashMap::new(),
        pairs: Vec::new(),
        eras: Vec::new(),
        unit_eras: Vec::new(),
        era_keys,
        sheets: Sheets::new(
            images.get_handle_provider(),
            asset_server.watching_for_changes(),
        ),
        in_view: Vec::new(),
        placed: false,
        local: Culture::default(),
    };
    // Every map uses the temperate set, including fallback textures.
    // Let it arrive while the player chooses a match.
    if cfg!(target_arch = "wasm32") {
        art.load_biomes(&[], &asset_server);
    }
    commands.insert_resource(art);
}

/// What each era's art adds to a name, from the tech tree (era 1 first).
fn era_keys() -> Vec<Option<String>> {
    sim::GameData::embedded()
        .tech_tree
        .eras
        .iter()
        .map(|era| era.art.clone())
        .collect()
}

/// The wonders' sprite names (wonders are told apart by their category in
/// `buildings.roe`).
fn wonder_names() -> Vec<&'static str> {
    let data = sim::GameData::embedded();
    BuildingType::ALL
        .into_iter()
        .filter(|&building| {
            data.building_defs
                .for_type(building)
                .is_some_and(|def| def.is_wonder())
        })
        .map(building_art)
        .collect()
}

/// bevy_egui 0.43 samples user textures as premultiplied. Our PNGs carry
/// straight alpha, including edge colours in transparent texels. Convert
/// only the HUD's team masks, once per load (including hot reloads).
pub(super) fn prepare_portrait_masks(
    mut events: MessageReader<AssetEvent<Image>>,
    art: Option<Res<ArtAssets>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(art) = art else { return };
    for event in events.read() {
        let AssetEvent::LoadedWithDependencies { id } = event else {
            continue;
        };
        if !art
            .portraits
            .values()
            .filter_map(LazyLock::get)
            .any(|layers| layers.team.as_ref().is_some_and(|mask| mask.id() == *id))
        {
            continue;
        }
        if let Some(mut image) = images.get_mut(*id) {
            if let Some(data) = &mut image.data {
                premultiply_mask(data);
            }
        }
    }
}

fn premultiply_mask(rgba: &mut [u8]) {
    for pixel in rgba.chunks_exact_mut(4) {
        match pixel[3] {
            0 => pixel[..3].fill(0),
            255 => {}
            alpha => {
                // Match the previous shader's multiplication in linear light.
                let coverage = f32::from(alpha) / 255.0;
                for channel in &mut pixel[..3] {
                    let linear = Srgba::gamma_function(f32::from(*channel) / 255.0);
                    *channel =
                        (Srgba::gamma_function_inverse(linear * coverage) * 255.0).round() as u8;
                }
            }
        }
    }
}

/// A terrain texture, sampled so it repeats across the map.
fn load_terrain(asset_server: &AssetServer, path: &str, wave_data: bool) -> Handle<Image> {
    let path = crate::shipped_assets::world_image(path.to_owned());
    asset_server
        .load_builder()
        .with_settings(move |settings: &mut ImageLoaderSettings| {
            settings.asset_usage = RenderAssetUsages::RENDER_WORLD;
            settings.is_srgb = !wave_data;
            settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load(path)
}

/// Whether the match's art is still arriving. A match the client runs
/// waits for it (`session::drive_sim`), so nobody plays with half the map
/// unseen; one a server runs goes on, and its sprites appear as they load.
#[derive(Resource, Default, PartialEq, Eq, Clone, Copy, Debug)]
pub struct MatchArtLoading {
    pending: usize,
    settled: usize,
    opened: bool,
    sites_since: Option<Duration>,
}

impl MatchArtLoading {
    fn observe(&mut self, requested: usize, pending: usize) {
        // The queue is drained in place. Count completions once even if
        // another group (e.g. a biome) joins the wait on the next frame.
        self.pending = pending;
        if pending == 0 {
            self.opened = true;
            self.settled = 0;
        } else {
            self.settled += requested - pending;
        }
    }

    pub fn waiting(&self) -> bool {
        self.pending != 0
    }

    pub fn opening(&self) -> bool {
        !self.opened
    }

    pub fn progress(&self) -> (usize, usize) {
        (self.settled, self.settled + self.pending)
    }
}

/// Out of a match: nothing is waited for, and the units and wonders it
/// needed are let go (`load_needed_art` doesn't run in the menus to let
/// them go itself). Keep the town and climate ready for a quick rematch.
pub fn reset_art_loading(mut loading: ResMut<MatchArtLoading>, art: Option<ResMut<ArtAssets>>) {
    *loading = MatchArtLoading::default();
    if let Some(mut art) = art {
        let next = art.bypass_change_detection();
        next.placed = false;
        next.in_view.clear();
        // Recheck the next match even at the same tick, culture and era.
        // A restore may need every pose we put off in a new town.
        next.after_opening.clear();
        next.pairs.clear();
        next.pending
            .retain(|group, _| matches!(group, Group::Biome(_)));
        if !art.on_demand.is_empty() {
            art.let_go_of_needs();
        }
    }
}

/// On the web a long match can leave hundreds of megabytes of pictures in
/// the menu. Give a quick restart and the one-frame trip through the menu
/// to load a save time to reclaim them. Keep temperate terrain as at boot.
#[cfg(any(target_arch = "wasm32", test))]
pub(super) fn retire_match_art(
    state: Res<State<crate::game_state::GameState>>,
    time: Res<Time<Real>>,
    mut since: Local<Option<f64>>,
    art: Option<ResMut<ArtAssets>>,
    server: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
    use crate::game_state::GameState;
    let menu = matches!(
        state.get(),
        GameState::MainMenu | GameState::GameSetup | GameState::Multiplayer | GameState::Profile
    );
    // A remote map can have terrain before its first snapshot names any players.
    let Some(mut art) = art.filter(|art| {
        menu && (!art.loaded.is_empty() || art.biomes.iter().any(|b| *b != Biome::Temperate))
    }) else {
        *since = None;
        return;
    };
    let now = time.elapsed_secs_f64();
    if now - *since.get_or_insert(now) < 5.0 {
        return;
    }
    art.load_looks(&[], &[], StartArt::All, &server, &mut layouts);
    art.load_biomes(&[], &server);
    *since = None;
}

/// The cultures of a match's players, each once, in [`Culture::ALL`] order.
fn match_cultures(players: impl IntoIterator<Item = Culture>) -> Vec<Culture> {
    let players: Vec<Culture> = players.into_iter().collect();
    Culture::ALL
        .into_iter()
        .filter(|culture| players.contains(culture))
        .collect()
}

/// How close (in tiles) a rival's unit or building must come to ground the
/// local player has explored for that rival's culture to load, so it has
/// arrived by the time it comes into view.
const MEET_MARGIN: i32 = 8;

/// The cultures whose art a match wants: the local player's, and those of
/// the `in_match` cultures already loaded or just `met`, in
/// [`Culture::ALL`] order. A rival's culture, once loaded, stays for the
/// match.
fn cultures_wanted(
    local: Culture,
    in_match: &[Culture],
    loaded: &[Culture],
    met: &[Culture],
) -> Vec<Culture> {
    Culture::ALL
        .into_iter()
        .filter(|culture| {
            *culture == local
                || (in_match.contains(culture)
                    && (loaded.contains(culture) || met.contains(culture)))
        })
        .collect()
}

/// The culture-and-era pairs whose looks a match wants: those `in_play`
/// (each player's culture with the era they are in or advancing into) whose
/// culture is `wanted`, and a wanted culture nobody is known to play yet in
/// the first era, so it is never left with nothing to draw
/// ([`sorted_pairs`]).
fn pairs_wanted(
    wanted: &[Culture],
    in_play: impl IntoIterator<Item = (Culture, u8)>,
) -> Vec<(Culture, u8)> {
    let mut pairs: Vec<(Culture, u8)> = in_play
        .into_iter()
        .filter(|(culture, _)| wanted.contains(culture))
        .collect();
    for &culture in wanted {
        if !pairs.iter().any(|(c, _)| *c == culture) {
            pairs.push((culture, 1));
        }
    }
    sorted_pairs(pairs)
}

/// Load the art of the local player's culture, and of each rival's once
/// something of theirs comes near ground the local player has explored (or
/// the map is revealed), and let go of cultures not in the match; then
/// watch it arrive. Only the local player's culture is waited for: a
/// rival's is fetched while their units walk out of the fog, and whatever
/// was drawn of theirs before it arrived is drawn again
/// (`presentation::VisualLink::stand_in`). A culture loads in the eras its
/// own players are in, not in every era in play ([`pairs_wanted`]). Fog is
/// presentation, so loading by it gives nothing away.
#[allow(clippy::too_many_arguments)]
pub fn load_match_cultures(
    time: Res<Time<Real>>,
    session: NonSend<crate::session::SimSession>,
    setup: Res<crate::game_state::GameSetupData>,
    cultures: Res<crate::game_state::PlayerCultures>,
    selection: Res<crate::input::SelectionState>,
    fog: Option<Res<crate::fog::FogOfWar>>,
    asset_server: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
    art: Option<ResMut<ArtAssets>>,
    icons: Option<Res<crate::ui::BuildIcons>>,
    (mut loading, mut checked): (ResMut<MatchArtLoading>, Local<Option<(u64, bool)>>),
) {
    let (Some(mut art), Some(snapshot)) = (art, session.current.as_ref()) else {
        return;
    };
    let viewer = selection.active_player;
    let local = cultures.of(Some(viewer));
    let in_match = match_cultures(
        snapshot
            .players
            .iter()
            .filter(|player| !player.id.is_neutral())
            .map(|player| cultures.of(Some(player.id))),
    );
    // Rivals not met yet, looked for once a tick.
    let unmet: Vec<Culture> = in_match
        .iter()
        .copied()
        .filter(|culture| *culture != local && !art.loaded_cultures().contains(culture))
        .collect();
    let mut met = Vec::new();
    // Again when the map is revealed, which can happen while paused.
    let key = (
        snapshot.tick,
        fog.as_deref().is_none_or(|fog| fog.revealed()),
    );
    if !unmet.is_empty() && (!art.placed || *checked != Some(key)) {
        *checked = Some(key);
        for entity in &snapshot.entities {
            let Some(owner) = entity.owner.filter(|o| !o.is_neutral() && *o != viewer) else {
                continue;
            };
            let culture = cultures.of(Some(owner));
            if !unmet.contains(&culture) || met.contains(&culture) {
                continue;
            }
            let near = fog.as_deref().is_none_or(|fog| {
                fog.explored_near(entity.position[0], entity.position[2], MEET_MARGIN)
            });
            if near {
                met.push(culture);
            }
        }
    }
    let wanted = cultures_wanted(local, &in_match, art.loaded_cultures(), &met);
    // Each player's culture in the era they are in, and in any an advance
    // of theirs under way leads into, so its look is on its way before it
    // is needed.
    let mut in_play: Vec<(Culture, u8)> = Vec::new();
    if let Some(info) = session.info.as_ref() {
        let tree = info.tech_tree();
        in_play.extend(
            info.eras()
                .filter(|(player, _)| !player.is_neutral())
                .map(|(player, era)| (cultures.of(Some(player)), era)),
        );
        for entity in &snapshot.entities {
            let Some(queue) = entity.production_queue.as_ref() else {
                continue;
            };
            let culture = cultures.of(entity.owner);
            in_play.extend(queue.items.iter().filter_map(|item| match &item.kind {
                shared::QueueKind::Research(id) => Some((culture, tree.get_age(id)?.era)),
                shared::QueueKind::Unit(_) => None,
            }));
        }
    }
    let pairs = pairs_wanted(&wanted, in_play);
    // The eras players' units are drawn in, for their portraits (units
    // keep the tier they reached after their owners move on).
    let unit_eras: Vec<u8> = session
        .info
        .as_ref()
        .map_or_else(Vec::new, |info| info.unit_eras().into_iter().collect());
    // A fresh base has only its small city. Restores, joined matches and
    // scenarios with other structures need their complete set right away.
    let start = StartArt::for_match(
        cfg!(target_arch = "wasm32"),
        &session,
        snapshot,
        setup.tutorial,
    );
    if art.bypass_change_detection().load_looks(
        &pairs,
        &unit_eras,
        start,
        &asset_server,
        &mut layouts,
    ) {
        if start == StartArt::FirstOrders {
            if let Some(info) = &session.info {
                art.first_farm(local, info.era_of(Some(viewer)));
            }
            if let Some(icons) = icons {
                icons.first_orders();
            }
        }
        art.set_changed();
    }
    // Only bookkeeping: nothing drawn changes, so don't mark the art changed.
    let mut observed = *loading;
    art.bypass_change_detection().check_match_art(
        &asset_server,
        local,
        &mut observed,
        time.elapsed(),
    );
    loading.set_if_neq(observed);
}

/// The things the viewer knows of and the queues they control. A trainer
/// alone needs only an idle pose. Ask for all clips of each unit in the
/// local queue, even behind research or another unit.
fn art_needs<'a, 'b>(
    things: impl IntoIterator<
        Item = (
            EntityType,
            Option<PlayerId>,
            Culture,
            &'b [shared::QueueItem],
        ),
    >,
    placing: Option<BuildingType>,
    look: impl Fn(Option<PlayerId>, UnitType) -> UnitLook,
    trains: impl Fn(BuildingType) -> &'a [UnitType],
    is_wonder: impl Fn(BuildingType) -> bool,
) -> std::collections::HashSet<Need> {
    let mut needs = std::collections::HashSet::new();
    for (kind, owner, culture, queue) in things {
        match kind {
            EntityType::Unit(unit) => {
                needs.insert(Need::Unit(unit, culture, look(owner, unit)));
            }
            EntityType::Building(building) => {
                needs.extend(
                    trains(building)
                        .iter()
                        .map(|&unit| Need::Trainable(unit, culture, look(owner, unit))),
                );
                for item in queue {
                    if let shared::QueueKind::Unit(unit) = item.kind {
                        needs.insert(Need::Unit(unit, culture, look(owner, unit)));
                    }
                }
                if is_wonder(building) {
                    needs.insert(Need::Wonder(building));
                }
            }
            EntityType::ResourceNode(_) => {}
        }
    }
    if let Some(building) = placing.filter(|&building| is_wonder(building)) {
        needs.insert(Need::Wonder(building));
    }
    needs
}

/// Load the units and wonders the match needs ([`art_needs`]) before their
/// sprites spawn, and let go of those it hasn't needed for a while. Nobody
/// waits for them: a unit whose sheets are still on their way is drawn
/// once they arrive.
#[allow(clippy::too_many_arguments)]
pub fn load_needed_art(
    session: NonSend<crate::session::SimSession>,
    cultures: Res<crate::game_state::PlayerCultures>,
    placement: Res<crate::input::BuildingPlacementState>,
    (selection, fog): (
        Res<crate::input::SelectionState>,
        Option<Res<crate::fog::FogOfWar>>,
    ),
    time: Res<Time<Real>>,
    asset_server: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
    art: Option<ResMut<ArtAssets>>,
    mut known: Local<KnownNeeds>,
) {
    let (Some(mut art), Some(snapshot), Some(info)) =
        (art, session.current.as_ref(), session.info.as_ref())
    else {
        return;
    };
    // What the player knows of: their own, and a rival's near ground they
    // have explored ([`MEET_MARGIN`], so it arrives before it comes into
    // view). A rival's barracks deep in the fog fetches nothing, so neither
    // the network nor the texture memory gives it away. Worked out once a
    // tick (and again when the map is revealed or something else is being
    // placed), since it looks around every rival's entity.
    let viewer = selection.active_player;
    let revealed = fog.as_deref().is_none_or(|fog| fog.revealed());
    let key = (snapshot.tick, viewer, revealed, placement.placing);
    // A rematch or a restore can start on the same tick as the last one.
    if !art.placed || known.key != Some(key) {
        known.key = Some(key);
        // Ask for the foundations as soon as the player picks a building,
        // even before a position has been chosen.
        if cfg!(target_arch = "wasm32") {
            if let Some(def) = placement
                .placing
                .filter(|kind| !kind.is_wall())
                .and_then(|kind| info.building_def(kind))
            {
                art.scaffold(def.footprint, 0, true);
                // A field uses only the low foundation, then its fence and pen.
                if def.building_type == BuildingType::Farm {
                    art.cultured_sprite(
                        FARM_PIGS_ART,
                        cultures.of(Some(viewer)),
                        info.era_of(Some(viewer)),
                    );
                } else {
                    art.scaffold(def.footprint, 1, true);
                }
                art.expect_work_at(
                    def.building_type,
                    cultures.of(Some(viewer)),
                    info.look_era(Some(viewer), UnitType::Citizen),
                );
            }
        }
        let things = snapshot
            .entities
            .iter()
            .filter(|entity| !matches!(entity.entity_type, EntityType::ResourceNode(_)))
            .filter(|entity| {
                entity.owner == Some(viewer)
                    || fog.as_deref().is_none_or(|fog| {
                        fog.explored_near(entity.position[0], entity.position[2], MEET_MARGIN)
                    })
            })
            .map(|entity| {
                // Even a known rival's building gives no hint of its orders.
                let queue = entity
                    .production_queue
                    .as_ref()
                    .filter(|_| entity.owner == Some(viewer))
                    .map_or(&[][..], |queue| &queue.items[..]);
                (
                    entity.entity_type,
                    entity.owner,
                    cultures.of(entity.owner),
                    queue,
                )
            });
        let needs = art_needs(
            things,
            placement.placing,
            |owner, unit| info.unit_look(owner, unit),
            |building| {
                info.building_def(building)
                    .map_or(&[], |def| &def.trains[..])
            },
            |building| {
                info.building_def(building)
                    .is_some_and(|def| def.is_wonder())
            },
        );
        known.needed = art.needed(&needs);
    }
    // Mostly the same as last frame: mark the art changed only when
    // something was loaded or let go.
    let now = time.elapsed_secs_f64();
    if art
        .bypass_change_detection()
        .load_needs(&known.needed, now, &asset_server, &mut layouts)
    {
        art.set_changed();
    }
}

/// The art that [`load_needed_art`] last found the match needs, by manifest
/// name, and the (tick, viewer, map revealed, building being placed) it found
/// it for.
#[derive(Default)]
pub struct KnownNeeds {
    key: Option<(u64, PlayerId, bool, Option<BuildingType>)>,
    needed: HashMap<String, Clips>,
}

/// What stays in main memory of an image's layers once they are on the GPU.
/// Their pixels are megabytes, so only what is read on the CPU.
#[derive(Clone, Copy)]
enum Kept {
    /// The pixels of the team layer (portraits), for
    /// [`prepare_portrait_masks`] to change.
    Mask,
    /// Where the base layer is solid: a building or a tree hides citizens
    /// there (`overlays`), and burns (`presentation::destruction`).
    Cover,
}

/// An image's layers (`{layer}` in `path`). (A unit's come through
/// [`Sheets`].)
fn load_layers(asset_server: &AssetServer, path: &str, kept: Kept) -> Layered {
    let (base, team, _) = layer_paths(path, false);
    let load = |path: String, usage: RenderAssetUsages| -> Handle<Image> {
        asset_server
            .load_builder()
            .with_settings(move |settings: &mut ImageLoaderSettings| {
                settings.asset_usage = usage;
            })
            .load(crate::shipped_assets::world_image(path))
    };
    let drawn = RenderAssetUsages::RENDER_WORLD;
    let (of_base, of_team) = match kept {
        Kept::Mask => (drawn, drawn | RenderAssetUsages::MAIN_WORLD),
        Kept::Cover => (drawn | COVER, drawn),
    };
    Layered {
        base: load(base, of_base),
        team: team.map(|path| load(path, of_team)),
        silhouette: None,
    }
}

fn sprite_art(asset_server: &AssetServer, def: &SpriteDef, density: f32) -> ArtSprite {
    let density = def.density.unwrap_or(density);
    ArtSprite {
        layers: load_layers(asset_server, &def.path, Kept::Cover),
        size: Vec2::new(def.size.0 as f32, def.size.1 as f32) / density,
        anchor: anchor(def.size, def.anchor),
        footprint: def.footprint / density,
        pick: def.pick.map(|pick| pick_rect(pick, def.anchor, density)),
        texels: Vec2::new(def.size.0 as f32, def.size.1 as f32),
    }
}

/// Whether a clip's sheet has come. One whose team colours are still on
/// their way isn't ready to take over from another, but does without them if
/// they never come.
fn can_draw(layers: &Layered, sheets: &Sheets) -> bool {
    let base = sheets.picture(layers.base.id());
    let team = layers.team.as_ref();
    matches!(base, Some(Picture::Indexed(_) | Picture::FullColour))
        && !team.is_some_and(|team| sheets.awaits(team.id()))
}

fn casualty_clips() -> &'static HashMap<String, AnimDef> {
    static FALLS: std::sync::OnceLock<HashMap<String, AnimDef>> = std::sync::OnceLock::new();
    FALLS.get_or_init(|| {
        serde_json::from_str(include_str!("../../assets/data/falls.json"))
            .expect("baked casualty index")
    })
}

/// The manifest path of the clip `name` of the unit `c`.
fn clip_path(c: &CitizenDef, def: &AnimDef, name: &str) -> String {
    let own = def.sheet.clone();
    own.unwrap_or_else(|| c.sheet.replace("{anim}", name))
}

/// A unit's sheets, on their way from now on. Keep the idle pose, its
/// atlas and even a part-arrived team layer across changes of demand.
fn citizen_art(
    sheets: &mut Sheets,
    layouts: &mut Assets<TextureAtlasLayout>,
    c: &CitizenDef,
    density: f32,
    clips: Clips,
    previous: Option<CitizenArt>,
) -> CitizenArt {
    let density = c.density.unwrap_or(density);
    let mut idle = previous.and_then(|mut look| look.anims.remove(&CitizenAnim::Idle));
    let mut bytes = 0;
    let mut load = |def: &AnimDef, name: &str, silhouette: bool| {
        let layered = def.sheet.as_ref().unwrap_or(&c.sheet).contains("{layer}");
        bytes += clip_bytes(def, c.directions, layered, layered && silhouette);
        if name == CitizenAnim::Idle.key() {
            if let Some(sheet) = idle.take() {
                return sheet;
            }
        }
        let (columns, rows) = clip_grid(def, c.directions).expect("validated animation grid");
        let frame = Vec2::new(def.frame.0 as f32, def.frame.1 as f32);
        let layout = TextureAtlasLayout::from_grid(frame.as_uvec2(), columns, rows, None, None);
        let path = clip_path(c, def, name);
        let (base, team, outline) = layer_paths(&path, silhouette);
        let layers = Layered {
            base: sheets.ask(&base),
            team: team.map(|path| sheets.ask(&path)),
            silhouette: outline.map(|path| sheets.ask(&path)),
        };
        SheetAnim {
            here: can_draw(&layers, sheets),
            layers,
            layout: layouts.add(layout),
            frames: def.frames as usize,
            fps: def.fps,
            size: frame / def.density.unwrap_or(density),
            anchor: anchor(def.frame, def.anchor),
            directions: resolved_directions(def, c.directions) as usize,
            stride: def
                .stride
                .filter(|stride| stride.is_finite() && *stride > 0.0),
            rolling: def.rolling,
        }
    };
    let anims: HashMap<CitizenAnim, SheetAnim> = CitizenAnim::ALL
        .iter()
        .filter(|&&anim| clips == Clips::All || anim == CitizenAnim::Idle)
        .filter_map(|&anim| {
            Some((
                anim,
                load(c.animations.get(anim.key())?, anim.key(), c.silhouette),
            ))
        })
        .collect();
    let fall = casualty_clips()
        .get(&c.sheet)
        .filter(|_| clips == Clips::All)
        .map(|def| load(def, "fall", false));
    let idle = &anims[&CitizenAnim::Idle];
    let (size, idle_anchor) = (idle.size, idle.anchor);
    CitizenArt {
        fall,
        bytes,
        shared_heading: anims
            .values()
            .any(|sheet| sheet.directions != c.directions as usize || sheet.stride.is_some()),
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

    fn art_app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .add_systems(Startup, load_art_assets);
        app.update();
        app
    }

    #[test]
    fn a_failed_mask_releases_the_base_but_a_missing_base_never_draws() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>();
        let server = app.world().resource::<AssetServer>().clone();
        let team =
            server.add_async::<Image, _>(async { Err(std::io::Error::other("missing mask")) });
        let mask = team.id();
        let base = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        let look = ArtSprite {
            layers: Layered {
                base,
                team: Some(team),
                silhouette: None,
            },
            size: Vec2::ONE,
            anchor: Anchor::default(),
            footprint: 1.,
            pick: None,
            texels: Vec2::ONE,
        };
        assert!(!look.ready(app.world().resource(), Some(&server)));
        let start = std::time::Instant::now();
        while !server.load_state(mask).is_failed() {
            assert!(start.elapsed() < Duration::from_secs(5));
            app.update();
            std::thread::yield_now();
        }
        assert!(look.ready(app.world().resource(), Some(&server)));
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(look.layers.base.id());
        assert!(!look.ready(app.world().resource(), Some(&server)));
    }

    #[test]
    fn an_image_arrival_does_not_request_unused_portraits() {
        let mut app = art_app();
        app.add_systems(Update, prepare_portrait_masks);
        let world = app.world_mut();
        let mut art = world.resource_mut::<ArtAssets>();
        art.portraits.clear();
        art.portraits.insert(
            "unused".into(),
            LazyLock::new(Box::new(|| {
                panic!("unexpected request for unused portrait")
            })),
        );
        world.write_message(AssetEvent::<Image>::LoadedWithDependencies {
            id: AssetId::default(),
        });
        app.update();
    }

    #[test]
    fn only_a_new_local_web_town_can_start_with_just_the_builders() {
        use crate::session::SimSession;
        use StartArt::{All, FirstOrders, Town};
        let mut session = SimSession::default();
        session.start_skirmish(20, 7, &shared::SkirmishSetup::default());
        let mut town = session.current.clone().unwrap();
        assert_eq!(StartArt::for_match(false, &session, &town, false), All);
        assert_eq!(
            StartArt::for_match(true, &session, &town, false),
            FirstOrders
        );
        assert_eq!(StartArt::for_match(true, &session, &town, true), Town);
        session.remote = true;
        assert_eq!(StartArt::for_match(true, &session, &town, false), Town);
        session.remote = false;
        session.loaded = true;
        assert_eq!(StartArt::for_match(true, &session, &town, false), Town);
        session.loaded = false;
        session.prepared = true;
        assert_eq!(StartArt::for_match(true, &session, &town, false), Town);
        session.prepared = false;
        town.tick = 1;
        assert_eq!(StartArt::for_match(true, &session, &town, false), All);
        town.tick = 0;
        town.entities[0].entity_type = EntityType::Building(BuildingType::Farm);
        assert_eq!(StartArt::for_match(true, &session, &town, false), All);
    }

    #[test]
    fn meeting_a_rival_does_not_hold_up_play_but_a_restore_rechecks_every_job() {
        use bevy::ecs::system::RunSystemOnce;
        use Culture::{Asian, European};
        let mut app = art_app();
        let world = app.world_mut();
        let server = world.resource::<AssetServer>().clone();
        let mut layouts = Assets::default();
        let mut art = world.remove_resource::<ArtAssets>().unwrap();
        let home = [(European, 1)];
        let both = [(European, 1), (Asian, 1)];
        art.load_looks(&home, &[1], StartArt::FirstOrders, &server, &mut layouts);
        let mine = art
            .unit(UnitType::Citizen, European, 1)
            .unwrap()
            .anim(CitizenAnim::Mine)
            .layers
            .base
            .id();
        let deferred = art.after_opening.clone();
        let before = art.pending[&Group::Culture(European)].clone();
        assert!(!before.contains(&mine.untyped()));
        art.load_looks(&both, &[1], StartArt::All, &server, &mut layouts);
        assert!(!art.pending[&Group::Culture(Asian)].is_empty());
        assert_eq!(art.pending[&Group::Culture(European)], before);
        assert_eq!(art.after_opening, deferred);

        world.insert_resource(art);
        world.init_resource::<MatchArtLoading>();
        world.run_system_once(reset_art_loading).unwrap();
        let mut art = world.resource_mut::<ArtAssets>();
        assert!(art.load_looks(&both, &[1], StartArt::All, &server, &mut layouts));
        assert!(art.pending[&Group::Culture(European)].contains(&mine.untyped()));
        art.local = European;
        art.rank_sheets(&HashSet::new(), true);
        assert_eq!(art.sheets.wanted(mine), Some(Wanted::First));
    }

    #[test]
    fn adding_and_retiring_an_era_preserves_the_other_eras_wait() {
        use Culture::{Asian, European};
        let Page { mut art, server } = Page::empty();
        let mut layouts = Assets::default();
        let both = [(European, 1), (Asian, 1)];
        art.load_looks(&both, &[1], StartArt::FirstOrders, &server, &mut layouts);
        let mine = art
            .unit(UnitType::Citizen, European, 1)
            .unwrap()
            .anim(CitizenAnim::Mine)
            .layers
            .base
            .id();
        let keep = art
            .unit(UnitType::Citizen, Asian, 1)
            .unwrap()
            .anim(CitizenAnim::Mine)
            .layers
            .base
            .id();
        art.in_view.push(keep.untyped());
        // Another empire can share the player's culture and lead by an age.
        let advancing = [(European, 1), (European, 2), (Asian, 1)];
        art.load_looks(&advancing, &[1, 2], StartArt::All, &server, &mut layouts);
        assert!(!art.pending[&Group::Culture(European)].contains(&mine.untyped()));
        // A city whose art is gone cannot keep the opening waiting for it.
        art.in_view.push(mine.untyped());
        let advanced = [(European, 2), (Asian, 1)];
        art.load_looks(&advanced, &[2], StartArt::All, &server, &mut layouts);
        assert!(!art.in_view.contains(&mine.untyped()));
        assert_eq!(art.in_view, [keep.untyped()]);
    }

    // Put one desktop sprite back behind the browser's lazy entry.
    fn defer_sprite(art: &mut ArtAssets, server: &AssetServer, name: &str) {
        let source = server.clone();
        let def = art.catalog.looks[name].clone();
        let density = art.density;
        let lazy: ArtEntry<ArtSprite> =
            LazyLock::new(Box::new(move || sprite_art(&source, &def, density)));
        art.sprites.insert(name.to_owned(), lazy);
    }

    #[test]
    fn a_quick_field_starts_early_without_extending_the_opening_wait() {
        for culture in Culture::ALL {
            let Page { mut art, server } = Page::empty();
            art.load_looks(
                &[(culture, 1)],
                &[1],
                StartArt::FirstOrders,
                &server,
                &mut Assets::default(),
            );
            let name = format!("{}_ancient", cultured("farm_tilled", culture));
            defer_sprite(&mut art, &server, &name);
            art.first_farm(culture, 1);
            let field = LazyLock::get(&art.sprites[&name]).unwrap();
            let worker = art.unit(UnitType::Citizen, culture, 1).unwrap();
            let sow = &worker.anim(CitizenAnim::Sow).layers;
            let expected = [&sow.base, sow.team.as_ref().unwrap()]
                .map(|layer| art.sheets.path(layer.id()).unwrap().to_owned());
            assert!(sow
                .ids()
                .chain(field.layers.ids())
                .all(|id| !art.pending.values().any(|group| group.contains(&id))));
            let mut asked = Vec::new();
            art.sheets.fetch(true, |path| {
                asked.push(path.to_owned());
                default()
            });
            assert_eq!(asked.len(), 2);
            assert!(expected.iter().all(|path| asked.contains(path)));
        }
    }

    #[test]
    fn choosing_a_workplace_brings_its_job_ahead_of_background_art() {
        let culture = Culture::European;
        for (site, job) in [
            (BuildingType::Farm, CitizenAnim::Sow),
            (BuildingType::LumberCamp, CitizenAnim::Chop),
            (BuildingType::Mine, CitizenAnim::Mine),
            (BuildingType::Dockyard, CitizenAnim::Row),
        ] {
            let Page { mut art, server } = Page::empty();
            art.load_looks(
                &[(culture, 1)],
                &[1],
                StartArt::FirstOrders,
                &server,
                &mut Assets::default(),
            );
            let name = art.after_opening[0].clone();
            defer_sprite(&mut art, &server, &name);
            art.pending.clear();
            art.placed = true;
            let mut loading = MatchArtLoading::default();
            art.check_match_art(&server, culture, &mut loading, Duration::ZERO);
            assert!(!loading.waiting());
            assert!(LazyLock::get(&art.sprites[&name]).is_none());

            let worker = art.unit(UnitType::Citizen, culture, 1).unwrap();
            let layers = &worker.anim(job).layers;
            let expected = [&layers.base, layers.team.as_ref().unwrap()]
                .map(|layer| art.sheets.path(layer.id()).unwrap().to_owned());
            let all: Vec<_> = worker
                .sheets()
                .flat_map(|sheet| sheet.layers.ids())
                .collect();
            art.expect_work_at(site, culture, 1);
            let mut asked = Vec::new();
            art.sheets.fetch(false, |path| {
                asked.push(path.to_owned());
                default()
            });
            assert!(expected.iter().all(|path| asked.contains(path)), "{site:?}");
            assert_eq!(asked.len(), 4); // Two background files plus this job.
            for id in all {
                art.sheets.arrive(id.typed());
            }
            art.check_match_art(&server, culture, &mut loading, Duration::ZERO);
            assert!(LazyLock::get(&art.sprites[&name]).is_some());
        }
    }

    #[test]
    fn stalled_scaffolding_cannot_hold_a_playable_town() {
        let Page { mut art, server } = Page::empty();
        let culture = Culture::European;
        art.load_looks(
            &[(culture, 1)],
            &[1],
            StartArt::FirstOrders,
            &server,
            &mut Assets::default(),
        );
        // Unregistered handles stay pending even when the asset server
        // would answer a real request with a quick failure.
        let late = Handle::<Image>::default().id().untyped();
        art.pending.clear();
        art.pending.insert(Group::Worksite, vec![late]);
        art.placed = true;
        let mut loading = MatchArtLoading::default();
        let mut check = |art: &mut ArtAssets, ms| {
            art.check_match_art(&server, culture, &mut loading, Duration::from_millis(ms));
            loading.waiting()
        };

        // A visible worker still holds the match, however long it takes.
        let idle = art
            .unit(UnitType::Citizen, culture, 1)
            .unwrap()
            .anim(CitizenAnim::Idle)
            .layers
            .base
            .id();
        art.in_view.push(idle.untyped());
        assert!(check(&mut art, 0));
        assert!(check(&mut art, 3000));
        art.sheets.arrive(idle);
        assert!(check(&mut art, 3000));
        assert!(check(&mut art, 3499));
        assert!(!check(&mut art, 3500));
        assert!(!check(&mut art, 3600));
        assert!(art.scaffold(3, 1, false).is_some());
    }

    #[test]
    fn builders_are_ready_before_play_and_other_jobs_can_take_priority() {
        use CitizenAnim::{Chop, Hammer, Idle, Mine, Row, Saw, Walk};
        for culture in Culture::ALL {
            let Page { mut art, server } = Page::empty();
            art.load_looks(
                &[(culture, 1)],
                &[1],
                StartArt::FirstOrders,
                &server,
                &mut Assets::default(),
            );
            let worker = art.unit(UnitType::Citizen, culture, 1).unwrap();
            let needed = &art.pending[&Group::Culture(culture)];
            for pose in [Idle, Walk, Hammer, Saw] {
                assert!(worker
                    .anim(pose)
                    .layers
                    .ids()
                    .all(|id| needed.contains(&id)));
            }
            for pose in [Chop, Mine, Row, CitizenAnim::Attack] {
                assert!(worker
                    .anim(pose)
                    .layers
                    .ids()
                    .all(|id| !needed.contains(&id)));
            }
            assert!(worker
                .fall
                .as_ref()
                .unwrap()
                .layers
                .ids()
                .all(|id| !needed.contains(&id)));
            let mine = worker.anim(Mine).layers.clone();
            let sites = &art.pending[&Group::Worksite];
            for tiles in [2, 3] {
                for stage in 0..2 {
                    let look = art.scaffold(tiles, stage, false).unwrap();
                    assert!(look.layers.ids().all(|id| sites.contains(&id)));
                }
                assert!(art.scaffold(tiles, 2, false).is_none());
            }
            assert!(art.scaffold(5, 0, false).is_none());
            let worker = Drawn {
                look: UnitLook::Era(1),
                culture,
                behind: true,
                ..drawn(UnitType::Citizen, Mine)
            };
            art.rank_sheets(&[worker].into(), true);
            assert!(mine.ids().all(|id| art.in_view.contains(&id)));
            assert!(art.wanted_now(&mine));
        }
    }

    #[test]
    fn a_menu_keeps_the_last_town_briefly_but_a_pause_keeps_it_indefinitely() {
        use crate::game_state::GameState;
        use bevy::ecs::system::RunSystemOnce;

        let mut app = art_app();
        let world = app.world_mut();
        world.init_resource::<MatchArtLoading>();
        world.init_resource::<Assets<TextureAtlasLayout>>();
        let server = world.resource::<AssetServer>().clone();
        let pairs = [(Culture::European, 1)];
        let mut art = world.remove_resource::<ArtAssets>().unwrap();
        art.load_biomes(&Biome::ALL, &server);
        let mut layouts = Assets::default();
        art.load_looks(&pairs, &[], StartArt::FirstOrders, &server, &mut layouts);
        let idle = |art: &ArtAssets| {
            art.unit(UnitType::Citizen, Culture::European, 1)
                .map(|worker| worker.anim(CitizenAnim::Idle).layers.base.id())
        };
        let old = idle(&art).unwrap();
        world.insert_resource(art);
        let mut schedule = Schedule::default();
        schedule.add_systems(retire_match_art);
        let mut spend = |world: &mut World, state, seconds| {
            world.insert_resource(State::new(state));
            world
                .resource_mut::<Time<Real>>()
                .advance_by(Duration::from_secs(seconds));
            schedule.run(world);
            idle(world.resource::<ArtAssets>())
        };
        assert_eq!(spend(world, GameState::MainMenu, 0), Some(old));
        assert_eq!(spend(world, GameState::InGame, 1), Some(old));
        assert_eq!(spend(world, GameState::Paused, 10), Some(old));
        assert_eq!(spend(world, GameState::Paused, 10), Some(old));
        world.run_system_once(reset_art_loading).unwrap();
        assert_eq!(spend(world, GameState::MainMenu, 0), Some(old));
        assert_eq!(spend(world, GameState::GameSetup, 4), Some(old));
        assert_eq!(spend(world, GameState::Profile, 1), None);
        let mut art = world.resource_mut::<ArtAssets>();
        art.sheets.let_go();
        assert!(art.sheets.picture(old).is_none());
        assert!(art.loaded.is_empty() && art.after_opening.is_empty());
        assert_eq!(art.biomes, [Biome::Temperate]);
        assert!(!art.sprites.contains_key("town_center_ancient"));
        assert!(art.sprites.contains_key("tree_0"));
        // Leave a remote lobby before its first keyframe brings any looks.
        art.load_biomes(&Biome::ALL, &server);
        assert_eq!(spend(world, GameState::Multiplayer, 0), None);
        assert_eq!(spend(world, GameState::Multiplayer, 5), None);
        let mut art = world.resource_mut::<ArtAssets>();
        assert_eq!(art.biomes, [Biome::Temperate]);
        assert!(art.load_looks(&pairs, &[], StartArt::All, &server, &mut layouts));
        assert_ne!(idle(&art).unwrap(), old);
        assert!(art.sprites.contains_key("town_center_ancient"));
    }

    #[test]
    fn opening_waits_for_the_city_and_citizens_but_a_restore_waits_for_all_buildings() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = art_app();
        let world = app.world_mut();
        let server = world.resource::<AssetServer>().clone();
        let mut layouts = Assets::<TextureAtlasLayout>::default();
        let mut art = world.remove_resource::<ArtAssets>().unwrap();
        for culture in Culture::ALL {
            let pairs = [(culture, 1)];
            art.load_looks(&pairs, &[1], StartArt::Town, &server, &mut layouts);
            let pending = &art.pending[&Group::Culture(culture)];
            let city = format!("{}_ancient", cultured("town_center", culture));
            assert!(art.sprites[&city]
                .layers
                .ids()
                .all(|id| pending.contains(&id)));
            assert!(art.wardrobe.loaded().count() > 0);
            for (_, citizen) in art.wardrobe.loaded() {
                for sheet in citizen.sheets() {
                    assert!(sheet.layers.ids().all(|id| pending.contains(&id)));
                }
            }
            let deferred = art.after_opening.clone();
            assert!(deferred.contains(&format!("{}_ancient", cultured("barracks", culture))));
            for name in &deferred {
                assert!(art.sprites[name]
                    .layers
                    .ids()
                    .all(|id| !pending.contains(&id)));
            }
            // Leaving during prefetch invalidates the cached pair list.
            world.insert_resource(art);
            world.init_resource::<MatchArtLoading>();
            world.run_system_once(reset_art_loading).unwrap();
            art = world.remove_resource::<ArtAssets>().unwrap();
            assert!(art.load_looks(&pairs, &[1], StartArt::All, &server, &mut layouts));
            assert!(art.after_opening.is_empty());
            let pending = &art.pending[&Group::Culture(culture)];
            for name in &deferred {
                assert!(art.sprites[name]
                    .layers
                    .ids()
                    .all(|id| pending.contains(&id)));
            }
        }
    }

    /// The art while its unit sheets are on their way.
    struct Page {
        art: ArtAssets,
        server: AssetServer,
    }

    impl Page {
        fn empty() -> Self {
            let mut app = art_app();
            let world = app.world_mut();
            let server = world.resource::<AssetServer>().clone();
            let art = world.remove_resource::<ArtAssets>().unwrap();
            Self { art, server }
        }

        /// With citizens' and soldiers' sheets asked for.
        fn new() -> Self {
            let Self { mut art, server } = Self::empty();
            let mut layouts = Assets::<TextureAtlasLayout>::default();
            let pairs = [(Culture::European, 2)];
            art.load_looks(&pairs, &[2], StartArt::All, &server, &mut layouts);
            let needs = [UnitType::Infantry, UnitType::Archer, UnitType::Warship]
                .map(|unit| Need::Unit(unit, Culture::European, UnitLook::Era(2)));
            let needed = art.needed(&needs.into());
            art.load_needs(&needed, 0.0, &server, &mut layouts);
            Self { art, server }
        }

        fn clip(&self, unit: UnitType, anim: CitizenAnim) -> &SheetAnim {
            let look = self.art.unit(unit, Culture::European, 2).unwrap();
            assert!(look.has(anim), "{unit:?} has no {anim:?}");
            look.anim(anim)
        }

        fn arrive(&mut self, unit: UnitType, anim: CitizenAnim) {
            let layers = self.clip(unit, anim).layers.clone();
            self.art.arrive(&layers);
        }

        fn wanted(&self, image: &Handle<Image>) -> Option<Wanted> {
            self.art.sheets.wanted(image.id())
        }
    }

    #[test]
    fn rapid_training_keeps_idle_until_the_moving_clip_and_its_colours_arrive() {
        use CitizenAnim::{Idle, Walk};
        use Culture::European;
        use UnitType::Infantry;
        let mut page = Page::empty();
        let art = &mut page.art;
        let mut layouts = Assets::default();
        let trainer = Need::Trainable(Infantry, European, UnitLook::Era(1));
        let idle = art.needed(&[trainer].into());
        let full = art.needed(&[trainer, Need::Unit(Infantry, European, UnitLook::Era(1))].into());
        assert!(art.load_needs(&idle, 0., &page.server, &mut layouts));
        let look = art.unit(Infantry, European, 1).unwrap();
        assert_eq!(look.sheets().count(), 1);
        assert!(look.fall.is_none());
        let pose = look.anim(Idle).clone();
        let bytes = look.bytes;
        assert_eq!(pose.layers.ids().count(), 3);
        art.arrive(&pose.layers);
        assert!(art.load_needs(&full, 1., &page.server, &mut layouts));
        let look = art.unit(Infantry, European, 1).unwrap();
        assert!(look.fall.is_some() && look.has(Walk) && look.bytes > bytes);
        assert_eq!(look.anim(Idle).layout, pose.layout);
        let walk = look.anim(Walk).layers.clone();
        art.sheets.arrive(walk.base.id());
        art.note_sheets_here();
        let shown = |art: &ArtAssets| {
            art.unit(Infantry, European, 1)
                .unwrap()
                .shown(Walk)
                .layers
                .base
                .id()
        };
        assert_eq!(shown(art), pose.layers.base.id());
        art.arrive(&walk);
        assert_eq!(shown(art), walk.base.id());

        // Cancel, order again before the grace period ends, then cancel
        // for good. The second order restarts the clock.
        assert!(!art.load_needs(&idle, 2., &page.server, &mut layouts));
        assert!(!art.load_needs(&full, 3., &page.server, &mut layouts));
        let until = 3. + LINGER_SECONDS;
        assert!(!art.load_needs(&idle, until, &page.server, &mut layouts));
        assert_eq!(shown(art), walk.base.id());
        let held = walk.base.id();
        drop(walk);
        assert!(art.load_needs(&idle, until + 1., &page.server, &mut layouts));
        art.sheets.let_go();
        assert!(art.sheets.picture(held).is_none());
        let look = art.unit(Infantry, European, 1).unwrap();
        assert_eq!(look.sheets().count(), 1);
        assert_eq!(look.bytes, bytes);
        assert_eq!(shown(art), pose.layers.base.id());
        assert!(look.anim(Idle).here);
    }

    #[test]
    fn a_parked_pose_cannot_replace_a_squadron_in_flight() {
        use CitizenAnim::{Fly, Idle, Left, Right, Spin, Wreck};
        use Culture::European;
        use UnitType::Squadron;
        let mut page = Page::empty();
        let art = &mut page.art;
        let mut layouts = Assets::default();
        let trainer = Need::Trainable(Squadron, European, UnitLook::Era(4));
        art.load_now(&[trainer].into(), &page.server, &mut layouts);
        let parked = art.unit(Squadron, European, 4).unwrap();
        assert_eq!(parked.sheets().count(), 1);
        art.arrive(&parked.anim(Idle).layers.clone());
        art.load_now(
            &[Need::Unit(Squadron, European, UnitLook::Era(4))].into(),
            &page.server,
            &mut layouts,
        );
        let planes = art.unit(Squadron, European, 4).unwrap();
        assert!(planes.anim(Idle).here);
        assert!([Fly, Left, Right, Spin, Wreck]
            .into_iter()
            .all(|anim| planes.has(anim)));
        assert!(!planes.any_here());
        art.arrive(&planes.anim(Fly).layers.clone());
        assert!(art.unit(Squadron, European, 4).unwrap().any_here());
    }

    #[test]
    fn a_shared_look_and_a_shared_rowboat_stay_until_the_last_user_leaves() {
        use CitizenAnim::Row;
        use Culture::{Asian, European};
        use UnitType::{Catapult, Trebuchet};
        let mut page = Page::empty();
        let art = &mut page.art;
        let mut layouts = Assets::default();
        let trainer = Need::Trainable(Catapult, European, UnitLook::Era(2));
        let engines = art.needed(
            &[
                trainer,
                Need::Unit(Catapult, Asian, UnitLook::Era(2)),
                Need::Unit(Trebuchet, European, UnitLook::Era(2)),
            ]
            .into(),
        );
        assert_eq!(engines.len(), 2);
        art.load_needs(&engines, 0., &page.server, &mut layouts);
        let row = art
            .unit(Catapult, European, 2)
            .unwrap()
            .anim(Row)
            .layers
            .clone();
        art.arrive(&row);
        let id = row.base.id();
        drop(row);
        let one = art.needed(&[trainer, Need::Unit(Trebuchet, European, UnitLook::Era(2))].into());
        art.load_needs(&one, LINGER_SECONDS + 1., &page.server, &mut layouts);
        art.sheets.let_go();
        assert!(!art.unit(Catapult, European, 2).unwrap().has(Row));
        let afloat = art.unit(Trebuchet, European, 2).unwrap().anim(Row);
        assert!(afloat.here && afloat.layers.base.id() == id);
        assert!(art.sheets.picture(id).is_some());
        // In the same frame the trebuchet lets go, the catapult needs
        // the boat again. Neither has to wait for a second arrival.
        let other = art.needed(
            &[
                Need::Unit(Catapult, European, UnitLook::Era(2)),
                Need::Trainable(Trebuchet, European, UnitLook::Era(2)),
            ]
            .into(),
        );
        let later = (LINGER_SECONDS + 1.) * 2.;
        art.load_needs(&other, later, &page.server, &mut layouts);
        art.sheets.let_go();
        assert!(!art.unit(Trebuchet, European, 2).unwrap().has(Row));
        let again = art.unit(Catapult, European, 2).unwrap().anim(Row);
        assert!(again.here && again.layers.base.id() == id);
        art.load_needs(&HashMap::new(), later * 2., &page.server, &mut layouts);
        art.sheets.let_go();
        assert!(art.sheets.picture(id).is_none());
    }

    fn drawn(kind: UnitType, anim: CitizenAnim) -> Drawn {
        Drawn {
            kind,
            culture: Culture::European,
            look: UnitLook::Era(2),
            anim,
            in_view: true,
            behind: false,
            stands_in: false,
        }
    }

    #[test]
    fn an_era_change_keeps_the_look_still_on_screen_and_follows_a_quick_pan() {
        use CitizenAnim::{Sail, Walk};
        use Culture::European;
        use UnitType::{Infantry, Warship};
        let mut page = Page::empty();
        let art = &mut page.art;
        let mut layouts = Assets::default();
        let trainer = Need::Trainable(Infantry, European, UnitLook::Era(2));
        let ship = Need::Unit(Warship, European, UnitLook::Era(2));
        let first = art.needed(&[Need::Unit(Infantry, European, UnitLook::Era(2)), ship].into());
        art.load_needs(&first, 0., &page.server, &mut layouts);
        let old = drawn(Infantry, Walk);
        let new = Drawn {
            look: UnitLook::Era(3),
            stands_in: true,
            ..old
        };
        let fleet = drawn(Warship, Sail);
        let next = art.needed(
            &[
                trainer,
                Need::Unit(Infantry, European, UnitLook::Era(3)),
                ship,
            ]
            .into(),
        );
        art.load_needs(&next, 1., &page.server, &mut layouts);
        let rank = |art: &ArtAssets, d: Drawn| {
            let look = art.unit(d.kind, d.culture, d.look).unwrap();
            assert!(look.has(d.anim));
            art.sheets
                .wanted(look.anim(d.anim).layers.base.id())
                .unwrap()
        };
        art.rank_sheets(
            &[
                old,
                new,
                Drawn {
                    in_view: false,
                    ..fleet
                },
            ]
            .into(),
            false,
        );
        assert_eq!(rank(art, old), Wanted::Now);
        assert_eq!(rank(art, new), Wanted::Next);
        assert_eq!(rank(art, fleet), Wanted::Next);
        // Even after a long stall the old look is still in use.
        let later = LINGER_SECONDS + 2.;
        art.load_needs(&next, later, &page.server, &mut layouts);
        art.rank_sheets(
            &[
                Drawn {
                    in_view: false,
                    ..old
                },
                fleet,
            ]
            .into(),
            false,
        );
        assert_eq!(rank(art, old), Wanted::Next);
        assert_eq!(rank(art, fleet), Wanted::Now);
        art.load_needs(&next, later + 1., &page.server, &mut layouts);
        art.rank_sheets(&[fleet].into(), false);
        art.load_needs(&next, later * 2., &page.server, &mut layouts);
        assert!(!art.unit(Infantry, European, 2).unwrap().has(Walk));
        assert!(art.unit(Infantry, European, 3).unwrap().has(Walk));
    }

    #[test]
    fn a_clip_on_its_way_is_stood_in_for_by_one_that_is_here() {
        use CitizenAnim::{Attack, Idle, Walk};
        let mut page = Page::new();
        let soldier = |page: &Page, anim| {
            let look = page.art.unit(UnitType::Infantry, Culture::European, 2);
            look.unwrap().shown(anim).layers.base.id()
        };
        let own = |page: &Page, anim| page.clip(UnitType::Infantry, anim).layers.base.id();
        // Nothing is here: each is drawn from its own as soon as that is.
        for anim in [Idle, Walk, Attack] {
            assert_eq!(soldier(&page, anim), own(&page, anim));
        }
        page.arrive(UnitType::Infantry, Walk);
        for anim in [Idle, Walk, Attack] {
            assert_eq!(soldier(&page, anim), own(&page, Walk));
        }
        page.arrive(UnitType::Infantry, Idle);
        assert_eq!(soldier(&page, Walk), own(&page, Walk));
        assert_eq!(soldier(&page, Attack), own(&page, Idle));
        page.arrive(UnitType::Infantry, Attack);
        assert_eq!(soldier(&page, Attack), own(&page, Attack));
    }

    #[test]
    fn a_clip_takes_over_once_its_team_colours_are_here_too() {
        let mut page = Page::new();
        page.arrive(UnitType::Infantry, CitizenAnim::Idle);
        let walk = page.clip(UnitType::Infantry, CitizenAnim::Walk).clone();
        page.art.sheets.arrive(walk.layers.base.id());
        page.art.note_sheets_here();
        assert!(!page.clip(UnitType::Infantry, CitizenAnim::Walk).here);
        assert!(page.art.can_draw_from(&walk.layers.base));
        let team = walk.layers.team.unwrap().id();
        page.art.sheets.arrive(team);
        page.art.note_sheets_here();
        assert!(page.clip(UnitType::Infantry, CitizenAnim::Walk).here);
    }

    #[test]
    fn sheets_come_in_the_order_the_player_misses_them() {
        use CitizenAnim::{Attack, Idle, Sail, Walk};
        let mut page = Page::new();
        page.art.rank_sheets(
            &HashSet::from([
                drawn(UnitType::Infantry, Walk),
                Drawn {
                    behind: true,
                    ..drawn(UnitType::Archer, Idle)
                },
                Drawn {
                    in_view: false,
                    ..drawn(UnitType::Warship, Sail)
                },
            ]),
            false,
        );
        let ranks = |unit, anim| {
            let layers = &page.clip(unit, anim).layers;
            let team = page.wanted(layers.team.as_ref().unwrap()).unwrap();
            (page.wanted(&layers.base).unwrap(), team)
        };
        let outline = |unit, anim| {
            let layers = &page.clip(unit, anim).layers;
            page.wanted(layers.silhouette.as_ref().unwrap()).unwrap()
        };
        use Wanted::{First, Later, Next, Now, Soon};
        assert_eq!(ranks(UnitType::Infantry, Walk), (Now, Now));
        assert_eq!(ranks(UnitType::Archer, Idle), (Now, Now));
        // One that hides behind a house is drawn from its silhouette.
        assert_eq!(outline(UnitType::Archer, Idle), Now);
        assert_eq!(outline(UnitType::Infantry, Walk), Soon);
        assert_eq!(ranks(UnitType::Infantry, Attack), (Soon, Soon));
        assert_eq!(ranks(UnitType::Warship, Sail), (Next, Next));
        assert_eq!(ranks(UnitType::Warship, Idle), (Later, Later));
        // Nobody is in view, but the match waits for its citizens.
        assert_eq!(ranks(UnitType::Citizen, Idle), (First, First));
        // It doesn't for a rival's.
        page.art.local = Culture::Asian;
        page.art.rank_sheets(&HashSet::new(), false);
        let layers = &page.clip(UnitType::Citizen, Idle).layers;
        assert_eq!(page.wanted(&layers.base), Some(Later));
    }

    #[test]
    fn a_match_opens_once_the_units_in_view_can_be_drawn() {
        use CitizenAnim::{Attack, Idle, Walk};
        let mut page = Page::new();
        page.art.pending.clear();
        let mut loading = MatchArtLoading::default();
        let mut check = |page: &mut Page| {
            page.art.check_match_art(
                &page.server,
                Culture::European,
                &mut loading,
                Duration::ZERO,
            );
            (loading.opening(), loading.waiting())
        };
        // It doesn't know yet which units are in view.
        assert_eq!(check(&mut page), (true, true));
        let seen = HashSet::from([
            drawn(UnitType::Infantry, Walk),
            Drawn {
                in_view: false,
                ..drawn(UnitType::Archer, Idle)
            },
        ]);
        assert!(page.art.ranks_sheets(true));
        page.art.rank_sheets(&seen, true);
        assert_eq!(check(&mut page), (true, true));
        page.arrive(UnitType::Infantry, Walk);
        assert_eq!(check(&mut page), (false, false));
        // Once it is open, it goes on whatever comes into view.
        let seen = HashSet::from([drawn(UnitType::Archer, Attack)]);
        page.art.rank_sheets(&seen, false);
        assert_eq!(check(&mut page), (false, false));
    }

    #[test]
    fn an_opening_wait_keeps_its_handles_even_if_the_view_moves_away() {
        use CitizenAnim::Walk;
        use Culture::European;
        use UnitType::Infantry;
        let mut page = Page::new();
        let mut layouts = Assets::default();
        page.art.pending.clear();
        let trainer = page
            .art
            .needed(&[Need::Trainable(Infantry, European, UnitLook::Era(2))].into());
        page.art.rank_sheets(&[drawn(Infantry, Walk)].into(), true);
        page.art
            .load_needs(&trainer, 1., &page.server, &mut layouts);
        page.art.rank_sheets(&HashSet::new(), true);
        page.art
            .load_needs(&trainer, LINGER_SECONDS + 2., &page.server, &mut layouts);
        let walk = &page.clip(Infantry, Walk).layers;
        assert_eq!(page.wanted(&walk.base), Some(Wanted::First));
        page.arrive(Infantry, Walk);
        let mut loading = MatchArtLoading::default();
        page.art
            .check_match_art(&page.server, European, &mut loading, Duration::ZERO);
        assert!(!loading.waiting());
        page.art
            .load_needs(&trainer, LINGER_SECONDS + 3., &page.server, &mut layouts);
        assert!(!page.art.unit(Infantry, European, 2).unwrap().has(Walk));
    }

    #[test]
    fn another_match_waits_for_its_own_view() {
        use bevy::ecs::system::RunSystemOnce;
        let mut page = Page::new();
        page.art.rank_sheets(
            &HashSet::from([drawn(UnitType::Infantry, CitizenAnim::Idle)]),
            true,
        );
        assert!(page.art.placed && !page.art.in_view.is_empty());
        let mut world = World::new();
        world.insert_resource(page.art);
        world.init_resource::<MatchArtLoading>();
        world.run_system_once(reset_art_loading).unwrap();
        let art = world.resource::<ArtAssets>();
        assert!(!art.placed && art.in_view.is_empty());
    }

    #[test]
    fn eight_bit_sheets_count_a_byte_a_texel() {
        let mut page = Page::new();
        let images = Assets::<Image>::default();
        let units = |page: &Page| {
            let rows = page.art.memory(&images);
            let row = rows.iter().find(|row| row.label == "Citizens");
            row.unwrap().bytes
        };
        let full = units(&page);
        page.arrive(UnitType::Citizen, CitizenAnim::Idle);
        assert_eq!(units(&page), full / 4);
    }

    #[test]
    fn loading_counts_only_new_completions_and_separates_later_waits() {
        let mut loading = MatchArtLoading::default();
        assert!(!loading.waiting());
        loading.observe(30, 18);
        loading.observe(18, 18);
        assert_eq!(loading.progress(), (12, 30));
        loading.observe(20, 2);
        assert_eq!(loading.progress(), (30, 32));
        assert!(loading.opening() && loading.waiting());
        loading.observe(2, 0);
        assert!(!loading.opening() && !loading.waiting());
        loading.observe(7, 3);
        assert!(!loading.opening() && loading.waiting());
        assert_eq!(loading.progress(), (4, 7));
    }

    #[test]
    fn lighting_covers_the_world_buildings_and_biomes() {
        let manifest: Manifest = ron::from_str(MANIFEST).unwrap();
        let names: std::collections::BTreeSet<_> = manifest
            .sprites
            .iter()
            .filter(|(name, sprite)| {
                (sprite.path.starts_with("sprites/buildings/")
                    && !name.starts_with("university_class_"))
                    || name.starts_with("tree_")
                    || name.starts_with("mountain_")
            })
            .map(|(name, sprite)| {
                // One picture under several names has one map.
                let file = sprite.path.trim_start_matches("sprites/buildings/");
                let own = file.trim_end_matches(".png").trim_end_matches("_{layer}");
                match manifest.sprites.contains_key(own) {
                    true => own,
                    false => name.as_str(),
                }
            })
            .collect();
        let maps = super::super::sunlight::frames();
        assert_eq!(names, maps.keys().map(String::as_str).collect());
    }

    #[test]
    fn portrait_mask_keeps_opaque_shading_and_clears_transparent_colour() {
        let mut rgba = [90, 90, 90, 0, 255, 255, 255, 128, 180, 180, 180, 255];
        premultiply_mask(&mut rgba);
        assert_eq!(rgba, [0, 0, 0, 0, 188, 188, 188, 128, 180, 180, 180, 255]);
    }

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
    fn every_farm_has_every_stage_of_its_season_and_its_pigs_in_one_frame() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        for culture in Culture::ALL {
            let farm = &manifest.sprites[&cultured("farm", culture)];
            for stage in FARM_STAGE_ART.into_iter().chain([FARM_PIGS_ART]) {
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
        // sprite for each way it can face the water, a gate one for each way
        // its wall runs, and a wall's pieces a stretch for each way between
        // them.
        let portrait_of = |building: BuildingType| match building {
            BuildingType::Dockyard => "dockyard",
            BuildingType::Wall => "wall",
            BuildingType::Gate => "gate",
            _ => building_art(building),
        };
        for kind in [
            crate::render::curved_walls::GateTowerKind::X,
            crate::render::curved_walls::GateTowerKind::Z,
            crate::render::curved_walls::GateTowerKind::Ew,
        ] {
            let plain = gate_tower_art(kind, 1, false);
            assert!(
                manifest.sprites.contains_key(plain),
                "missing sprite {plain}"
            );
            for tier in 1..=4u8 {
                let name = gate_tower_art(kind, tier, true);
                assert!(
                    manifest.sprites.contains_key(name),
                    "missing small gate tier {tier}: {name}"
                );
            }
        }
        // A merchant camped at a rare, and every rare's site and portrait.
        assert!(manifest.sprites.contains_key("ancient_ruins"));
        assert!(manifest.sprites.contains_key("merchant_camp"));
        assert!(manifest.sprites.contains_key(shared::HIDDEN_ART));
        for rare in shared::Rare::ALL {
            assert!(manifest.sprites.contains_key(rare.art()), "{rare:?}");
            assert!(manifest.portraits.contains_key(rare.art()), "{rare:?}");
        }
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
        // Every site from a small field to a six-tile wonder has all
        // three stages. A stage is shared across eras and cultures.
        for n in 2..=shared::MAX_FOOTPRINT {
            for key in scaffold_keys(n) {
                let stage = &manifest.sprites[key];
                assert_eq!(stage.path, format!("sprites/buildings/{key}.png"));
            }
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
        // Each Modern gun rides its own ferry. Earlier engines share a ship.
        for (name, unit) in manifest
            .units
            .iter()
            .filter(|(name, _)| name.starts_with("catapult") || name.starts_with("trebuchet"))
        {
            let row = unit
                .animations
                .get("row")
                .unwrap_or_else(|| panic!("{name} has no row animation"));
            let expected = match name.as_str() {
                "catapult_modern" | "trebuchet_modern" | "catapult_type63" | "trebuchet_k9" => {
                    format!("sprites/units/{name}_row_{{layer}}.png")
                }
                _ => "sprites/units/afloat_row_{layer}.png".to_owned(),
            };
            assert_eq!(clip_path(unit, row, "row"), expected, "{name}");
        }
        // The scout and soldiers have sheets and a portrait. They walk
        // and row on the water like a citizen.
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
        // The caravan, one look for every culture (a mule cart, and in
        // later eras a lorry and a truck), stands, drives and crosses
        // water: it never fights.
        assert!(manifest.units.contains_key("caravan"), "no caravan sheets");
        for (name, caravan) in manifest
            .units
            .iter()
            .filter(|(name, _)| name.starts_with("caravan"))
        {
            for anim in ["idle", "walk", "row"] {
                assert!(caravan.animations.contains_key(anim), "{name} can't {anim}");
            }
            assert!(
                manifest.portraits.contains_key(name.as_str()),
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
        // Walls, wonders and missile silos have one look for everyone.
        let data = sim::GameData::embedded();
        let shared = |building: BuildingType| {
            building.is_wall()
                || building == BuildingType::MissileSilo
                || data
                    .building_defs
                    .for_type(building)
                    .is_some_and(|def| def.is_wonder())
        };
        for culture in Culture::ALL {
            for building in BuildingType::ALL.into_iter().filter(|&b| !shared(b)) {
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
            for (anim, def) in &unit.animations {
                let sheet = def
                    .sheet
                    .clone()
                    .unwrap_or_else(|| unit.sheet.replace("{anim}", anim));
                paths.extend(all(layer_paths(&sheet, unit.silhouette)));
            }
        }
        paths.extend(manifest.terrain.layers.values().cloned());
        paths.extend(manifest.doodads.values().map(|def| def.path.clone()));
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

    #[test]
    fn signatures_have_distinct_clips_and_portraits_only_at_their_own_tier() {
        use crate::session::{MatchInfo, DEFAULT_SEED};
        use shared::{Ruler, SkirmishSetup, WorldSnapshot};
        let mut info = MatchInfo::new(DEFAULT_SEED, &SkirmishSetup::default(), Default::default());
        let Page { mut art, server } = Page::empty();
        let mut layouts = Assets::default();
        let mut distinct = HashSet::new();
        let owner = PlayerId::PLAYER_1;
        for empire in sim::load_empire_data().all_empires() {
            for spec in &empire.unique_units {
                let unit = spec.replaces;
                let model = spec.art;
                let key = model.key();
                assert!(
                    LazyLock::get(&art.portraits[key]).is_none(),
                    "{key} loaded before use"
                );
                let line = match unit {
                    UnitType::Warship => "galley",
                    _ => unit_art(unit).unwrap(),
                };
                let mut world = WorldSnapshot::new(1);
                let mut player = crate::dev_capture::scene_player(owner, "modern_age");
                player.ruler = Some(Ruler {
                    empire: empire.id.clone(),
                    leader: empire.leaders[0].id.clone(),
                });
                world.players.push(player);
                for tier in 1..=4 {
                    if tier > 1 {
                        world.players[0]
                            .researched_techs
                            .push(format!("{line}_{tier}"));
                    }
                    info.observe(&world);
                    let look = info.unit_look(Some(owner), unit);
                    assert_eq!(
                        info.signature_art(Some(owner), unit, spec.tier),
                        Some(model)
                    );
                    let expected = empire
                        .unique_units
                        .iter()
                        .find(|s| s.replaces == unit && s.tier == tier)
                        .map_or(UnitLook::Era(tier), |s| UnitLook::Signature(s.art));
                    assert_eq!(look, expected, "{key} at tier {tier}");
                    if tier != spec.tier {
                        continue;
                    }
                    let trainer = Need::Trainable(unit, empire.culture, look);
                    let deployed = Need::Unit(unit, empire.culture, look);
                    assert_eq!(art.needed(&[trainer].into())[key], Clips::Idle);
                    let need = art.needed(&[trainer, deployed].into());
                    assert_eq!(need, HashMap::from([(key.to_owned(), Clips::All)]));
                    art.load_needs(&need, 0., &server, &mut layouts);
                    let portrait = art.signature_portrait(model).unwrap();
                    assert!(portrait.team.is_some() && distinct.insert(portrait.base.id()));
                    let rig = art.unit(unit, empire.culture, look).unwrap();
                    let ship = matches!(unit, UnitType::Warship | UnitType::HeavyWarship);
                    let travel = if ship {
                        CitizenAnim::Sail
                    } else {
                        CitizenAnim::Walk
                    };
                    assert!(rig.has(travel) && rig.has(CitizenAnim::Attack), "{key}");
                    assert_eq!(rig.anim(travel).directions, 16);
                    let detailed = matches!(unit, UnitType::Infantry | UnitType::Archer)
                        || model == shared::SignatureArt::Gendarme;
                    let attack = rig.anim(CitizenAnim::Attack);
                    let frames = if detailed {
                        18
                    } else if unit == UnitType::Trebuchet {
                        15
                    } else {
                        16
                    };
                    assert_eq!(attack.frames, frames, "{key}");
                    if detailed {
                        check_action_clip(&art.catalog.units[key], "attack", 18, 27.0);
                    } else if ship {
                        check_action_clip(&art.catalog.units[key], "attack", 16, 24.0);
                    }
                    assert_eq!(rig.has(CitizenAnim::Row), !ship);
                    assert_eq!(rig.fall.is_some(), !ship, "{key}");
                    if let Some(fall) = &rig.fall {
                        let kneels = model == shared::SignatureArt::LegionGunner;
                        assert_eq!(fall.frames, if kneels { 22 } else { 15 }, "{key}");
                    }
                    assert!(distinct.insert(attack.layers.base.id()));
                }
            }
        }
        assert_eq!(distinct.len(), 2 * shared::SignatureArt::ALL.len());
    }

    #[test]
    fn regional_regiments_resolve_in_the_correct_era_with_a_matching_fall() {
        let manifest: Manifest = ron::from_str(MANIFEST).unwrap();
        let keys = era_keys();
        let catalog = Catalog::new(manifest, &wonder_names(), &keys);
        for culture in Culture::ALL {
            for (kind, tiers) in [
                (UnitType::Infantry, 1..=4),
                (UnitType::Archer, 1..=4),
                (UnitType::Cavalry, 1..=3),
                (UnitType::MountedArcher, 2..=3),
            ] {
                for tier in tiers {
                    let name = catalog
                        .need_name(Need::Unit(kind, culture, UnitLook::Era(tier)), &keys)
                        .unwrap();
                    let base = cultured(unit_art(kind).unwrap(), culture);
                    let expected = era_key(&keys, tier)
                        .map_or_else(|| base.clone(), |suffix| format!("{base}_{suffix}"));
                    assert_eq!(name, expected);
                    if kind == UnitType::Infantry
                        || (matches!(kind, UnitType::Archer | UnitType::MountedArcher)
                            && tier >= crate::arrows::FIREARMS_TIER)
                    {
                        check_action_clip(&catalog.units[&name], "attack", 18, 27.0);
                    }
                    let key = &catalog.units[&name].sheet;
                    let fall = &casualty_clips()[key];
                    let kneels = kind == UnitType::Archer && tier >= crate::arrows::FIREARMS_TIER;
                    assert_eq!(
                        (fall.frames, fall.directions),
                        (if kneels { 22 } else { 15 }, Some(8))
                    );
                    clip_extent(fall, 8).unwrap();
                }
            }
        }
    }

    #[test]
    fn aircraft_sheets_hold_the_headings_and_banks_that_are_drawn() {
        use crate::aircraft::{BANKS, STEPS};
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        for name in ["squadron_industrial", "squadron_modern"] {
            let unit = &manifest.units[name];
            let clip = |anim: CitizenAnim| {
                let clip = &unit.animations[anim.key()];
                assert_eq!(resolved_directions(clip, unit.directions), 8, "{name}");
                clip.frames as usize
            };
            assert_eq!(clip(CitizenAnim::Fly), STEPS, "{name}");
            assert_eq!(clip(CitizenAnim::Left), STEPS * BANKS.len(), "{name}");
            assert_eq!(clip(CitizenAnim::Right), STEPS * BANKS.len(), "{name}");
            for anim in [CitizenAnim::Idle, CitizenAnim::Spin, CitizenAnim::Wreck] {
                assert!(clip(anim) > 0, "{name}");
            }
        }
    }

    #[test]
    fn every_unit_sheet_fits_a_webgl2_texture() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let sheets = std::iter::once(&manifest.citizen)
            .chain(manifest.citizens.values())
            .chain(manifest.units.values());
        for unit in sheets {
            for (anim, def) in &unit.animations {
                let (w, h) = clip_extent(def, unit.directions).unwrap_or_else(|err| {
                    panic!("{} ({anim}) {err}", unit.sheet);
                });
                assert!(
                    w <= MAX_TEXTURE && h <= MAX_TEXTURE,
                    "{} ({anim}) is {w}x{h}",
                    unit.sheet
                );
            }
        }
    }

    #[test]
    fn idles_keep_their_period_on_land_and_at_sea() {
        let manifest: Manifest = ron::from_str(MANIFEST).unwrap();
        for (key, look) in &manifest.units {
            if look.animations.contains_key("sail") {
                check_action_clip(look, "idle", 18, 12.0);
            } else if look.animations.contains_key("walk") {
                let trader = key.starts_with("merchant") || key.starts_with("caravan");
                check_action_clip(look, "idle", 12, if trader { 8.0 } else { 12.0 });
            }
        }
    }

    #[test]
    fn falls_reach_the_ground_on_the_same_beat_in_every_heading() {
        for (key, fall) in casualty_clips() {
            assert_eq!(fall.fps, 26.0, "{key}");
            assert_eq!(fall.directions, Some(8), "{key}");
            let grid = clip_grid(fall, 8).unwrap();
            assert!(
                matches!((fall.frames, grid), (15, (10, 12)) | (22, (11, 16))),
                "{key}"
            );
            clip_extent(fall, 8).unwrap();
        }
    }

    #[test]
    fn crews_keep_their_work_rhythm_and_the_cart_keeps_its_stride() {
        let manifest: Manifest = ron::from_str(MANIFEST).unwrap();
        for look in std::iter::once(&manifest.citizen)
            .chain(manifest.citizens.values())
            .chain(manifest.units.values())
            .filter(|look| look.animations.contains_key("walk"))
        {
            // Earlier siege engines share a transport with a slower sail.
            if look.animations["row"].sheet.is_some() {
                check_action_clip(look, "row", 18, 18.0);
            } else {
                check_action_clip(look, "row", 18, 22.5);
            }
        }
        for key in [
            "fishing_boat",
            "fishing_boat_industrial",
            "fishing_boat_modern",
        ] {
            check_action_clip(&manifest.units[key], "fish", 18, 11.25);
        }
        let cart = &manifest.units["caravan"];
        for (name, frames, fps, stride, grid) in [
            ("idle", 12, 8.0, None, (8, 12)),
            ("walk", 16, 32.0, Some(1.0), (16, 16)),
        ] {
            let clip = &cart.animations[name];
            assert_eq!((clip.frames, clip.fps, clip.stride), (frames, fps, stride));
            assert_eq!(clip_grid(clip, cart.directions).unwrap(), grid);
            check_layers(cart, name);
        }
    }

    fn check_action_clip(look: &CitizenDef, name: &str, frames: u32, fps: f32) {
        let clip = &look.animations[name];
        let path = clip_path(look, clip, name);
        assert_eq!((clip.frames, clip.fps), (frames, fps), "{path}");
        assert_eq!(clip.stride, None, "{path}");
        assert_eq!(resolved_directions(clip, look.directions), 8, "{path}");
        let grid = clip_grid(clip, look.directions).unwrap();
        assert!(
            matches!(
                (frames, grid),
                (8, (8, 8)) | (12, (12, 8) | (8, 12)) | (16, (8, 16)) | (18, (12, 12) | (9, 16))
            ),
            "{path} {grid:?}"
        );

        check_layers(look, name);
    }

    fn check_layers(look: &CitizenDef, name: &str) {
        let clip = &look.animations[name];
        let path = clip_path(look, clip, name);
        // A heading may start halfway across a row. A stale layer with the
        // old dimensions would put a different pose under the team colour.
        let extent = clip_extent(clip, look.directions).unwrap();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let (base, team, silhouette) = layer_paths(&path, look.silhouette);
        for layer in std::iter::once(base).chain(team).chain(silhouette) {
            let file = std::fs::File::open(root.join(&layer)).unwrap();
            let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
            let info = decoder.read_header_info().unwrap();
            assert_eq!((info.width, info.height), extent, "{layer}");
        }
    }

    #[test]
    fn riders_and_bowmen_keep_the_same_attack_duration() {
        let manifest: Manifest = ron::from_str(MANIFEST).unwrap();
        for (base, era) in [
            ("cavalry", ""),
            ("archer", ""),
            ("mounted_archer", ""),
            ("cavalry", "_ancient"),
            ("cavalry", "_industrial"),
            ("archer", "_ancient"),
        ] {
            for suffix in ["", "_asian", "_mediterranean"] {
                check_action_clip(
                    &manifest.units[&format!("{base}{suffix}{era}")],
                    "attack",
                    18,
                    27.0,
                );
            }
        }
        check_action_clip(
            &manifest.units["mounted_archer_ancient"],
            "attack",
            18,
            27.0,
        );
    }

    #[test]
    fn citizen_idle_and_work_keep_their_timing_across_all_eras() {
        let manifest: Manifest = ron::from_str(MANIFEST).unwrap();
        assert_eq!(1 + manifest.citizens.len(), 8);
        for look in std::iter::once(&manifest.citizen).chain(manifest.citizens.values()) {
            check_action_clip(look, "idle", 12, 12.0);
            check_action_clip(look, "kneel", 8, 24.0);
            if look.sheet.contains("industrial") {
                check_action_clip(look, "drill_kneel", 8, 24.0);
            }
            if look.sheet.contains("industrial") || look.sheet.contains("modern") {
                check_action_clip(look, "service", 18, 27.0);
            }
            // Keep the duration of each original eight-frame loop.
            for (name, old_fps) in [
                ("mine", 11.0),
                ("sow", 8.0),
                ("reap", 9.0),
                ("hammer", 10.0),
                ("saw", 8.0),
            ] {
                check_action_clip(look, name, 18, old_fps * 18.0 / 8.0);
            }
        }
    }

    #[test]
    fn the_axe_keeps_eight_headings_when_the_sequence_wraps() {
        let manifest: Manifest = ron::from_str(MANIFEST).unwrap();
        let mut axes = 0;
        for look in std::iter::once(&manifest.citizen).chain(manifest.citizens.values()) {
            let clip = &look.animations["chop"];
            if look.sheet.contains("industrial") || look.sheet.contains("modern") {
                check_action_clip(look, "chop", 18, 27.0);
                continue;
            }
            axes += 1;
            assert_eq!((clip.frames, clip.fps), (40, 12.5));
            assert_eq!(resolved_directions(clip, look.directions), 8);
            assert_eq!(clip_grid(clip, look.directions).unwrap(), (16, 20));
            let mut invalid = clip.clone();
            for cols in [0, 17] {
                invalid.columns = Some(cols);
                assert!(clip_extent(&invalid, look.directions).is_err());
            }
        }
        assert_eq!(axes, 6);
    }

    #[test]
    fn a_clip_may_carry_its_own_directions_and_stride() {
        // What the art pipeline will write for the plain medieval Asian
        // citizen's walk, and what every clip looks like until then.
        let legacy: AnimDef =
            ron::from_str("(frames: 8, fps: 12.0, frame: (138, 136), anchor: (44.16, 18.08))")
                .expect("legacy clip");
        assert_eq!(legacy.directions, None);
        assert_eq!(legacy.stride, None);
        assert!(!legacy.rolling);
        assert_eq!(resolved_directions(&legacy, 8), 8);
        assert_eq!(clip_extent(&legacy, 8).unwrap(), (138 * 8, 136 * 8));

        let walk: AnimDef = ron::from_str(
            "(frames: 16, fps: 14.222222, frame: (64, 80), anchor: (32.0, 10.0), \
             directions: Some(16), stride: Some(2.25))",
        )
        .expect("stride clip");
        assert_eq!(walk.directions, Some(16));
        assert_eq!(walk.stride, Some(2.25));
        assert!((walk.fps - 14.222222).abs() < 1.0e-5);
        assert_eq!(resolved_directions(&walk, 8), 16);
        // Height follows the clip's 16 headings, not the look's 8.
        assert_eq!(clip_extent(&walk, 8).unwrap(), (64 * 16, 80 * 16));
        let bytes = clip_bytes(&walk, 8, true, true);
        assert_eq!(bytes, 64 * 16 * 80 * 16 * 4 * 3);

        let look: CitizenDef = ron::from_str(
            r#"(
                sheet: "sprites/units/citizen_asian_{anim}_{layer}.png",
                silhouette: true,
                footprint: 72.9,
                directions: 8,
                animations: {
                    "idle": (frames: 6, fps: 6.0, frame: (112, 127), anchor: (24.0, 9.0)),
                    "walk": (frames: 16, fps: 14.222222, frame: (64, 80), anchor: (32.0, 10.0), directions: Some(16), stride: Some(2.25)),
                },
            )"#,
        )
        .expect("look");
        assert_eq!(
            resolved_directions(&look.animations["idle"], look.directions),
            8
        );
        assert!(look.animations["idle"].stride.is_none());
        assert_eq!(
            resolved_directions(&look.animations["walk"], look.directions),
            16
        );

        // Column is the frame, row is the heading, and a 16-row index
        // never addresses an 8-row sheet.
        assert_eq!(atlas_index(0, 0, 16, 16), 0);
        assert_eq!(atlas_index(1, 0, 16, 16), 16);
        assert_eq!(atlas_index(15, 15, 16, 16), 15 * 16 + 15);
        assert!(atlas_index(15, 15, 16, 16) < 16 * 16);
        assert_eq!(atlas_index(16, 16, 16, 16), 0);
        assert!(atlas_index(15, 3, 8, 8) < 8 * 8);
    }

    #[test]
    fn roster_shares_sixteen_travel_headings_and_eight_action_headings() {
        let manifest: Manifest = ron::from_str(MANIFEST).unwrap();
        let looks = std::iter::once(&manifest.citizen)
            .chain(manifest.citizens.values())
            .chain(manifest.units.values());
        for look in looks {
            let clips = &look.animations;
            // An aircraft does neither, and turns further along its rows.
            let ways = ["walk", "sail", "fly"];
            let ways = ways.iter().filter(|&&way| clips.contains_key(way));
            assert_eq!(ways.count(), 1, "{}", look.sheet);
            for (name, clip) in clips {
                let travel = matches!(name.as_str(), "walk" | "sail");
                assert_eq!(
                    resolved_directions(clip, look.directions),
                    if travel { 16 } else { 8 },
                    "{} {name}",
                    look.sheet
                );
                if clip.stride.is_some() {
                    assert_eq!(name, "walk");
                    assert_eq!(
                        clip.frames,
                        if clip.rolling { 12 } else { 16 },
                        "{}",
                        look.sheet
                    );
                }
            }
        }
    }

    #[test]
    fn only_vehicles_roll_and_their_longer_recoil_strips_keep_the_shot_duration() {
        let manifest: Manifest = ron::from_str(MANIFEST).unwrap();
        let vehicles = [
            ("caravan_industrial", None),
            ("caravan_modern", None),
            ("cavalry_modern", Some(24.)),
            ("cavalry_churchill", Some(24.)),
            ("cavalry_t34", Some(24.)),
            ("mounted_archer_modern", Some(24.)),
            ("catapult", Some(18.)),
            ("catapult_industrial", Some(18.)),
            ("catapult_modern", Some(18.)),
            ("catapult_type63", Some(18.)),
            ("trebuchet_industrial", Some(13.125)),
            ("trebuchet_modern", Some(13.125)),
            ("trebuchet_k9", Some(13.125)),
        ];
        for (key, unit) in &manifest.units {
            let rolls = unit.animations.get("walk").is_some_and(|walk| walk.rolling);
            assert_eq!(
                rolls,
                vehicles.iter().any(|(name, _)| key.as_str() == *name),
                "{key}"
            );
        }
        for (key, shot_fps) in vehicles {
            let unit = &manifest.units[key];
            let walk = &unit.animations["walk"];
            assert!(
                (walk.fps * walk.stride.unwrap() - 24.).abs() < 1e-4,
                "{key}"
            );
            check_layers(unit, "walk");
            if let Some(fps) = shot_fps {
                let shot = &unit.animations["attack"];
                let (frames, grid) = if key.starts_with("trebuchet_") {
                    (15, (10, 12))
                } else {
                    (16, (8, 16))
                };
                assert_eq!((shot.frames, shot.fps), (frames, fps), "{key}");
                assert_eq!(clip_grid(shot, unit.directions).unwrap(), grid);
                check_layers(unit, "attack");
            }
        }
    }

    #[test]
    fn each_medieval_person_has_one_distance_driven_clip() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        validate(&manifest).expect("art.roe is usable");
        for (look, stride) in [
            (&manifest.citizen, 2.25),
            (&manifest.citizens["asian"], 2.25),
            (&manifest.citizens["mediterranean"], 2.25),
            (&manifest.units["scout"], 3.30),
            (&manifest.units["merchant"], 1.68),
        ] {
            let walk = &look.animations["walk"];
            assert_eq!(walk.stride, Some(stride), "{}", look.sheet);
            assert_eq!(resolved_directions(walk, look.directions), 16);
            assert_eq!(walk.frames, 16);
            assert!((walk.fps - 32. / stride).abs() < 1.0e-4);
            for (name, def) in &look.animations {
                if name != "walk" {
                    assert_eq!(def.directions, None, "{name}");
                    assert_eq!(def.stride, None, "{name}");
                }
                clip_extent(def, look.directions).unwrap_or_else(|err| panic!("{name} {err}"));
            }
        }
    }

    #[test]
    fn a_bad_stride_or_an_oversized_clip_is_rejected() {
        let mut manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let walk = manifest
            .citizens
            .get_mut("asian")
            .unwrap()
            .animations
            .get_mut("walk")
            .unwrap();
        walk.directions = Some(0);
        assert!(clip_extent(walk, 8).is_err());
        walk.directions = Some(16);
        walk.frames = 16;
        walk.frame = (64, 80);
        for stride in [0.0, -2.25, f32::NAN, f32::INFINITY] {
            walk.stride = Some(stride);
            assert!(clip_extent(walk, 8).is_err());
        }
        walk.stride = Some(2.25);
        assert!(clip_extent(walk, 8).is_ok());
        // These cells fit into the look's eight rows but exceed the height
        // limit with the clip's sixteen headings.
        walk.frame = (64, 200);
        assert!(validate(&manifest).is_err());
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
        // except wonders, walls and the missile silo.
        let data = sim::GameData::embedded();
        for building in BuildingType::ALL {
            let def = data.building_defs.for_type(building).expect("defined");
            if def.is_wonder() || building.is_wall() || building == BuildingType::MissileSilo {
                let name = building_art(building);
                assert!(has(name), "{name} missing from the manifest");
                assert_eq!(culture_of(name, has, &era_keys()), None, "{name}");
            }
        }
        for culture in Culture::ALL {
            let cultured_buildings = BuildingType::ALL.into_iter().filter(|&b| {
                !b.is_wall()
                    && b != BuildingType::MissileSilo
                    && !data
                        .building_defs
                        .for_type(b)
                        .is_some_and(|def| def.is_wonder())
            });
            for building in cultured_buildings {
                let name = cultured(building_art(building), culture);
                assert_eq!(culture_of(&name, has, &era_keys()), Some(culture), "{name}");
            }
            for stage in FARM_STAGE_ART.into_iter().chain([FARM_PIGS_ART]) {
                let name = cultured(stage, culture);
                assert_eq!(culture_of(&name, has, &era_keys()), Some(culture), "{name}");
            }
        }
        // Trees, peaks (in any biome) and scaffolding look alike in every
        // culture.
        for name in ["tree_0", "tree_1_winter", "mountain_2_desert", "scaffold_3"] {
            assert!(has(name), "{name} missing from the manifest");
            assert_eq!(culture_of(name, has, &era_keys()), None, "{name}");
        }
    }

    #[test]
    fn art_waits_for_the_match_that_needs_it() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let has = |name: &str| manifest.sprites.contains_key(name);
        let wonders = wonder_names();
        assert!(wonders.contains(&"great_wall"));
        let group = |name: &str| {
            assert!(has(name), "{name} missing from the manifest");
            group_of(name, has, &wonders, &era_keys(), &HashSet::new())
        };
        assert_eq!(group("great_wall"), Group::Wonder);
        assert_eq!(group("barracks"), Group::Culture(Culture::European));
        assert_eq!(group("barracks_asian"), Group::Culture(Culture::Asian));
        // Trees and peaks come with the climates on the map; the temperate
        // look with every map, as it stands in where a climate has none.
        assert_eq!(group("tree_0"), Group::Biome(Biome::Temperate));
        assert_eq!(group("tree_1_winter"), Group::Biome(Biome::Winter));
        assert_eq!(group("mountain_2_desert"), Group::Biome(Biome::Desert));
        for key in (2..=shared::MAX_FOOTPRINT).flat_map(scaffold_keys) {
            assert_eq!(group(key), Group::Worksite);
        }
        assert_eq!(group("fish"), Group::Always);

        let catalog = Catalog::new(manifest, &wonders, &era_keys());
        // Every terrain texture is in its climate's group.
        for biome in Biome::ALL {
            let terrain = catalog.biomes.get(&biome).map_or(0, |b| b.terrain.len());
            assert!(terrain > 0, "no terrain for {biome:?}");
        }
        // Every unit drawn on the map has sheets to load when it's needed,
        // in every culture; citizens come with their culture.
        for unit in UnitType::ALL {
            for culture in Culture::ALL {
                let name =
                    catalog.need_name(Need::Unit(unit, culture, UnitLook::Era(3)), &era_keys());
                let drawn = !matches!(unit, UnitType::Citizen | UnitType::Scholar);
                assert_eq!(name.is_some(), drawn, "{unit:?} in {culture:?}");
            }
        }
        for name in &wonders {
            assert!(catalog.wonders.contains_key(*name), "{name}");
        }
    }

    #[test]
    fn walls_and_camps_take_their_owners_era() {
        // A wall's pieces and a merchant's camp look the same in every
        // culture, but each later era has a look of its own: it loads with
        // its era, never at startup, and every culture draws it.
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let names: HashSet<String> = manifest.sprites.keys().cloned().collect();
        let keys = era_keys();
        let catalog = Catalog::new(manifest, &wonder_names(), &keys);
        let always = [
            gate_tower_art(crate::render::curved_walls::GateTowerKind::X, 1, false),
            gate_tower_art(crate::render::curved_walls::GateTowerKind::Z, 1, false),
            gate_tower_art(crate::render::curved_walls::GateTowerKind::Ew, 1, false),
            building_art(BuildingType::Wall),
            "merchant_camp",
        ];
        for piece in always {
            assert_eq!(catalog.groups.get(piece), Some(&Group::Always), "{piece}");
        }
        let shared = [
            gate_tower_art(crate::render::curved_walls::GateTowerKind::X, 2, true),
            gate_tower_art(crate::render::curved_walls::GateTowerKind::Z, 3, true),
            gate_tower_art(crate::render::curved_walls::GateTowerKind::Ew, 4, true),
        ];
        for piece in shared {
            assert_eq!(catalog.groups.get(piece), Some(&Group::Shared), "{piece}");
        }
        let pieces: Vec<_> = always.into_iter().chain(shared).collect();
        for key in ["industrial", "modern"] {
            let era = keys
                .iter()
                .position(|k| k.as_deref() == Some(key))
                .map(|index| index as u8 + 1)
                .expect("an era with this key");
            let pairs: Vec<(Culture, u8)> = Culture::ALL.map(|culture| (culture, era)).to_vec();
            let wanted = wanted_looks(
                &[],
                &catalog.bases,
                &pairs,
                &keys,
                &catalog.own_era_looks,
                |name| catalog.looks.contains_key(name),
            );
            for piece in &pieces {
                let look = format!("{piece}_{key}");
                assert!(names.contains(&look), "{look} missing from the manifest");
                assert_eq!(catalog.groups.get(&look), Some(&Group::Shared), "{look}");
                assert_eq!(wanted.get(&look).map(Vec::len), Some(Culture::ALL.len()));
                for culture in Culture::ALL {
                    let best = looks(piece, culture, Some(key), &catalog.own_era_looks)
                        .into_iter()
                        .find(|name| names.contains(name));
                    assert_eq!(best, Some(look.clone()), "{piece} in {culture:?}");
                }
            }
        }
    }

    #[test]
    fn little_art_loads_before_a_match() {
        // What every screen holds: the sprites and portraits that load at
        // startup, decoded at 4 bytes a texel. Units, terrain and each
        // culture's buildings come with the match that needs them.
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/");
        let decoded = |path: &str| -> u64 {
            let mut header = [0u8; 24];
            use std::io::Read;
            std::fs::File::open(format!("{root}{path}"))
                .and_then(|mut file| file.read_exact(&mut header))
                .unwrap_or_else(|err| panic!("{path}: {err}"));
            let width = u32::from_be_bytes(header[16..20].try_into().unwrap());
            let height = u32::from_be_bytes(header[20..24].try_into().unwrap());
            u64::from(width) * u64::from(height) * 4
        };
        let layers = |path: &str| {
            let (base, team, silhouette) = layer_paths(path, false);
            std::iter::once(base).chain(team).chain(silhouette)
        };
        // Era portraits load with their era and signatures with their cards.
        let portraits: Vec<String> = manifest
            .portraits
            .iter()
            .filter(|(name, _)| {
                era_of_name(name, &era_keys()).is_none() && !is_signature_portrait(name)
            })
            .map(|(_, path)| path.clone())
            .collect();
        let catalog = Catalog::new(manifest, &wonder_names(), &era_keys());
        let paths = catalog
            .always
            .iter()
            .map(|(_, def)| def.path.clone())
            .chain(portraits);
        let bytes: u64 = paths
            .flat_map(|path| layers(&path).collect::<Vec<_>>())
            .map(|p| decoded(&p))
            .sum();
        let mb = bytes / (1024 * 1024);
        assert!(mb < 48, "{mb} MB of textures load at startup");
    }

    #[test]
    fn a_match_needs_its_units_their_trainees_and_its_wonders() {
        use BuildingType::*;
        use Culture::*;
        let trains = |building: BuildingType| -> &'static [UnitType] {
            match building {
                Barracks => &[UnitType::Infantry, UnitType::Archer],
                TownCenter => &[UnitType::Citizen],
                _ => &[],
            }
        };
        let is_wonder = |building: BuildingType| building == GreatWall;
        // Player 2 has the infantry at their second tier.
        let tier = |owner: Option<PlayerId>, unit| match (owner, unit) {
            (Some(PlayerId(2)), UnitType::Infantry) => UnitLook::Era(2),
            _ => UnitLook::Era(1),
        };
        let (one, two) = (Some(PlayerId(1)), Some(PlayerId(2)));
        let needs = art_needs(
            [
                (EntityType::Unit(UnitType::Scout), one, European, &[][..]),
                (EntityType::Building(Barracks), two, Asian, &[]),
                (EntityType::Building(TownCenter), two, Asian, &[]),
                (EntityType::Building(Colossus), one, European, &[]),
            ],
            None,
            tier,
            trains,
            is_wonder,
        );
        let expected: std::collections::HashSet<Need> = [
            Need::Unit(UnitType::Scout, European, UnitLook::Era(1)),
            Need::Trainable(UnitType::Infantry, Asian, UnitLook::Era(2)),
            Need::Trainable(UnitType::Archer, Asian, UnitLook::Era(1)),
            Need::Trainable(UnitType::Citizen, Asian, UnitLook::Era(1)),
        ]
        .into_iter()
        .collect();
        assert_eq!(needs, expected);
        // A wonder on the map, or being placed.
        let needs = art_needs(
            [(EntityType::Building(GreatWall), None, Asian, &[][..])],
            Some(GreatWall),
            tier,
            trains,
            is_wonder,
        );
        assert_eq!(needs, [Need::Wonder(GreatWall)].into_iter().collect());
        let needs = art_needs([], Some(GreatWall), tier, trains, is_wonder);
        assert_eq!(needs, [Need::Wonder(GreatWall)].into_iter().collect());
        assert!(art_needs([], Some(Barracks), tier, trains, is_wonder).is_empty());
    }

    fn match_app() -> App {
        use crate::session::SimSession;
        let mut app = art_app();
        app.init_asset::<TextureAtlasLayout>()
            .init_resource::<MatchArtLoading>()
            .init_resource::<crate::game_state::PlayerCultures>()
            .init_resource::<crate::input::BuildingPlacementState>()
            .init_resource::<crate::input::SelectionState>()
            .add_systems(Update, load_needed_art);
        let mut session = SimSession::default();
        let setup = shared::SkirmishSetup::default();
        session.start_skirmish(
            crate::session::DEFAULT_TICK_RATE,
            crate::session::DEFAULT_SEED,
            &setup,
        );
        app.insert_non_send(session);
        app
    }

    #[test]
    fn only_local_orders_promote_a_trainer_and_a_rematch_forgets_them() {
        use crate::session::SimSession;
        use bevy::ecs::system::RunSystemOnce;
        use shared::{ProductionQueueState, QueueItem, QueueKind};
        use UnitType::{Archer, Infantry, Scout};
        let mut app = match_app();
        let item = |kind| QueueItem {
            kind,
            ticks_remaining: 1,
            total_ticks: 1,
        };
        let mut session = app.world_mut().non_send_mut::<SimSession>();
        let snapshot = session.current.as_mut().unwrap();
        let mut trainer = snapshot.entities[0].clone();
        trainer.entity_type = EntityType::Building(BuildingType::Barracks);
        trainer.owner = Some(PlayerId(2));
        trainer.production_queue = Some(ProductionQueueState {
            items: vec![
                item(QueueKind::Research("drill".into())),
                item(QueueKind::Unit(Infantry)),
                item(QueueKind::Unit(Archer)),
            ],
            ..default()
        });
        snapshot.entities = vec![trainer];
        // Even with the whole map revealed a rival's queue is private.
        let moving = |app: &App| {
            let art = app.world().resource::<ArtAssets>();
            [Infantry, Archer, Scout].map(|kind| {
                art.unit(kind, Culture::European, 1)
                    .unwrap()
                    .has(CitizenAnim::Walk)
            })
        };
        app.update();
        assert_eq!(moving(&app), [false; 3]);

        let mut session = app.world_mut().non_send_mut::<SimSession>();
        let snapshot = session.current.as_mut().unwrap();
        snapshot.tick += 1;
        snapshot.entities[0].owner = Some(PlayerId(1));
        app.update();
        assert_eq!(moving(&app), [true, true, false]);
        let world = app.world_mut();
        let mut art = world.resource_mut::<ArtAssets>();
        art.rank_sheets(&HashSet::new(), false);
        let rank = |kind| {
            let idle = art
                .unit(kind, Culture::European, 1)
                .unwrap()
                .anim(CitizenAnim::Idle);
            art.sheets.wanted(idle.layers.base.id()).unwrap()
        };
        assert!(rank(Archer) < rank(Scout));

        // Same tick, viewer, fog and placement. No orders this time.
        world.run_system_once(reset_art_loading).unwrap();
        let mut session = world.non_send_mut::<SimSession>();
        let snapshot = session.current.as_mut().unwrap();
        snapshot.entities[0].production_queue = None;
        app.update();
        assert_eq!(moving(&app), [false; 3]);
        // A unit can appear without us ever seeing it in a queue.
        let mut session = app.world_mut().non_send_mut::<SimSession>();
        let snapshot = session.current.as_mut().unwrap();
        snapshot.tick += 1;
        let mut unit = snapshot.entities[0].clone();
        unit.entity_type = EntityType::Unit(Scout);
        unit.id = EntityId(99);
        snapshot.entities.push(unit);
        app.update();
        assert_eq!(moving(&app), [false, false, true]);
    }

    /// What a match needs changes with its units, but also between two ticks,
    /// and stays loaded for as long as it is needed.
    #[test]
    fn needed_art_loads_the_moment_it_is_needed_and_stays() {
        use crate::session::SimSession;
        let mut app = match_app();
        app.update();
        let has = |app: &App, unit| {
            let art = app.world().resource::<ArtAssets>();
            art.unit(unit, Culture::European, 1).is_some()
        };
        let pyramid = |app: &App| {
            let art = app.world().resource::<ArtAssets>();
            art.sprites.contains_key("great_pyramid")
        };
        assert!(!has(&app, UnitType::Trebuchet) && !pyramid(&app));

        // A wonder is being placed, and the tick is still the same.
        let mut placement = app
            .world_mut()
            .resource_mut::<crate::input::BuildingPlacementState>();
        placement.placing = Some(BuildingType::GreatPyramid);
        app.update();
        assert!(pyramid(&app) && !has(&app, UnitType::Trebuchet));

        // The next tick brings an engine.
        let mut session = app.world_mut().non_send_mut::<SimSession>();
        let snapshot = session.current.as_mut().unwrap();
        snapshot.tick += 1;
        let mut units = snapshot
            .entities
            .iter_mut()
            .filter(|e| matches!(e.entity_type, EntityType::Unit(_)));
        units.next().unwrap().entity_type = EntityType::Unit(UnitType::Trebuchet);
        app.update();
        assert!(has(&app, UnitType::Trebuchet));

        // Both are needed for as long as this tick lasts, and a while longer.
        let world = app.world_mut();
        let server = world.resource::<AssetServer>().clone();
        let mut layouts = Assets::<TextureAtlasLayout>::default();
        let mut art = world.resource_mut::<ArtAssets>();
        let needed = art
            .on_demand
            .keys()
            .cloned()
            .map(|name| (name, Clips::All))
            .collect();
        let later = LINGER_SECONDS * 2.0;
        assert!(!art.load_needs(&needed, later, &server, &mut layouts));
        assert!(!art.load_needs(&needed, later * 2.0, &server, &mut layouts));
        assert!(!art.load_needs(
            &HashMap::new(),
            later * 2.0 + LINGER_SECONDS,
            &server,
            &mut layouts
        ));
        assert!(art.load_needs(&HashMap::new(), later * 3.0, &server, &mut layouts));
        assert!(!has(&app, UnitType::Trebuchet) && !pyramid(&app));
    }

    #[test]
    fn an_eras_art_is_shared_unless_a_culture_has_its_own() {
        let keys = era_keys();
        // Today's art is the Middle Ages' (era 2), which has no key.
        assert_eq!(era_key(&keys, 2), None);
        let ancient = era_key(&keys, 1).expect("Antiquity has its own art");
        let industrial = era_key(&keys, 3).expect("the Industrial era has its own art");
        let name = format!("town_center_asian_{industrial}");
        assert_eq!(era_of_name(&name, &keys), Some(3));
        assert_eq!(without_era(&name, &keys), "town_center_asian");
        assert_eq!(base_of(&name, &keys), "town_center");
        assert_eq!(era_of_name("town_center_asian", &keys), None);

        // Barracks look alike in every culture in the Industrial era; in
        // Antiquity the Asian one has a look of its own.
        let names: Vec<String> = [
            "barracks".to_owned(),
            "barracks_asian".to_owned(),
            "barracks_mediterranean".to_owned(),
            format!("barracks_{industrial}"),
            format!("barracks_{ancient}"),
            format!("barracks_asian_{ancient}"),
        ]
        .into();
        let own = own_era_looks(&names, &keys);
        assert_eq!(own, HashSet::from([format!("barracks_{ancient}")]));
        let has = |name: &str| names.iter().any(|n| n == name);
        assert_eq!(
            group_of(&format!("barracks_{industrial}"), has, &[], &keys, &own),
            Group::Shared
        );
        assert_eq!(
            group_of(&format!("barracks_{ancient}"), has, &[], &keys, &own),
            Group::Culture(Culture::European)
        );
        assert_eq!(
            group_of(&format!("barracks_asian_{ancient}"), has, &[], &keys, &own),
            Group::Culture(Culture::Asian)
        );

        // Best first: the culture's look in the era, the look the era
        // shares, the culture's plain look, the plain look.
        assert_eq!(
            looks("barracks", Culture::Asian, Some(industrial), &own),
            [
                format!("barracks_asian_{industrial}"),
                format!("barracks_{industrial}"),
                "barracks_asian".to_owned(),
                "barracks".to_owned(),
            ]
        );
        // The European ancient barracks are Europe's alone: a culture
        // without one of its own keeps its plain look.
        assert_eq!(
            looks("barracks", Culture::Mediterranean, Some(ancient), &own),
            [
                format!("barracks_mediterranean_{ancient}"),
                "barracks_mediterranean".to_owned(),
                "barracks".to_owned(),
            ]
        );
        assert_eq!(
            looks("barracks", Culture::European, Some(ancient), &own),
            [format!("barracks_{ancient}"), "barracks".to_owned()]
        );
        assert_eq!(
            looks("barracks", Culture::European, None, &own),
            ["barracks"]
        );
    }

    #[test]
    fn each_culture_loads_its_best_look_in_each_era_in_play() {
        let keys = era_keys();
        let industrial = era_key(&keys, 3).expect("the Industrial era has its own art");
        let names: HashSet<String> = [
            "barracks".to_owned(),
            "barracks_asian".to_owned(),
            format!("barracks_{industrial}"),
            "farm_tilled".to_owned(),
            "farm_tilled_asian".to_owned(),
        ]
        .into();
        let bases = ["barracks".to_owned(), "farm_tilled".to_owned()];
        let own = own_era_looks(&names, &keys);
        use Culture::*;
        let pairs = |pairs: &[(Culture, u8)]| {
            wanted_looks(&[], &bases, pairs, &keys, &own, |name| names.contains(name))
        };
        let wanted = |eras: &[u8]| {
            let all: Vec<(Culture, u8)> = [European, Asian]
                .into_iter()
                .flat_map(|culture| eras.iter().map(move |&era| (culture, era)))
                .collect();
            pairs(&all)
        };
        // Everyone in the Middle Ages: each culture's own.
        let middle = wanted(&[2]);
        assert_eq!(middle.len(), 4);
        assert_eq!(middle["barracks_asian"], [Asian]);
        // The Industrial era: shared barracks, each culture's own farm (the
        // era has no field of its own yet).
        let industrial_only = wanted(&[3]);
        let shared = format!("barracks_{industrial}");
        assert_eq!(industrial_only[&shared], [European, Asian]);
        assert!(!industrial_only.contains_key("barracks_asian"));
        assert_eq!(industrial_only["farm_tilled_asian"], [Asian]);
        // Players of both cultures in both: both looks.
        assert_eq!(wanted(&[2, 3]).len(), 5);
        // A culture loads in its own players' eras only: with the Europeans
        // in the Middle Ages and the Asians in the Industrial era, no
        // Asian barracks of the Middle Ages, and the shared one for the
        // Asians alone.
        let apart = pairs(&[(European, 2), (Asian, 3)]);
        assert_eq!(apart[&shared], [Asian]);
        assert_eq!(apart["barracks"], [European]);
        assert!(!apart.contains_key("barracks_asian"));
        assert_eq!(apart.len(), 4);
    }

    #[test]
    fn each_city_size_has_a_matching_map_and_selection_look_in_its_age() {
        use crate::cities::CitySize::*;
        let keys = era_keys();
        let manifest: Manifest = ron::from_str(MANIFEST).unwrap();
        let catalog = Catalog::new(ron::from_str(MANIFEST).unwrap(), &wonder_names(), &keys);
        for culture in Culture::ALL {
            for era in 1..=4 {
                let wanted = wanted_looks(
                    &[],
                    &catalog.bases,
                    &[(culture, era)],
                    &keys,
                    &catalog.own_era_looks,
                    |name| catalog.looks.contains_key(name),
                );
                let mut city_count = 0;
                for size in [Small, Large, Major].into_iter().take(usize::from(era)) {
                    let mut expected = cultured(size.art(), culture);
                    if let Some(key) = era_key(&keys, era) {
                        expected.push('_');
                        expected.push_str(key);
                    }
                    assert_eq!(wanted[&expected], [culture], "{expected}");
                    assert_eq!(catalog.groups[&expected], Group::Culture(culture));
                    assert!(
                        crate::render::sunlight::frames().contains_key(&expected),
                        "{expected}"
                    );
                    assert!(manifest.portraits.contains_key(&expected), "{expected}");
                    assert!(
                        manifest.sprites[&expected].path.contains("{layer}"),
                        "{expected}"
                    );
                    city_count += 1;
                }
                assert_eq!(
                    wanted
                        .keys()
                        .filter(|n| n.starts_with("town_center"))
                        .count(),
                    city_count
                );
            }
        }
    }

    #[test]
    fn regional_buildings_keep_their_culture_through_every_age() {
        let keys = era_keys();
        let manifest: Manifest = ron::from_str(MANIFEST).unwrap();
        let catalog = Catalog::new(ron::from_str(MANIFEST).unwrap(), &wonder_names(), &keys);
        for culture in Culture::ALL {
            for era in 1..=4 {
                let wanted = wanted_looks(
                    &[],
                    &catalog.bases,
                    &[(culture, era)],
                    &keys,
                    &catalog.own_era_looks,
                    |name| catalog.looks.contains_key(name),
                );
                for kind in ["temple", "market", "library", "university"] {
                    let mut expected = cultured(kind, culture);
                    if let Some(age) = era_key(&keys, era) {
                        expected.push('_');
                        expected.push_str(age);
                    }
                    assert_eq!(wanted[&expected], [culture], "{expected}");
                    assert_eq!(catalog.groups[&expected], Group::Culture(culture));
                    assert!(manifest.portraits.contains_key(&expected), "{expected}");
                    assert!(
                        manifest.sprites[&expected].path.contains("{layer}"),
                        "{expected}"
                    );
                    assert!(
                        crate::render::sunlight::frames().contains_key(&expected),
                        "{expected}"
                    );
                    assert_eq!(
                        wanted
                            .keys()
                            .filter(|name| name.starts_with(kind)
                                && !CLASSROOMS.contains(&name.as_str()))
                            .count(),
                        1
                    );
                }
            }
        }
    }

    #[test]
    fn every_university_uses_the_same_seated_groups() {
        let keys = era_keys();
        let catalog = Catalog::new(ron::from_str(MANIFEST).unwrap(), &wonder_names(), &keys);
        let university = sim::GameData::embedded()
            .building_defs
            .for_type(BuildingType::University)
            .unwrap()
            .clone();
        assert_eq!(
            university.work_inside().unwrap().slots as usize,
            CLASSROOMS.len()
        );
        let empty = wanted_looks(
            &[],
            &catalog.bases,
            &[],
            &keys,
            &catalog.own_era_looks,
            |name| catalog.looks.contains_key(name),
        );
        assert!(empty.is_empty());
        let mixed = wanted_looks(
            &[],
            &catalog.bases,
            &[
                (Culture::Asian, 2),
                (Culture::European, 1),
                (Culture::Asian, 3),
            ],
            &keys,
            &catalog.own_era_looks,
            |name| catalog.looks.contains_key(name),
        );
        for layer in CLASSROOMS {
            assert_eq!(mixed[layer], [Culture::Asian, Culture::European]);
        }
        for culture in Culture::ALL {
            for era in 1..=4 {
                let wanted = wanted_looks(
                    &[],
                    &catalog.bases,
                    &[(culture, era)],
                    &keys,
                    &catalog.own_era_looks,
                    |name| catalog.looks.contains_key(name),
                );
                for layer in CLASSROOMS {
                    assert_eq!(
                        wanted.get(layer).map(Vec::as_slice),
                        Some([culture].as_slice()),
                        "{layer}, {culture:?}, era {era}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_match_wants_each_culture_in_its_own_players_eras() {
        use Culture::*;
        // A European in era 1, advancing into 2; Asians in eras 2 and 4;
        // a Mediterranean player the local one has not met.
        let in_play = [
            (European, 1),
            (Asian, 4),
            (Mediterranean, 3),
            (Asian, 2),
            (European, 2),
            (Asian, 4),
        ];
        assert_eq!(
            pairs_wanted(&[European, Asian], in_play),
            sorted_pairs([(European, 1), (European, 2), (Asian, 2), (Asian, 4)])
        );
        // In `Culture::ALL` order, then by era, each once.
        let sorted = sorted_pairs(in_play);
        let place = |culture| Culture::ALL.iter().position(|c| *c == culture);
        assert!(sorted
            .windows(2)
            .all(|w| (place(w[0].0), w[0].1) < (place(w[1].0), w[1].1)));
        // A culture wanted before anyone is known to play it: era 1.
        assert_eq!(pairs_wanted(&[Asian], []), [(Asian, 1)]);
    }

    #[test]
    fn caravans_drive_a_lorry_then_a_truck_in_the_later_eras() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let keys = era_keys();
        let catalog = Catalog::new(manifest, &wonder_names(), &keys);
        for culture in Culture::ALL {
            let caravan = |era| {
                catalog.need_name(
                    Need::Unit(UnitType::Caravan, culture, UnitLook::Era(era)),
                    &keys,
                )
            };
            // The mule cart until the Industrial era.
            for era in [1, 2] {
                assert_eq!(
                    caravan(era).as_deref(),
                    Some("caravan"),
                    "{culture:?}, era {era}"
                );
            }
            for era in [3, 4] {
                let key = era_key(&keys, era).expect("the era has its own art");
                assert_eq!(
                    caravan(era),
                    Some(format!("caravan_{key}")),
                    "{culture:?}, era {era}"
                );
            }
        }
    }

    #[test]
    fn industrial_barracks_are_shared_but_their_fusiliers_are_regional() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let keys = era_keys();
        let industrial = era_key(&keys, 3).expect("the Industrial era has its own art");
        let catalog = Catalog::new(manifest, &wonder_names(), &keys);
        let barracks = format!("barracks_{industrial}");
        assert_eq!(catalog.groups.get(&barracks), Some(&Group::Shared));
        for culture in Culture::ALL {
            // The barracks, in every culture's hands in the era.
            let best = looks(
                "barracks",
                culture,
                Some(industrial),
                &catalog.own_era_looks,
            )
            .into_iter()
            .find(|name| catalog.looks.contains_key(name));
            assert_eq!(best.as_deref(), Some(barracks.as_str()), "{culture:?}");
            // Every era's buildings load for the culture, and resolve.
            let every_era = [1, 2, 3, 4].map(|era| (culture, era));
            let wanted = wanted_looks(
                &[],
                &catalog.bases,
                &every_era,
                &keys,
                &catalog.own_era_looks,
                |name| catalog.looks.contains_key(name),
            );
            assert!(wanted.contains_key(&barracks), "{culture:?}");
            for building in BuildingType::ALL {
                let def = sim::GameData::embedded()
                    .building_defs
                    .for_type(building)
                    .cloned();
                if building.is_wall() || def.is_some_and(|def| def.is_wonder()) {
                    continue;
                }
                let base = building_art(building);
                for era in 1..=4 {
                    let found = looks(base, culture, era_key(&keys, era), &catalog.own_era_looks)
                        .into_iter()
                        .any(|name| wanted.contains_key(&name));
                    assert!(found, "{base} in {culture:?}, era {era}");
                }
            }
            // Each culture fields its own regiment from the same building.
            let fusilier = catalog.need_name(
                Need::Unit(UnitType::Infantry, culture, UnitLook::Era(3)),
                &keys,
            );
            assert_eq!(
                fusilier,
                Some(format!("{}_{industrial}", cultured("infantry", culture))),
                "{culture:?}"
            );
        }
    }

    #[test]
    fn antiquity_has_a_look_per_culture() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let keys = era_keys();
        let ancient = era_key(&keys, 1).expect("Antiquity has its own art");
        let dress: HashSet<String> = manifest
            .citizens
            .keys()
            .map(|key| format!("citizen_{key}"))
            .collect();
        let catalog = Catalog::new(manifest, &wonder_names(), &keys);
        let data = sim::GameData::embedded();
        for culture in Culture::ALL {
            // Every building there is in Antiquity, in the culture's own
            // look then: never another culture's.
            for building in BuildingType::ALL {
                let Some(def) = data.building_defs.for_type(building) else {
                    continue;
                };
                let later = def
                    .required_age
                    .as_deref()
                    .is_some_and(|age| data.tech_tree.get_age(age).is_some_and(|age| age.era > 1));
                if building.is_wall() || def.is_wonder() || later {
                    continue;
                }
                let bases: Vec<String> = if building == BuildingType::Dockyard {
                    ["px", "pz", "nx", "nz"]
                        .map(|turn| format!("dockyard_{turn}"))
                        .into()
                } else {
                    vec![building_art(building).to_owned()]
                };
                for base in bases {
                    let own = format!("{}_{ancient}", cultured(&base, culture));
                    let best = looks(&base, culture, Some(ancient), &catalog.own_era_looks)
                        .into_iter()
                        .find(|name| catalog.looks.contains_key(name));
                    assert_eq!(best, Some(own), "{base} in {culture:?}");
                }
            }
            // Citizens in the culture's ancient dress.
            let own = format!("{}_{ancient}", cultured("citizen", culture));
            assert!(dress.contains(&own), "{own}");
            // The hoplite is Antiquity's infantry; the bombard keeps the
            // catapult's plain name, Antiquity's catapult its era's.
            let unit =
                |unit, era| catalog.need_name(Need::Unit(unit, culture, UnitLook::Era(era)), &keys);
            assert_eq!(
                unit(UnitType::Infantry, 1),
                Some(format!("{}_{ancient}", cultured("infantry", culture)))
            );
            assert_eq!(
                unit(UnitType::Catapult, 1),
                Some(format!("catapult_{ancient}"))
            );
            assert_eq!(unit(UnitType::Catapult, 2).as_deref(), Some("catapult"));
            // A fishing boat steams, then motors, in the later eras.
            for era in [3, 4] {
                let key = era_key(&keys, era).expect("the era has its own art");
                assert_eq!(
                    unit(UnitType::FishingBoat, era),
                    Some(format!("fishing_boat_{key}")),
                    "{culture:?}, era {era}"
                );
            }
        }
    }

    #[test]
    fn a_heavy_warship_is_drawn_from_its_own_line() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let keys = era_keys();
        let tiers = [
            (1, "heavy_warship_ancient"),
            (2, "heavy_warship"),
            (3, "heavy_warship_industrial"),
            (4, "heavy_warship_modern"),
        ];
        for (_, name) in tiers {
            assert!(manifest.portraits.contains_key(name), "no {name} portrait");
            for anim in ["idle", "sail"] {
                assert!(
                    manifest.units[name].animations.contains_key(anim),
                    "{name} can't {anim}"
                );
            }
        }
        let catalog = Catalog::new(manifest, &wonder_names(), &keys);
        for (tier, name) in tiers {
            for culture in Culture::ALL {
                let need = Need::Unit(UnitType::HeavyWarship, culture, UnitLook::Era(tier));
                assert_eq!(catalog.need_name(need, &keys).as_deref(), Some(name));
            }
        }
    }

    #[test]
    fn a_units_portrait_stays_while_units_are_drawn_in_its_era() {
        let keys = era_keys();
        let (industrial, modern) = (era_key(&keys, 3).unwrap(), era_key(&keys, 4).unwrap());
        let names = [
            format!("infantry_{industrial}"),
            format!("infantry_{modern}"),
            "infantry".to_owned(),
        ];
        // Everyone in the Modern era, Fusiliers still about: both kept.
        let kept = portraits_wanted(names.iter(), &keys, &[4], &[3, 4]);
        assert!(
            kept.contains(&names[0]) && kept.contains(&names[1]),
            "{kept:?}"
        );
        // Once they are all upgraded, the Industrial one goes.
        assert_eq!(
            portraits_wanted(names.iter(), &keys, &[4], &[4]),
            [names[1].clone()]
        );
    }

    #[test]
    fn a_match_stops_waiting_for_art_it_let_go_of() {
        use bevy::asset::uuid::Uuid;
        let id = |n: u128| {
            AssetId::<Image>::Uuid {
                uuid: Uuid::from_u128(n),
            }
            .untyped()
        };
        let mut pending = HashMap::from([
            (Group::Culture(Culture::Asian), vec![id(1), id(2)]),
            (Group::Biome(Biome::Winter), vec![id(3)]),
        ]);
        forget_pending(&mut pending, &HashSet::from([id(2), id(3)]));
        assert_eq!(pending[&Group::Culture(Culture::Asian)], [id(1)]);
        assert!(pending[&Group::Biome(Biome::Winter)].is_empty());
    }

    #[test]
    fn a_rivals_culture_loads_once_met_and_stays() {
        use Culture::*;
        let in_match = [European, Asian];
        // At the start: only your own.
        assert_eq!(cultures_wanted(European, &in_match, &[], &[]), [European]);
        // A rival comes near: theirs too, and it stays once loaded.
        assert_eq!(
            cultures_wanted(European, &in_match, &[European], &[Asian]),
            [European, Asian]
        );
        assert_eq!(
            cultures_wanted(European, &in_match, &[European, Asian], &[]),
            [European, Asian]
        );
        // A culture left from the last match goes.
        assert_eq!(
            cultures_wanted(Asian, &[Asian], &[Mediterranean, Asian], &[]),
            [Asian]
        );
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

        // A ground detail must lie inside its image.
        let mut manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        manifest.doodads.insert(
            "desert".into(),
            DoodadDef {
                path: "sprites/doodads/doodads_desert.png".into(),
                size: (64, 64),
                density: 2.0,
                items: vec![DoodadItemDef {
                    rect: (40, 0, 32, 16),
                    anchor: (16.0, 4.0),
                }],
            },
        );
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
            doodads: HashMap::new(),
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
    fn ground_details_are_cut_from_their_image_in_world_pixels() {
        let def = DoodadDef {
            path: "sprites/doodads/doodads_temperate.png".into(),
            size: (200, 100),
            density: 2.0,
            items: vec![DoodadItemDef {
                rect: (50, 20, 40, 30),
                anchor: (20.0, 6.0),
            }],
        };
        let art = DoodadArt::new(&def, Handle::default());
        let item = &art.items[0];
        assert_eq!(item.uv, [Vec2::new(0.25, 0.2), Vec2::new(0.45, 0.5)]);
        assert_eq!(item.size, Vec2::new(20.0, 15.0));
        assert_eq!(item.anchor, Vec2::new(10.0, 3.0));
    }

    #[test]
    fn terrain_uv_repeats_every_tiles() {
        let art = TerrainArt {
            images: HashMap::new(),
            tiles: 12.0,
            doodads: HashMap::new(),
        };
        assert_eq!(art.uv(Vec2::ZERO), Vec2::ZERO);
        assert_eq!(art.uv(Vec2::new(12.0, -6.0)), Vec2::new(1.0, -0.5));
    }
}
