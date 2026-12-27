//! Orders that wait their turn: what a unit does once it is done with what
//! it is doing ([`GameCommand::Queue`]).
//!
//! Each unit has its own list. An order without waiting replaces it all, as
//! it replaces what the unit is doing.

use serde::{Deserialize, Serialize};

use crate::{BuildingType, EntityId, GameCommand, StateHasher};

/// The most orders a unit has waiting. Another is refused until one of them
/// is under way.
pub const MOST_WAITING: usize = 16;

/// An order that can wait its turn. Each is the command of the same name,
/// for the units that have it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum UnitOrder {
    Move {
        x: f32,
        z: f32,
        /// Line up facing this way, as `GameCommand::Move` has it.
        facing: Option<[f32; 2]>,
    },
    AttackMove {
        x: f32,
        z: f32,
    },
    Patrol {
        x: f32,
        z: f32,
    },
    Attack(EntityId),
    /// Build, mend or work in a building.
    Work(EntityId),
    Garrison(EntityId),
    Fish(EntityId),
    Trade(EntityId),
    Exploit(EntityId),
    Explore,
    /// Lay a building now, and pay for it, and build it when its turn comes:
    /// what waits is `Work`.
    Build {
        building_type: BuildingType,
        grid_x: i32,
        grid_z: i32,
    },
    /// The same for a wall.
    BuildWall {
        from: [i32; 2],
        to: [i32; 2],
    },
}

impl UnitOrder {
    /// Where on the grid it goes, for an order to a place.
    pub fn place(&self) -> Option<[f32; 2]> {
        match *self {
            UnitOrder::Move { x, z, .. }
            | UnitOrder::AttackMove { x, z }
            | UnitOrder::Patrol { x, z } => Some([x, z]),
            _ => None,
        }
    }

    /// The same order to another place, for one to a place.
    pub fn to(self, (x, z): (f32, f32)) -> Self {
        match self {
            UnitOrder::Move { facing, .. } => UnitOrder::Move { x, z, facing },
            UnitOrder::AttackMove { .. } => UnitOrder::AttackMove { x, z },
            UnitOrder::Patrol { .. } => UnitOrder::Patrol { x, z },
            other => other,
        }
    }

    /// Fold it into `h`.
    pub fn hash_into(&self, h: &mut StateHasher) {
        match *self {
            UnitOrder::Move { x, z, facing } => {
                placed(h, 0, x, z);
                h.option(facing, |h, [x, z]| {
                    h.f32(x);
                    h.f32(z);
                });
            }
            UnitOrder::AttackMove { x, z } => placed(h, 1, x, z),
            UnitOrder::Patrol { x, z } => placed(h, 2, x, z),
            UnitOrder::Attack(id) => aimed(h, 3, id),
            UnitOrder::Work(id) => aimed(h, 4, id),
            UnitOrder::Garrison(id) => aimed(h, 5, id),
            UnitOrder::Fish(id) => aimed(h, 6, id),
            UnitOrder::Trade(id) => aimed(h, 7, id),
            UnitOrder::Exploit(id) => aimed(h, 8, id),
            UnitOrder::Explore => h.u8(9),
            UnitOrder::Build {
                building_type,
                grid_x,
                grid_z,
            } => {
                h.u8(10);
                h.u8(building_type as u8);
                h.i32(grid_x);
                h.i32(grid_z);
            }
            UnitOrder::BuildWall { from, to } => {
                h.u8(11);
                for value in from.into_iter().chain(to) {
                    h.i32(value);
                }
            }
        }
    }
}

fn placed(h: &mut StateHasher, tag: u8, x: f32, z: f32) {
    h.u8(tag);
    h.f32(x);
    h.f32(z);
}

fn aimed(h: &mut StateHasher, tag: u8, id: EntityId) {
    h.u8(tag);
    h.u64(id.0);
}

/// The orders a unit has waiting, as a snapshot carries them: the next one
/// first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaitingOrders {
    pub unit: EntityId,
    pub orders: Vec<UnitOrder>,
}

impl GameCommand {
    /// The same order to wait its turn ([`GameCommand::Queue`]). One that is
    /// not for units to carry out, or that can't wait, stays as it is.
    pub fn queued(self) -> Self {
        let (units, order) = match self {
            GameCommand::Move {
                entities,
                target_x: x,
                target_z: z,
                facing,
            } => (entities, UnitOrder::Move { x, z, facing }),
            GameCommand::AttackMove {
                entities,
                target_x: x,
                target_z: z,
            } => (entities, UnitOrder::AttackMove { x, z }),
            GameCommand::Patrol {
                entities,
                target_x: x,
                target_z: z,
            } => (entities, UnitOrder::Patrol { x, z }),
            GameCommand::Attack { entities, target } => (entities, UnitOrder::Attack(target)),
            GameCommand::Work { entities, building } => (entities, UnitOrder::Work(building)),
            GameCommand::Garrison { entities, building } => {
                (entities, UnitOrder::Garrison(building))
            }
            GameCommand::Fish { boats, node } => (boats, UnitOrder::Fish(node)),
            GameCommand::Trade { caravans, to } => (caravans, UnitOrder::Trade(to)),
            GameCommand::Exploit { merchants, site } => (merchants, UnitOrder::Exploit(site)),
            GameCommand::Explore { scouts } => (scouts, UnitOrder::Explore),
            GameCommand::Build {
                builders,
                building_type,
                grid_x,
                grid_z,
            } => (
                builders,
                UnitOrder::Build {
                    building_type,
                    grid_x,
                    grid_z,
                },
            ),
            GameCommand::BuildWall { builders, from, to } => {
                (builders, UnitOrder::BuildWall { from, to })
            }
            other => return other,
        };
        GameCommand::Queue { units, order }
    }

    /// Whom it tells to drop what they are doing and do this instead: every
    /// order to units but those that only add to it ([`GameCommand::Queue`]),
    /// change how they fight, or remove them.
    pub fn redirects(&self) -> Option<&[EntityId]> {
        match self {
            GameCommand::Move { entities, .. }
            | GameCommand::AttackMove { entities, .. }
            | GameCommand::Patrol { entities, .. }
            | GameCommand::Attack { entities, .. }
            | GameCommand::Work { entities, .. }
            | GameCommand::Garrison { entities, .. }
            | GameCommand::Stop { entities } => Some(entities),
            GameCommand::Fish { boats, .. } => Some(boats),
            GameCommand::Trade { caravans, .. } => Some(caravans),
            GameCommand::Exploit { merchants, .. } => Some(merchants),
            GameCommand::Explore { scouts } => Some(scouts),
            GameCommand::Build { builders, .. } | GameCommand::BuildWall { builders, .. } => {
                Some(builders)
            }
            GameCommand::Queue { .. }
            | GameCommand::QueueUnit { .. }
            | GameCommand::ResearchTech { .. }
            | GameCommand::CancelProduction { .. }
            | GameCommand::SetRally { .. }
            | GameCommand::GrantResources { .. }
            | GameCommand::Ungarrison { .. }
            | GameCommand::TownBell { .. }
            | GameCommand::AllClear { .. }
            | GameCommand::ReachAge { .. }
            | GameCommand::Delete { .. }
            | GameCommand::CancelFoundation { .. }
            | GameCommand::PrepareMissile { .. }
            | GameCommand::LaunchMissile { .. }
            | GameCommand::Raid { .. }
            | GameCommand::Cover { .. }
            | GameCommand::Exchange { .. }
            | GameCommand::SetStance { .. }
            | GameCommand::Resign
            | GameCommand::UpgradeGate { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_to_units_can_wait_and_the_rest_stay_as_they_are() {
        let units = vec![EntityId(4), EntityId(9)];
        let queued = GameCommand::Move {
            entities: units.clone(),
            target_x: 3.0,
            target_z: -2.5,
            facing: Some([0.0, 1.0]),
        }
        .queued();
        assert!(matches!(
            queued,
            GameCommand::Queue {
                units: who,
                order: UnitOrder::Move { x: 3.0, z: -2.5, facing: Some([0.0, 1.0]) },
            } if who == units
        ));
        let wall = GameCommand::BuildWall {
            builders: units.clone(),
            from: [1, 2],
            to: [3, 4],
        };
        assert!(matches!(
            wall.queued(),
            GameCommand::Queue {
                order: UnitOrder::BuildWall {
                    from: [1, 2],
                    to: [3, 4]
                },
                ..
            }
        ));
        // Stopping waits for nothing, and no unit carries a rally point out.
        for order in [
            GameCommand::Stop {
                entities: units.clone(),
            },
            GameCommand::SetRally {
                building: EntityId(1),
                rally: None,
            },
        ] {
            assert!(!matches!(order.queued(), GameCommand::Queue { .. }));
        }
    }

    #[test]
    fn whatever_can_wait_replaces_everything_when_it_does_not() {
        let units = vec![EntityId(4)];
        let target = EntityId(7);
        for order in [
            GameCommand::Attack {
                entities: units.clone(),
                target,
            },
            GameCommand::Work {
                entities: units.clone(),
                building: target,
            },
            GameCommand::Garrison {
                entities: units.clone(),
                building: target,
            },
            GameCommand::Fish {
                boats: units.clone(),
                node: target,
            },
            GameCommand::Trade {
                caravans: units.clone(),
                to: target,
            },
            GameCommand::Exploit {
                merchants: units.clone(),
                site: target,
            },
            GameCommand::Explore {
                scouts: units.clone(),
            },
            GameCommand::Build {
                builders: units.clone(),
                building_type: BuildingType::Farm,
                grid_x: 2,
                grid_z: 4,
            },
        ] {
            assert_eq!(order.redirects(), Some(&units[..]), "{order:?}");
            let waiting = order.queued();
            assert!(matches!(waiting, GameCommand::Queue { .. }), "{waiting:?}");
            assert_eq!(waiting.redirects(), None);
        }
    }
}
