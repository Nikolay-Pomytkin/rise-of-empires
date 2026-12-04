//! Fighting: what a unit is after, and what a captured building is going
//! through.

use bevy_ecs::prelude::*;
use shared::{EntityId, PlayerId};

/// What a player told a unit to fight.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum CombatOrder {
    /// No order to fight: it takes on enemies that come near if it is a
    /// soldier standing idle, and strikes back at whoever hits it.
    #[default]
    None,
    /// Fight this one enemy until it falls or is captured
    /// (`GameCommand::Attack`).
    Attack(EntityId),
    /// Walk to this spot, fighting anyone met on the way
    /// (`GameCommand::AttackMove`). Each unit has its own spot in the
    /// group's formation.
    AttackMove { x: f32, z: f32 },
}

/// A unit that can fight (attack above 0 in units.roe). `combat_system`
/// picks its targets, walks it into reach and strikes.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct Combatant {
    pub order: CombatOrder,
    /// The enemy it is fighting now: the one it was ordered to attack, or
    /// one it took on by itself.
    pub target: Option<EntityId>,
    /// Where it stood when it took on an enemy by itself. It goes back
    /// there when the fight is over or has drawn it too far away.
    pub anchor: Option<(f32, f32)>,
    /// Where it was last sent to catch its target. A new path is planned
    /// only once the target has moved well away from it.
    pub chase: Option<(f32, f32)>,
    /// Blows struck in its life, for the renderer.
    pub strikes: u32,
    /// Whether its target was within reach this tick.
    pub in_range: bool,
    /// The last unit that hit it, until it has had the chance to strike
    /// back.
    pub provoked_by: Option<EntityId>,
}

impl Combatant {
    /// Forget any fight and any order to fight (a new order of another kind).
    pub fn stand_down(&mut self) {
        let strikes = self.strikes;
        *self = Self {
            strikes,
            ..Self::default()
        };
    }

    /// Whether it is fighting or under orders to.
    pub fn engaged(&self) -> bool {
        self.target.is_some() || self.order != CombatOrder::None
    }
}

/// The player whose unit last struck a building. A town center taken down
/// to nothing goes to them.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastHit(pub PlayerId);

/// A captured building settling in under its new owner. Until the time is
/// up it trains nothing, researches nothing and can't be repaired. When a
/// city finishes assimilating, the player it was taken from may be out of
/// the match (`victory_system`).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assimilating {
    pub ticks_left: u32,
    /// Who held it before.
    pub from: PlayerId,
}

/// How long a captured building takes to assimilate, in seconds.
pub const ASSIMILATION_SECONDS: u32 = 60;

/// A building that shoots (`attack` in buildings.roe): a castle. Once it is
/// finished and settled, `combat_system` keeps it on the nearest enemy unit
/// in reach and looses a volley on its cooldown.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tower {
    /// The enemy unit it is shooting at.
    pub target: Option<EntityId>,
    /// Ticks until its next volley.
    pub cooldown: u32,
    /// Arrows loosed in its life, for the renderer.
    pub strikes: u32,
}
