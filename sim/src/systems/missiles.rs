//! Missile orders spend their cost and launch allowance in command order.
//! Only impact ticks need to visit units. A launch survives loss of its silo.

use bevy_ecs::prelude::*;
use shared::{PlayerStatus, SiloState, BLAST_DAMAGE, BLAST_RADIUS};

use crate::components::*;
use crate::{PlayerModifiers, SimWorld, TickScheduler};

/// Hit friends and foes alike. As in a raid, those inside are sheltered
/// and a finished town cannot be taken by a strike. Death handles the
/// buildings, including the people inside them and any loot, in id order.
pub fn missile_system(
    mut commands: Commands,
    sim: Res<SimWorld>,
    modifiers: Res<PlayerModifiers>,
    clock: Res<TickScheduler>,
    mut exposed: Query<
        (
            Entity,
            &SimPosition,
            Option<&Owner>,
            &mut Health,
            Has<Building>,
            Has<TownCenter>,
            Has<Wonder>,
            Has<UnderConstruction>,
        ),
        (Without<Inside>, Or<(With<Building>, With<Unit>)>),
    >,
) {
    for shot in sim
        .missiles
        .strikes
        .iter()
        .filter(|s| s.impact == clock.tick())
    {
        let (x, z) = shot.target;
        for (entity, at, owner, mut hp, building, town, wonder, site) in &mut exposed {
            let (dx, dz) = (at.x - x as f32, at.z - z as f32);
            if dx * dx + dz * dz > BLAST_RADIUS * BLAST_RADIUS || (wonder && !site) || hp.is_dead()
            {
                continue;
            }
            let mut damage = BLAST_DAMAGE;
            // The same defence as for bombs. It belongs to the building's
            // owner at impact, even when the ground has changed hands.
            if let Some(owner) = owner.filter(|_| building) {
                damage = modifiers
                    .get(owner.player_id)
                    .incoming_strike(damage, owner.player_id != shot.owner);
            }
            if town && !site {
                damage = damage.min(hp.current.saturating_sub(shared::city_floor(hp.max)));
            }
            if damage > 0 {
                hp.damage(damage);
                if building {
                    commands.entity(entity).insert(LastHit(shot.owner));
                }
            }
        }
    }
}

/// After capture, death and victory. Captors must pay for their own missile.
/// An ordinary win ends any outstanding flights, even if play continues.
pub fn silo_system(
    mut sim: ResMut<SimWorld>,
    clock: Res<TickScheduler>,
    owners: Query<&Owner, Without<Assimilating>>,
) {
    if sim.missiles.silos.is_empty() && sim.missiles.strikes.is_empty() {
        return;
    }
    let now = clock.tick();
    if sim.players.values().any(|p| p.status == PlayerStatus::Won) {
        sim.missiles.silos.clear();
        sim.missiles.strikes.clear();
        return;
    }
    let SimWorld {
        entity_map,
        missiles,
        ..
    } = &mut *sim;
    missiles.silos.retain(|s| {
        !matches!(s.state, SiloState::Reloading { empty_at } if empty_at <= now)
            && entity_map
                .get(&s.id)
                .and_then(|e| owners.get(*e).ok())
                .is_some_and(|o| o.player_id == s.owner)
    });
    let linger = 3 * u64::from(clock.tick_rate.max(1));
    missiles
        .strikes
        .retain(|s| now.saturating_sub(s.impact) < linger);
}
