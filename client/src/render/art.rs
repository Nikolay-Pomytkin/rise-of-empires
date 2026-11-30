//! Generated art: the manifest written by `tools/art/post.py` and the
//! texture handles it points at.
//!
//! The manifest (`assets/data/art.roe`) is embedded at compile time; images
//! load through Bevy's asset server so the browser fetches them over HTTP.

use std::collections::HashMap;

use bevy::prelude::*;
use bevy::sprite::Anchor;
use serde::Deserialize;
use shared::{BuildingType, EntityId, EntityType, PlayerId, ResourceType};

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
    frame: (u32, u32),
    anchor: (f32, f32),
    footprint: f32,
    directions: u32,
    animations: HashMap<String, AnimDef>,
}

#[derive(Deserialize)]
struct TerrainDef {
    path: String,
    cell: (u32, u32),
    tiles: u32,
}

#[derive(Deserialize)]
struct Manifest {
    density: f32,
    teams: Vec<String>,
    sprites: HashMap<String, SpriteDef>,
    citizen: CitizenDef,
    terrain: TerrainDef,
}

/// One static sprite: one image per team (or a single shared image).
pub struct ArtSprite {
    images: Vec<Handle<Image>>,
    /// Size in world pixels.
    pub size: Vec2,
    pub anchor: Anchor,
    /// Ground contact width in world pixels.
    pub footprint: f32,
}

impl ArtSprite {
    pub fn image(&self, team: usize) -> Handle<Image> {
        self.images[team.min(self.images.len() - 1)].clone()
    }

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
    images: Vec<Handle<Image>>,
    pub layout: Handle<TextureAtlasLayout>,
    pub frames: usize,
    pub fps: f32,
}

impl SheetAnim {
    pub fn image(&self, team: usize) -> Handle<Image> {
        self.images[team.min(self.images.len() - 1)].clone()
    }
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

pub struct TerrainArt {
    pub image: Handle<Image>,
    pub layout: Handle<TextureAtlasLayout>,
    pub tiles: i32,
    /// Size of one atlas cell in world pixels (a tile plus its bleed edge).
    pub cell_size: Vec2,
}

impl TerrainArt {
    /// Atlas index for grid tile (x, z); the texture repeats every `tiles` tiles.
    pub fn index(&self, x: i32, z: i32) -> usize {
        let col = x.rem_euclid(self.tiles);
        let row = z.rem_euclid(self.tiles);
        (row * self.tiles + col) as usize
    }
}

#[derive(Resource)]
pub struct ArtAssets {
    sprites: HashMap<String, ArtSprite>,
    pub citizen: CitizenArt,
    pub terrain: TerrainArt,
}

impl ArtAssets {
    pub fn sprite(&self, name: &str) -> Option<&ArtSprite> {
        self.sprites.get(name)
    }

    /// Static sprite for a building or resource node, if one exists.
    pub fn for_entity(&self, kind: EntityType, id: EntityId) -> Option<&ArtSprite> {
        const TREES: [&str; 3] = ["tree_0", "tree_1", "tree_2"];
        let name = match kind {
            EntityType::Building(BuildingType::TownCenter) => "town_center",
            EntityType::Building(BuildingType::Barracks) => "barracks",
            EntityType::ResourceNode(ResourceType::Wood) => TREES[(id.0 % 3) as usize],
            EntityType::ResourceNode(ResourceType::Food) => "berry_bush",
            EntityType::ResourceNode(ResourceType::Gold) => "gold_mine",
            EntityType::ResourceNode(ResourceType::Stone) => "stone_quarry",
            EntityType::Unit(_) => return None,
        };
        self.sprites.get(name)
    }
}

/// Team colour index for an owner: player 1 is team 0, player 2 is team 1.
pub fn team_index(owner: Option<PlayerId>) -> usize {
    owner.map_or(0, |player| usize::from(player.0.saturating_sub(1)))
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
    if manifest.teams.is_empty() {
        return Err("no teams listed".into());
    }
    let c = &manifest.citizen;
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
    if manifest.terrain.tiles == 0 {
        return Err("terrain atlas has no tiles".into());
    }
    Ok(())
}

fn team_paths(path: &str, teams: &[String]) -> Vec<String> {
    if path.contains("{team}") {
        teams
            .iter()
            .map(|team| path.replace("{team}", team))
            .collect()
    } else {
        vec![path.to_owned()]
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
    let load_all = |path: &str| -> Vec<Handle<Image>> {
        team_paths(path, &manifest.teams)
            .into_iter()
            .map(|path| asset_server.load(path))
            .collect()
    };

    let sprites = manifest
        .sprites
        .iter()
        .map(|(name, def)| {
            let sprite = ArtSprite {
                images: load_all(&def.path),
                size: Vec2::new(def.size.0 as f32, def.size.1 as f32) / density,
                anchor: anchor(def.size, def.anchor),
                footprint: def.footprint / density,
            };
            (name.clone(), sprite)
        })
        .collect();

    let c = &manifest.citizen;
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
                images: load_all(&c.sheet.replace("{anim}", anim.key())),
                layout: layouts.add(layout),
                frames: def.frames as usize,
                fps: def.fps,
            }
        })
        .collect();
    let citizen = CitizenArt {
        anims,
        directions: c.directions as usize,
        size: Vec2::new(c.frame.0 as f32, c.frame.1 as f32) / density,
        anchor: anchor(c.frame, c.anchor),
        footprint: c.footprint / density,
    };

    let t = &manifest.terrain;
    let terrain = TerrainArt {
        image: asset_server.load(t.path.clone()),
        layout: layouts.add(TextureAtlasLayout::from_grid(
            UVec2::new(t.cell.0, t.cell.1),
            t.tiles,
            t.tiles,
            None,
            None,
        )),
        tiles: t.tiles as i32,
        cell_size: Vec2::new(t.cell.0 as f32, t.cell.1 as f32) / density,
    };

    info!("Loaded art manifest: {} sprites", manifest.sprites.len());
    commands.insert_resource(ArtAssets {
        sprites,
        citizen,
        terrain,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_parses_and_lists_every_animation() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        validate(&manifest).expect("art.roe is usable");
        for name in [
            "town_center",
            "barracks",
            "tree_0",
            "tree_1",
            "tree_2",
            "berry_bush",
            "gold_mine",
            "stone_quarry",
            "selection_ring",
        ] {
            assert!(manifest.sprites.contains_key(name), "missing sprite {name}");
        }
    }

    #[test]
    fn manifest_images_exist_on_disk() {
        let manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/");
        let mut paths: Vec<String> = manifest
            .sprites
            .values()
            .flat_map(|def| team_paths(&def.path, &manifest.teams))
            .collect();
        for anim in CitizenAnim::ALL {
            let sheet = manifest.citizen.sheet.replace("{anim}", anim.key());
            paths.extend(team_paths(&sheet, &manifest.teams));
        }
        paths.push(manifest.terrain.path.clone());
        for path in paths {
            assert!(
                std::path::Path::new(&format!("{root}{path}")).exists(),
                "missing {path}"
            );
        }
    }

    #[test]
    fn validate_rejects_unusable_manifests() {
        let mut manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        manifest.teams.clear();
        assert!(validate(&manifest).is_err());

        let mut manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        manifest.citizen.animations.remove("gather");
        assert!(validate(&manifest).is_err());

        let mut manifest: Manifest = ron::from_str(MANIFEST).expect("art.roe parses");
        manifest.citizen.directions = 0;
        assert!(validate(&manifest).is_err());
    }

    #[test]
    fn terrain_index_wraps_negative_coordinates() {
        let art = TerrainArt {
            image: Handle::default(),
            layout: Handle::default(),
            tiles: 12,
            cell_size: Vec2::ONE,
        };
        assert_eq!(art.index(0, 0), 0);
        assert_eq!(art.index(-1, 0), 11);
        assert_eq!(art.index(0, -1), 132);
        assert_eq!(art.index(13, 1), 13);
    }
}
