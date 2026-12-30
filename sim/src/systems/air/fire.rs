//! Fighting in the air: guns, riflemen and squadrons shoot at squadrons in
//! flight, and raiders bomb what they were sent to.

use bevy_ecs::prelude::*;
use shared::{EntityId, PlayerId};

use super::flying;
use crate::components::*;
use crate::data::{GameData, PlayerModifiers};
use crate::world::{SimWorld, WorldMap};
use crate::TickScheduler;

/// How much room a unit takes, in tiles from its centre, as on the ground.
const UNIT_RADIUS: f32 = 0.3;
/// A raider this near the middle of what it is after, in tiles, is over it.
const OVER: f32 = 0.6;
/// One already flying away from it lets go all the same this near it.
const OVERSHOT: f32 = 3.0;
/// Ticks after dropping its bombs before a squadron's guns are any use.
const STEADIES: u32 = 20;

/// A squadron in flight, as those shooting at it see it.
struct Flyer {
    id: EntityId,
    entity: Entity,
    owner: PlayerId,
    x: f32,
    z: f32,
    armor: u32,
}

/// The enemy of `player` in `flyers` nearest by `gap` and within `reach`,
/// the lower id on a tie; or the one it already had (`kept`) while that is
/// still within reach.
fn aim(
    flyers: &[Flyer],
    player: PlayerId,
    kept: Option<EntityId>,
    reach: f32,
    gap: impl Fn(&Flyer) -> f32,
) -> Option<usize> {
    let mut best: Option<(bool, f32, usize)> = None;
    for (index, flyer) in flyers.iter().enumerate() {
        if flyer.owner == player {
            continue;
        }
        let away = gap(flyer);
        if away > reach {
            continue;
        }
        let other = Some(flyer.id) != kept;
        // In id order, so strictly nearer keeps the lower id.
        if best.is_none_or(|(o, d, _)| (other, away) < (o, d)) {
            best = Some((other, away, index));
        }
    }
    best.map(|(.., index)| index)
}

type Squadrons<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimEntity,
        &'static Owner,
        &'static Unit,
        &'static SimPosition,
        &'static mut Squadron,
        &'static mut CombatStats,
        &'static mut Health,
    ),
    With<Airborne>,
>;

type Guns<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        &'static Building,
        &'static mut Tower,
    ),
    (Without<UnderConstruction>, Without<Assimilating>),
>;

type Soldiers<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        &'static Unit,
        &'static mut CombatStats,
        &'static mut Combatant,
    ),
    (Without<Squadron>, Without<Inside>),
>;

/// Whatever stands on the ground or the water, for bombs to fall on.
type Ground<'w, 's> = Query<
    'w,
    's,
    (
        &'static Owner,
        &'static SimPosition,
        &'static mut Health,
        Option<&'static Unit>,
        Option<&'static Building>,
        Has<UnderConstruction>,
    ),
    (Without<Squadron>, Without<Inside>),
>;

/// Shoot at everyone in the air who can be reached, then drop the bombs of
/// raiders over their targets. Runs right after `combat_system`, so a
/// soldier busy on the ground is known to be, and before anything that has
/// fallen changes hands or is removed. Shots land after everyone has fired;
/// bombs after that, so a raider shot down over its target has still let go.
#[allow(clippy::too_many_arguments)]
pub fn air_combat_system(
    mut commands: Commands,
    tick: Res<TickScheduler>,
    game_data: Res<GameData>,
    mut sim_world: ResMut<SimWorld>,
    modifiers: Res<PlayerModifiers>,
    map: Res<WorldMap>,
    mut squadrons: Squadrons,
    mut guns: Guns,
    mut soldiers: Soldiers,
    mut ground: Ground,
) {
    let mut flyers: Vec<Flyer> = squadrons
        .iter()
        .filter(|(.., health)| !health.is_dead())
        .map(|(entity, sim, owner, unit, at, ..)| Flyer {
            id: sim.id,
            entity,
            owner: owner.player_id,
            x: at.x,
            z: at.z,
            armor: flying(&game_data, unit).map_or(0, |(def, _)| def.armor)
                + modifiers.get(owner.player_id).armor(unit.unit_type),
        })
        .collect();
    flyers.sort_by_key(|flyer| flyer.id);
    let mut hits: Vec<(usize, u32)> = Vec::new();

    // Guns, in id order. (Order never matters here but for reading: shots
    // land together.)
    let mut order: Vec<(EntityId, Entity)> = guns
        .iter()
        .map(|(entity, sim, ..)| (sim.id, entity))
        .collect();
    order.sort_by_key(|(id, _)| *id);
    for (_, entity) in order {
        let Ok((_, _, owner, at, building, mut tower)) = guns.get_mut(entity) else {
            continue;
        };
        let me = owner.player_id;
        let Some(def) = game_data
            .building_defs
            .for_type(building.building_type)
            .filter(|def| !def.anti_air.is_empty())
        else {
            continue;
        };
        let age = sim_world.get_player(me).map(|state| &state.current_age.0);
        let Some(gun) = def.anti_air_for(|needed| {
            age.is_some_and(|age| game_data.tech_tree.age_reached(age, needed))
        }) else {
            continue;
        };
        let half = building.footprint as f32 / 2.0;
        // Always at the nearest: a raid's squadrons share a lone gun's fire
        // between them, and it takes several to bring each down in turn.
        let target = aim(&flyers, me, None, gun.range, |flyer| {
            let dx = ((flyer.x - at.x).abs() - half).max(0.0);
            let dz = ((flyer.z - at.z).abs() - half).max(0.0);
            ((dx * dx + dz * dz).sqrt() - UNIT_RADIUS).max(0.0)
        });
        let aimed = target.map(|index| flyers[index].id);
        if tower.target != aimed {
            tower.target = aimed;
        }
        if tower.cooldown > 0 {
            tower.cooldown -= 1;
        }
        let Some(index) = target.filter(|_| tower.cooldown == 0) else {
            continue;
        };
        let bonus = modifiers.get(me).unit_attack_bonus;
        hits.push((
            index,
            crate::data::unit_data::blow(gun.attack, bonus, 100, flyers[index].armor),
        ));
        tower.cooldown = gun.cooldown_ticks;
        tower.strikes = tower.strikes.wrapping_add(1);
    }

    // Ships with guns for it, whatever else they are about; and soldiers
    // whose weapons reach that high, standing or on the march, but only while
    // nobody on the ground keeps them busy, and not from a boat.
    for (_, sim, owner, at, unit, mut stats, mut fighter) in &mut soldiers {
        if fighter.flak_cooldown > 0 {
            fighter.flak_cooldown -= 1;
        }
        let me = owner.player_id;
        let free = !fighter.in_range && map.0.is_land(at.x, at.z);
        let target = if flyers.is_empty() {
            None
        } else {
            game_data
                .unit_defs
                .for_player(me, unit.unit_type, unit.tier)
                .filter(|def| def.flak.is_some() || (def.vs_air > 0 && free))
                .and_then(|def| {
                    let reach = def.flak.map_or(def.attack_range, |guns| guns.range);
                    let index = aim(&flyers, me, fighter.flak, reach, |flyer| {
                        let away = shared::distance(at.x, at.z, flyer.x, flyer.z);
                        (away - 2.0 * UNIT_RADIUS).max(0.0)
                    })?;
                    Some((index, def))
                })
        };
        let aimed = target.map(|(index, _)| flyers[index].id);
        if fighter.flak != aimed {
            fighter.flak = aimed;
        }
        let Some((index, def)) = target else {
            continue;
        };
        let armor = flyers[index].armor;
        let mods = modifiers.get(me);
        let damage = match def.flak {
            Some(guns) if fighter.flak_cooldown == 0 => {
                fighter.flak_cooldown = guns.cooldown_ticks;
                sim_world.naval_fire.push(shared::NavalShot {
                    ship: sim.id,
                    target: flyers[index].id,
                    flak: true,
                });
                let bonus = mods.attack_bonus(unit.unit_type, guns.attack);
                crate::data::unit_data::blow(guns.attack, bonus, 100, armor)
            }
            None if stats.can_attack() => {
                stats.start_cooldown();
                def.damage_to_aircraft(armor, mods.attack_bonus(unit.unit_type, def.attack))
            }
            _ => continue,
        };
        hits.push((index, damage));
        fighter.strikes = fighter.strikes.wrapping_add(1);
    }

    // Ships fire together. Query order must not affect snapshots or saves.
    sim_world
        .naval_fire
        .sort_unstable_by_key(|shot| (shot.ship, shot.flak));

    // Squadrons at squadrons. One still carrying its bombs flies on.
    let mut bombs: Vec<(EntityId, Entity, EntityId)> = Vec::new();
    for flyer in &flyers {
        let Ok((entity, sim, owner, unit, at, mut squadron, mut stats, _)) =
            squadrons.get_mut(flyer.entity)
        else {
            continue;
        };
        let me = owner.player_id;
        let Some((def, _)) = flying(&game_data, unit) else {
            continue;
        };
        stats.tick_cooldown();
        // The snapshot shows what it let go at for a moment, not all the way
        // home.
        if stats.can_attack() && squadron.struck.is_some() {
            squadron.struck = None;
        }
        if squadron.laden {
            if let Mission::Raid {
                target: Some(target),
                ..
            } = squadron.mission
            {
                bombs.push((sim.id, entity, target));
            }
            continue;
        }
        if !stats.can_attack() {
            continue;
        }
        let target = aim(&flyers, me, squadron.foe, def.attack_range, |other| {
            let away = shared::distance(at.x, at.z, other.x, other.z);
            (away - 2.0 * UNIT_RADIUS).max(0.0)
        });
        let Some(index) = target else {
            continue;
        };
        let bonus = modifiers.get(me).attack_bonus(unit.unit_type, def.attack);
        hits.push((index, def.damage_to_aircraft(flyers[index].armor, bonus)));
        stats.start_cooldown();
        squadron.strikes = squadron.strikes.wrapping_add(1);
        squadron.struck = Some(flyers[index].id);
    }

    for (index, damage) in hits {
        if let Ok((.., mut health)) = squadrons.get_mut(flyers[index].entity) {
            health.damage(damage);
        }
    }

    // The bombs, in the order of the squadrons that drop them.
    for (_, entity, target) in bombs {
        let Ok((_, _, owner, unit, at, mut squadron, mut stats, _)) = squadrons.get_mut(entity)
        else {
            continue;
        };
        let me = owner.player_id;
        let Some((def, flight)) = flying(&game_data, unit) else {
            continue;
        };
        let Some(below) = sim_world.get_bevy_entity(target) else {
            continue;
        };
        let Ok((theirs, place, mut health, other, building, site)) = ground.get_mut(below) else {
            continue;
        };
        let away = shared::distance(at.x, at.z, place.x, place.z);
        let ahead = squadron.heading.0 * (place.x - at.x) + squadron.heading.1 * (place.z - at.z);
        if away > OVER && !(away <= OVERSHOT && ahead <= 0.0) {
            continue;
        }
        let mods = modifiers.get(me);
        let bonus = mods.attack_bonus(unit.unit_type, def.attack);
        let each = match (other, building) {
            (Some(other), _) => {
                let armor = game_data
                    .unit_defs
                    .for_player(theirs.player_id, other.unit_type, other.tier)
                    .map_or(0, |def| def.armor)
                    + modifiers.get(theirs.player_id).armor(other.unit_type);
                def.damage_to_unit(other.unit_type, armor, bonus)
            }
            (None, Some(building)) => {
                let armor = game_data
                    .building_defs
                    .for_type(building.building_type)
                    .map_or(0, |def| def.armor);
                def.damage_to_building(armor, bonus)
            }
            (None, None) => continue,
        };
        let mut damage = each * flight.bombs;
        if building.is_some() {
            damage = modifiers
                .get(theirs.player_id)
                .incoming_strike(damage, theirs.player_id != me);
        }
        // A finished city is never brought lower than this from the air.
        if !site && building.is_some_and(|b| b.building_type == shared::BuildingType::TownCenter) {
            damage = damage.min(
                health
                    .current
                    .saturating_sub(shared::city_floor(health.max)),
            );
        }
        if damage > 0 {
            health.damage(damage);
            if building.is_some() {
                commands.entity(below).insert(LastHit(me));
            }
        }
        stats.cooldown_remaining = STEADIES;
        squadron.laden = false;
        squadron.strikes = squadron.strikes.wrapping_add(1);
        squadron.struck = Some(target);
        squadron.mission = Mission::Return;
        squadron.fuel = shared::DITCH_SECONDS * tick.tick_rate.max(1);
    }
}
