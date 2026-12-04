//! Missiles in flight: each blow an archer, mounted archer or galley strikes
//! looses an arrow from the shooter to its target, and each a siege engine
//! strikes flings a stone, higher and slower, that raises a puff of dust
//! where it lands. A building that shoots (a castle) looses a volley of
//! arrows from high on its walls.
//!
//! Presentation only. The sim lands a ranged blow the moment it is struck
//! (missiles always hit); a new blow shows as a rise in the shooter's
//! `CombatState::strikes`, and the missile flies after it.

use std::collections::HashMap;

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::{EntityId, EntityType, UnitType};

use crate::fog::FogOfWar;
use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::iso::grid_to_screen;
use crate::render::layers;
use crate::session::SimSession;

/// Tiles an arrow covers in a second.
const SPEED: f32 = 18.0;
/// Shortest flight, in seconds, so a close shot is still seen.
const SHORTEST: f32 = 0.15;
/// Shaft size, in world px.
const SHAFT: Vec2 = Vec2::new(16.0, 2.0);
const COLOR: Color = Color::srgb(0.32, 0.22, 0.12);
/// How far above its feet a shooter looses and a target is struck, in world
/// px.
const LOOSE_HEIGHT: f32 = 24.0;
const STRIKE_HEIGHT: f32 = 18.0;

/// How high on its walls a building looses its arrows, in world px.
const WALL_HEIGHT: f32 = 60.0;
/// The most arrows drawn for one volley.
const MOST_IN_A_VOLLEY: u32 = 6;

/// Tiles a stone covers in a second: slower than an arrow.
const STONE_SPEED: f32 = 8.0;
/// A stone's colour, and its dust's.
const STONE_COLOR: Color = Color::srgb(0.36, 0.33, 0.3);
const DUST_COLOR: Color = Color::srgba(0.62, 0.55, 0.45, 0.7);
/// Seconds a puff of dust takes to spread and settle, and how wide it
/// spreads, in world px.
const DUST_LIFE: f32 = 0.45;
const DUST_REACH: f32 = 14.0;

/// What a unit looses: arrows, or (a siege engine) a stone of this radius
/// in world px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Missile {
    Arrow,
    Stone(f32),
}

impl Missile {
    pub fn of(unit: UnitType) -> Self {
        match unit {
            UnitType::Catapult => Missile::Stone(4.5),
            UnitType::Trebuchet => Missile::Stone(6.0),
            _ => Missile::Arrow,
        }
    }
}

/// One missile, from `from` to `to` in world px.
#[derive(Component)]
pub struct Arrow {
    from: Vec2,
    to: Vec2,
    age: f32,
    flight: f32,
    missile: Missile,
}

impl Arrow {
    fn new(from: Vec2, to: Vec2, tiles: f32, missile: Missile) -> Self {
        let speed = match missile {
            Missile::Arrow => SPEED,
            Missile::Stone(_) => STONE_SPEED,
        };
        Self {
            from,
            to,
            age: 0.0,
            flight: (tiles / speed).max(SHORTEST),
            missile,
        }
    }

    /// Height of the arc at its top, in world px: higher for longer shots,
    /// and a stone is lobbed high.
    fn arc(&self) -> f32 {
        let span = self.from.distance(self.to);
        match self.missile {
            Missile::Arrow => (span * 0.25).min(40.0),
            Missile::Stone(_) => (span * 0.45).clamp(30.0, 120.0),
        }
    }

    /// Where it is, and which way it points, `t` of the way along (0..=1).
    fn at(&self, t: f32) -> (Vec2, f32) {
        let lift = |t: f32| 4.0 * t * (1.0 - t) * self.arc();
        let place = |t: f32| self.from.lerp(self.to, t) + Vec2::Y * lift(t);
        let ahead = place((t + 0.01).min(1.0)) - place((t - 0.01).max(0.0));
        (place(t), ahead.y.atan2(ahead.x))
    }
}

/// A puff of dust where a stone came down.
#[derive(Component)]
pub struct Dust {
    age: f32,
    material: Handle<ColorMaterial>,
}

/// The shapes stones and dust are drawn with, made once.
#[derive(Clone)]
pub struct StoneArt {
    circle: Handle<Mesh>,
    stone: Handle<ColorMaterial>,
}

/// Loose a missile for every new blow by a unit that shoots, where the
/// local player can see either end.
#[allow(clippy::too_many_arguments)]
pub fn loose_arrows(
    mut commands: Commands,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    fog: Option<Res<FogOfWar>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut stone_art: Local<Option<StoneArt>>,
    // Blows each ranged unit had struck when last seen fighting (zero for
    // one not yet seen to fight), kept between fights.
    mut seen: Local<HashMap<EntityId, u32>>,
) {
    let stone_art = stone_art
        .get_or_insert_with(|| StoneArt {
            circle: meshes.add(Circle::new(1.0)),
            stone: materials.add(ColorMaterial::from(STONE_COLOR)),
        })
        .clone();
    if *state.get() != GameState::InGame {
        return;
    }
    let (Some(current), Some(info)) = (session.current.as_ref(), session.info.as_ref()) else {
        return;
    };
    let me = selection.active_player;
    let mut now = HashMap::with_capacity(seen.len());
    for shooter in &current.entities {
        // What it looses, from how high, and how far from its centre the
        // arrows of a volley may start (a building's walls), in tiles.
        let (missile, height, walls) = match shooter.entity_type {
            EntityType::Unit(unit) if info.unit_def(unit).is_some_and(|def| def.is_ranged()) => {
                (Missile::of(unit), LOOSE_HEIGHT, None)
            }
            EntityType::Building(kind) => match info.building_def(kind) {
                Some(def) if def.attack.is_some() => (
                    Missile::Arrow,
                    WALL_HEIGHT,
                    Some(def.footprint as f32 / 2.0),
                ),
                _ => continue,
            },
            _ => continue,
        };
        let before = seen.get(&shooter.id).copied();
        let Some(combat) = shooter.combat else {
            now.insert(shooter.id, before.unwrap_or(0));
            continue;
        };
        now.insert(shooter.id, combat.strikes);
        // A shooter first seen mid-fight shows its next blow, not one
        // struck before it came into view.
        if before.is_none_or(|before| before == combat.strikes) {
            continue;
        }
        // A target the blow killed is gone already: it stood where the
        // snapshot before showed it.
        let find = |snapshot: &shared::WorldSnapshot| {
            snapshot
                .entities
                .binary_search_by_key(&combat.target, |e| e.id)
                .ok()
                .map(|index| snapshot.entities[index].clone())
        };
        let Some(target) = find(current).or_else(|| session.previous.as_ref().and_then(find))
        else {
            continue;
        };
        let (from, to) = (
            Vec2::new(shooter.position[0], shooter.position[2]),
            Vec2::new(target.position[0], target.position[2]),
        );
        let shown = |owner, at: Vec2| {
            fog.as_deref()
                .is_none_or(|fog| fog.shows(me, owner, at.x, at.y))
        };
        if !shown(shooter.owner, from) && !shown(target.owner, to) {
            continue;
        }
        // A unit looses one at a time; a building a volley, its arrows
        // from about its walls.
        let flights: Vec<(Vec2, Vec2)> = match walls {
            None => vec![(from, to)],
            Some(half) => {
                let arrows = combat
                    .strikes
                    .wrapping_sub(before.unwrap_or(0))
                    .clamp(1, MOST_IN_A_VOLLEY);
                (0..arrows)
                    .map(|k| volley_spread(from, to, half, k))
                    .collect()
            }
        };
        for (from, to) in flights {
            let arrow = Arrow::new(
                grid_to_screen(from.x, from.y) + Vec2::Y * height,
                grid_to_screen(to.x, to.y) + Vec2::Y * STRIKE_HEIGHT,
                from.distance(to),
                missile,
            );
            let (place, angle) = arrow.at(0.0);
            let at = Transform::from_translation(place.extend(layers::OVERLAY - 0.5));
            match missile {
                Missile::Arrow => {
                    commands.spawn((
                        Sprite {
                            color: COLOR,
                            custom_size: Some(SHAFT),
                            ..default()
                        },
                        at.with_rotation(Quat::from_rotation_z(angle)),
                        arrow,
                    ));
                }
                Missile::Stone(radius) => {
                    commands.spawn((
                        Mesh2d(stone_art.circle.clone()),
                        MeshMaterial2d(stone_art.stone.clone()),
                        at.with_scale(Vec3::splat(radius)),
                        arrow,
                    ));
                }
            }
        }
    }
    *seen = now;
}

/// Where the `k`th arrow of a volley from a building centred on `from`,
/// `half` tiles each way, starts and lands (grid): spread round its walls,
/// and a little about the target, so the volley reads as many arrows.
fn volley_spread(from: Vec2, to: Vec2, half: f32, k: u32) -> (Vec2, Vec2) {
    // The golden angle keeps successive arrows apart.
    let turn = k as f32 * 2.4;
    let start = from + Vec2::new(turn.cos(), turn.sin()) * half * 0.6;
    let land = to + Vec2::new((turn * 1.7).sin(), (turn * 1.3).cos()) * 0.25;
    (start, land)
}

/// Move missiles along their arcs and remove those that have landed, a
/// stone leaving a puff of dust. They hang in the air while the game is
/// paused.
#[allow(clippy::type_complexity)]
pub fn fly_arrows(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut arrows: Query<(Entity, &mut Arrow, &mut Transform, Option<&Mesh2d>), Without<Dust>>,
    mut dust: Query<(Entity, &mut Dust, &mut Transform), Without<Arrow>>,
) {
    if *state.get() != GameState::InGame {
        return;
    }
    for (entity, mut arrow, mut transform, mesh) in arrows.iter_mut() {
        arrow.age += time.delta_secs();
        let t = arrow.age / arrow.flight;
        if t >= 1.0 {
            commands.entity(entity).despawn();
            if let (Missile::Stone(_), Some(mesh)) = (arrow.missile, mesh) {
                let material = materials.add(ColorMaterial::from(DUST_COLOR));
                commands.spawn((
                    Mesh2d(mesh.0.clone()),
                    MeshMaterial2d(material.clone()),
                    Transform::from_translation(arrow.to.extend(layers::OVERLAY - 0.6))
                        .with_scale(Vec3::new(2.0, 1.0, 1.0)),
                    Dust { age: 0.0, material },
                ));
            }
            continue;
        }
        let (place, angle) = arrow.at(t);
        transform.translation = place.extend(transform.translation.z);
        if arrow.missile == Missile::Arrow {
            transform.rotation = Quat::from_rotation_z(angle);
        }
    }
    // Dust spreads flat over the ground (twice as wide as it is deep, as
    // the camera sees the ground) and fades.
    for (entity, mut puff, mut transform) in dust.iter_mut() {
        puff.age += time.delta_secs();
        let k = puff.age / DUST_LIFE;
        if k >= 1.0 {
            materials.remove(&puff.material);
            commands.entity(entity).despawn();
            continue;
        }
        let spread = DUST_REACH * (0.35 + 0.65 * (1.0 - (1.0 - k) * (1.0 - k)));
        transform.scale = Vec3::new(spread, spread * 0.5, 1.0);
        if let Some(material) = materials.get_mut(&puff.material) {
            material.color = DUST_COLOR.with_alpha(0.7 * (1.0 - k));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arrow_arcs_from_shooter_to_target() {
        let arrow = Arrow::new(Vec2::ZERO, Vec2::new(100.0, 0.0), 5.0, Missile::Arrow);
        let (start, rising) = arrow.at(0.0);
        let (top, level) = arrow.at(0.5);
        let (end, falling) = arrow.at(1.0);
        assert!(start.distance(Vec2::ZERO) < 0.01);
        assert!(end.distance(Vec2::new(100.0, 0.0)) < 0.01);
        assert!((top.y - arrow.arc()).abs() < 0.01);
        assert!(rising > 0.0 && falling < 0.0 && level.abs() < 0.05);
        assert!((arrow.flight - 5.0 / SPEED).abs() < 1e-6);
    }

    #[test]
    fn a_volleys_arrows_start_round_the_walls_and_land_about_the_target() {
        let (from, to) = (Vec2::new(10.0, 10.0), Vec2::new(20.0, 10.0));
        let flights: Vec<(Vec2, Vec2)> = (0..MOST_IN_A_VOLLEY)
            .map(|k| volley_spread(from, to, 2.0, k))
            .collect();
        for (i, &(start, land)) in flights.iter().enumerate() {
            assert!(start.distance(from) <= 1.2 + 1e-4);
            assert!(land.distance(to) <= 0.36);
            for &(other, _) in &flights[..i] {
                assert!(start.distance(other) > 0.1);
            }
        }
    }

    #[test]
    fn siege_engines_lob_stones_high_and_slow() {
        assert_eq!(Missile::of(UnitType::Archer), Missile::Arrow);
        assert!(matches!(Missile::of(UnitType::Catapult), Missile::Stone(_)));
        assert!(matches!(
            Missile::of(UnitType::Trebuchet),
            Missile::Stone(_)
        ));
        let to = Vec2::new(100.0, 0.0);
        let arrow = Arrow::new(Vec2::ZERO, to, 5.0, Missile::Arrow);
        let stone = Arrow::new(Vec2::ZERO, to, 5.0, Missile::of(UnitType::Catapult));
        assert!(stone.arc() > arrow.arc());
        assert!(stone.flight > arrow.flight);
        let (end, _) = stone.at(1.0);
        assert!(end.distance(to) < 0.01);
    }
}
