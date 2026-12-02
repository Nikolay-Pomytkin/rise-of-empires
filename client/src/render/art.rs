//! Generated art: the manifest written by `tools/art/post.py` and the
//! texture handles it points at.
//!
//! The manifest (`assets/data/art.roe`) is embedded at compile time; images
//! load through Bevy's asset server so the browser fetches them over HTTP.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};

use bevy::image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::sprite::Anchor;
use serde::Deserialize;
use shared::{BuildingType, Culture, EntityId, EntityType, PlayerId, ResourceType};

const MANIFEST: &str = include_str!("../../assets/data/art.roe");

#[derive(Deserialize)]
struct SpriteDef {
    path: String,
    size: (u32, u32),
    anchor: (f32, f32),
    /// Width of the ground contact in texture pixels (selection ring size).
    footprint: f32,
}

#[derive(Deserialize)]
struct AnimDef {
    frames: u32,
    fps: f32,
}

#[derive(Deserialize)]
struct CitizenDef {
    sheet: String,
    /// Whether each sheet has a `silhouette` layer (drawn when the citizen
    /// is behind something).
    #[serde(default)]
    silhouette: bool,
    frame: (u32, u32),
    anchor: (f32, f32),
    footprint: f32,
    directions: u32,
    animations: HashMap<String, AnimDef>,
}

#[derive(Deserialize)]
struct TerrainDef {
    /// One seamless square texture per terrain layer.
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

/// One static sprite.
pub struct ArtSprite {
    pub layers: Layered,
    /// Size in world pixels.
    pub size: Vec2,
    pub anchor: Anchor,
    /// Ground contact width in world pixels.
    pub footprint: f32,
}

impl ArtSprite {
    /// Height of the image above its ground anchor, in world pixels.
    pub fn top(&self) -> f32 {
        self.size.y * (0.5 - self.anchor.0.y)
    }
}

/// Citizen animations, in sheet order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CitizenAnim {
    Idle,
    Walk,
    Gather,
}

impl CitizenAnim {
    const ALL: [CitizenAnim; 3] = [CitizenAnim::Idle, CitizenAnim::Walk, CitizenAnim::Gather];

    fn key(self) -> &'static str {
        match self {
            CitizenAnim::Idle => "idle",
            CitizenAnim::Walk => "walk",
            CitizenAnim::Gather => "gather",
        }
    }
}

pub struct SheetAnim {
    pub layers: Layered,
    pub layout: Handle<TextureAtlasLayout>,
    pub frames: usize,
    pub fps: f32,
}

pub struct CitizenArt {
    anims: Vec<SheetAnim>,
    pub directions: usize,
    pub size: Vec2,
    pub anchor: Anchor,
    /// Ground contact width in world pixels.
    pub footprint: f32,
}

impl CitizenArt {
    pub fn anim(&self, anim: CitizenAnim) -> &SheetAnim {
        &self.anims[anim as usize]
    }
}

/// Terrain layers. Water is near-white and tinted per vertex by depth.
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
    images: Vec<Handle<Image>>,
    /// Each texture repeats every `tiles` tiles along both grid axes.
    pub tiles: f32,
}

impl TerrainArt {
    pub fn image(&self, layer: TerrainLayer) -> Handle<Image> {
        self.images[layer as usize].clone()
    }

    /// Texture coordinate of a grid position. The sampler repeats, so the
    /// texture tiles across the whole map.
    pub fn uv(&self, grid: Vec2) -> Vec2 {
        grid / self.tiles
    }
}

#[derive(Resource)]
pub struct ArtAssets {
    sprites: HashMap<String, ArtSprite>,
    /// European citizens; [`ArtAssets::citizen_for`] picks a culture's look.
    pub citizen: CitizenArt,
    citizen_variants: HashMap<Culture, CitizenArt>,
    pub terrain: TerrainArt,
    portraits: HashMap<String, Layered>,
}

impl ArtAssets {
    pub fn sprite(&self, name: &str) -> Option<&ArtSprite> {
        self.sprites.get(name)
    }

    /// Static sprite for a building or resource node, if one exists.
    /// Citizens in a culture's dress, or the European look if it has none.
    pub fn citizen_for(&self, culture: Culture) -> &CitizenArt {
        self.citizen_variants.get(&culture).unwrap_or(&self.citizen)
    }

    /// Static sprite for a building or resource node, in a culture's style
    /// where the building has one.
    pub fn for_entity(
        &self,
        kind: EntityType,
        id: EntityId,
        culture: Culture,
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
            // Food comes from farms; there are no food nodes on the map.
            EntityType::ResourceNode(ResourceType::Food) => return None,
            EntityType::Unit(_) => return None,
        };
        self.sprites.get(name)
    }

    /// Construction scaffolding for a building of `footprint` tiles.
    pub fn scaffold(&self, footprint: u32) -> Option<&ArtSprite> {
        self.sprites
            .get(&format!("scaffold_{}", footprint.clamp(2, 4)))
    }

    /// HUD portrait for an entity, if one exists: draw its base, then its
    /// team layer (if any) tinted with the owner's colour.
    pub fn portrait(&self, kind: EntityType, culture: Culture) -> Option<Layered> {
        let name = match kind {
            EntityType::Unit(shared::UnitType::Citizen) => "citizen",
            EntityType::Unit(_) => return None,
            EntityType::Building(building) => building_art(building),
            EntityType::ResourceNode(ResourceType::Wood) => "tree",
            EntityType::ResourceNode(ResourceType::Stone) => "mountain",
            EntityType::ResourceNode(ResourceType::Food) => return None,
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

/// Art name for a culture's version of `name`: European art has no suffix.
fn cultured(name: &str, culture: Culture) -> String {
    match culture {
        Culture::European => name.to_owned(),
        _ => format!("{name}_{}", culture.key()),
    }
}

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
    for c in std::iter::once(&manifest.citizen).chain(manifest.citizens.values()) {
        if c.directions == 0 || c.frame.0 == 0 || c.frame.1 == 0 {
            return Err("citizen sheet has no frames or directions".into());
        }
        for anim in CitizenAnim::ALL {
            match c.animations.get(anim.key()) {
                Some(def) if def.frames > 0 && def.fps > 0.0 => {}
                Some(_) => return Err(format!("citizen animation {} is empty", anim.key())),
                None => return Err(format!("missing citizen animation {}", anim.key())),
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
    let load = |path: &str, silhouette: bool| -> Layered {
        let (base, team, outline) = layer_paths(path, silhouette);
        Layered {
            base: asset_server.load(base),
            team: team.map(|path| asset_server.load(path)),
            silhouette: outline.map(|path| asset_server.load(path)),
        }
    };

    let sprites = manifest
        .sprites
        .iter()
        .map(|(name, def)| {
            let sprite = ArtSprite {
                layers: load(&def.path, false),
                size: Vec2::new(def.size.0 as f32, def.size.1 as f32) / density,
                anchor: anchor(def.size, def.anchor),
                footprint: def.footprint / density,
            };
            (name.clone(), sprite)
        })
        .collect();

    let mut citizen_art = |c: &CitizenDef| {
        let anims = CitizenAnim::ALL
            .iter()
            .map(|anim| {
                let def = &c.animations[anim.key()];
                let layout = TextureAtlasLayout::from_grid(
                    UVec2::new(c.frame.0, c.frame.1),
                    def.frames,
                    c.directions,
                    None,
                    None,
                );
                SheetAnim {
                    layers: load(&c.sheet.replace("{anim}", anim.key()), c.silhouette),
                    layout: layouts.add(layout),
                    frames: def.frames as usize,
                    fps: def.fps,
                }
            })
            .collect();
        CitizenArt {
            anims,
            directions: c.directions as usize,
            size: Vec2::new(c.frame.0 as f32, c.frame.1 as f32) / density,
            anchor: anchor(c.frame, c.anchor),
            footprint: c.footprint / density,
        }
    };
    let citizen = citizen_art(&manifest.citizen);
    let citizen_variants = Culture::ALL
        .iter()
        .filter_map(|&culture| {
            let def = manifest.citizens.get(culture.key())?;
            Some((culture, citizen_art(def)))
        })
        .collect();

    let t = &manifest.terrain;
    let terrain = TerrainArt {
        images: TerrainLayer::ALL
            .iter()
            .map(|layer| {
                asset_server.load_with_settings(
                    t.layers[layer.key()].clone(),
                    |settings: &mut ImageLoaderSettings| {
                        settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                            address_mode_u: ImageAddressMode::Repeat,
                            address_mode_v: ImageAddressMode::Repeat,
                            ..ImageSamplerDescriptor::linear()
                        });
                    },
                )
            })
            .collect(),
        tiles: t.tiles as f32,
    };

    let portraits = manifest
        .portraits
        .iter()
        .map(|(name, path)| (name.clone(), load(path, false)))
        .collect();

    info!("Loaded art manifest: {} sprites", manifest.sprites.len());
    commands.insert_resource(ArtAssets {
        sprites,
        citizen,
        citizen_variants,
        terrain,
        portraits,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_parses_and_lists_every_animation() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        validate(&manifest).expect("art.roe is usable");
        // Every building type has a sprite and a portrait.
        for building in BuildingType::ALL {
            let name = building_art(building);
            assert!(manifest.sprites.contains_key(name), "missing sprite {name}");
            assert!(
                manifest.portraits.contains_key(name),
                "missing portrait {name}"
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
        ] {
            assert!(manifest.sprites.contains_key(name), "missing sprite {name}");
        }
        // Every culture has its own buildings, citizens and portraits.
        for culture in Culture::ALL {
            for building in BuildingType::ALL {
                let name = cultured(building_art(building), culture);
                assert!(
                    manifest.sprites.contains_key(&name),
                    "missing sprite {name}"
                );
                assert!(
                    manifest.portraits.contains_key(&name),
                    "missing portrait {name}"
                );
            }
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
            for anim in CitizenAnim::ALL {
                let sheet = citizen.sheet.replace("{anim}", anim.key());
                paths.extend(all(layer_paths(&sheet, citizen.silhouette)));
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
    fn validate_rejects_unusable_manifests() {
        let mut manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        manifest.citizen.animations.remove("gather");
        assert!(validate(&manifest).is_err());

        let mut manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        manifest.citizen.directions = 0;
        assert!(validate(&manifest).is_err());
    }

    #[test]
    fn terrain_uv_repeats_every_tiles() {
        let art = TerrainArt {
            images: Vec::new(),
            tiles: 12.0,
        };
        assert_eq!(art.uv(Vec2::ZERO), Vec2::ZERO);
        assert_eq!(art.uv(Vec2::new(12.0, -6.0)), Vec2::new(1.0, -0.5));
    }
}
