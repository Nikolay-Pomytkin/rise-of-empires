//! Wonders: one of a kind in the world.
//!
//! - Several players may build the same wonder at once, one foundation each.
//!   The first to finish it keeps it; every other foundation of it is lost,
//!   with nothing paid back (`wonder_system`). Two finishing in the same
//!   tick: the one laid first (lower id) is finished, the other stops a step
//!   short (`construction_system`) and is lost.
//! - A finished wonder can't be attacked (combat leaves it out) or fall
//!   (`death_system`). It changes hands only with its city.
//! - While its owner holds it finished and settled (not assimilating after a
//!   capture), its effects count among their modifiers (`modifiers_system`).

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use shared::{BuildingType, EntityId, PlayerId};

use crate::components::*;
use crate::data::{GameData, PlayerModifiers};
use crate::world::SimWorld;

/// Work out every player's modifiers afresh, from what they have researched
/// and the wonders they hold, at the start of the tick.
pub fn modifiers_system(
    sim_world: Res<SimWorld>,
    game_data: Res<GameData>,
    mut modifiers: ResMut<PlayerModifiers>,
    wonders: Query<
        (&SimEntity, &Owner, &Building),
        (
            With<Wonder>,
            Without<UnderConstruction>,
            Without<Assimilating>,
        ),
    >,
) {
    let mut held: BTreeMap<PlayerId, Vec<(EntityId, BuildingType)>> = BTreeMap::new();
    for (sim_entity, owner, building) in &wonders {
        held.entry(owner.player_id)
            .or_default()
            .push((sim_entity.id, building.building_type));
    }
    for player in sim_world.players.values() {
        let mut theirs = held.remove(&player.id).unwrap_or_default();
        theirs.sort();
        let kinds: Vec<BuildingType> = theirs.into_iter().map(|(_, kind)| kind).collect();
        modifiers.set_wonders(player.id, kinds);
        modifiers.recalculate(
            player.id,
            &player.researched_techs,
            &player.current_age.0,
            &player.rares,
            player.ruler.as_ref(),
            &game_data,
        );
    }
}

/// Take down the foundations of wonders that can't be finished any more:
/// every foundation of a wonder someone has finished, and a player's second
/// foundation of the same wonder (one they captured with a city: they keep
/// the one further along). Nobody brought them down, so they yield no loot.
#[allow(clippy::type_complexity)]
pub fn wonder_system(
    mut commands: Commands,
    mut wonders: Query<
        (
            Entity,
            &SimEntity,
            &Owner,
            &Building,
            &mut Health,
            Option<&UnderConstruction>,
        ),
        With<Wonder>,
    >,
) {
    let finished: Vec<BuildingType> = wonders
        .iter()
        .filter(|(.., site)| site.is_none())
        .map(|(_, _, _, building, ..)| building.building_type)
        .collect();
    // (type, owner) -> the foundation kept: (progress, id)
    let mut kept: BTreeMap<(BuildingType, PlayerId), (u32, EntityId)> = BTreeMap::new();
    for (_, sim_entity, owner, building, _, site) in &wonders {
        let Some(site) = site else { continue };
        let kind = building.building_type;
        if finished.contains(&kind) {
            continue;
        }
        let mine = (site.progress, sim_entity.id);
        kept.entry((kind, owner.player_id))
            .and_modify(|best| {
                // Furthest along; between equals, the one laid first.
                if mine.0 > best.0 || (mine.0 == best.0 && mine.1 < best.1) {
                    *best = mine;
                }
            })
            .or_insert(mine);
    }
    for (entity, sim_entity, owner, building, mut health, site) in &mut wonders {
        if site.is_none() || health.is_dead() {
            continue;
        }
        let kind = building.building_type;
        let lost = finished.contains(&kind)
            || kept
                .get(&(kind, owner.player_id))
                .is_some_and(|(_, id)| *id != sim_entity.id);
        if lost {
            health.current = 0;
            commands.entity(entity).remove::<LastHit>();
        }
    }
}
