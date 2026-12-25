//! Aircraft: squadrons, the bases they fly from, and what brings them down.
//!
//! - A squadron ([`Squadron`]) lives at a base ([`AirBase`]) with room for
//!   it: an airfield. On the ground it is [`Inside`] its base, out of sight
//!   and out of harm's way, and is lost with it, whether that is destroyed or
//!   captured: nobody gets their hands on an enemy's aircraft. In the air it
//!   is [`Airborne`], with a berth kept for it at home.
//! - Orders go to the base, never to a squadron ([`AirOrders`]): raid a
//!   place, keep one covered, stand down.
//! - [`flight_system`] flies them: off the ground, burning oil; to the place
//!   and back, wherever their base has got to; and down again to rearm.
//!   Squadrons at home go up by themselves to meet a raid. One whose base is
//!   lost makes for the nearest other with room, and with none is lost in
//!   the end.
//! - [`air_combat_system`]: guns, riflemen and other squadrons shoot at those
//!   in the air, and raiders drop their bombs. The ground's own fighting
//!   (`combat_system`) never sees an aircraft.
//!
//! Nothing here takes a base for a building, or for something that stays
//! put: anything with an [`AirBase`] and room by its definition ([`berths`])
//! will do. Everything goes in id order.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use shared::{EntityId, EntityType, PlayerId, RaidMark, RaidThing, ResourceBundle};

use crate::components::*;
use crate::data::{FlightDef, GameData, UnitDef};
use crate::systems::Exploration;
use crate::world::SimWorld;

mod fire;
mod flight;

pub use fire::air_combat_system;
pub use flight::flight_system;

/// Ticks between one squadron taking off and the next of those sent
/// together.
pub const TAKE_OFF_GAP: u32 = 4;
/// Of its most, in thousandths a second, what a base's crews mend a squadron
/// on the ground by (at least one hit point).
pub const MEND_PER_MILLE_PER_SECOND: u32 = 15;

/// How many squadrons something has room for as their base.
pub fn berths(data: &GameData, building: Option<&Building>) -> u32 {
    building
        .and_then(|building| data.building_defs.for_type(building.building_type))
        .map_or(0, |def| def.squadrons)
}

/// Hit points a second a base mends a squadron of `max` by.
pub fn mend_per_second(max: u32) -> u32 {
    (max * MEND_PER_MILLE_PER_SECOND / 1000).max(1)
}

/// A squadron's definition at its tier, and how it flies.
fn flying<'a>(data: &'a GameData, unit: &Unit) -> Option<(&'a UnitDef, FlightDef)> {
    let def = data.unit_defs.for_tier(unit.unit_type, unit.tier)?;
    Some((def, def.flight?))
}

/// What a flight costs as it takes off.
fn oil_for(flight: &FlightDef) -> ResourceBundle {
    ResourceBundle {
        oil: flight.oil,
        ..ResourceBundle::ZERO
    }
}

/// Everything a raid could be sent against, on the ground or the water.
type Things<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        &'static Health,
        Option<&'static Unit>,
        Option<&'static Building>,
        Has<UnderConstruction>,
    ),
    (Without<Inside>, Without<Squadron>),
>;

/// One of [`Things`].
type Thing<'a> = (
    &'a SimEntity,
    &'a Owner,
    &'a SimPosition,
    &'a Health,
    Option<&'a Unit>,
    Option<&'a Building>,
    bool,
);

/// `thing` as a raid of `player`'s squadrons (of `def`) sees it. `None` if
/// it is nothing of a rival's that bombs can hurt.
fn mark_of(thing: Thing, player: PlayerId, def: &UnitDef) -> Option<RaidMark> {
    let (sim, owner, at, health, unit, building, site) = thing;
    if owner.player_id == player || owner.is_neutral() || health.is_dead() {
        return None;
    }
    let (kind, footprint) = match (unit, building) {
        (Some(unit), _) => (EntityType::Unit(unit.unit_type), 0),
        (None, Some(b)) => (EntityType::Building(b.building_type), b.footprint),
        (None, None) => return None,
    };
    RaidMark::of(
        RaidThing {
            id: sim.id,
            kind,
            x: at.x,
            z: at.z,
            footprint,
            finished: !site,
            health: (health.current, health.max),
        },
        |unit| def.percent_vs(unit),
    )
}

/// What a raid of `player`'s squadrons (of `def`) sent to `place` bombs.
fn target_near(
    things: &Things,
    player: PlayerId,
    def: &UnitDef,
    place: (f32, f32),
) -> Option<RaidMark> {
    shared::raid_target(
        place,
        things
            .iter()
            .filter_map(|thing| mark_of(thing, player, def)),
    )
}

/// The orders players give their air bases, for `process_commands`.
#[derive(SystemParam)]
pub struct AirOrders<'w, 's> {
    bases: Query<
        'w,
        's,
        (
            &'static Owner,
            &'static SimPosition,
            &'static mut AirBase,
            Has<UnderConstruction>,
            Has<Assimilating>,
        ),
    >,
    squadrons: Query<
        'w,
        's,
        (
            Entity,
            &'static SimEntity,
            &'static Owner,
            &'static Unit,
            &'static mut Squadron,
            Has<Airborne>,
        ),
    >,
    things: Things<'w, 's>,
    seen: Res<'w, Exploration>,
}

impl AirOrders<'_, '_> {
    /// How many squadrons call `base` home, on the ground there or not.
    pub fn housed(&self, base: EntityId) -> u32 {
        self.squadrons
            .iter()
            .filter(|(.., squadron, _)| squadron.base == Some(base))
            .count() as u32
    }

    /// Where `player`'s base `id` is, if squadrons can fly from it now.
    fn base_at(&self, world: &SimWorld, player: PlayerId, id: EntityId) -> Option<(f32, f32)> {
        let (owner, at, _, site, settling) = self.bases.get(world.get_bevy_entity(id)?).ok()?;
        (owner.player_id == player && !site && !settling).then_some((at.x, at.z))
    }

    /// The squadrons of `player`'s whose home is `base`, in id order.
    fn of(&self, player: PlayerId, base: EntityId) -> Vec<Entity> {
        let mut theirs: Vec<(EntityId, Entity)> = self
            .squadrons
            .iter()
            .filter(|(_, _, owner, _, squadron, _)| {
                owner.player_id == player && squadron.base == Some(base)
            })
            .map(|(entity, sim, ..)| (sim.id, entity))
            .collect();
        theirs.sort_by_key(|(id, _)| *id);
        theirs.into_iter().map(|(_, entity)| entity).collect()
    }

    /// `GameCommand::Raid`. `place` is on the map.
    pub(crate) fn raid(
        &mut self,
        world: &SimWorld,
        data: &GameData,
        player: PlayerId,
        bases: &[EntityId],
        place: (f32, f32),
        most: Option<u32>,
    ) {
        // Nobody bombs what they have never seen.
        if !self.seen.has_seen(player, place.0, place.1) {
            return;
        }
        // The nearest base's squadrons first (the lower id on a tie).
        let mut from: Vec<(f32, EntityId)> = bases
            .iter()
            .filter_map(|&id| {
                let at = self.base_at(world, player, id)?;
                Some((shared::distance(at.0, at.1, place.0, place.1), id))
            })
            .collect();
        from.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        from.dedup_by_key(|(_, id)| *id);

        // What they make for, worked out for the first to go. There may be
        // nothing there that they know of, or at all: they go and look, or
        // staying at home would tell their owner what the fog hides.
        let mut target: Option<Option<EntityId>> = None;
        let mut left = most.unwrap_or(u32::MAX);
        for (away, base) in from {
            let mut hold = 0;
            for entity in self.of(player, base) {
                let Ok((.., unit, squadron, airborne)) = self.squadrons.get(entity) else {
                    continue;
                };
                let Some((def, flight)) = flying(data, unit) else {
                    continue;
                };
                if left == 0 || airborne || !squadron.ready() || away > flight.reach {
                    continue;
                }
                let target = *target.get_or_insert_with(|| {
                    target_near(&self.things, player, def, place).map(|mark| mark.id)
                });
                if let Ok((.., mut squadron, _)) = self.squadrons.get_mut(entity) {
                    squadron.mission = Mission::Raid { place, target };
                    squadron.hold = hold;
                    hold += TAKE_OFF_GAP;
                    left -= 1;
                }
            }
        }
    }

    /// `GameCommand::Cover`: from now on, the bases with `place` in reach
    /// keep it covered, and what they have up covering another goes there.
    pub(crate) fn cover(
        &mut self,
        world: &SimWorld,
        data: &GameData,
        player: PlayerId,
        (bases, tier): (&[EntityId], u8),
        place: (f32, f32),
    ) {
        let reach = data
            .unit_defs
            .for_tier(shared::UnitType::Squadron, tier)
            .and_then(|def| def.flight)
            .map_or(0.0, |flight| flight.reach);
        for &id in bases {
            let near = self
                .base_at(world, player, id)
                .is_some_and(|at| shared::distance(at.0, at.1, place.0, place.1) <= reach);
            if !near {
                continue;
            }
            if let Some((.., mut base, _, _)) = world
                .get_bevy_entity(id)
                .and_then(|entity| self.bases.get_mut(entity).ok())
            {
                base.cover = Some(place);
            }
            for entity in self.of(player, id) {
                if let Ok((.., mut squadron, _)) = self.squadrons.get_mut(entity) {
                    if matches!(squadron.mission, Mission::Cover { .. }) {
                        squadron.mission = Mission::Cover { place };
                    }
                }
            }
        }
    }

    /// `GameCommand::Stop` for any of `ids` that are the player's bases:
    /// nowhere is covered, and everyone in the air comes home.
    pub(crate) fn stand_down(&mut self, world: &SimWorld, player: PlayerId, ids: &[EntityId]) {
        for &id in ids {
            let Some((owner, _, mut base, ..)) = world
                .get_bevy_entity(id)
                .and_then(|entity| self.bases.get_mut(entity).ok())
            else {
                continue;
            };
            if owner.player_id != player {
                continue;
            }
            base.cover = None;
            for entity in self.of(player, id) {
                let Ok((.., mut squadron, airborne)) = self.squadrons.get_mut(entity) else {
                    continue;
                };
                squadron.mission = if airborne {
                    Mission::Return
                } else {
                    Mission::None
                };
                squadron.hold = 0;
                squadron.foe = None;
            }
        }
    }
}
