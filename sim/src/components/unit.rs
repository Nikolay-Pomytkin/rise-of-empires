//! Unit components

use std::collections::BTreeSet;

use bevy_ecs::prelude::*;
use shared::{Domain, EntityId, UnitType};

use crate::data::UnitDef;

/// Marker component for unit entities
#[derive(Component, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Unit {
    pub unit_type: UnitType,
    /// Its tier (`UnitDef::tier`): its owner's, kept up to date by
    /// `promotion_system`. Its numbers are that tier's.
    pub tier: u8,
    /// Base movement speed (tiles per second)
    pub move_speed: f32,
}

impl Unit {
    pub fn from_def(def: &UnitDef) -> Self {
        Self {
            unit_type: def.unit_type,
            tier: def.tier,
            move_speed: def.speed,
        }
    }
}

/// Marker for citizen-specific behavior
#[derive(Component, Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Citizen;

/// Where a unit may go. Ships are always at sea. Land units take to the
/// water, rowing little boats, while their owner has a finished dockyard
/// (`sailing_system`).
#[derive(
    Component, Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize,
)]
pub struct Mobility(pub Domain);

/// A fishing boat's job: the fish site it was sent to, whether it is there
/// casting its nets, and its catch in progress (thousandths of a unit).
#[derive(
    Component, Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize,
)]
pub struct Fisher {
    pub node: Option<EntityId>,
    pub casting: bool,
    pub food_milli: u32,
    pub gold_milli: u32,
}

impl Fisher {
    /// Leave the fish site (a new order).
    pub fn stop(&mut self) {
        self.node = None;
        self.casting = false;
    }
}

/// A merchant's camp (`GameCommand::Exploit`): the rare resource site it
/// was sent to, the spot beside it it holds (`shared::rares::spot`, one
/// merchant to a spot, whoever's), how long it has been setting up there,
/// and its income in progress (thousandths of a unit). While it is
/// `deployed`, its owner holds the site's rare.
#[derive(
    Component, Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize,
)]
pub struct Merchant {
    pub site: Option<EntityId>,
    pub spot: u8,
    pub setting_up: u32,
    pub deployed: bool,
    pub milli: u32,
}

impl Merchant {
    /// Pack up and leave (a new order): the rare goes at once.
    pub fn stop(&mut self) {
        self.site = None;
        self.setting_up = 0;
        self.deployed = false;
    }
}

/// A rare resource site: part of the map, like a resource node, but worked
/// by merchants rather than citizens (`shared::rares`).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RareSite(pub shared::Rare);

/// A unit inside a building or aboard a ship, out of sight: a scholar
/// working in its university, a soldier garrisoned in a castle, or a land
/// unit aboard a transport (which carries it along: `ferry_system`). It
/// takes no orders and doesn't move by itself.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Inside(pub EntityId);

/// The way a unit is to face once it stands on `spot`, the place a
/// formation gave it (`GameCommand::Move` with a facing). Any later order
/// removes it.
#[derive(Component, Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Facing {
    pub spot: (f32, f32),
    /// A unit vector on the grid.
    pub toward: (f32, f32),
}

/// How near its spot a unit counts as standing on it, in tiles (separation
/// may nudge it a little).
pub const ON_SPOT: f32 = 0.75;

/// A soldier on its way into one of its owner's buildings to garrison it
/// (`GameCommand::Garrison`). `garrison_system` lets it in once it gets
/// there, if there is room; any other order calls it off.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Garrisoning(pub EntityId);

/// A land unit on its way aboard one of its owner's transports
/// (`GameCommand::Board`). `ferry_system` takes it aboard once it is
/// beside the ship, if there is room; any other order calls it off.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Boarding(pub EntityId);

/// A transport sailing to put those aboard ashore (`GameCommand::Unload`):
/// `ferry_system` lets them off on the land beside it once it stops,
/// nearest `land` first. Any other order calls it off.
#[derive(Component, Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Unloading {
    pub land: (f32, f32),
}

/// What a citizen was before it was let out of the building it worked
/// inside (a scholar, out of a university). It lives as any other citizen,
/// and `GameCommand::Garrison` sends it back into such a building, where it
/// is that unit again.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Vocation(pub UnitType);

/// A unit spared attrition inside other players' borders
/// (`attrition_immune` in units.roe): a scout.
#[derive(Component, Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct AttritionImmune;

/// A unit that can explore by itself (`explores` in units.roe): a scout.
/// `explore_system` steers it while `exploring`.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Explorer {
    pub exploring: bool,
    /// The tile it is making for: the nearest it can reach from which it
    /// would see something new.
    pub goal: Option<(i32, i32)>,
    /// The tile on the way there that it is walking to now. A long way is
    /// walked a stretch at a time.
    pub leg: Option<(i32, i32)>,
    /// How many tiles of walking the goal was away when last planned.
    pub steps: u32,
    /// Plans in a row that brought it no nearer a goal it still has not
    /// reached.
    pub stalls: u8,
    /// Exploration cells it could not get to, which it no longer makes for.
    pub skipped: BTreeSet<(i32, i32)>,
    /// It ran out of places to go and is trying the skipped ones once more.
    pub retried: bool,
}

impl Explorer {
    /// Start exploring afresh (the Explore order).
    pub fn start(&mut self) {
        *self = Self {
            exploring: true,
            ..Self::default()
        };
    }

    /// Stop exploring (any other order, or nothing left to find).
    pub fn stop(&mut self) {
        *self = Self::default();
    }
}

/// A unit that trades (`trades` in units.roe): a caravan. It walks between
/// two of its owner's trade posts in different cities, `home` and `away`,
/// and is paid in gold at each (`trade_system`).
///
/// With `home` and no `away` it is waiting at `home` (the market that
/// trained it) for a city to trade with, and sets out for the farthest as
/// soon as there is one. With neither it is idle: any other order ends its
/// trading, and so does losing both ends of its route.
#[derive(
    Component, Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize,
)]
pub struct Trader {
    pub home: Option<EntityId>,
    pub away: Option<EntityId>,
    /// On its way to `away` (otherwise back to `home`).
    pub heading_away: bool,
    /// How long the route is (`shared::route_tiles`), which sets the pay.
    pub route_tiles: u32,
    /// The post it was last paid at (the market that trained it, before
    /// its first trip). It is paid at each end in turn, never twice running
    /// in one city, so an order sending it back to where it was just paid,
    /// or to the other trade post of that city, pays nothing there. Kept
    /// when it stops trading, so stopping and starting again doesn't pay
    /// twice either.
    pub paid_at: Option<EntityId>,
}

impl Trader {
    /// Waiting at `home`, a market that just trained it, for a route. It
    /// counts as paid there: its first pay is at the other end.
    pub fn waiting_at(home: EntityId) -> Self {
        Self {
            home: Some(home),
            paid_at: Some(home),
            ..Self::default()
        }
    }

    /// Stop trading (any other order, or nowhere left to trade with).
    pub fn stop(&mut self) {
        *self = Self {
            paid_at: self.paid_at,
            ..Self::default()
        };
    }

    /// Whether it is walking a route between two posts.
    pub fn trading(&self) -> bool {
        self.home.is_some() && self.away.is_some()
    }

    /// The post it is heading for, while it trades.
    pub fn destination(&self) -> Option<EntityId> {
        if self.heading_away {
            self.away
        } else {
            self.home
        }
    }
}
