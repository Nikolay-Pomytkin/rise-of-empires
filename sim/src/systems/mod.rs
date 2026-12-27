//! Simulation systems
//!
//! All systems run on fixed ticks for determinism.

mod ai;
mod air;
mod bell;
mod combat;
mod command_processor;
mod economy;
mod foundation;
mod garrison;
mod goals;
mod missiles;
mod movement;
mod naval;
mod order_queue;
mod pathfinding;
mod production;
mod rares;
mod roads;
mod ruins;
mod scouting;
mod snapshot;
mod tiers;
mod trade;
mod wonders;

pub use ai::*;
pub use air::*;
pub use bell::town_bell_system;
pub use combat::*;
pub use command_processor::*;
pub use economy::*;
pub use garrison::*;
pub use goals::*;
pub use missiles::*;
pub use movement::*;
pub use naval::*;
pub use order_queue::*;
pub use pathfinding::*;
pub use production::*;
pub use rares::*;
pub use roads::*;
pub use ruins::*;
pub use scouting::*;
pub use snapshot::*;
pub use tiers::*;
pub use trade::*;
pub use wonders::*;
