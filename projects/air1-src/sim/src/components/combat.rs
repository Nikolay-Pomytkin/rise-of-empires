//! Fighting: what a unit is after, and what a captured building is going
//! through.

use bevy_ecs::prelude::*;
use shared::{EntityId, PlayerId, Stance};

/// What a player told a unit to fight.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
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
    /// Walk back and forth between two places, fighting anyone met on the
    /// way as its stance allows (`GameCommand::Patrol`): `from` is where it
    /// stood when ordered, `to` its own spot in the group's formation where
    /// it was sent, and `outbound` whether it is heading for `to`. An end
    /// it can't get to is moved to where it stopped.
    Patrol {
        from: (f32, f32),
        to: (f32, f32),
        outbound: bool,
    },
}

/// A unit that can fight (attack above 0 in units.roe). `combat_system`
/// picks its targets, walks it into reach and strikes.
#[derive(Component, Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Combatant {
    pub order: CombatOrder,
    /// How far it goes after an enemy it takes on by itself
    /// (`GameCommand::SetStance`). It outlasts every order.
    pub stance: Stance,
    /// The enemy it is fighting now: the one it was ordered to attack, or
    /// one it took on by itself.
    pub target: Option<EntityId>,
    /// Where it stood when it took on an enemy by itself, while its stance
    /// is defensive. It goes back there when the fight is over or has drawn
    /// it too far away; on patrol, only when drawn too far, and it is still
    /// set, with no target, while it walks back.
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
    /// The squadron overhead it is shooting at (`air_combat_system`), beside
    /// whatever else it is about.
    #[serde(default)]
    pub flak: Option<EntityId>,
    /// Ticks until its guns against aircraft fire again, if it has any of
    /// their own (`UnitDef::flak_cooldown_ticks`).
    #[serde(default)]
    pub flak_cooldown: u32,
}

impl Combatant {
    /// Forget any fight and any order to fight (a new order of another
    /// kind). Its stance stays.
    pub fn stand_down(&mut self) {
        *self = Self {
            strikes: self.strikes,
            stance: self.stance,
            flak_cooldown: self.flak_cooldown,
            ..Self::default()
        };
    }

    /// The two ends of its patrol, while it is on one.
    pub fn patrol(&self) -> Option<[(f32, f32); 2]> {
        match self.order {
            CombatOrder::Patrol { from, to, .. } => Some([from, to]),
            _ => None,
        }
    }

    /// Whether it is fighting or under orders to.
    pub fn engaged(&self) -> bool {
        self.target.is_some() || self.order != CombatOrder::None
    }
}

/// The player whose unit last struck a building. A town center taken down
/// to nothing goes to them.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LastHit(pub PlayerId);

/// A captured building settling in under its new owner. Until the time is
/// up it trains nothing, researches nothing and can't be repaired. When a
/// city finishes assimilating, the player it was taken from may be out of
/// the match (`victory_system`).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
#[derive(
    Component, Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize,
)]
pub struct Tower {
    /// The enemy unit it is shooting at.
    pub target: Option<EntityId>,
    /// Ticks until its next volley.
    pub cooldown: u32,
    /// Arrows loosed in its life, for the renderer.
    pub strikes: u32,
}
