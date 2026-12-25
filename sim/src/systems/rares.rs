//! Rare resources and the merchants who camp at them (`shared::rares`).
//!
//! `GameCommand::Exploit` gives a merchant a spot beside a site
//! ([`free_spot`]); [`merchant_system`] walks it there, sets up camp over
//! [`DEPLOY_SECONDS`](shared::DEPLOY_SECONDS) and, while it is camped,
//! counts the site's rare as its owner's (`PlayerState::rares`, which
//! `modifiers_system` reads next tick). `work_system` pays what camped
//! merchants bring in.

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::prelude::*;
use shared::{EntityId, PlayerId, Rare};

use crate::components::*;
use crate::data::GameData;
use crate::world::{MapRares, SimWorld};
use crate::TickScheduler;

/// How near its spot a merchant must stand to camp there, in tiles.
pub const CAMP_REACH: f32 = 0.6;

/// Whether `age` lets a player see `rare` and work it.
pub fn revealed(data: &GameData, age: &str, rare: Rare) -> bool {
    data.rares
        .get(rare)
        .is_some_and(|def| data.tech_tree.age_reached(age, &def.revealed_in))
}

/// The free spot at the site `site` (`shared::rares::spot`) nearest `from`,
/// given the spots `taken` there: the lowest on a tie. `None` if every spot
/// is taken.
pub fn free_spot(site: (f32, f32), taken: &[u8], from: (f32, f32)) -> Option<u8> {
    (0..shared::MERCHANT_SPOTS as u8)
        .filter(|spot| !taken.contains(spot))
        .map(|spot| {
            let (x, z) = shared::spot(site, usize::from(spot));
            // Hundredths of a tile, so the order needs no float compare.
            let far = (shared::distance(x, z, from.0, from.1) * 100.0) as u32;
            (far, spot)
        })
        .min()
        .map(|(_, spot)| spot)
}

/// A merchant reserves its spot when it sets out. Return None if this
/// empire already has a merchant assigned to the site.
pub fn spots_taken<'a>(
    world: &SimWorld,
    merchants: impl Iterator<Item = (&'a SimEntity, &'a Owner, &'a Merchant)>,
    site: EntityId,
    player: PlayerId,
) -> Option<Vec<u8>> {
    let mut taken = Vec::new();
    for (unit, owner, merchant) in merchants {
        // Delete unregisters a unit before its deferred despawn.
        if merchant.site != Some(site) || world.get_bevy_entity(unit.id).is_none() {
            continue;
        }
        if owner.player_id == player {
            return None;
        }
        taken.push(merchant.spot);
    }
    Some(taken)
}

/// Merchants with a site walk to their spot beside it and set up camp
/// there; one pushed off its spot walks back and sets up again, and one
/// that stopped short (it couldn't get there) gives up. Then every player
/// holds the rares of the sites their camped merchants are at.
#[allow(clippy::type_complexity)]
pub fn merchant_system(
    mut commands: Commands,
    tick: Res<TickScheduler>,
    rares: Res<MapRares>,
    mut sim_world: ResMut<SimWorld>,
    mut merchants: Query<
        (Entity, &Owner, &SimPosition, &mut Merchant, Has<MoveTarget>),
        Without<Inside>,
    >,
) {
    let setting_up = shared::DEPLOY_SECONDS * tick.tick_rate.max(1);
    let mut held: BTreeMap<PlayerId, BTreeSet<Rare>> = BTreeMap::new();
    for (entity, owner, pos, mut merchant, moving) in merchants.iter_mut() {
        let Some(id) = merchant.site else {
            continue;
        };
        let Some(site) = rares.get(id) else {
            merchant.stop();
            continue;
        };
        let spot = shared::spot(site.at(), usize::from(merchant.spot));
        let near = shared::distance(pos.x, pos.z, spot.0, spot.1) <= CAMP_REACH;
        if near {
            if moving {
                commands.entity(entity).remove::<(MoveTarget, Path)>();
            }
            if !merchant.deployed {
                merchant.setting_up += 1;
                if merchant.setting_up >= setting_up {
                    merchant.deployed = true;
                }
            }
        } else if merchant.deployed || merchant.setting_up > 0 {
            // Pushed off its spot: back it goes, to set up again.
            merchant.deployed = false;
            merchant.setting_up = 0;
            if !moving {
                commands
                    .entity(entity)
                    .insert(MoveTarget::new(spot.0, spot.1));
            }
        } else if !moving {
            merchant.stop();
        }
        if merchant.deployed {
            held.entry(owner.player_id).or_default().insert(site.rare);
        }
    }
    for player in sim_world.players.values_mut() {
        let now: Vec<Rare> = held
            .remove(&player.id)
            .map(|rares| rares.into_iter().collect())
            .unwrap_or_default();
        if player.rares != now {
            player.rares = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_merchant_takes_the_free_spot_nearest_it() {
        let site = (0.0, 0.0);
        // From +x, the +x spot.
        assert_eq!(free_spot(site, &[], (5.0, 0.0)), Some(0));
        // Taken: the next nearest of the rest (a tie: the lower).
        assert_eq!(free_spot(site, &[0], (5.0, 0.0)), Some(1));
        assert_eq!(free_spot(site, &[0, 1, 2, 3], (5.0, 0.0)), None);
        // From -z, the -z spot.
        assert_eq!(free_spot(site, &[], (0.0, -9.0)), Some(3));
    }
}
