//! A multiplayer match's replay, as the server stores it and a game plays
//! it back.
//!
//! A replay is the match's seed and setup, every order the humans gave as
//! the server stamped it, and the state hash every
//! [`HASH_EVERY_SECONDS`]. Computer opponents' moves are not stored: they
//! act through orders the sim makes itself, so they come out the same
//! again. A game plays one by starting a sim from the seed and setup and
//! feeding it the orders on their ticks, checking each hash as it goes.
//!
//! Require the same protocol unless a change leaves orders, setup and
//! rules intact and the original checkpoints can still be verified.
//!
//! Stored as [`MAGIC`], the [`crate::PROTOCOL_VERSION`] it was recorded at
//! (two bytes, little-endian), and the replay itself, encoded as the wire
//! protocol encodes and deflated.

use serde::{Deserialize, Serialize};
use shared::{GameCommand, PlayerId, SkirmishSetup, StampedCommand};

/// The first bytes of a stored replay.
pub const MAGIC: &[u8; 4] = b"RRPL";

/// Seconds of match time between two hashes a replay keeps.
pub const HASH_EVERY_SECONDS: u32 = 10;

/// The largest replay a server keeps, stored. A long match between eight
/// people is a megabyte or so; one past this is kept without its replay.
pub const MAX_REPLAY_BYTES: usize = 4 * 1024 * 1024;

/// The most a stored replay may grow to as it is read: a replay that claims
/// more is refused rather than filling memory.
const MAX_INFLATED_BYTES: usize = 64 * 1024 * 1024;

/// One order, as the server stamped it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    pub tick: u64,
    pub player: PlayerId,
    /// The server's count of orders: within a tick, the sim takes orders in
    /// (player, sequence) order.
    pub sequence: u64,
    pub command: GameCommand,
}

impl Order {
    pub fn stamped(&self) -> StampedCommand {
        StampedCommand::new(self.tick, self.player, self.sequence, self.command.clone())
    }
}

/// The state hash at a tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub tick: u64,
    pub hash: u64,
}

/// A match to play back.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Replay {
    /// Already in the file header. Never write this into the body.
    #[serde(skip)]
    pub protocol_version: u16,
    /// The game's version the server was built from.
    pub game_version: String,
    pub seed: u64,
    pub tick_rate: u32,
    pub setup: SkirmishSetup,
    /// In the order they ran.
    pub orders: Vec<Order>,
    /// The first is the world before the first tick, which says whether
    /// the world a game generates is the one that was played.
    pub hashes: Vec<Checkpoint>,
    /// The last tick recorded.
    pub end_tick: u64,
}

/// Why a stored replay can't be played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayError {
    /// Recorded by a game speaking another protocol version.
    OtherVersion(u16),
    /// Not a replay, or a damaged one.
    Malformed(String),
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReplayError::OtherVersion(version) => write!(
                f,
                "recorded by another version of the game (protocol {version}, this one {})",
                crate::PROTOCOL_VERSION
            ),
            ReplayError::Malformed(why) => write!(f, "not a replay this game can read: {why}"),
        }
    }
}

impl Replay {
    /// The replay as it is stored.
    pub fn to_bytes(&self) -> Vec<u8> {
        let body = crate::encode(self);
        let mut bytes = Vec::with_capacity(body.len() / 2 + 6);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&self.protocol_version.to_le_bytes());
        bytes.extend_from_slice(&miniz_oxide::deflate::compress_to_vec(&body, 6));
        bytes
    }

    /// The protocol version a stored replay was recorded at, read without
    /// reading the rest.
    pub fn version_of(bytes: &[u8]) -> Option<u16> {
        if bytes.len() < 6 || &bytes[..4] != MAGIC {
            return None;
        }
        Some(u16::from_le_bytes([bytes[4], bytes[5]]))
    }

    /// Read a stored replay.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ReplayError> {
        let version = Self::version_of(bytes)
            .ok_or_else(|| ReplayError::Malformed("no replay header".to_owned()))?;
        // 59 added naval fire only to snapshots. 60 appends a generator
        // variant, so both earlier versions still encode their original maps.
        if version != crate::PROTOCOL_VERSION
            && !matches!((version, crate::PROTOCOL_VERSION), (58 | 59, 60))
        {
            return Err(ReplayError::OtherVersion(version));
        }
        let body =
            miniz_oxide::inflate::decompress_to_vec_with_limit(&bytes[6..], MAX_INFLATED_BYTES)
                .map_err(|err| ReplayError::Malformed(format!("{err:?}")))?;
        let mut replay: Self =
            crate::decode(&body).map_err(|err| ReplayError::Malformed(err.to_string()))?;
        replay.protocol_version = version;
        replay
            .setup
            .rules
            .validate(replay.setup.victory)
            .map_err(|message| ReplayError::Malformed(message.into()))?;
        Ok(replay)
    }

    /// Check a recording against exactly the fields its server hashed.
    pub fn checkpoint_hash(&self, snapshot: &shared::WorldSnapshot) -> u64 {
        if self.protocol_version == 58 && !snapshot.naval_fire.is_empty() {
            let mut original = snapshot.clone();
            original.naval_fire.clear();
            original.compute_hash()
        } else {
            snapshot.compute_hash()
        }
    }

    /// The orders stamped for `tick`.
    pub fn orders_at(&self, tick: u64) -> &[Order] {
        let start = self.orders.partition_point(|order| order.tick < tick);
        let end = self.orders.partition_point(|order| order.tick <= tick);
        &self.orders[start..end]
    }

    /// The hash recorded at `tick`, if one was.
    pub fn hash_at(&self, tick: u64) -> Option<u64> {
        self.hashes
            .binary_search_by_key(&tick, |checkpoint| checkpoint.tick)
            .ok()
            .map(|at| self.hashes[at].hash)
    }

    /// Whether it can be played back at all: its orders and hashes are in
    /// tick order and none is past its end.
    pub fn is_sound(&self) -> bool {
        self.tick_rate > 0
            && self.orders.windows(2).all(|w| w[0].tick <= w[1].tick)
            && self.hashes.windows(2).all(|w| w[0].tick < w[1].tick)
            && self.orders.last().is_none_or(|o| o.tick <= self.end_tick)
            && self.hashes.last().is_none_or(|c| c.tick <= self.end_tick)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{EntityId, MapKind};

    fn replay() -> Replay {
        Replay {
            protocol_version: crate::PROTOCOL_VERSION,
            game_version: "0.8.0".to_owned(),
            seed: 42,
            tick_rate: 20,
            setup: SkirmishSetup {
                map: MapKind::Islands,
                extra_humans: 1,
                ..SkirmishSetup::default()
            },
            orders: (0..500)
                .map(|n| Order {
                    tick: 10 + n * 3,
                    player: PlayerId(1 + (n % 2) as u8),
                    sequence: n,
                    command: GameCommand::Move {
                        entities: vec![EntityId(4 + n % 7)],
                        target_x: n as f32,
                        target_z: -(n as f32),
                        facing: None,
                    },
                })
                .chain([
                    Order {
                        tick: 1800,
                        player: PlayerId(1),
                        sequence: 500,
                        command: GameCommand::ResearchTech {
                            building: EntityId(6),
                            tech_id: shared::TechId::new("strategic_shield"),
                        },
                    },
                    Order {
                        tick: 2000,
                        player: PlayerId(2),
                        sequence: 501,
                        command: GameCommand::Resign,
                    },
                ])
                .collect(),
            hashes: vec![
                Checkpoint { tick: 0, hash: 7 },
                Checkpoint {
                    tick: 200,
                    hash: u64::MAX,
                },
            ],
            end_tick: 2000,
        }
    }

    #[test]
    fn classic_replay_obeys_the_match_limits() {
        let mut game = replay();
        game.setup.victory = shared::VictoryCondition::Classic;
        game.setup.rules.fast_economy = true;
        game.setup.rules.start_age = 4;
        let copy = Replay::from_bytes(&game.to_bytes()).unwrap();
        assert_eq!(copy.setup, game.setup);
        game.setup.rules.final_age = 2;
        assert!(matches!(
            Replay::from_bytes(&game.to_bytes()),
            Err(ReplayError::Malformed(_))
        ));
    }

    #[test]
    fn missile_orders_survive_the_replay_file() {
        let mut played = replay();
        played.orders[0].command = GameCommand::PrepareMissile { silo: EntityId(7) };
        played.orders[1].command = GameCommand::LaunchMissile {
            silo: EntityId(7),
            target: (-3, 2),
            confirm_final: true,
        };
        let stored = Replay::from_bytes(&played.to_bytes()).unwrap();
        assert!(matches!(
            stored.orders_at(10)[0].command,
            GameCommand::PrepareMissile { silo: EntityId(7) }
        ));
        assert!(matches!(
            stored.orders_at(13)[0].command,
            GameCommand::LaunchMissile {
                silo: EntityId(7),
                target: (-3, 2),
                confirm_final: true
            }
        ));
    }

    #[test]
    fn a_replay_survives_being_stored() {
        let replay = replay();
        assert!(replay.is_sound());
        let bytes = replay.to_bytes();
        assert_eq!(Replay::version_of(&bytes), Some(crate::PROTOCOL_VERSION));
        assert!(bytes.len() < crate::encode(&replay).len(), "it is deflated");
        let back = Replay::from_bytes(&bytes).expect("reads back");
        assert_eq!(format!("{back:?}"), format!("{replay:?}"));
    }

    #[test]
    fn a_replay_finds_its_orders_and_hashes_by_tick() {
        let replay = replay();
        assert_eq!(replay.orders_at(10).len(), 1);
        assert_eq!(replay.orders_at(11).len(), 0);
        assert!(matches!(
            replay.orders_at(2000)[0].command,
            GameCommand::Resign
        ));
        assert_eq!(replay.hash_at(200), Some(u64::MAX));
        assert_eq!(replay.hash_at(201), None);
    }

    #[test]
    fn a_recording_before_naval_fire_still_checks_every_original_field() {
        let mut current = replay();
        current.setup.geography = shared::Geography::Varied;
        let mut bytes = current.to_bytes();
        bytes[4..6].copy_from_slice(&58_u16.to_le_bytes());
        let old = Replay::from_bytes(&bytes).unwrap();
        assert_eq!(old.to_bytes(), bytes);
        let mut world = shared::WorldSnapshot::new(200);
        let recorded = world.compute_hash();
        world.naval_fire.push(shared::NavalShot {
            ship: EntityId(1),
            target: EntityId(3),
            flak: true,
        });
        assert_eq!(old.checkpoint_hash(&world), recorded);
        assert_ne!(current.checkpoint_hash(&world), recorded);
        bytes[4..6].copy_from_slice(&59_u16.to_le_bytes());
        let naval = Replay::from_bytes(&bytes).unwrap();
        assert_eq!(naval.setup.geography, shared::Geography::Varied);
        assert_eq!(naval.checkpoint_hash(&world), world.compute_hash());
        world.sim_digest ^= 1;
        assert_ne!(old.checkpoint_hash(&world), recorded);
        bytes[4..6].copy_from_slice(&57_u16.to_le_bytes());
        assert!(matches!(
            Replay::from_bytes(&bytes),
            Err(ReplayError::OtherVersion(57))
        ));
    }

    #[test]
    fn another_versions_replay_or_none_at_all_is_refused_plainly() {
        let mut bytes = replay().to_bytes();
        bytes[4] = bytes[4].wrapping_add(1);
        assert!(matches!(
            Replay::from_bytes(&bytes),
            Err(ReplayError::OtherVersion(_))
        ));
        assert!(matches!(
            Replay::from_bytes(b"hello"),
            Err(ReplayError::Malformed(_))
        ));
        let mut damaged = replay().to_bytes();
        damaged.truncate(damaged.len() / 2);
        assert!(matches!(
            Replay::from_bytes(&damaged),
            Err(ReplayError::Malformed(_))
        ));
    }
}
