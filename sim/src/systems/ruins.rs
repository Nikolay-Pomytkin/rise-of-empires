//! Discovery and collection are separate. A land unit has to reach the
//! landmark, even if a building or the player's borders showed it first.

use crate::{
    Health, Inside, Mobility, Owner, Ruins, SimEntity, SimPosition, SimWorld, TickScheduler, Unit,
};
use bevy_ecs::prelude::*;
use shared::{Domain, Pickup, PlayerId, Ruin};

pub fn visit_ruins(
    tick: Res<TickScheduler>,
    mut world: ResMut<SimWorld>,
    mut ruins: ResMut<Ruins>,
    units: Query<
        (&SimEntity, &Owner, &SimPosition, &Mobility, &Health),
        (With<Unit>, Without<Inside>),
    >,
) {
    for site in &mut ruins.0 {
        if site.pickup.is_some() {
            continue;
        }
        let (x, z) = site.at();
        // The two-tile square of the landmark. Even simultaneous arrivals
        // pay only once, to the lowest simulation id.
        let visitor = units
            .iter()
            .filter(|(_, _, pos, domain, hp)| {
                (pos.x - x).abs() <= 1.0
                    && (pos.z - z).abs() <= 1.0
                    && matches!(domain.0, Domain::Land | Domain::Amphibious)
                    && !hp.is_dead()
            })
            .min_by_key(|(id, ..)| id.id);
        let Some((_, owner, ..)) = visitor else {
            continue;
        };
        let Some(player) = world.get_player_mut(owner.player_id) else {
            continue;
        };
        let before = player.resources;
        player.gather(&Ruin::SUPPLIES);
        site.pickup = Some(Pickup {
            player: owner.player_id,
            tick: tick.tick(),
            food: player.resources.food - before.food,
            wood: player.resources.wood - before.wood,
            witnesses: Ruin::seat(owner.player_id),
        });
    }
}

impl Ruins {
    /// The border can reach a still-hidden landmark, or a wall can go
    /// beyond it. An accepted foundation clears any stones it covers,
    /// without giving away a hidden site, paying supplies or leaving an
    /// unreachable goal. Other players still have to see the empty ground.
    pub(super) fn clear_under(&mut self, building: shared::Occupant, tick: u64) {
        let Some(owner) = building.owner else { return };
        for site in &mut self.0 {
            let (x, z) = site.at();
            if shared::squares_overlap(
                x,
                z,
                shared::SITE_SIZE,
                building.x,
                building.z,
                building.size,
            ) {
                let pickup = site.pickup.get_or_insert(Pickup {
                    player: PlayerId::NEUTRAL,
                    tick,
                    food: 0,
                    wood: 0,
                    witnesses: 0,
                });
                pickup.witnesses |= Ruin::seat(owner);
            }
        }
    }

    /// A visit outside a player's sight mustn't change their map or a
    /// scout's destination. Remember the empty site on seeing it again.
    pub(super) fn look(&mut self, player: PlayerId, x: f32, z: f32, sight: f32) {
        let bit = Ruin::seat(player);
        for site in &mut self.0 {
            let (rx, rz) = site.at();
            if let Some(pickup) = &mut site.pickup {
                if pickup.witnesses & bit == 0
                    && (rx - x) * (rx - x) + (rz - z) * (rz - z) <= sight * sight
                {
                    pickup.witnesses |= bit;
                }
            }
        }
    }
}
