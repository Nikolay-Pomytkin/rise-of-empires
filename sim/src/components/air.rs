//! Aircraft: a squadron, and the base it flies from (`systems::air`).

use bevy_ecs::prelude::*;
use shared::EntityId;

/// What a squadron is doing, or about to take off to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Mission {
    /// Nothing: it is at its base.
    #[default]
    None,
    /// Bomb `target`, or once that is gone whatever is nearest `place`.
    Raid {
        place: (f32, f32),
        target: Option<EntityId>,
    },
    /// Circle over `place`, fighting enemy aircraft that come near it.
    Cover { place: (f32, f32) },
    /// Meet a raid on something its base guards.
    Intercept,
    /// Fly home.
    Return,
}

/// A squadron of aircraft (`flight` in units.roe). It lives at its `base`,
/// [`Inside`](crate::components::Inside) it while on the ground, and is
/// [`Airborne`] in flight. The base may be anything with an [`AirBase`], and
/// may move: a squadron flies home to where its base is by then.
#[derive(
    Component, Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize,
)]
pub struct Squadron {
    /// Where it lives, and has a place kept for it while it is away. `None`
    /// once that is lost and nowhere else has room.
    pub base: Option<EntityId>,
    pub mission: Mission,
    /// On the ground: ticks until it is armed and fuelled again.
    pub rearm: u32,
    /// On the ground with a mission: ticks until it takes off, so squadrons
    /// sent together follow one another up.
    pub hold: u32,
    /// The way it flies: a unit vector on the grid.
    pub heading: (f32, f32),
    /// Carrying bombs.
    pub laden: bool,
    /// The enemy squadron it is after.
    pub foe: Option<EntityId>,
    /// Ticks it has left in the air: on a raid before it gives up, over a
    /// place it covers before it turns for home, and with no base to go to
    /// before it is lost.
    pub fuel: u32,
    /// Bursts and loads of bombs let go in its life, and what the last was
    /// let go at, for the renderer.
    pub strikes: u32,
    pub struck: Option<EntityId>,
}

impl Squadron {
    /// A squadron ready to fly, on the ground at `base`.
    pub fn at_home(base: EntityId) -> Self {
        Self {
            base: Some(base),
            heading: (1.0, 0.0),
            ..Self::default()
        }
    }

    /// On the ground with nothing to do, armed and fuelled.
    pub fn ready(&self) -> bool {
        self.mission == Mission::None && self.rearm == 0
    }
}

/// A squadron in flight: over the map, not on it. Nothing on the ground
/// touches it but weapons meant for aircraft, and it is no soldier's to
/// push, tax or block.
#[derive(Component, Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Airborne;

/// Somewhere squadrons live and take off from (`squadrons` in
/// buildings.roe): an airfield. How many it has room for comes from its
/// definition (`systems::berths`).
#[derive(
    Component, Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize,
)]
pub struct AirBase {
    /// The place its squadrons keep covered (`GameCommand::Cover`).
    pub cover: Option<(f32, f32)>,
}
