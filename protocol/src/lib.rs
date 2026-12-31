//! Multiplayer wire protocol for Rise RTS.
//!
//! The messages a client and the match server exchange over a WebSocket:
//! the handshake, lobbies, and a running match. In a multiplayer match the
//! server runs the simulation and is the only authority. A client sends
//! bare [`shared::GameCommand`]s; the server decides who sent them and on
//! which tick they run, and sends back what the world looks like.
//!
//! Every message is one binary WebSocket frame, encoded with [`encode`] and
//! read with [`decode`]. The encoding is not self-describing, so both ends
//! must agree on [`PROTOCOL_VERSION`]: bump it with any change to a type
//! that travels, including the `shared` types these messages carry.
//!
//! Some of a match never travels: the map, and the trees, peaks, fish and
//! oil on it, which each client works out itself from the seed and the
//! setup the server sends. So a change to how a map is generated or to
//! where the scenario puts resources is a change of version too: a client
//! built before it would draw a different world from the one the server
//! plays. Building footprints are also local to each end. Version 39
//! adds selectable capital openings, three layouts and navigable rivers.
//! Version 40 changes grove shapes and the positions of starting resources.
//! Version 41 adds each player's share of the settled land and countdown.
//! Version 42 adds whether a match's starts are fair to its setup.
//! Version 43 sends only what changed about an entity or a player.
//! Version 44 adds the order that takes a foundation back.
//! Version 45 adds orders that wait their turn.
//! The same goes for the empires in the data and for how they are dealt:
//! each end draws the computer opponents' from the seed and the list it has
//! compiled in, so an empire or a leader added, removed or renamed is a
//! change of version. Version 46 draws them from the seed.
//! Version 47 adds aircraft: two orders, two buildings, a unit, and what a
//! snapshot says of them.
//! Version 48 shares out among fair starts what lies around them.
//! Version 52 resolves empire-specific unit prices and stats on both ends.
//! Version 53 adds the Modern Age signatures. Older clients would quote
//! the wrong prices and combat stats.
//! Version 54 carries silo orders, missile warnings and a draw.
//! Version 55 adds Library projects to research and replay rules.
//! Version 56 records which geography a match uses to turn its seed into a map.
//! Version 57 carries Classic countdowns and the host’s custom match rules.
//! Version 58 adds ancient ruins, bell orders and shelter activity.
//! Version 59 distinguishes a ship's surface fire from its anti-air fire.
//! Version 60 moves starting mountains to the city limit in new matches.
//!
//! [`telemetry`] is apart from all of that: the usage reports a game sends
//! the server as JSON, which the version does not cover. So is [`history`]:
//! accounts and the match history, JSON over HTTP. [`replay`] is the form
//! a multiplayer match's replay is stored in, which carries its version.
//!
//! This crate has no Bevy and no I/O. It builds for the browser.

pub mod chat;
pub mod delta;
pub mod feedback;
pub mod history;
pub mod lobby;
pub mod messages;
pub mod replay;
pub mod telemetry;

pub use chat::*;
pub use delta::*;
pub use lobby::*;
pub use messages::*;

use serde::{de::DeserializeOwned, Serialize};

/// Version of the wire format. A server refuses a client whose version
/// differs from its own.
pub const PROTOCOL_VERSION: u16 = 60;

/// The game's version this crate was built from: the server's record of a
/// match says which build played it.
pub const GAME_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Largest frame a client may send, in bytes. Lobby messages and commands
/// are far smaller; a server drops a connection that exceeds it.
pub const MAX_CLIENT_FRAME_BYTES: usize = 16 * 1024;

/// A frame that could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError(String);

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "malformed frame: {}", self.0)
    }
}

impl std::error::Error for DecodeError {}

/// Encode a message as one binary frame.
pub fn encode<T: Serialize>(message: &T) -> Vec<u8> {
    // Writing to a growable buffer only fails if a type's own `Serialize`
    // does, and none of the protocol's types can.
    postcard::to_allocvec(message).expect("protocol messages always serialize")
}

/// Read a message from one binary frame. Trailing bytes are an error.
pub fn decode<T: DeserializeOwned>(frame: &[u8]) -> Result<T, DecodeError> {
    let (message, rest) =
        postcard::take_from_bytes(frame).map_err(|err| DecodeError(err.to_string()))?;
    if rest.is_empty() {
        Ok(message)
    } else {
        Err(DecodeError(format!("{} trailing bytes", rest.len())))
    }
}
