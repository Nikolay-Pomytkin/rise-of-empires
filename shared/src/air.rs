//! Aircraft: the rules the sim flies by and the client shows, and what a
//! snapshot says of a squadron and its base.
//!
//! A squadron ([`UnitType::Squadron`]) lives at a base of its owner's with
//! room for it, and is never ordered by itself: the base is told to raid a
//! place or to keep one covered ([`crate::GameCommand::Raid`],
//! [`crate::GameCommand::Cover`]). A base is named by its [`EntityId`] and
//! nothing here takes it for a building, so a ship can be one: squadrons fly
//! home to wherever their base has got to.
//!
//! The sim runs [`raid_target`], so it uses only deterministic float
//! arithmetic (`+ - * /`, `sqrt`, comparisons).

use serde::{Deserialize, Serialize};

use crate::{BuildingType, EntityId, EntityType, StateHasher, UnitType};

/// How far from the place it was sent to a raid looks for something to
/// bomb, in tiles.
pub const RAID_SPREAD: f32 = 8.0;
/// Bombs never bring a finished city below this share of its hit points, in
/// percent. A city goes to whoever struck it last once it has none left, and
/// only soldiers and engines may take one.
pub const CITY_FLOOR_PERCENT: u32 = 25;
/// Once raiders are this near what they are after, in tiles, its owner is
/// warned, and squadrons that guard it go up to meet them.
pub const RAID_WARNING: f32 = 60.0;
/// Squadrons at home go up by themselves against a raid on anything of their
/// owner's within this of their base, in tiles.
pub const GUARD_RADIUS: f32 = 40.0;
/// Squadrons covering a place fight whatever enemy aircraft comes within
/// this of it, and go to meet a raid on anything of their owner's as near,
/// in tiles.
pub const COVER_RADIUS: f32 = 20.0;
/// With no base left to land at, a squadron circles this long, in seconds,
/// for one to have room for it, and then is lost.
pub const DITCH_SECONDS: u32 = 20;

/// The least hit points bombs leave a finished city of `max`.
pub fn city_floor(max: u32) -> u32 {
    (u64::from(max) * u64::from(CITY_FLOOR_PERCENT) / 100) as u32
}

/// Something a raid could bomb.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaidMark {
    pub id: EntityId,
    pub x: f32,
    pub z: f32,
    /// From its centre to its edge, in tiles: half a building's side.
    pub half: f32,
    /// Whether bombs are made for it (a building, a ship, a siege engine),
    /// rather than doing it little harm (a soldier).
    pub prime: bool,
}

/// What a raid may bomb, as [`RaidMark::of`] looks at it: whatever a sim
/// entity and a snapshot's both say.
#[derive(Debug, Clone, Copy)]
pub struct RaidThing {
    pub id: EntityId,
    pub kind: EntityType,
    pub x: f32,
    pub z: f32,
    /// A building's side, in tiles.
    pub footprint: u32,
    /// A building that is no longer a foundation.
    pub finished: bool,
    /// Hit points left, and the most it can have.
    pub health: (u32, u32),
}

impl RaidMark {
    /// `thing` as a raid sees it. `None` for what bombs can do nothing to:
    /// a finished wonder, or a city already as low as they bring one.
    /// `percent` is how much of a bomb's attack a unit type takes
    /// (`bonus_vs` and `vs_units` in units.roe).
    pub fn of(thing: RaidThing, percent: impl Fn(UnitType) -> u32) -> Option<Self> {
        let (half, prime) = match thing.kind {
            EntityType::Building(kind) => {
                let spared = thing.finished
                    && (kind.is_wonder()
                        || (kind == BuildingType::TownCenter
                            && thing.health.0 <= city_floor(thing.health.1)));
                if spared {
                    return None;
                }
                (thing.footprint as f32 / 2.0, true)
            }
            EntityType::Unit(unit) => (0.0, percent(unit) >= 100),
            EntityType::ResourceNode(_) => return None,
        };
        Some(Self {
            id: thing.id,
            x: thing.x,
            z: thing.z,
            half,
            prime,
        })
    }

    /// From (x, z) to its edge, in tiles.
    fn distance(&self, x: f32, z: f32) -> f32 {
        let dx = ((x - self.x).abs() - self.half).max(0.0);
        let dz = ((z - self.z).abs() - self.half).max(0.0);
        (dx * dx + dz * dz).sqrt()
    }
}

/// What a raid sent to `place` bombs, out of the enemy's `marks`: of those
/// within [`RAID_SPREAD`], the nearest building, ship or siege engine, or
/// with none of those the nearest unit of any other kind (the lower id on a
/// tie). `None` if there is nothing there to bomb.
pub fn raid_target(
    place: (f32, f32),
    marks: impl IntoIterator<Item = RaidMark>,
) -> Option<RaidMark> {
    let mut best: Option<(bool, f32, RaidMark)> = None;
    for mark in marks {
        let away = mark.distance(place.0, place.1);
        if away > RAID_SPREAD {
            continue;
        }
        let better = best.is_none_or(|(prime, nearest, held)| {
            prime
                .cmp(&mark.prime)
                .then(away.total_cmp(&nearest))
                .then(mark.id.cmp(&held.id))
                .is_lt()
        });
        if better {
            best = Some((mark.prime, away, mark));
        }
    }
    best.map(|(.., mark)| mark)
}

/// What a squadron is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AirPhase {
    /// At its base, armed and fuelled.
    Ready,
    /// At its base after a flight, being armed, fuelled and mended.
    Rearming,
    /// On its way to bomb something.
    Raiding,
    /// On its way to a place it covers, or circling over it.
    Covering,
    /// Up from its base to meet a raid.
    Intercepting,
    /// Flying home, or with no base left, circling for one.
    Returning,
}

impl AirPhase {
    /// Whether it is off the ground.
    pub fn airborne(self) -> bool {
        !matches!(self, AirPhase::Ready | AirPhase::Rearming)
    }
}

/// A squadron, as a snapshot shows it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AirState {
    /// Where it lives and lands: an air base of its owner's. `None` while
    /// its old one is lost and no other has room for it.
    pub base: Option<EntityId>,
    pub phase: AirPhase,
    /// What it is after: what it is to bomb, or the squadron it is fighting.
    pub target: Option<EntityId>,
    /// Where it was sent to raid or cover, while in the air for that.
    pub place: Option<[f32; 2]>,
    /// The way it flies: a unit vector on the grid.
    pub heading: [f32; 2],
    /// Ticks until it is ready again (rearming), or until it turns for home
    /// (covering) or is lost (with no base); 0 for anything else.
    pub ticks_left: u32,
    /// Carrying bombs.
    pub laden: bool,
}

impl AirState {
    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        h.option(self.base, |h, base| h.u64(base.0));
        h.u8(self.phase as u8);
        h.option(self.target, |h, target| h.u64(target.0));
        h.option(self.place, |h, [x, z]| {
            h.f32(x);
            h.f32(z);
        });
        h.f32(self.heading[0]);
        h.f32(self.heading[1]);
        h.u32(self.ticks_left);
        h.bool(self.laden);
    }
}

/// An air base, as a snapshot shows it: a finished airfield. Its squadrons
/// are those whose [`AirState::base`] it is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AirBaseState {
    /// How many squadrons it has room for, at home or in the air.
    pub squadrons: u32,
    /// The place it keeps covered, if it was told to.
    pub cover: Option<[f32; 2]>,
}

impl AirBaseState {
    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        h.u32(self.squadrons);
        h.option(self.cover, |h, [x, z]| {
            h.f32(x);
            h.f32(z);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(id: u64, kind: EntityType, x: f32, z: f32) -> RaidThing {
        RaidThing {
            id: EntityId(id),
            kind,
            x,
            z,
            footprint: 3,
            finished: true,
            health: (900, 900),
        }
    }

    /// Bombs are made for ships and engines, not soldiers.
    fn percent(unit: UnitType) -> u32 {
        match unit {
            UnitType::Warship | UnitType::Catapult => 100,
            _ => 15,
        }
    }

    fn hit(place: (f32, f32), things: &[RaidThing]) -> Option<u64> {
        raid_target(
            place,
            things.iter().filter_map(|t| RaidMark::of(*t, percent)),
        )
        .map(|mark| mark.id.0)
    }

    #[test]
    fn a_raid_bombs_the_nearest_building_ship_or_engine() {
        let well = thing(1, EntityType::Building(BuildingType::OilWell), 6.0, 0.0);
        let engine = thing(2, EntityType::Unit(UnitType::Catapult), 0.0, 5.0);
        let soldier = thing(3, EntityType::Unit(UnitType::Infantry), 0.5, 0.0);
        // The well's edge is 4.5 away and the engine 5; the soldier under
        // the pointer is passed over.
        assert_eq!(hit((0.0, 0.0), &[well, engine, soldier]), Some(1));
        assert_eq!(hit((0.0, 1.0), &[well, engine, soldier]), Some(2));
        // With nothing better there, the soldier.
        assert_eq!(hit((0.0, 0.0), &[soldier]), Some(3));
        // Too far from the place, whatever it is.
        assert_eq!(hit((0.0, 0.0), &[]), None);
        let far = thing(4, EntityType::Unit(UnitType::Warship), 0.0, 8.5);
        assert_eq!(hit((0.0, 0.0), &[far]), None);
        assert_eq!(hit((0.0, 0.5), &[far]), Some(4));
        // Two as near: the lower id.
        let twin = thing(9, EntityType::Building(BuildingType::OilWell), -6.0, 0.0);
        assert_eq!(hit((0.0, 0.0), &[twin, well]), Some(1));
    }

    #[test]
    fn wonders_and_beaten_cities_are_spared() {
        let mut wonder = thing(1, EntityType::Building(BuildingType::Colossus), 0.0, 0.0);
        assert_eq!(hit((0.0, 0.0), &[wonder]), None);
        // A wonder still going up can be bombed.
        wonder.finished = false;
        assert_eq!(hit((0.0, 0.0), &[wonder]), Some(1));

        let mut city = thing(2, EntityType::Building(BuildingType::TownCenter), 0.0, 0.0);
        city.health = (601, 2400);
        assert_eq!(hit((0.0, 0.0), &[city]), Some(2));
        city.health = (600, 2400);
        assert_eq!(city_floor(2400), 600);
        assert_eq!(hit((0.0, 0.0), &[city]), None);
        // As a foundation it is any other building.
        city.finished = false;
        assert_eq!(hit((0.0, 0.0), &[city]), Some(2));
    }
}
