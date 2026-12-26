//! Unit tiers: research at a unit's building (`Effect::UnitUpgrade`) moves
//! its player on to the type's next tier (`UnitDef::tier`), which every one
//! they have takes at once, as in Rise of Nations. Town centers' hit points
//! follow their owner's religion the same way.

use bevy_ecs::prelude::*;
use shared::BuildingType;

use crate::components::{CombatStats, Health, Owner, TownCenter, UnderConstruction, Unit};
use crate::data::{GameData, PlayerModifiers};

/// Bring every unit to its owner's tier for its type: its name, speed,
/// attack and armour become that tier's, and its hit points keep their
/// share of the new most. Runs right after `production_system`, so research
/// finished this tick promotes this tick, and a unit trained the same tick
/// joins it.
pub fn promotion_system(
    game_data: Res<GameData>,
    modifiers: Res<PlayerModifiers>,
    mut units: Query<(&Owner, &mut Unit, &mut Health, Option<&mut CombatStats>)>,
) {
    // Each unit is set from its own owner's tier alone, so the order they
    // are visited in doesn't matter.
    for (owner, mut unit, mut health, stats) in &mut units {
        let want = modifiers.get(owner.player_id).tier(unit.unit_type);
        // Looked at before anything is borrowed mutably, so units that stay
        // as they are aren't marked changed.
        if unit.tier == want {
            continue;
        }
        let Some(def) = game_data
            .unit_defs
            .for_player(owner.player_id, unit.unit_type, want)
        else {
            continue;
        };
        if def.tier == unit.tier {
            // Its type has no tier that high: it is at its last already.
            continue;
        }
        apply_tier(&mut unit, &mut health, stats.map(Mut::into_inner), def);
    }
}

/// Promotions and saves made before a tier got its signature unit keep
/// the same share of health and the time still to wait for the next blow.
pub(crate) fn apply_tier(
    unit: &mut Unit,
    health: &mut Health,
    stats: Option<&mut CombatStats>,
    def: &crate::UnitDef,
) {
    unit.tier = def.tier;
    unit.move_speed = def.speed;
    if health.current > 0 && health.max > 0 {
        let share = u64::from(health.current) * u64::from(def.hp) / u64::from(health.max);
        health.current = (share as u32).clamp(1, def.hp);
    }
    health.max = def.hp;
    if let Some(stats) = stats {
        let fresh = CombatStats::from_def(def);
        let waiting = stats.cooldown_remaining.min(fresh.attack_cooldown);
        *stats = CombatStats {
            cooldown_remaining: waiting,
            ..fresh
        };
    }
}

/// Every finished town center's hit points at what its owner's religion
/// makes them (`Modifiers::city_hp_bonus`, from a temple's research), its
/// wounds kept in proportion when they change: so a captured one comes to
/// its new owner's.
pub fn town_hit_points_system(
    game_data: Res<GameData>,
    modifiers: Res<PlayerModifiers>,
    mut towns: Query<(&Owner, &mut Health), (With<TownCenter>, Without<UnderConstruction>)>,
) {
    let Some(def) = game_data.building_defs.for_type(BuildingType::TownCenter) else {
        return;
    };
    // Each from its own owner's research alone, so the order doesn't matter.
    for (owner, mut health) in &mut towns {
        let bonus = modifiers.get(owner.player_id).city_hp_bonus;
        let want = (u64::from(def.hp) * u64::from(100 + bonus) / 100) as u32;
        // Compared before borrowing mutably, so ones that stay as they are
        // aren't marked changed.
        if health.max == want {
            continue;
        }
        if health.current > 0 && health.max > 0 {
            let share = u64::from(health.current) * u64::from(want) / u64::from(health.max);
            health.current = (share as u32).clamp(1, want);
        }
        health.max = want;
    }
}
