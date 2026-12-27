//! Shared types for Rise RTS
//!
//! This crate contains types shared between the simulation and client:
//! - Entity and player identifiers
//! - Game commands with tick stamps
//! - Resource types and bundles
//! - World snapshots for rendering
//! - Empire and leader definitions
//! - Generated maps (land and water)
//! - Skirmish setup (computer opponents and their difficulty)
//! - Roads, laid out from the buildings and borders
//! - Trade: what a caravan earns between two cities
//! - The market exchange: prices every player shares
//! - Aircraft: what raids hit, and what a snapshot shows of a flight

pub mod air;
pub mod buildings;
pub mod commands;
pub mod effects;
pub mod empires;
pub mod figures;
pub mod formation;
pub mod goals;
pub mod hash;
pub mod ids;
pub mod map;
pub mod market;
pub mod match_rules;
pub mod missiles;
pub mod orders;
pub mod placement;
pub mod rares;
pub mod requirements;
pub mod resources;
pub mod roads;
pub mod score;
pub mod skirmish;
pub mod snapshot;
pub mod territory;
pub mod trade;
pub mod walls;

pub use air::*;
pub use buildings::*;
pub use commands::*;
pub use effects::*;
pub use empires::*;
pub use formation::{FormationRank, Member};
pub use goals::*;
pub use hash::*;
pub use ids::*;
pub use map::*;
pub use market::*;
pub use match_rules::*;
pub use missiles::*;
pub use orders::*;
pub use placement::*;
pub use rares::*;
pub use requirements::*;
pub use resources::*;
pub use roads::*;
pub use skirmish::*;
pub use snapshot::*;
pub use territory::*;
pub use trade::*;
pub use walls::{WallGround, WallPiece};
