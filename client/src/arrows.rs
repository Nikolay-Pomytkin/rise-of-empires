//! Ranged combat presentation. Each new strike launches a projectile.
//! The simulation resolves damage at the strike, independently of the art.
//! The projectile and its contact clip keep playing if the target dies.

mod effects;
use effects::Budget;
pub(crate) use effects::{atlas, projectile, Clip, Effect};

use std::collections::HashMap;
use std::f32::consts::TAU;

use bevy::ecs::system::{NonSend, NonSendMut};
use bevy::prelude::*;
use shared::{BuildingType, EntityId, EntityType, PlayerId, UnitType};

use crate::fog::FogOfWar;
use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::iso::grid_to_screen;
use crate::presentation::{
    effect_step, locomotion, siege, snapshots_advanced, CitizenVisual, VisualMap,
};
use crate::render::activity::{Activity, AT_REST};
use crate::render::layers;
use crate::session::SimSession;
use crate::sound::{Cue, WorldSound};

/// Tiles an arrow covers in a second.
const SPEED: f32 = 18.0;
/// Shortest flight, in seconds, so a close shot is still seen.
const SHORTEST: f32 = 0.15;
/// How far above its feet a shooter looses and a target is struck, in world
/// px.
const LOOSE_HEIGHT: f32 = 24.0;
const STRIKE_HEIGHT: f32 = 18.0;

/// How high on its walls a building looses its arrows, in world px.
const WALL_HEIGHT: f32 = 60.0;
/// Where the barrels of an anti-air gun end, the first age's and the next
/// one's: how far out from its middle, in tiles, and how high up, in world px.
const GUN_MUZZLES: [(f32, f32); 2] = [(0.47, 52.0), (0.7, 56.0)];
/// The most arrows drawn for one volley.
const MOST_IN_A_VOLLEY: u32 = 6;

/// Tiles a stone covers in a second: slower than an arrow.
const STONE_SPEED: f32 = 8.0;
/// Tiles a bullet covers in a second.
const BULLET_SPEED: f32 = 45.0;
/// Tiles a shell covers in a second: lobbed from a gun's high barrel, or
/// fired flat from a ship's.
const LOBBED_SHELL_SPEED: f32 = 11.0;
const FLAT_SHELL_SPEED: f32 = 26.0;
/// Seconds a bomb takes to the ground.
const BOMB_FALLS: f32 = 0.6;
/// The first tier (an era's: tier 3 is the Industrial era's) whose units
/// shoot with guns.
pub const FIREARMS_TIER: u8 = 3;
/// The catapult line's tier that is a gun (the bombard), and the archers'
/// first that shoots arrows rather than stones.
const BOMBARD_TIER: u8 = 2;
/// What a unit looses: arrows, bullets, (a siege engine) a stone of this
/// radius in world px, or (a gun) a shell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Missile {
    Arrow,
    /// A slinger's stone: flown like an arrow.
    Sling,
    Bullet,
    Stone(f32),
    /// `radius` in world px; `lobbed` high (a field gun, a howitzer) or
    /// fired flat (a ship's gun).
    Shell {
        radius: f32,
        lobbed: bool,
    },
    /// An anti-air gun's or a ship's, which bursts up among the aircraft.
    Flak,
    /// Let fall from an aircraft.
    Bomb,
}

impl Missile {
    /// What a `unit` of `tier` looses.
    pub fn of(unit: UnitType, tier: u8) -> Self {
        let guns = tier >= FIREARMS_TIER;
        match unit {
            // At one another. What they let fall on the ground is a bomb.
            UnitType::Squadron => Missile::Bullet,
            UnitType::Cavalry if tier >= 4 => Missile::Shell {
                radius: 3.0,
                lobbed: false,
            },
            UnitType::Catapult if guns => Missile::Shell {
                radius: 3.0,
                lobbed: true,
            },
            UnitType::Trebuchet if guns => Missile::Shell {
                radius: 4.0,
                lobbed: true,
            },
            UnitType::Warship if guns => Missile::Shell {
                radius: 2.5,
                lobbed: false,
            },
            // Wider than a galley's shell, and still flat: a ship's gun.
            UnitType::HeavyWarship if guns => Missile::Shell {
                radius: 4.0,
                lobbed: false,
            },
            UnitType::Catapult if tier >= BOMBARD_TIER => Missile::Shell {
                radius: 3.5,
                lobbed: false,
            },
            UnitType::Archer if tier < BOMBARD_TIER => Missile::Sling,
            UnitType::Catapult | UnitType::Trebuchet => {
                Missile::Stone(siege::release(unit, tier).map_or(3.847, |(_, _, r)| r))
            }
            // Before guns, a heavy warship throws a stone rather than an arrow.
            UnitType::HeavyWarship => Missile::Stone(5.5),
            _ if guns => Missile::Bullet,
            _ => Missile::Arrow,
        }
    }

    /// What a building that shoots looses, its owner being in `era`:
    /// arrows, or shots once its owner's soldiers have guns.
    pub fn of_building(era: u8) -> Self {
        if era >= FIREARMS_TIER {
            Missile::Bullet
        } else {
            Missile::Arrow
        }
    }

    /// What a fitted gate looses, from the highest ladder rung on that gate.
    pub fn of_gate_rung(rung: u8) -> Self {
        match rung {
            3 | 4 => Missile::Bullet,
            _ => Missile::Arrow,
        }
    }

    /// What leaves a shooter who looses this, once either end is in the air.
    /// A squadron has guns for others up there, and bombs for the rest. A
    /// ship has guns that reach so high beside its big ones.
    fn between(self, from_air: bool, into_air: bool) -> Self {
        match self {
            _ if from_air && !into_air => Self::Bomb,
            Self::Shell { .. } if into_air => Self::Flak,
            _ => self,
        }
    }

    /// Whether the shot is heavy enough to throw up a column of water.
    fn bursts(self) -> bool {
        matches!(
            self,
            Missile::Stone(_) | Missile::Shell { .. } | Missile::Bomb
        )
    }

    /// Whether it is long, and drawn along its flight.
    fn points(self) -> bool {
        matches!(
            self,
            Missile::Arrow | Missile::Bullet | Missile::Flak | Missile::Bomb
        )
    }

    /// Over the clips, but for a bomb: it is hidden in the fire of those that
    /// fell before it.
    fn layer(self) -> f32 {
        match self {
            Self::Bomb => layers::FOG - 0.35,
            _ => layers::FOG - 0.1,
        }
    }

    /// What one volley sounds like as it leaves, from the hands of soldiers
    /// of `tier` (an era's): rifles give way to machine guns, and black
    /// powder to the big guns of the last era.
    fn loosed(self, tier: u8) -> Cue {
        match self {
            Self::Arrow => Cue::Bow,
            Self::Sling => Cue::Sling,
            Self::Stone(_) => Cue::Siege,
            Self::Bullet if tier >= 4 => Cue::Burst,
            Self::Bullet => Cue::Shot,
            Self::Flak => Cue::Flak,
            Self::Bomb => Cue::BombFalls,
            Self::Shell { .. } if tier >= 4 => Cue::Gun,
            Self::Shell { .. } => Cue::Cannon,
        }
    }

    /// Heavy stones fracture on land. In the water they splash like shells.
    fn struck(self, water: bool) -> Cue {
        match self {
            Self::Arrow | Self::Sling => Cue::Hit,
            Self::Bullet => Cue::Bullet,
            Self::Flak => Cue::Airburst,
            Self::Stone(_) | Self::Shell { .. } | Self::Bomb if water => Cue::Splash,
            Self::Bomb => Cue::Bomb,
            Self::Stone(_) => Cue::StoneHit,
            Self::Shell { .. } => Cue::Blast,
        }
    }
}

/// One missile, from `from` to `to` in world px.
struct Flight {
    from: Vec2,
    to: Vec2,
    age: f32,
    flight: f32,
    missile: Missile,
}

impl Flight {
    fn new(from: Vec2, to: Vec2, tiles: f32, missile: Missile) -> Self {
        let speed = match missile {
            Missile::Arrow | Missile::Sling => SPEED,
            Missile::Bullet | Missile::Flak => BULLET_SPEED,
            Missile::Stone(_) => STONE_SPEED,
            Missile::Shell { lobbed: true, .. } => LOBBED_SHELL_SPEED,
            Missile::Shell { lobbed: false, .. } => FLAT_SHELL_SPEED,
            // As long to the ground however far along it falls.
            Missile::Bomb => tiles.max(0.01) / BOMB_FALLS,
        };
        Self {
            from,
            to,
            age: 0.0,
            flight: (tiles / speed).max(SHORTEST),
            missile,
        }
    }

    /// Height of the arc at its top, in world px: higher for longer shots;
    /// a stone or a gun's shell is lobbed high, a bullet or a tank or ship's shell
    /// flies almost flat.
    fn arc(&self) -> f32 {
        let span = self.from.distance(self.to);
        match self.missile {
            Missile::Arrow | Missile::Sling => (span * 0.25).min(40.0),
            Missile::Bullet | Missile::Flak => (span * 0.03).min(6.0),
            Missile::Bomb => 0.0,
            Missile::Stone(_) | Missile::Shell { lobbed: true, .. } => {
                (span * 0.45).clamp(30.0, 120.0)
            }
            Missile::Shell { lobbed: false, .. } => (span * 0.1).min(20.0),
        }
    }

    /// Where it is, and which way it points, `t` of the way along (0..=1).
    fn at(&self, t: f32) -> (Vec2, f32) {
        let lift = |t: f32| match self.missile {
            // It keeps the aircraft's pace and falls faster and faster.
            Missile::Bomb => (self.from.y - self.to.y) * t * (1.0 - t),
            _ => 4.0 * t * (1.0 - t) * self.arc(),
        };
        let place = |t: f32| self.from.lerp(self.to, t) + Vec2::Y * lift(t);
        let ahead = place((t + 0.01).min(1.0)) - place((t - 0.01).max(0.0));
        (place(t), ahead.y.atan2(ahead.x))
    }
}

/// Fog uses the entity position, not the offset of a muzzle, a volley or a
/// wall's decorative curve. Recheck it at contact and while the clip plays.
#[derive(Clone, Copy)]
struct Endpoint {
    grid: Vec2,
    owner: Option<PlayerId>,
}

impl Endpoint {
    fn of(entity: &shared::EntitySnapshot) -> Self {
        Self {
            grid: Vec2::new(entity.position[0], entity.position[2]),
            owner: entity.owner,
        }
    }

    fn shown(self, fog: Option<&FogOfWar>, viewer: PlayerId) -> bool {
        fog.is_none_or(|f| f.shows(viewer, self.owner, self.grid.x, self.grid.y))
    }
}

#[derive(Component)]
pub(crate) struct Arrow {
    path: Flight,
    /// Only a live, visibly hurt target can wait on this shot.
    brace: Option<Entity>,
    muzzle: Option<Endpoint>,
    target: Endpoint,
    water: bool,
    flip: bool,
    /// The volley's landing, carried by one of its shots. The rest stay quiet.
    landing: Option<Cue>,
}

/// Only the three land throwers have a windup. A ship's stone leaves
/// immediately as before. The victim id is only for a confirmed fatality.
#[derive(Component)]
pub(crate) struct SiegeStone {
    source: Endpoint,
    engine: Option<Entity>,
    reach: f32,
    height: f32,
    elapsed: Option<f32>,
    victim: Option<Entity>,
    visible_at_start: bool,
}

/// A detached picture which has already lost its SimVisual, bars and
/// selection ring. Any one of several simultaneous hits can release it.
#[derive(Component)]
pub(crate) struct AwaitStone(Endpoint);

fn pouch(heading: f32, reach: f32, height: f32) -> Vec2 {
    let row = locomotion::direction_of(heading, 8);
    let v = Vec2::from_angle(locomotion::heading_from_index(row, 8)) * reach;
    grid_to_screen(v.x, v.y) + Vec2::Y * height
}

// The Modern field gunner and Legion Gunner use the same firing stance.
const MACHINE_GUN: (f32, f32, f32) = (26.28, 41.07, -8.07);

/// Height, forward reach and lateral offset of the flashes on the first
/// attack frame, in world pixels. Match the eight baked headings. Infantry
/// and field guns already have their own recoil, flash and powder smoke.
fn barrel(unit: UnitType, tier: u8, heading: f32) -> Vec2 {
    use UnitType::*;
    let (height, reach, side) = match (unit, tier) {
        // The Slinger opens the pouch overhead on the first pose.
        // Its stone is at (.41, -.27, 1.55) before the unit projection.
        (Archer, tier) if tier < BOMBARD_TIER => (51.64, 15.77, -10.39),
        (Cavalry, 4..) => (24., 56., 0.),
        (Archer, 3) => (28.25, 40.73, -6.28),
        (Archer, 4..) => MACHINE_GUN,
        (MountedArcher, 3) => (50.59, 33.11, -6.23),
        (MountedArcher, 4..) => (24., 44., 0.),
        (Catapult, 2) => (16., 22., 0.),
        (Catapult, 3..) => (20., 42., 0.),
        (Trebuchet, 3) => (45., 48., 0.),
        (Trebuchet, 4..) => (55., 60., 0.),
        _ => return Vec2::Y * LOOSE_HEIGHT,
    };
    attachment(heading, height, reach, side)
}

fn attachment(heading: f32, height: f32, reach: f32, side: f32) -> Vec2 {
    let axis = Vec2::from_angle(heading + std::f32::consts::FRAC_PI_4);
    let tip = axis * reach + axis.perp() * side;
    Vec2::new(tip.x, height + tip.y * 0.5)
}

// Weapon tips measured on the first (release) pose of the signature rigs.
// Guns already have a flash in that frame.
fn signature_tip(key: shared::SignatureArt, heading: f32) -> Option<Vec2> {
    let (height, reach, side) = match key {
        shared::SignatureArt::Longbowman => (40., 23., -6.),
        shared::SignatureArt::ChuKoNu => (33., 28., -3.5),
        shared::SignatureArt::Streltsy => (36., 54., -8.5),
        shared::SignatureArt::TurtleShip => (27., 60., 0.),
        shared::SignatureArt::LegionGunner => MACHINE_GUN,
        shared::SignatureArt::Churchill => (25., 51., 0.),
        shared::SignatureArt::T34 => (23.6, 59., 0.),
        shared::SignatureArt::Type63 => (30.34, 28.64, -2.67),
        shared::SignatureArt::K9 => (60.3, 62.9, 0.),
        shared::SignatureArt::Churruca => (13.68, 54.88, -0.13),
        shared::SignatureArt::Yamato => (17.90, 70.62, -0.17),
        _ => return None,
    };
    Some(attachment(heading, height, reach, side))
}

/// Project attachment points on the hull, using the row that is actually
/// on screen. A ship can fire broadside without turning toward the target.
fn hull(unit: UnitType, heading: f32, toward: Vec2) -> (Vec2, Vec2) {
    let scale = match unit {
        UnitType::HeavyWarship => 1.,
        UnitType::Warship => 0.80,
        _ => 0.48, // fishing boats and transports
    };
    let axis = Vec2::from_angle(heading);
    let screen = |v: Vec2| grid_to_screen(v.x, v.y) * scale;
    let turret = if toward.dot(axis) >= 0. { 0.92 } else { -0.76 };
    let gun = screen(axis * turret) + Vec2::Y * (17. * scale);
    // The near side points down the screen. For a bow-on view, move
    // toward the near end instead of drawing the splash over the deck.
    let near = |v: Vec2| if v.x + v.y > 0. { -v } else { v };
    let beam = near(axis.perp());
    let forward = if (axis.x + axis.y).abs() > 0.5 {
        near(axis) * 0.87
    } else {
        axis * turret * 0.63
    };
    let waterline = screen(forward + beam * 0.55) - Vec2::Y * 4.;
    (gun, waterline)
}

/// The raised twin guns either side of the second funnel. Choose the tub
/// facing the aircraft, independently of the fore and aft surface guns.
fn flak_muzzle(heading: f32, toward: Vec2, signature: Option<shared::SignatureArt>) -> Vec2 {
    let side = if Vec2::from_angle(heading).perp().dot(toward) < 0. {
        -1.
    } else {
        1.
    };
    let aft = if signature == Some(shared::SignatureArt::Churruca) {
        21.
    } else {
        25.
    };
    attachment(heading, 10., -aft, side * 10.)
}

/// Loose a missile for every new blow by a unit that shoots, where the
/// local player can see either end.
#[allow(clippy::too_many_arguments)]
pub fn loose_arrows(
    mut commands: Commands,
    state: Res<State<GameState>>,
    mut session: NonSendMut<SimSession>,
    selection: Res<SelectionState>,
    fog: Option<Res<FogOfWar>>,
    curved_network: Res<crate::render::curved_walls::CurvedWallNetwork>,
    visuals: Res<VisualMap>,
    mut poses: Query<(&mut CitizenVisual, &Transform)>,
    squadrons: Query<&crate::aircraft::Squadron>,
    guns: Query<&Activity>,
    server: Res<AssetServer>,
    mut art: Local<Option<Handle<Image>>>,
    // Kept between fights, even when idle snapshots omit the counter.
    mut seen: Local<HashMap<EntityId, crate::presentation::StrikeCount>>,
    mut sounds: MessageWriter<WorldSound>,
) {
    if *state.get() != GameState::InGame {
        return;
    }
    let (Some(current), Some(info)) = (session.current.as_ref(), session.info.as_ref()) else {
        return;
    };
    // A different strike count after a seek is the new baseline. Comparing
    // it to the old one would sound a volley even if we discard its shots.
    let replaced = !snapshots_advanced(&session);
    if replaced {
        seen.clear();
    }
    let after_seek = replaced && session.watching() && current.tick > 0;
    let art = art.get_or_insert_with(|| effects::atlas(&server));
    let me = selection.active_player;
    let mut now = HashMap::with_capacity(seen.len());
    let ordinary = current.entities.iter().map(|entity| (entity, None));
    let naval = session
        .naval_fire
        .iter()
        .map(|shot| (&shot.ship, Some(shot)));
    for (shooter, volley) in ordinary.chain(naval) {
        // What it looses, from how high, and how far from its centre the
        // arrows of a volley may start (a building's walls), in tiles.
        // Use the owner's tier here. A cavalry upgrade can introduce a gun.
        let mut tier = info.era_of(shooter.owner);
        let (missile, walls) = match shooter.entity_type {
            EntityType::Unit(unit)
                if info.unit_def_of(shooter.owner, unit).is_some_and(|def| {
                    def.is_ranged() && def.flak.is_some() == volley.is_some()
                }) =>
            {
                tier = info.tier_of(shooter.owner, unit);
                let missile = Missile::of(unit, tier);
                tier = heard_as(unit, tier);
                (missile, None)
            }
            EntityType::Building(kind) => match info.building_def(kind) {
                Some(def) if !def.anti_air.is_empty() => (Missile::Flak, Some(0.1)),
                // A town center shoots while a temple arms it; a gate once
                // fitted with arrow slits (its snapshot `combat` then says
                // so, and an unfitted gate never has any).
                Some(def)
                    if def.attack.is_some()
                        || kind == BuildingType::TownCenter
                        || kind == BuildingType::Gate =>
                {
                    let missile = if kind == BuildingType::Gate && !shooter.gate_upgrades.is_empty()
                    {
                        let rung = shooter
                            .gate_upgrades
                            .iter()
                            .map(|upgrade| upgrade.tier())
                            .max()
                            .unwrap_or(1);
                        tier = rung;
                        Missile::of_gate_rung(rung)
                    } else {
                        Missile::of_building(info.era_of(shooter.owner))
                    };
                    let half = def.footprint as f32 / 2.0;
                    (missile, Some(half))
                }
                _ => continue,
            },
            _ => continue,
        };
        let engine = visuals.siege.get(&shooter.id);
        let cast = engine.and_then(|e| e.fired.as_ref());
        let (target, strike, shots) = if let Some(shot) = volley {
            (&shot.target, shot.tick as u32, 1)
        } else {
            let mut counter = seen.get(&shooter.id).copied().unwrap_or_else(|| {
                crate::presentation::StrikeCount::new(shooter.combat, after_seek)
            });
            let shots = counter.observe(shooter, session.previous.as_ref(), current);
            now.insert(shooter.id, counter);
            let Some(combat) = cast.map(|(c, _)| *c).or(shooter.combat) else {
                continue;
            };
            if engine.is_some() {
                if cast.is_none() {
                    continue;
                }
            } else if shots == 0 {
                continue;
            }
            let Some(target) = cast
                .map(|(_, t)| t)
                .or_else(|| crate::presentation::entity_of(current, combat.target))
                .or_else(|| {
                    crate::presentation::entity_of(session.previous.as_ref()?, combat.target)
                })
            else {
                continue;
            };
            (target, combat.strikes, shots)
        };
        let signature = match shooter.entity_type {
            EntityType::Unit(unit) => info.signature_art(shooter.owner, unit, tier),
            _ => None,
        };
        let missile = if let Some(shot) = volley {
            if shot.flak {
                Missile::Flak
            } else {
                missile
            }
        } else if signature == Some(shared::SignatureArt::TurtleShip) {
            Missile::Shell {
                radius: 2.5,
                lobbed: false,
            }
        } else {
            missile.between(shooter.airborne(), target.airborne())
        };
        let source = Endpoint::of(shooter);
        let target_site = Endpoint::of(target);
        if !source.shown(fog.as_deref(), me) && !target_site.shown(fog.as_deref(), me) {
            continue;
        }
        let release = match shooter.entity_type {
            EntityType::Unit(unit) => siege::release(unit, tier),
            _ => None,
        };
        let mut from = source.grid;
        if shooter.entity_type == EntityType::Building(BuildingType::Gate) {
            if let Some(pos) = curved_network.gate_tower_pos(crate::render::walls::tile_of(shooter))
            {
                from = pos;
            }
        }
        let mut to = target_site.grid;
        if matches!(target.entity_type, EntityType::Building(b) if b.is_wall()) {
            if let Some(pos) = curved_network.piece_drawn_pos(crate::render::walls::tile_of(target))
            {
                to = pos;
            }
        }
        let pose = |entity: &shared::EntitySnapshot, site: Endpoint, toward: Vec2| {
            if let Some((visual, transform)) = visuals
                .root(entity.id)
                .and_then(|root| poses.get(root).ok())
            {
                let offset =
                    transform.translation.truncate() - grid_to_screen(site.grid.x, site.grid.y);
                return (visual.displayed_heading(), visual.afloat(), offset);
            }
            // A killed unit may only be in the previous snapshot.
            let facing = entity.facing.map(Vec2::from).unwrap_or(toward);
            (
                facing.to_angle(),
                !info.map().is_land(site.grid.x, site.grid.y),
                Vec2::ZERO,
            )
        };
        let squadron = |id| visuals.root(id).and_then(|root| squadrons.get(root).ok());
        let aloft = |entity: &shared::EntitySnapshot, site: Endpoint| {
            let air = entity.air.filter(|air| air.phase.airborne())?;
            Some(Vec2::Y * crate::aircraft::height(current, &air, site.grid, squadron(entity.id)))
        };
        let (offset, needs_flash) = if let Some(up) = aloft(shooter, source) {
            (up, false)
        } else if missile == Missile::Flak && walls.is_some() {
            // It may still be turning.
            let turret = visuals
                .root(shooter.id)
                .and_then(|root| guns.get(root).ok());
            let heading = turret.map_or(AT_REST, Activity::heading);
            (gun_muzzle(heading, tier), true)
        } else if let EntityType::Unit(unit) = shooter.entity_type {
            let (heading, water, delta) = pose(shooter, source, to - from);
            if volley.is_some_and(|shot| shot.flak) {
                (flak_muzzle(heading, to - from, signature) + delta, true)
            } else if let Some((reach, height, _)) = release {
                (pouch(heading, reach, height) + delta, false)
            } else if let Some(tip) = signature.and_then(|key| signature_tip(key, heading)) {
                (tip + delta, false)
            } else if water || volley.is_some() {
                (hull(unit, heading, to - from).0 + delta, true)
            } else {
                (
                    barrel(unit, info.tier_of(shooter.owner, unit), heading) + delta,
                    false,
                )
            }
        } else {
            (Vec2::Y * WALL_HEIGHT, true)
        };
        let muzzle = (needs_flash
            && matches!(
                missile,
                Missile::Bullet | Missile::Shell { .. } | Missile::Flak
            ))
        .then_some(source);
        let (contact, water) = if let Some(up) = aloft(target, target_site) {
            // Shells burst all round what they are meant for.
            let round = match missile {
                Missile::Flak => flak_miss(shooter.id.0 as u32, strike),
                _ => Vec2::ZERO,
            };
            (up + round, false)
        } else if let EntityType::Unit(unit) = target.entity_type {
            let (heading, water, delta) = pose(target, target_site, from - to);
            let offset = if water {
                hull(unit, heading, from - to).1
            } else {
                Vec2::Y * STRIKE_HEIGHT
            };
            (offset + delta, water)
        } else {
            (Vec2::Y * STRIKE_HEIGHT, false)
        };
        let count = if missile == Missile::Bomb {
            crate::aircraft::FORMATION.len() as u32
        } else if walls.is_some() {
            shots.clamp(1, MOST_IN_A_VOLLEY)
        } else {
            1
        };
        for k in 0..count {
            let (from, to) = match (missile, shooter.air) {
                // The surviving planes share the same spread of impacts.
                (Missile::Bomb, Some(air)) => {
                    let place = crate::aircraft::FORMATION[k as usize];
                    let side = Vec2::from(air.heading).rotate(place);
                    let release = crate::aircraft::bomb_offset(
                        shooter,
                        &air,
                        k as usize,
                        squadron(shooter.id),
                    );
                    (from + release, to + bomb_spread(side, shooter.id.0))
                }
                _ => walls.map_or((from, to), |half| volley_spread(from, to, half, k)),
            };
            let mut path = Flight::new(
                grid_to_screen(from.x, from.y) + offset,
                grid_to_screen(to.x, to.y) + contact,
                from.distance(to),
                missile,
            );
            // One report per volley. Check each end separately when it occurs.
            if k == 0 && release.is_none() && source.shown(fog.as_deref(), me) {
                sounds.write(WorldSound {
                    cue: if shooter.entity_type == EntityType::Unit(UnitType::Cavalry) {
                        Cue::Tank
                    } else {
                        missile.loosed(tier)
                    },
                    position: path.from,
                });
            }
            let (place, angle) = path.at(0.);
            let mut at = Transform::from_translation(place.extend(missile.layer()));
            if missile.points() {
                at.rotation = Quat::from_rotation_z(angle);
            }
            if release.is_some() {
                path.flight = (0.16 + from.distance(to) * 0.015).min(0.34);
            }
            let mut projectile = commands.spawn_empty();
            let brace = visuals.root(target.id).filter(|&root| {
                k == 0
                    && !water
                    && target_site.shown(fog.as_deref(), me)
                    && poses
                        .get_mut(root)
                        .is_ok_and(|(mut actor, _)| actor.wait_for_impact(projectile.id()))
            });
            projectile.insert((
                effects::projectile(art, missile),
                at,
                Arrow {
                    path,
                    brace,
                    muzzle,
                    target: target_site,
                    water,
                    flip: (shooter.id.0 as u32 ^ strike ^ k) & 1 == 1,
                    landing: (k == 0).then(|| missile.struck(water)),
                },
            ));
            if let Some((reach, height, _)) = release {
                let victim = engine.and_then(|e| e.victim);
                projectile.insert((
                    Visibility::Hidden,
                    SiegeStone {
                        source,
                        engine: visuals.root(shooter.id),
                        reach,
                        height,
                        elapsed: None,
                        victim,
                        visible_at_start: source.shown(fog.as_deref(), me),
                    },
                ));
                if let Some(root) = victim {
                    commands.entity(root).insert(AwaitStone(target_site));
                }
            }
        }
    }
    *seen = now;
    session.naval_fire.clear();
}

/// Where the barrels of an anti-air gun of this tier end that points this
/// way, in world px from its ground point.
fn gun_muzzle(heading: f32, tier: u8) -> Vec2 {
    let (out, up) = GUN_MUZZLES[usize::from(tier >= 4)];
    let end = Vec2::from_angle(heading) * out;
    grid_to_screen(end.x, end.y) + Vec2::Y * up
}

/// The tier whose shots a `unit` of this one sounds like: the guns of any
/// aircraft fire as fast as a machine gunner's.
fn heard_as(unit: UnitType, tier: u8) -> u8 {
    match unit {
        UnitType::Squadron => 4,
        _ => tier,
    }
}

/// How far from what it is meant for a bomb lands that is let go this far to
/// the side of its squadron's middle, in tiles. Each squadron aims a little
/// off in its own way, or the second would hit the very spots of the first.
fn bomb_spread(side: Vec2, squadron: u64) -> Vec2 {
    side * 0.65 + Vec2::from_angle((squadron % 1000) as f32 * 2.4) * 0.5
}

/// Four numbers from 0 to 1 as if drawn by lot, the same for the same two.
fn lots(a: u32, b: u32) -> [f32; 4] {
    let mix = a
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add(b.wrapping_mul(0x85eb_ca6b));
    let mix = (mix ^ (mix >> 15)).wrapping_mul(0xc2b2_ae35);
    let mix = mix ^ (mix >> 13);
    [0, 8, 16, 24].map(|shift| ((mix >> shift) & 0xff) as f32 / 255.0)
}

/// How far from a squadron the `strike`th shell of gun number `gun` bursts, in
/// world px: near enough to look meant for it, and never twice the same.
fn flak_miss(gun: u32, strike: u32) -> Vec2 {
    let [turn, away, ..] = lots(gun, strike);
    let away = 12.0 + 40.0 * away;
    Vec2::from_angle(TAU * turn) * Vec2::new(away, away * 0.7)
}

/// Play `clip`, `size` world px across, on the ground at `grid`, where an
/// aircraft of `owner`'s has come down.
pub(crate) fn play_clip(
    commands: &mut Commands,
    server: &AssetServer,
    (owner, grid): (Option<PlayerId>, Vec2),
    clip: Clip,
    size: f32,
) {
    let (image, at) = (effects::atlas(server), grid_to_screen(grid.x, grid.y));
    let site = Endpoint { grid, owner };
    Budget(0).spawn(commands, &image, site, at, clip, size, 0., false);
}

/// Let go of the `nth` puff of fire and smoke at `at`, in world px, where an
/// aircraft of `owner`'s burns over `grid` or on it. No two look the same,
/// so that many of them make one flame and one trail of smoke.
pub(crate) fn burn(
    commands: &mut Commands,
    server: &AssetServer,
    (owner, grid): (Option<PlayerId>, Vec2),
    at: Vec2,
    size: f32,
    nth: u32,
) {
    let [turn, big, x, y] = lots(nth, 7);
    let at = at + Vec2::new(14.0 * x - 7.0, 8.0 * y - 4.0);
    Budget(0).spawn(
        commands,
        &effects::atlas(server),
        Endpoint { grid, owner },
        at,
        Clip::Burning,
        size * (0.78 + 0.46 * big),
        TAU * turn,
        nth.is_multiple_of(2),
    );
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

/// Pause the missiles and their clips together. Discharge and contact are
/// separate visibility events, even if the same projectile connects them.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fly_arrows(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    selection: Res<SelectionState>,
    fog: Option<Res<FogOfWar>>,
    session: Option<NonSend<SimSession>>,
    mut actors: Query<(&mut CitizenVisual, &Transform), (Without<Arrow>, Without<Effect>)>,
    waiting: Query<(Entity, &AwaitStone)>,
    mut arrows: Query<(
        Entity,
        &mut Arrow,
        &mut Transform,
        &Sprite,
        &mut Visibility,
        Option<&mut SiegeStone>,
    )>,
    mut effects: Query<(Entity, &mut Effect, &mut Sprite, &mut Transform), Without<Arrow>>,
    mut sounds: MessageWriter<WorldSound>,
) {
    let shown = |site: Endpoint| site.shown(fog.as_deref(), selection.active_player);
    let replaced = session.as_ref().is_some_and(|s| !snapshots_advanced(s));
    for (root, victim) in &waiting {
        if replaced || !shown(victim.0) {
            commands.entity(root).despawn();
        }
    }
    let dt = session.as_ref().map_or(time.delta_secs(), |s| {
        effect_step(state.get(), s, time.delta_secs())
    });
    if !replaced && *state.get() != GameState::InGame {
        return;
    }
    let mut budget = Budget(0);
    for (entity, mut effect, mut sprite, place) in &mut effects {
        if !replaced && shown(effect.site) && effect.advance(dt, &mut sprite, place) {
            budget.0 += usize::from(effect.counts());
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (entity, mut shot, mut transform, sprite, mut visibility, stone) in &mut arrows {
        if replaced {
            commands.entity(entity).despawn();
            continue;
        }
        if dt <= 0. {
            continue;
        }
        let shot = &mut *shot;
        let path = &mut shot.path;
        if let Some(site) = shot.muzzle.take().filter(|s| shown(*s)) {
            let angle = path.at(0.).1;
            let size = if path.missile.bursts() { 54. } else { 25. };
            budget.spawn(
                &mut commands,
                &sprite.image,
                site,
                path.from,
                Clip::Flash,
                size,
                angle,
                false,
            );
            budget.spawn(
                &mut commands,
                &sprite.image,
                site,
                path.from + Vec2::from_angle(angle) * size * 0.22,
                Clip::Smoke,
                size * 1.2,
                0.,
                shot.flip,
            );
        }
        let siege = stone.is_some();
        if let Some(mut stone) = stone {
            let Some(before) = stone.elapsed else {
                stone.elapsed = Some(0.);
                continue;
            };
            let age = before + dt;
            stone.elapsed = Some(age);
            // The siege clip opens with ratchet clicks. Its drum and
            // scrape start 190 and 210 ms in (tools/audio/effects.py).
            if before < 0.05 && age >= 0.05 && stone.visible_at_start && shown(stone.source) {
                sounds.write(WorldSound {
                    cue: Cue::Siege,
                    position: path.from,
                });
            }
            if age < siege::RELEASE {
                continue;
            }
            if before < siege::RELEASE {
                // Use the actual feet and row on the first empty pose, even
                // after a shove. Show the stone there for one render frame.
                if let Some((visual, root)) = stone.engine.and_then(|e| actors.get(e).ok()) {
                    path.from = root.translation.truncate()
                        + pouch(visual.displayed_heading(), stone.reach, stone.height);
                }
            } else {
                path.age += dt;
            }
            if path.age >= path.flight {
                if let Some(root) = stone.victim {
                    commands.entity(root).try_remove::<AwaitStone>();
                }
            }
            let point = stone
                .source
                .grid
                .lerp(shot.target.grid, (path.age / path.flight).min(1.));
            *visibility = if fog
                .as_ref()
                .is_none_or(|f| f.at(point.x, point.y) == crate::fog::Knowledge::InSight)
            {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        } else {
            path.age += dt;
        }
        // A rider can travel a full body length during the flight. Keep
        // the original arrival time and follow only a visible, waiting
        // survivor. Bombs keep their spread over the ground.
        if path.missile != Missile::Bomb {
            if let Some((actor, body)) = shot.brace.and_then(|root| actors.get(root).ok()) {
                if let Some(grid) = actor.awaiting(entity) {
                    let site = Endpoint {
                        grid,
                        ..shot.target
                    };
                    if shown(site) {
                        shot.target = site;
                        path.to = body.translation.truncate() + Vec2::Y * STRIKE_HEIGHT;
                    }
                }
            }
        }
        let t = path.age / path.flight;
        if t >= 1.0 {
            commands.entity(entity).despawn();
            let visible = shown(shot.target);
            if let Some((mut actor, _)) = shot.brace.and_then(|root| actors.get_mut(root).ok()) {
                actor.impact(entity, visible);
            }
            if visible {
                if let Some(cue) = shot.landing {
                    sounds.write(WorldSound {
                        cue,
                        position: path.to,
                    });
                }
                let (clip, mut size) = Clip::impact(path.missile, shot.water);
                if siege && !shot.water {
                    // A physically smaller stone still kicks up a broad
                    // cloud of chalk and debris, even over a falling roof.
                    size = size.max(92.);
                }
                budget.spawn(
                    &mut commands,
                    &sprite.image,
                    shot.target,
                    path.to,
                    clip,
                    size,
                    0.,
                    shot.flip,
                );
            }
            continue;
        }
        let (place, angle) = path.at(t);
        transform.translation = place.extend(transform.translation.z);
        if path.missile.points() {
            transform.rotation = Quat::from_rotation_z(angle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sling_stone_leaves_the_pouch_in_the_shown_direction() {
        let right = -std::f32::consts::FRAC_PI_4;
        let left = right + std::f32::consts::PI;
        assert!(barrel(UnitType::Archer, 1, right).distance(Vec2::new(15.77, 46.44)) < 0.02);
        assert!(barrel(UnitType::Archer, 1, left).distance(Vec2::new(-15.77, 56.84)) < 0.02);
        assert_eq!(barrel(UnitType::Archer, 2, right), Vec2::Y * LOOSE_HEIGHT);
    }

    #[test]
    fn signature_fire_starts_at_the_shown_weapon() {
        use shared::SignatureArt::*;
        let right = -std::f32::consts::FRAC_PI_4;
        for (look, tip) in [
            (Longbowman, Vec2::new(23., 37.)),
            (ChuKoNu, Vec2::new(28., 31.25)),
            (Streltsy, Vec2::new(54., 31.75)),
            (TurtleShip, Vec2::new(60., 27.)),
            (LegionGunner, Vec2::new(41.07, 22.245)),
            (Churchill, Vec2::new(51., 25.)),
            (T34, Vec2::new(59., 23.6)),
            (Type63, Vec2::new(28.64, 29.005)),
            (K9, Vec2::new(62.9, 60.3)),
            (Churruca, Vec2::new(54.88, 13.615)),
            (Yamato, Vec2::new(70.62, 17.815)),
        ] {
            assert!(signature_tip(look, right).unwrap().distance(tip) < 0.1);
            let opposite = signature_tip(look, right + std::f32::consts::PI).unwrap();
            assert!((opposite.x + tip.x).abs() < 0.1);
        }
    }

    #[test]
    fn bullets_start_at_the_rifle_carbine_and_machine_gun_muzzles() {
        use shared::UnitType::{Archer, MountedArcher};
        let right = -std::f32::consts::FRAC_PI_4;
        for (unit, tier, reach, up, back) in [
            (Archer, 3, 40.73, 25.11, 31.39),
            (MountedArcher, 3, 33.11, 47.475, 53.705),
            (Archer, 4, 41.07, 22.245, 30.315),
        ] {
            let tip = barrel(unit, tier, right);
            assert!(tip.distance(Vec2::new(reach, up)) < 0.1);
            let opposite = barrel(unit, tier, right + std::f32::consts::PI);
            assert!(opposite.distance(Vec2::new(-reach, back)) < 0.1);
        }
    }

    #[test]
    fn the_bore_and_waterline_follow_the_displayed_heading() {
        let right = -std::f32::consts::FRAC_PI_4;
        let muzzle = barrel(UnitType::Trebuchet, 4, right);
        assert!(muzzle.distance(Vec2::new(60., 55.)) < 0.1);
        for i in 0..16 {
            let heading = TAU * i as f32 / 16.;
            let (gun, contact) = hull(UnitType::HeavyWarship, heading, Vec2::X);
            assert!(contact.y < -12., "splash must stay below deck at {i}");
            assert!(gun.y > contact.y);
        }
    }

    fn replay_battle() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_resource::<SelectionState>()
            .init_resource::<VisualMap>()
            .init_resource::<crate::render::curved_walls::CurvedWallNetwork>()
            .add_message::<WorldSound>()
            .insert_resource(State::new(GameState::InGame))
            .insert_non_send(crate::replay::tests::short_replay());
        app
    }

    #[test]
    fn an_idle_archer_after_a_seek_waits_for_a_real_shot() {
        use crate::dev_capture::scene_piece;
        use shared::{CombatState, WorldSnapshot};

        let mut app = replay_battle();
        let mut systems = Schedule::default();
        systems.add_systems((loose_arrows, fly_arrows).chain());
        let w = app.world_mut();
        let mut frame = |tick, seek, fight: Option<(u32, bool)>, hp| {
            let mut now = WorldSnapshot::new(tick);
            let unit = |id, kind, x| {
                scene_piece(
                    EntityId(id),
                    PlayerId(id as u8),
                    EntityType::Unit(kind),
                    x,
                    0.,
                )
            };
            let mut archer = unit(1, UnitType::Archer, 0.);
            let mut foe = unit(2, UnitType::Infantry, 3.);
            foe.health = Some((hp, 100));
            archer.combat = fight.map(|(strikes, in_range)| CombatState {
                target: foe.id,
                strikes,
                in_range,
            });
            now.entities = vec![archer, foe];
            w.non_send_mut::<SimSession>().show(now, seek);
            systems.run(w);
            let heard = w.resource_mut::<Messages<WorldSound>>().drain().count();
            (heard, w.query::<&Arrow>().iter(w).count())
        };
        // The target is hurt by someone else while the archer is still
        // approaching. Its old count appears, then it steps into range.
        assert_eq!(frame(10, true, None, 100), (0, 0));
        assert_eq!(frame(11, false, None, 100), (0, 0));
        assert_eq!(frame(12, false, Some((7, false)), 90), (0, 0));
        assert_eq!(frame(13, false, Some((7, true)), 90), (0, 0));
        assert_eq!(frame(14, false, Some((8, true)), 80), (1, 1));
        // Reacquiring in range can still be during cooldown.
        assert_eq!(frame(5, true, None, 100), (0, 0));
        assert_eq!(frame(6, false, Some((5, true)), 100), (0, 0));
        // A hit on the first tick after the seek still gets a missile.
        assert_eq!(frame(5, true, None, 100), (0, 0));
        assert_eq!(frame(6, false, Some((6, true)), 90), (1, 1));
        // At the start the count is known, even if healing masks the hit.
        assert_eq!(frame(0, true, None, 100), (0, 0));
        assert_eq!(frame(1, false, Some((1, true)), 100), (1, 1));
    }

    #[test]
    fn replay_keeps_the_flash_flight_and_impact_together_and_seeks_silently() {
        use crate::input::sorties::tests::{airfield, squadron};
        use shared::{AirPhase, CombatState, WorldSnapshot};
        use std::time::Duration;

        let mut app = replay_battle();
        let mut systems = Schedule::default();
        systems.add_systems((loose_arrows, fly_arrows).chain());
        let mut frame = |world: &mut World, ms| {
            world
                .resource_mut::<Time>()
                .advance_by(Duration::from_millis(ms));
            systems.run(world);
            world
                .resource_mut::<Messages<WorldSound>>()
                .drain()
                .map(|s| s.cue)
                .collect::<Vec<_>>()
        };
        let scene = |tick, strikes| {
            let mut gun = airfield(1, 0.);
            gun.entity_type = EntityType::Building(BuildingType::AntiAirGun);
            let mut plane = squadron(2, 3, AirPhase::Raiding);
            plane.owner = Some(PlayerId(2));
            plane.position[0] = 4.;
            gun.combat = Some(CombatState {
                target: plane.id,
                in_range: true,
                strikes,
            });
            let mut now = WorldSnapshot::new(tick);
            now.entities = vec![gun, plane];
            now
        };
        let w = app.world_mut();
        w.non_send_mut::<SimSession>().show(scene(1, 3), true);
        assert!(frame(w, 0).is_empty());
        w.non_send_mut::<SimSession>().show(scene(2, 4), false);
        w.non_send_mut::<SimSession>()
            .watching
            .as_mut()
            .unwrap()
            .speed = 0;
        assert_eq!(frame(w, 40), [Cue::Flak]);
        assert!(frame(w, 40).is_empty());
        let age = |w: &mut World| w.query::<&Arrow>().single(w).unwrap().path.age;
        let has_frame = |w: &mut World, clip: Clip, age| {
            w.query_filtered::<&Sprite, With<Effect>>()
                .iter(w)
                .any(|s| s.rect == clip.frame(age))
        };
        // Half speed. The flash was born at the end of the first frame.
        assert!((age(w) - 0.04).abs() < 1e-5);
        assert!(has_frame(w, Clip::Flash, 0.02));
        for (paused, jump_to, broken) in [
            (true, None, None),
            (false, Some(8), None),
            (false, None, Some(2)),
        ] {
            let mut session = w.non_send_mut::<SimSession>();
            let replay = session.watching.as_mut().unwrap();
            replay.paused = paused;
            replay.jump_to = jump_to;
            replay.broken = broken;
            drop(session);
            assert!(frame(w, 500).is_empty());
            assert!((age(w) - 0.04).abs() < 1e-5);
            assert!(has_frame(w, Clip::Flash, 0.02));
        }
        {
            let mut session = w.non_send_mut::<SimSession>();
            let replay = session.watching.as_mut().unwrap();
            replay.broken = None;
            replay.speed = 2;
        }
        // Double speed. The shot lands at 150 ms of replay time.
        assert_eq!(frame(w, 60), [Cue::Airburst]);
        assert!(has_frame(w, Clip::Flak, 0.));
        w.non_send_mut::<SimSession>().show(scene(3, 5), false);
        assert_eq!(frame(w, 30), [Cue::Flak]);
        assert!(has_frame(w, Clip::Flak, 0.06));
        w.non_send_mut::<SimSession>()
            .watching
            .as_mut()
            .unwrap()
            .paused = true;
        w.non_send_mut::<SimSession>().show(scene(1, 3), true);
        assert!(frame(w, 1000).is_empty());
        assert_eq!(w.query::<&Arrow>().iter(w).count(), 0);
        assert_eq!(w.query::<&Effect>().iter(w).count(), 0);
    }

    #[test]
    fn fog_checks_each_end_and_a_pause_freezes_live_effects() {
        use bevy::ecs::system::RunSystemOnce;
        use std::time::Duration;
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<SelectionState>();
        world.init_resource::<Messages<WorldSound>>();
        world.insert_resource(State::new(GameState::InGame));
        let mut fog = FogOfWar::new(16, default(), default());
        let target = Endpoint {
            grid: Vec2::new(8., 0.),
            owner: Some(PlayerId(2)),
        };
        let source = Endpoint {
            grid: Vec2::new(-8., 0.),
            ..target
        };
        fog.restamp(&[(source.grid, 3.)]);
        world.insert_resource(fog);
        let launch = |world: &mut World, muzzle, target| {
            world.spawn((
                Sprite::default(),
                Arrow {
                    path: Flight::new(Vec2::ZERO, Vec2::X * 12., 1., Missile::Bullet),
                    brace: None,
                    muzzle: Some(muzzle),
                    target,
                    water: false,
                    flip: false,
                    landing: Some(Cue::Hit),
                },
            ));
        };
        let step = |world: &mut World, ms| {
            world
                .resource_mut::<Time>()
                .advance_by(Duration::from_millis(ms));
            world.run_system_once(fly_arrows).unwrap();
            world
                .query::<&Effect>()
                .iter(world)
                .map(|fx| fx.site.grid)
                .collect::<Vec<_>>()
        };
        let heard = |world: &mut World| {
            world
                .resource_mut::<Messages<WorldSound>>()
                .drain()
                .collect::<Vec<_>>()
        };
        launch(&mut world, source, target);
        assert_eq!(step(&mut world, 10), [source.grid; 2]);
        assert!(heard(&mut world).is_empty());
        world.insert_resource(State::new(GameState::Paused));
        assert_eq!(step(&mut world, 1000), [source.grid; 2]);
        assert!(heard(&mut world).is_empty());
        assert_eq!(world.query::<&Arrow>().iter(&world).count(), 1);
        world.insert_resource(State::new(GameState::InGame));
        world.resource_mut::<FogOfWar>().restamp(&[]);
        assert!(step(&mut world, 200).is_empty());
        assert!(heard(&mut world).is_empty());
        launch(&mut world, source, target);
        assert!(step(&mut world, 10).is_empty());
        assert!(heard(&mut world).is_empty());
        world
            .resource_mut::<FogOfWar>()
            .restamp(&[(target.grid, 3.)]);
        assert_eq!(step(&mut world, 200), [target.grid]);
        let hit = heard(&mut world);
        assert_eq!(hit.len(), 1);
        assert!(matches!(hit[0].cue, Cue::Hit));
        assert!(hit[0].position.distance(Vec2::X * 12.) < 1e-3);
        assert!(step(&mut world, 400).is_empty());
        assert!(heard(&mut world).is_empty());
        assert_eq!(world.query::<&Arrow>().iter(&world).count(), 0);
    }

    #[test]
    fn each_shot_has_one_voice_for_the_loose_and_one_for_the_strike() {
        use Missile::*;
        let shell = Shell {
            radius: 3.,
            lobbed: true,
        };
        for (missile, tier, cue) in [
            (Sling, 1, Cue::Sling),
            (Arrow, 2, Cue::Bow),
            (Stone(4.), 1, Cue::Siege),
            (shell, 2, Cue::Cannon),
            (shell, 3, Cue::Cannon),
            (shell, 4, Cue::Gun),
            (Bullet, 3, Cue::Shot),
            (Bullet, 4, Cue::Burst),
            (Flak, 3, Cue::Flak),
            (Bomb, 2, Cue::BombFalls),
        ] {
            assert_eq!(missile.loosed(tier), cue, "{missile:?} of tier {tier}");
        }
        assert_eq!(Arrow.struck(false), Cue::Hit);
        assert_eq!(Sling.struck(true), Cue::Hit);
        assert_eq!(Bullet.struck(true), Cue::Bullet);
        assert_eq!(Stone(6.).struck(false), Cue::StoneHit);
        assert_eq!(shell.struck(false), Cue::Blast);
        assert_eq!(Stone(6.).struck(true), Cue::Splash);
        assert_eq!(shell.struck(true), Cue::Splash);
        // A biplane has machine guns before the infantry does.
        assert_eq!(Bullet.loosed(heard_as(UnitType::Squadron, 1)), Cue::Burst);
        assert_eq!(Bullet.loosed(heard_as(UnitType::Archer, 3)), Cue::Shot);
        assert_eq!(Flak.struck(false), Cue::Airburst);
        assert_eq!(Bomb.struck(false), Cue::Bomb);
        assert_eq!(Bomb.struck(true), Cue::Splash);
    }

    #[test]
    fn a_tank_fires_flat_shells() {
        let tank = Missile::of(UnitType::Cavalry, 4);
        assert!(matches!(tank, Missile::Shell { lobbed: false, .. }));
        assert_eq!(tank.struck(false), Cue::Blast);
    }

    #[test]
    fn a_ship_fires_flak_at_aircraft_and_shells_at_the_rest() {
        let destroyer = Missile::of(UnitType::Warship, 4);
        assert_eq!(destroyer.between(false, true), Missile::Flak);
        assert_eq!(destroyer.between(false, false), destroyer);
        // A squadron's guns are for others in the air, a soldier's rifle for
        // either.
        let squadron = Missile::of(UnitType::Squadron, 2);
        assert_eq!(squadron.between(true, true), squadron);
        assert_eq!(squadron.between(true, false), Missile::Bomb);
        let rifle = Missile::of(UnitType::Archer, 3);
        assert_eq!(rifle.between(false, true), rifle);
    }

    #[test]
    fn a_gun_fires_the_way_it_points_and_its_shells_burst_all_round() {
        for tier in [3, 4] {
            for turn in 0..8 {
                let heading = turn as f32 * std::f32::consts::FRAC_PI_4;
                let off = gun_muzzle(heading, tier) - gun_muzzle(heading + 3.1416, tier);
                let way = Vec2::from_angle(heading);
                let ahead = grid_to_screen(way.x, way.y);
                assert!(off.normalize().distance(ahead.normalize()) < 1e-3);
            }
        }
        // No two alike, and on every side of what they are meant for.
        let bursts: Vec<Vec2> = (0..24).map(|strike| flak_miss(7, strike)).collect();
        for (i, burst) in bursts.iter().enumerate() {
            assert!(burst.length() > 7.0 && burst.length() < 53.0, "{burst}");
            assert!(bursts[..i].iter().all(|other| other.distance(*burst) > 0.1));
        }
        for side in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
            assert!(bursts.iter().any(|burst| burst.dot(side) > 5.0), "{side}");
        }
        assert_ne!(flak_miss(7, 1), flak_miss(8, 1));
    }

    #[test]
    fn the_smoke_of_burning_planes_rises_and_leaves_room_for_the_battle() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<SelectionState>();
        world.init_resource::<Messages<WorldSound>>();
        world.insert_resource(State::new(GameState::InGame));
        // What twenty of them trail, and a shell about to land.
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>();
        let server = app.world().resource::<AssetServer>().clone();
        for nth in 0..600 {
            let site = (Some(PlayerId(2)), Vec2::ZERO);
            burn(&mut world.commands(), &server, site, Vec2::ZERO, 50., nth);
        }
        world.flush();
        let shell = Missile::Shell {
            radius: 3.,
            lobbed: false,
        };
        world.spawn((
            Sprite::default(),
            Arrow {
                path: Flight::new(Vec2::ZERO, Vec2::X, 1., shell),
                brace: None,
                muzzle: None,
                target: Endpoint {
                    grid: Vec2::ZERO,
                    owner: None,
                },
                water: false,
                flip: false,
                landing: None,
            },
        ));
        let puffs = |world: &mut World| {
            let mut puffs = world.query::<(&Effect, &Transform, &Sprite)>();
            let puffs = puffs.iter(world).filter(|(puff, ..)| !puff.counts());
            let look = |(_, at, sprite): (_, &Transform, &Sprite)| {
                let size = sprite.custom_size.map(|size| size * at.scale.xy().abs());
                (at.translation.xy(), at.rotation, size)
            };
            puffs.map(look).collect::<Vec<_>>()
        };
        let before = puffs(&mut world);
        assert_eq!(before.len(), 600);
        for (i, (at, turn, size)) in before.iter().enumerate() {
            // Each near its place, and none like the one before it.
            assert!(at.length() < 8.1, "{at}");
            let size = size.unwrap().x;
            assert!((39.0..62.1).contains(&size), "{size}");
            assert!(i == 0 || (before[i - 1].0, before[i - 1].1) != (*at, *turn));
        }
        world
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(500));
        world.run_system_once(fly_arrows).unwrap();
        for ((now, ..), (was, ..)) in puffs(&mut world).iter().zip(&before) {
            assert_eq!((*now - *was).round(), Vec2::new(4., 16.));
        }
        let mut clips = world.query::<&Effect>();
        assert_eq!(clips.iter(&world).filter(|clip| clip.counts()).count(), 1);
    }

    #[test]
    fn the_puffs_of_a_fire_are_drawn_together_the_new_over_the_old() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<SelectionState>();
        world.init_resource::<Messages<WorldSound>>();
        world.insert_resource(State::new(GameState::InGame));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>();
        let server = app.world().resource::<AssetServer>().clone();
        // Two squadrons coming down, for two seconds.
        for frame in 0..120 {
            let site = (Some(PlayerId(2)), Vec2::ZERO);
            for nth in 0..2 {
                let nth = frame * 2 + nth;
                let size = 40. + (nth % 20) as f32;
                burn(&mut world.commands(), &server, site, Vec2::ZERO, size, nth);
            }
            world.flush();
            world
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_millis(16));
            world.run_system_once(fly_arrows).unwrap();
        }
        let mut puffs = world.query_filtered::<(&Transform, &Sprite), With<Effect>>();
        let mut puffs: Vec<_> = puffs.iter(&world).collect();
        assert!(puffs.len() > 180, "{}", puffs.len());
        // As the engine draws them: in the order of their depths, and what
        // is alike and next to each other in one go.
        puffs.sort_by(|a, b| a.0.translation.z.total_cmp(&b.0.translation.z));
        let new = puffs.windows(2).filter(|two| two[0].1 != two[1].1).count();
        assert!(new < 24, "{} draws for {} puffs", new + 1, puffs.len());
        let first = |puff: &(&Transform, &Sprite)| puff.1.rect.unwrap().min.x;
        assert!(first(&puffs[0]) > first(&puffs[puffs.len() - 1]));
        assert!(puffs[0].0.translation.z > Missile::Bomb.layer());
    }

    #[test]
    fn squadrons_one_behind_the_other_hit_different_spots() {
        let sides = crate::aircraft::FORMATION;
        let spots: Vec<Vec2> = (2301..2307)
            .flat_map(|squadron| sides.map(|side| bomb_spread(side, squadron)))
            .collect();
        for (i, spot) in spots.iter().enumerate() {
            // On what they are meant for, or right beside it.
            assert!(spot.length() < 1.6, "{spot}");
            assert!(spots[..i].iter().all(|other| other.distance(*spot) > 0.05));
        }
        // Nor are they seen in front of the first ones' fire, as arrows are.
        assert!(Missile::Bomb.layer() < Clip::Blast.layer());
        assert!(Missile::Bomb.layer() > layers::AIRCRAFT);
        assert!(Missile::Arrow.layer() > Clip::Blast.layer());
    }

    #[test]
    fn an_arrow_arcs_from_shooter_to_target() {
        let arrow = Flight::new(Vec2::ZERO, Vec2::new(100.0, 0.0), 5.0, Missile::Arrow);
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
    fn siege_pouches_use_the_attack_row_and_the_rigs_stone_radius() {
        use UnitType::{Catapult, HeavyWarship, Trebuchet};
        for (unit, tier, expected, radius) in [
            (Catapult, 1, Vec2::new(-1.1314, 40.892), 3.847),
            (Trebuchet, 1, Vec2::new(-2.1677, 57.629), 3.847),
            (Trebuchet, 2, Vec2::new(-15.3503, 110.570), 4.616),
        ] {
            let (reach, height, _) = siege::release(unit, tier).unwrap();
            let heading = -TAU / 8.;
            assert!(pouch(heading + 0.1, reach, height).distance(expected) < 0.01);
            let shot = Missile::of(unit, tier);
            assert_eq!(shot, Missile::Stone(radius));
            let sprite = effects::projectile(&default(), shot);
            // The stone in combat.png occupies 86% of the cell's width.
            assert!((sprite.custom_size.unwrap().x * 0.43 - radius).abs() < 0.06);
        }
        for (unit, tier) in [
            (Catapult, 0),
            (Catapult, 2),
            (Trebuchet, 3),
            (HeavyWarship, 1),
        ] {
            assert!(siege::release(unit, tier).is_none());
        }
        assert!(matches!(Missile::of(Trebuchet, 0), Missile::Stone(_)));
    }

    #[test]
    fn siege_engines_lob_stones_and_give_way_to_guns() {
        assert_eq!(Missile::of(UnitType::Archer, 2), Missile::Arrow);
        // A slinger slings a stone, flown like an arrow, that raises no
        // dust; the bombard fires its ball flat, with a burst of smoke.
        assert_eq!(Missile::of(UnitType::Archer, 1), Missile::Sling);
        assert!(!Missile::Sling.bursts());
        assert!(matches!(
            Missile::of(UnitType::Catapult, 2),
            Missile::Shell { lobbed: false, .. }
        ));
        assert!(matches!(
            Missile::of(UnitType::Catapult, 1),
            Missile::Stone(_)
        ));
        assert!(matches!(
            Missile::of(UnitType::Trebuchet, 2),
            Missile::Stone(_)
        ));
        let to = Vec2::new(100.0, 0.0);
        let arrow = Flight::new(Vec2::ZERO, to, 5.0, Missile::Arrow);
        let stone = Flight::new(Vec2::ZERO, to, 5.0, Missile::of(UnitType::Catapult, 1));
        assert!(stone.arc() > arrow.arc());
        let (end, _) = stone.at(1.0);
        assert!(end.distance(to) < 0.01);
    }

    #[test]
    fn from_the_industrial_tier_on_they_shoot_with_guns() {
        use UnitType::*;
        for unit in [Archer, MountedArcher] {
            assert_eq!(Missile::of(unit, FIREARMS_TIER - 1), Missile::Arrow);
            assert_eq!(Missile::of(unit, FIREARMS_TIER), Missile::Bullet);
            assert_eq!(Missile::of(unit, FIREARMS_TIER + 1), Missile::Bullet);
        }
        for unit in [Catapult, Trebuchet] {
            assert!(matches!(
                Missile::of(unit, FIREARMS_TIER),
                Missile::Shell { lobbed: true, .. }
            ));
        }
        assert_eq!(Missile::of(Warship, 2), Missile::Arrow);
        assert!(matches!(
            Missile::of(Warship, FIREARMS_TIER),
            Missile::Shell { lobbed: false, .. }
        ));
        // A heavy warship throws a stone until it has guns, then a larger
        // shell than a galley's, still flat.
        assert!(matches!(
            Missile::of(HeavyWarship, 1),
            Missile::Stone(radius) if radius > 4.5
        ));
        assert!(matches!(Missile::of(HeavyWarship, 2), Missile::Stone(_)));
        let Missile::Shell {
            radius: heavy,
            lobbed: false,
        } = Missile::of(HeavyWarship, FIREARMS_TIER)
        else {
            panic!("a heavy warship's gun");
        };
        let Missile::Shell {
            radius: light,
            lobbed: false,
        } = Missile::of(Warship, FIREARMS_TIER)
        else {
            panic!("a warship's gun");
        };
        assert!(heavy > light);
        assert!(matches!(
            Missile::of(HeavyWarship, FIREARMS_TIER + 1),
            Missile::Shell { lobbed: false, .. }
        ));
        // A castle shoots with its owner's era.
        assert_eq!(Missile::of_building(2), Missile::Arrow);
        assert_eq!(Missile::of_building(FIREARMS_TIER), Missile::Bullet);

        // A bullet is quicker and flatter than an arrow; a gun's shell is
        // lobbed like a stone, a ship's flies flatter.
        let to = Vec2::new(200.0, 0.0);
        let shot = |missile| Flight::new(Vec2::ZERO, to, 10.0, missile);
        let (arrow, bullet) = (shot(Missile::Arrow), shot(Missile::Bullet));
        assert!(bullet.flight < arrow.flight && bullet.arc() < arrow.arc());
        let lobbed = shot(Missile::of(Catapult, FIREARMS_TIER));
        let flat = shot(Missile::of(Warship, FIREARMS_TIER));
        let heavy = shot(Missile::of(HeavyWarship, FIREARMS_TIER));
        assert!(lobbed.arc() > flat.arc() && flat.arc() > bullet.arc());
        assert!((heavy.flight - flat.flight).abs() < 1e-4);
        assert!(heavy.arc() < lobbed.arc());
        assert!(lobbed.missile.bursts() && flat.missile.bursts() && heavy.missile.bursts());
        assert!(!bullet.missile.bursts());
        let stone = shot(Missile::of(HeavyWarship, 2));
        let arrow = shot(Missile::of(Warship, 2));
        assert!(stone.flight > arrow.flight && stone.arc() > arrow.arc());
        assert!(stone.missile.bursts() && !arrow.missile.bursts());
    }
}
