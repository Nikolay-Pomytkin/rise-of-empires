//! Fog of war, for the local player.
//!
//! Each tile is unexplored (black), explored (dimmed: terrain and resources
//! show, enemy units and buildings don't), or in sight (fully visible). Sight
//! comes from the player's own units and buildings. Tiles stay explored once
//! seen.
//!
//! The fog is presentation, like the rest of the client: every client runs the
//! whole deterministic sim, so the fog only decides what this player is shown.
//! It never feeds back into the sim. It updates once per sim tick, from the
//! latest snapshot.

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::NonSend;
use bevy::image::ImageSampler;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::sprite_render::AlphaMode2d;
use shared::{EntityType, PlayerId, WorldSnapshot};

use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::iso::grid_to_screen;
use crate::render::layers;
use crate::session::SimSession;

/// Fog darkness over explored tiles that nothing currently sees.
const EXPLORED_SHADE: f32 = 0.5;

pub struct FogPlugin;

impl Plugin for FogPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            update_fog
                .after(crate::session::drive_sim)
                .before(crate::presentation::sync_presentation)
                .run_if(in_state(GameState::InGame).or(in_state(GameState::Paused))),
        );
    }
}

/// What the local player knows about one spot on the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Knowledge {
    Unexplored,
    /// Seen before, not in sight now.
    Explored,
    InSight,
}

/// Marker for the fog overlay mesh.
#[derive(Component)]
pub struct FogLayer;

#[derive(Resource)]
pub struct FogOfWar {
    half: i32,
    side: usize,
    explored: Vec<bool>,
    /// How much each tile is in sight this tick, 0..=1 (soft at the edges).
    sight: Vec<f32>,
    /// Tiles touched by the last update, as (min col, min row, max col, max
    /// row), so the next update only clears and redraws that area.
    stamped: Option<(usize, usize, usize, usize)>,
    last_tick: Option<u64>,
    image: Handle<Image>,
    /// The overlay's material. Touched whenever the image changes: a 2D
    /// material keeps its texture binding until the material itself changes.
    material: Handle<ColorMaterial>,
    /// Debug: show everything.
    pub reveal_all: bool,
    shown_reveal_all: bool,
    /// The borders last marked explored (see [`FogOfWar::explore_territory`]).
    explored_claims: Vec<shared::Claim>,
}

impl FogOfWar {
    fn new(half: i32, image: Handle<Image>, material: Handle<ColorMaterial>) -> Self {
        let side = (half * 2 + 1) as usize;
        Self {
            half,
            side,
            explored: vec![false; side * side],
            sight: vec![0.0; side * side],
            stamped: None,
            last_tick: None,
            image,
            material,
            reveal_all: false,
            shown_reveal_all: false,
            explored_claims: Vec::new(),
        }
    }

    /// The fog texture: one texel per tile, alpha is how deep the fog is.
    /// The minimap draws it too, so it is uploaded once and always current.
    pub fn image(&self) -> &Handle<Image> {
        &self.image
    }

    fn index(&self, x: i32, z: i32) -> Option<usize> {
        let (col, row) = (x + self.half, z + self.half);
        let side = self.side as i32;
        (col >= 0 && row >= 0 && col < side && row < side)
            .then(|| row as usize * self.side + col as usize)
    }

    /// What the player knows about grid tile (x, z).
    pub fn tile(&self, x: i32, z: i32) -> Knowledge {
        if self.reveal_all {
            return Knowledge::InSight;
        }
        match self.index(x, z) {
            Some(i) if self.sight[i] >= 0.5 => Knowledge::InSight,
            Some(i) if self.explored[i] => Knowledge::Explored,
            _ => Knowledge::Unexplored,
        }
    }

    /// What the player knows about grid position (x, z).
    pub fn at(&self, x: f32, z: f32) -> Knowledge {
        self.tile((x + 0.5).floor() as i32, (z + 0.5).floor() as i32)
    }

    /// Whether the player may see an entity: their own always; neutral ones
    /// (resources) once explored; other players' only while in sight.
    pub fn shows(&self, viewer: PlayerId, owner: Option<PlayerId>, x: f32, z: f32) -> bool {
        match owner {
            Some(owner) if owner == viewer => true,
            None => self.at(x, z) != Knowledge::Unexplored,
            Some(_) => self.at(x, z) == Knowledge::InSight,
        }
    }

    /// Whether the player may see `owner`'s border at grid position (x, z):
    /// all of their own, and anyone else's where they have explored. A rival
    /// across the sea is not given away before it is found.
    pub fn shows_border(&self, viewer: PlayerId, owner: PlayerId, x: f32, z: f32) -> bool {
        owner == viewer || self.at(x, z) != Knowledge::Unexplored
    }

    /// Mark everything inside `player`'s borders explored: you know your own
    /// land. Returns true if anything changed. Cheap when the borders haven't
    /// changed since the last call.
    fn explore_territory(&mut self, territory: &shared::Territory, player: PlayerId) -> bool {
        if territory.claims() == self.explored_claims.as_slice() {
            return false;
        }
        self.explored_claims = territory.claims().to_vec();
        let mut changed = false;
        for z in -self.half..=self.half {
            for x in -self.half..=self.half {
                if territory.owner(x, z) == Some(player) {
                    let i = self.index(x, z).expect("on the map");
                    changed |= !self.explored[i];
                    self.explored[i] = true;
                }
            }
        }
        changed
    }

    /// Fog opacity of one tile, 0 (clear) ..= 1 (black).
    pub fn shade(&self, index: usize) -> f32 {
        if self.reveal_all {
            return 0.0;
        }
        let base = if self.explored[index] {
            EXPLORED_SHADE
        } else {
            1.0
        };
        base * (1.0 - self.sight[index])
    }

    /// Recompute sight from `viewers` (grid position, sight radius in tiles).
    /// Returns the tile area that changed, if any.
    fn restamp(&mut self, viewers: &[(Vec2, f32)]) -> Option<(usize, usize, usize, usize)> {
        if let Some((c0, r0, c1, r1)) = self.stamped {
            for row in r0..=r1 {
                self.sight[row * self.side + c0..=row * self.side + c1].fill(0.0);
            }
        }
        let max = self.side as i32 - 1;
        let mut area: Option<(usize, usize, usize, usize)> = None;
        for &(at, radius) in viewers {
            let reach = radius.ceil() as i32 + 1;
            let (cx, cz) = (
                at.x.round() as i32 + self.half,
                at.y.round() as i32 + self.half,
            );
            let (c0, c1) = ((cx - reach).clamp(0, max), (cx + reach).clamp(0, max));
            let (r0, r1) = ((cz - reach).clamp(0, max), (cz + reach).clamp(0, max));
            for row in r0..=r1 {
                for col in c0..=c1 {
                    let tile = Vec2::new((col - self.half) as f32, (row - self.half) as f32);
                    // Soft edge: fully seen within the radius, fading over a tile.
                    let amount = (radius - tile.distance(at) + 0.5).clamp(0.0, 1.0);
                    if amount <= 0.0 {
                        continue;
                    }
                    let i = row as usize * self.side + col as usize;
                    self.sight[i] = self.sight[i].max(amount);
                    if amount >= 0.5 {
                        self.explored[i] = true;
                    }
                }
            }
            let rect = (c0 as usize, r0 as usize, c1 as usize, r1 as usize);
            area = Some(area.map_or(rect, |a| union(a, rect)));
        }
        let changed = match (self.stamped, area) {
            (Some(a), Some(b)) => Some(union(a, b)),
            (a, b) => a.or(b),
        };
        self.stamped = area;
        changed
    }

    /// Write fog opacity into the overlay texture for the given tile area.
    fn paint(&self, image: &mut Image, area: (usize, usize, usize, usize)) {
        let Some(data) = image.data.as_mut() else {
            return;
        };
        let (c0, r0, c1, r1) = area;
        for row in r0..=r1 {
            for col in c0..=c1 {
                let i = row * self.side + col;
                data[i * 4 + 3] = (self.shade(i) * 255.0).round() as u8;
            }
        }
    }
}

fn union(
    a: (usize, usize, usize, usize),
    b: (usize, usize, usize, usize),
) -> (usize, usize, usize, usize) {
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

/// Create the fog resource and its overlay mesh for a map of `half` tiles.
pub fn spawn_fog(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
    images: &mut Assets<Image>,
    half: i32,
) {
    let side = (half * 2 + 1) as u32;
    // Black everywhere; the alpha channel carries the fog. One texel per
    // tile, filtered linearly so sight edges come out soft.
    let mut image = Image::new_fill(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    let image = images.add(image);

    // One quad over the whole map. Texel (col, row) is grid tile
    // (col - half, row - half); the quad's corners are the map's outer edges.
    let edge = half as f32 + 0.5;
    let corners = [(-edge, -edge), (edge, -edge), (edge, edge), (-edge, edge)];
    let positions: Vec<[f32; 3]> = corners
        .iter()
        .map(|&(x, z)| grid_to_screen(x, z).extend(0.0).to_array())
        .collect();
    let uvs = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    let material = materials.add(ColorMaterial {
        texture: Some(image.clone()),
        alpha_mode: AlphaMode2d::Blend,
        ..default()
    });
    commands.spawn((
        FogLayer,
        Mesh2d(meshes.add(mesh)),
        MeshMaterial2d(material.clone()),
        Transform::from_xyz(0.0, 0.0, layers::FOG),
    ));
    commands.insert_resource(FogOfWar::new(half, image, material));
}

/// What the player's own units and buildings see: (grid position, sight).
fn viewers(snapshot: &WorldSnapshot, session: &SimSession, player: PlayerId) -> Vec<(Vec2, f32)> {
    let runtime = session.runtime.as_ref();
    snapshot
        .entities
        .iter()
        .filter(|entity| entity.owner == Some(player))
        .filter_map(|entity| {
            let sight = match entity.entity_type {
                EntityType::Unit(unit) => runtime?.unit_def(unit)?.sight,
                EntityType::Building(building) => runtime?.building_def(building)?.sight,
                EntityType::ResourceNode(_) => return None,
            };
            Some((Vec2::new(entity.position[0], entity.position[2]), sight))
        })
        .collect()
}

fn update_fog(
    fog: Option<ResMut<FogOfWar>>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let Some(mut fog) = fog else {
        return;
    };
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let toggled = fog.reveal_all != fog.shown_reveal_all;
    if fog.last_tick == Some(snapshot.tick) && !toggled {
        return;
    }
    fog.last_tick = Some(snapshot.tick);

    let viewers = viewers(snapshot, &session, selection.active_player);
    let changed = fog.restamp(&viewers);
    let borders_explored = session
        .runtime
        .as_ref()
        .is_some_and(|runtime| fog.explore_territory(runtime.territory(), selection.active_player));
    let area = if toggled || borders_explored {
        fog.shown_reveal_all = fog.reveal_all;
        Some((0, 0, fog.side - 1, fog.side - 1))
    } else {
        changed
    };
    let Some(area) = area else {
        return;
    };
    if let Some(image) = images.get_mut(&fog.image) {
        fog.paint(image, area);
        // Rebind the new texture contents.
        materials.get_mut(&fog.material);
    }
}

/// Remove the fog when a match ends.
pub fn teardown_fog(mut commands: Commands, layers: Query<Entity, With<FogLayer>>) {
    for entity in &layers {
        commands.entity(entity).despawn();
    }
    commands.remove_resource::<FogOfWar>();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fog(half: i32) -> FogOfWar {
        FogOfWar::new(half, Handle::default(), Handle::default())
    }

    #[test]
    fn map_starts_unexplored() {
        let fog = fog(16);
        assert_eq!(fog.tile(0, 0), Knowledge::Unexplored);
        assert_eq!(fog.shade(fog.index(0, 0).unwrap()), 1.0);
    }

    #[test]
    fn sight_reveals_and_memory_stays_explored() {
        let mut fog = fog(16);
        fog.restamp(&[(Vec2::new(0.0, 0.0), 4.0)]);
        assert_eq!(fog.tile(0, 0), Knowledge::InSight);
        assert_eq!(fog.tile(4, 0), Knowledge::InSight);
        assert_eq!(fog.tile(6, 0), Knowledge::Unexplored);
        assert_eq!(fog.shade(fog.index(0, 0).unwrap()), 0.0);

        // The viewer walks away: the old spot stays explored, dimmed.
        fog.restamp(&[(Vec2::new(12.0, 0.0), 4.0)]);
        assert_eq!(fog.tile(0, 0), Knowledge::Explored);
        assert_eq!(fog.shade(fog.index(0, 0).unwrap()), EXPLORED_SHADE);
        assert_eq!(fog.tile(12, 0), Knowledge::InSight);
    }

    #[test]
    fn your_own_borders_count_as_explored() {
        let mut fog = fog(20);
        let territory = shared::Territory::compute(
            20,
            &[shared::Claim {
                id: 1,
                owner: PlayerId::PLAYER_1,
                x: 0.0,
                z: 0.0,
            }],
        );
        assert!(fog.explore_territory(&territory, PlayerId::PLAYER_1));
        assert_eq!(fog.tile(10, 0), Knowledge::Explored);
        assert_eq!(fog.tile(18, 0), Knowledge::Unexplored);
        // Unchanged borders: nothing to do.
        assert!(!fog.explore_territory(&territory, PlayerId::PLAYER_1));
    }

    #[test]
    fn who_is_shown_where() {
        let mut fog = fog(16);
        fog.restamp(&[(Vec2::new(0.0, 0.0), 4.0)]);
        fog.restamp(&[(Vec2::new(12.0, 0.0), 4.0)]);
        let me = PlayerId::PLAYER_1;
        let enemy = Some(PlayerId::PLAYER_2);
        // Own entities always; resources once explored; enemies only in sight.
        assert!(fog.shows(me, Some(me), -14.0, -14.0));
        assert!(fog.shows(me, None, 0.0, 0.0));
        assert!(!fog.shows(me, None, -14.0, -14.0));
        assert!(!fog.shows(me, enemy, 0.0, 0.0));
        assert!(fog.shows(me, enemy, 12.0, 0.0));

        fog.reveal_all = true;
        assert!(fog.shows(me, enemy, -14.0, -14.0));
    }

    #[test]
    fn rival_borders_stay_hidden_until_explored() {
        let mut fog = fog(16);
        fog.restamp(&[(Vec2::new(0.0, 0.0), 4.0)]);
        fog.restamp(&[(Vec2::new(12.0, 0.0), 4.0)]);
        let (me, rival) = (PlayerId::PLAYER_1, PlayerId::PLAYER_2);
        // Unexplored: only my own border. Explored or in sight: anyone's.
        assert!(fog.shows_border(me, me, -14.0, -14.0));
        assert!(!fog.shows_border(me, rival, -14.0, -14.0));
        assert!(fog.shows_border(me, rival, 0.0, 0.0));
        assert!(fog.shows_border(me, rival, 12.0, 0.0));

        fog.reveal_all = true;
        assert!(fog.shows_border(me, rival, -14.0, -14.0));
    }

    #[test]
    fn restamp_reports_old_and_new_areas() {
        let mut fog = fog(16);
        let first = fog.restamp(&[(Vec2::new(0.0, 0.0), 2.0)]).unwrap();
        let second = fog.restamp(&[(Vec2::new(10.0, 0.0), 2.0)]).unwrap();
        // The second update must clear where the viewer was, too.
        assert!(second.0 <= first.0 && second.2 >= 10 + 16);
        assert!(fog.restamp(&[]).is_some());
        assert_eq!(fog.restamp(&[]), None);
    }
}
