//! The messages themselves.

use serde::{Deserialize, Serialize};
use shared::{GameCommand, PlayerId, SkirmishSetup, WorldSnapshot};

use crate::history::{DeviceKey, MatchId};
use crate::{
    LobbyCode, LobbyInfo, LobbySettings, LobbySummary, SeatChoice, SeatInfo, SessionToken,
    SnapshotDelta,
};

/// What a client sends.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClientMessage {
    /// Must be the first message on a connection.
    Hello {
        /// The client's [`crate::PROTOCOL_VERSION`].
        protocol_version: u16,
        name: String,
        /// The token from an earlier [`ServerMessage::Welcome`], to take
        /// back the seat a dropped connection left.
        resume: Option<SessionToken>,
        /// This copy of the game's key ([`crate::history`]): the server
        /// records the player's matches to the account it belongs to. Sent
        /// only to the game's own server, never to one a player typed in.
        device: Option<DeviceKey>,
    },
    /// Ask for the public lobbies. Answered with [`ServerMessage::LobbyList`].
    ListLobbies,
    /// Open a lobby and become its host.
    CreateLobby {
        name: String,
        public: bool,
        settings: LobbySettings,
    },
    JoinLobby {
        code: LobbyCode,
    },
    /// Leave the lobby, and the match it is playing. Answered with
    /// [`ServerMessage::LeftLobby`]; a few updates already on their way may
    /// still follow it, and are to be ignored.
    LeaveLobby,
    /// Choose this player's empire, leader and colour.
    SetSeat(SeatChoice),
    /// Host only.
    UpdateSettings(LobbySettings),
    /// Host only.
    StartMatch,
    /// An order in a running match. The server decides which player it is
    /// from and which tick it runs on.
    Command(GameCommand),
    /// Answered with a [`ServerMessage::Pong`] carrying the same number.
    Ping {
        nonce: u64,
    },
    /// A line of chat to everyone in the lobby, and in its match. The server
    /// cleans it ([`crate::clean_chat`]), drops one with nothing left, and
    /// passes it on as a [`ServerMessage::Chat`] from this client's seat.
    Chat {
        text: String,
    },
}

/// What the server sends.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ServerMessage {
    /// The answer to [`ClientMessage::Hello`].
    Welcome {
        /// Keep this to reconnect.
        session: SessionToken,
        /// Whether a `resume` token was accepted. If so, the state of the
        /// lobby and match the session was in follows.
        resumed: bool,
    },
    LobbyList(Vec<LobbySummary>),
    /// The lobby this client is in, sent on joining and on every change.
    LobbyState {
        lobby: LobbyInfo,
        /// This client's seat.
        you: PlayerId,
    },
    /// This client is no longer in a lobby.
    LeftLobby,
    /// A match begins, or a reconnecting client is back in one. A
    /// [`ServerMessage::Keyframe`] follows.
    ///
    /// The map is not sent: it is `GameMap::for_match(setup, seed, ..)`.
    MatchStarted {
        seed: u64,
        tick_rate: u32,
        setup: SkirmishSetup,
        /// This client's player.
        you: PlayerId,
        /// The human players. Computer opponents are the players after them,
        /// up to `setup.player_count()`.
        roster: Vec<SeatInfo>,
        /// The match's id in the players' histories
        /// ([`crate::history::entry_path`]).
        match_id: MatchId,
    },
    /// The whole world. Sent when a client enters a match.
    Keyframe(WorldSnapshot),
    /// What changed in one tick. Apply with [`crate::apply`], in order.
    Update(SnapshotDelta),
    MatchEnded {
        reason: MatchEndReason,
    },
    /// A request was refused. The connection stays open unless the code is
    /// [`ErrorCode::ProtocolMismatch`] or [`ErrorCode::BadMessage`].
    Error {
        code: ErrorCode,
        message: String,
    },
    Pong {
        nonce: u64,
    },
    /// A line of chat from a player in this client's lobby, this client's
    /// own included, in the order the server received them.
    Chat {
        from: PlayerId,
        text: String,
    },
}

/// Why a request was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCode {
    /// The client and server speak different protocol versions.
    ProtocolMismatch,
    /// A frame that could not be read, or one sent at the wrong time.
    BadMessage,
    NotInLobby,
    AlreadyInLobby,
    LobbyNotFound,
    LobbyFull,
    MatchInProgress,
    NotInMatch,
    NotHost,
    /// The server is at its limit of lobbies or matches.
    ServerFull,
    /// Too many messages too quickly.
    RateLimited,
}

/// What a server speaking `version` of the protocol says as it turns away a
/// client that speaks another ([`ErrorCode::ProtocolMismatch`]). Games of
/// every version read it, so it goes on naming the number.
pub fn mismatch_message(version: u16) -> String {
    format!("This server speaks protocol version {version}. Update the game.")
}

/// The version the server named in its [`mismatch_message`], which tells
/// whether it is the game or the server that is behind.
pub fn mismatch_version(message: &str) -> Option<u16> {
    message
        .split(|c: char| !c.is_ascii_digit())
        .find_map(|number| number.parse().ok())
}

/// Why a match stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchEndReason {
    /// The match failed on the server. The lobby is still there.
    ServerError,
    /// The server is shutting down.
    ServerShutdown,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decode, encode};
    use shared::{
        AiDifficulty, BuildingType, EntityId, MapKind, RallyPoint, UnitOrder, VictoryCondition,
    };

    fn roundtrip_client(message: ClientMessage) {
        let frame = encode(&message);
        let back: ClientMessage = decode(&frame).expect("decodes");
        assert_eq!(format!("{message:?}"), format!("{back:?}"));
    }

    #[test]
    fn client_messages_roundtrip() {
        roundtrip_client(ClientMessage::Hello {
            protocol_version: crate::PROTOCOL_VERSION,
            name: "Ada".to_string(),
            resume: Some(SessionToken(u128::MAX - 7)),
            device: Some(DeviceKey([9; 32])),
        });
        roundtrip_client(ClientMessage::Hello {
            protocol_version: crate::PROTOCOL_VERSION,
            name: "Ben".to_string(),
            resume: None,
            device: None,
        });
        roundtrip_client(ClientMessage::ListLobbies);
        roundtrip_client(ClientMessage::CreateLobby {
            name: "Friday game".to_string(),
            public: true,
            settings: LobbySettings {
                map: MapKind::default(),
                opening: shared::Opening::Inland,
                ai_opponents: 3,
                difficulty: AiDifficulty::Hard,
                victory: VictoryCondition::Territory,
                rules: shared::MatchRules {
                    start_age: 3,
                    final_age: 5,
                    stock: shared::StartingStock::Rich,
                    peace: shared::Peace::FiveMinutes,
                    fast_economy: true,
                },
                requirements: false,
                goals: false,
            },
        });
        // Requirements are on unless the host switches them off.
        assert!(LobbySettings::default().requirements);
        assert!(LobbySettings::default().goals);
        // Every way to win travels.
        for victory in VictoryCondition::ALL {
            roundtrip_client(ClientMessage::CreateLobby {
                name: victory.label().to_string(),
                public: false,
                settings: LobbySettings {
                    victory,
                    ..LobbySettings::default()
                },
            });
        }
        roundtrip_client(ClientMessage::JoinLobby {
            code: LobbyCode("ABC23".to_string()),
        });
        roundtrip_client(ClientMessage::Command(GameCommand::Move {
            entities: vec![EntityId(4), EntityId(u64::MAX)],
            target_x: -12.5,
            target_z: 0.25,
            facing: None,
        }));
        roundtrip_client(ClientMessage::Command(GameCommand::AttackMove {
            entities: vec![EntityId(4)],
            target_x: 3.5,
            target_z: -1.0,
        }));
        roundtrip_client(ClientMessage::Command(GameCommand::Attack {
            entities: vec![EntityId(4), EntityId(5)],
            target: EntityId(70),
        }));
        roundtrip_client(ClientMessage::Command(GameCommand::SetRally {
            building: EntityId(9),
            rally: Some(RallyPoint::Ground { x: 1.0, z: 2.0 }),
        }));
        roundtrip_client(ClientMessage::Command(GameCommand::CancelProduction {
            building: EntityId(9),
            queue_index: 4,
        }));
        roundtrip_client(ClientMessage::Command(GameCommand::GrantResources {
            resources: shared::ResourceBundle::new(1, 2, 3).with_gold(u32::MAX),
        }));
        roundtrip_client(ClientMessage::Command(GameCommand::Explore {
            scouts: vec![EntityId(7), EntityId(u64::MAX)],
        }));
        for unit_type in shared::UnitType::ALL {
            roundtrip_client(ClientMessage::Command(GameCommand::QueueUnit {
                building: EntityId(3),
                unit_type,
            }));
        }
        roundtrip_client(ClientMessage::Command(GameCommand::Garrison {
            entities: vec![EntityId(4), EntityId(5)],
            building: EntityId(12),
        }));
        roundtrip_client(ClientMessage::Command(GameCommand::Ungarrison {
            building: EntityId(12),
        }));
        roundtrip_client(ClientMessage::Command(GameCommand::TownBell {
            city: EntityId(12),
        }));
        roundtrip_client(ClientMessage::Command(GameCommand::AllClear {
            city: EntityId(12),
        }));
        for stance in shared::Stance::ALL {
            roundtrip_client(ClientMessage::Command(GameCommand::SetStance {
                entities: vec![EntityId(4), EntityId(u64::MAX)],
                stance,
            }));
        }
        roundtrip_client(ClientMessage::Command(GameCommand::Patrol {
            entities: vec![EntityId(4), EntityId(5)],
            target_x: 12.5,
            target_z: -7.75,
        }));
        roundtrip_client(ClientMessage::Command(GameCommand::ReachAge {
            age: shared::AgeId::new("industrial_age"),
        }));
        roundtrip_client(ClientMessage::Command(GameCommand::Delete {
            entities: vec![EntityId(2), EntityId(u64::MAX)],
        }));
        roundtrip_client(ClientMessage::Command(GameCommand::Resign));
        roundtrip_client(ClientMessage::Command(GameCommand::CancelFoundation {
            sites: vec![EntityId(9), EntityId(u64::MAX)],
        }));
        for order in [
            UnitOrder::Move {
                x: 1.5,
                z: -2.25,
                facing: Some([0.6, -0.8]),
            },
            UnitOrder::AttackMove { x: 0.0, z: -0.0 },
            UnitOrder::Patrol { x: 1.0, z: 2.0 },
            UnitOrder::Attack(EntityId(u64::MAX)),
            UnitOrder::Work(EntityId(1)),
            UnitOrder::Garrison(EntityId(2)),
            UnitOrder::Fish(EntityId(3)),
            UnitOrder::Trade(EntityId(4)),
            UnitOrder::Exploit(EntityId(5)),
            UnitOrder::Explore,
            UnitOrder::Build {
                building_type: BuildingType::Farm,
                grid_x: -7,
                grid_z: 301,
            },
            UnitOrder::BuildWall {
                from: [-20, 153],
                to: [54, -142],
            },
        ] {
            roundtrip_client(ClientMessage::Command(GameCommand::Queue {
                units: vec![EntityId(4), EntityId(5)],
                order,
            }));
        }
        roundtrip_client(ClientMessage::Chat {
            text: "gg, wp — ça va? 你好".to_string(),
        });
    }

    #[test]
    fn a_session_token_survives_the_wire() {
        // Its `Debug` hides the value, so the round trips above cannot tell.
        let token = SessionToken(u128::MAX - 7);
        let hello = ClientMessage::Hello {
            protocol_version: crate::PROTOCOL_VERSION,
            name: "Ada".to_string(),
            resume: Some(token),
            device: Some(DeviceKey([3; 32])),
        };
        match decode(&encode(&hello)).expect("decodes") {
            ClientMessage::Hello { resume, device, .. } => {
                assert_eq!(resume, Some(token));
                assert_eq!(device, Some(DeviceKey([3; 32])));
            }
            other => panic!("{other:?}"),
        }
        let welcome = ServerMessage::Welcome {
            session: token,
            resumed: true,
        };
        match decode(&encode(&welcome)).expect("decodes") {
            ServerMessage::Welcome { session, resumed } => {
                assert_eq!((session, resumed), (token, true));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn server_messages_roundtrip() {
        let seat = SeatInfo {
            player: PlayerId(2),
            name: "Ben".to_string(),
            choice: SeatChoice::default(),
            connected: false,
        };
        let lobby = LobbyInfo {
            code: LobbyCode("ABC23".to_string()),
            name: "Friday game".to_string(),
            public: true,
            host: PlayerId(1),
            seats: vec![seat.clone()],
            settings: LobbySettings::default(),
            in_match: true,
        };
        let messages = [
            ServerMessage::LobbyList(vec![LobbySummary {
                code: LobbyCode("ABC23".to_string()),
                name: "Friday game".to_string(),
                host_name: "Ada".to_string(),
                humans: 2,
                ai_opponents: 1,
                map: MapKind::default(),
                opening: shared::Opening::Inland,
            }]),
            ServerMessage::LobbyState {
                lobby,
                you: PlayerId(2),
            },
            ServerMessage::LeftLobby,
            ServerMessage::MatchStarted {
                seed: u64::MAX,
                tick_rate: 20,
                setup: SkirmishSetup::against_ai(3, AiDifficulty::Hard),
                you: PlayerId(2),
                roster: vec![seat],
                match_id: MatchId::from_random(u128::MAX / 3),
            },
            ServerMessage::Keyframe(WorldSnapshot::new(7)),
            ServerMessage::MatchEnded {
                reason: MatchEndReason::ServerShutdown,
            },
            ServerMessage::Error {
                code: ErrorCode::LobbyFull,
                message: "That lobby is full.".to_string(),
            },
            ServerMessage::Pong { nonce: 9 },
            ServerMessage::Chat {
                from: PlayerId(3),
                text: "Attack at dawn".to_string(),
            },
        ];
        for message in messages {
            let back: ServerMessage = decode(&encode(&message)).expect("decodes");
            assert_eq!(format!("{message:?}"), format!("{back:?}"));
        }
    }

    #[test]
    fn a_command_is_small_on_the_wire() {
        let frame = encode(&ClientMessage::Command(GameCommand::Move {
            entities: vec![EntityId(40), EntityId(41), EntityId(42)],
            target_x: 100.0,
            target_z: -100.0,
            facing: None,
        }));
        assert!(frame.len() <= 16, "{} bytes", frame.len());
    }

    #[test]
    fn garbage_and_trailing_bytes_are_refused() {
        assert!(decode::<ClientMessage>(&[0xff, 0xff, 0xff]).is_err());
        assert!(decode::<ClientMessage>(&[]).is_err());

        let mut frame = encode(&ClientMessage::ListLobbies);
        frame.push(0);
        assert!(decode::<ClientMessage>(&frame).is_err());
    }
}
