//! A headless player, for trying a server by hand and for measuring it.
//!
//! ```text
//! bot [--url ws://127.0.0.1:8080/ws] [--name Bot] [--seconds 30] [--key HEX] host [--public] [--ai N] [--players N]
//! bot [--url ...] [--name Bot] [--seconds 30] [--key HEX] join CODE
//! ```
//!
//! `host` opens a lobby, prints its code, and starts the match once
//! `--players` humans are seated (default 1: straight away). `join` takes a
//! seat in someone else's. In the match the bot walks a citizen back and
//! forth, checks every hash the server sends, and reports once a second
//! what it received. With `--key` (64 hexadecimal digits) it says hello as
//! the copy of the game that key is, so its matches are recorded to that
//! copy's history.

use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use protocol::history::DeviceKey;
use protocol::{ClientMessage, LobbyCode, LobbySettings, ServerMessage, PROTOCOL_VERSION};
use shared::{AiDifficulty, EntityType, GameCommand, MapKind, PlayerId, UnitType, WorldSnapshot};
use tokio_tungstenite::tungstenite::Message;

enum Role {
    Host {
        public: bool,
        ai: u8,
        players: usize,
    },
    Join(LobbyCode),
}

struct Args {
    url: String,
    name: String,
    seconds: u64,
    key: Option<DeviceKey>,
    role: Role,
}

fn usage() -> ! {
    eprintln!(
        "usage: bot [--url URL] [--name NAME] [--seconds N] [--key HEX] (host [--public] [--ai N] [--players N] | join CODE)"
    );
    std::process::exit(2);
}

fn parse_args() -> Args {
    let mut args = Args {
        url: "ws://127.0.0.1:8080/ws".to_string(),
        name: "Bot".to_string(),
        seconds: 30,
        key: None,
        role: Role::Host {
            public: false,
            ai: 1,
            players: 1,
        },
    };
    let mut role = None;
    let (mut public, mut ai, mut players) = (false, 1u8, 1usize);
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        let mut value = || words.next().unwrap_or_else(|| usage());
        match word.as_str() {
            "--url" => args.url = value(),
            "--name" => args.name = value(),
            "--seconds" => args.seconds = value().parse().unwrap_or_else(|_| usage()),
            "--key" => args.key = Some(DeviceKey::from_hex(&value()).unwrap_or_else(|| usage())),
            "--public" => public = true,
            "--ai" => ai = value().parse().unwrap_or_else(|_| usage()),
            "--players" => players = value().parse().unwrap_or_else(|_| usage()),
            "host" => role = Some("host".to_string()),
            "join" => role = Some(value()),
            _ => usage(),
        }
    }
    args.role = match role.as_deref() {
        Some("host") => Role::Host {
            public,
            ai,
            players,
        },
        Some(code) => Role::Join(LobbyCode::parse(code).unwrap_or_else(|| {
            eprintln!("not a lobby code: {code}");
            std::process::exit(2);
        })),
        None => usage(),
    };
    args
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args();
    let (mut socket, _) = tokio_tungstenite::connect_async(&args.url).await?;
    let send = |message: ClientMessage| Message::binary(protocol::encode(&message));

    socket
        .send(send(ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
            name: args.name.clone(),
            resume: None,
            device: args.key,
        }))
        .await?;
    socket
        .send(match &args.role {
            Role::Host { public, ai, .. } => send(ClientMessage::CreateLobby {
                name: String::new(),
                public: *public,
                settings: LobbySettings {
                    map: MapKind::default(),
                    ai_opponents: *ai,
                    difficulty: AiDifficulty::Medium,
                    ..LobbySettings::default()
                },
            }),
            Role::Join(code) => send(ClientMessage::JoinLobby { code: code.clone() }),
        })
        .await?;

    let mut me = PlayerId(0);
    let mut world: Option<WorldSnapshot> = None;
    let mut started = false;
    let mut ends_at: Option<Instant> = None;
    let mut report_at = Instant::now() + Duration::from_secs(1);
    let (mut bytes, mut frames, mut hashes, mut largest) = (0usize, 0usize, 0usize, 0usize);
    let mut heading_west = true;

    while let Some(frame) = socket.next().await {
        let Message::Binary(frame) = frame? else {
            continue;
        };
        let message: ServerMessage = protocol::decode(&frame)?;
        match message {
            ServerMessage::LobbyState { lobby, you } => {
                me = you;
                if !started {
                    println!(
                        "lobby {} \"{}\": {} of us, {} computer opponents",
                        lobby.code,
                        lobby.name,
                        lobby.seats.len(),
                        lobby.settings.ai_opponents
                    );
                }
                let ready = matches!(&args.role, Role::Host { players, .. } if lobby.seats.len() >= *players);
                if ready && !lobby.in_match && !started && lobby.host == you {
                    started = true;
                    socket.send(send(ClientMessage::StartMatch)).await?;
                }
            }
            ServerMessage::MatchStarted {
                seed, setup, you, ..
            } => {
                me = you;
                started = true;
                ends_at = Some(Instant::now() + Duration::from_secs(args.seconds));
                println!(
                    "match started: seed {seed}, {} players ({} human), I am player {}",
                    setup.player_count(),
                    setup.human_count(),
                    you.0
                );
            }
            ServerMessage::Keyframe(snapshot) => {
                println!(
                    "keyframe: tick {}, {} entities, {} bytes",
                    snapshot.tick,
                    snapshot.entities.len(),
                    frame.len()
                );
                world = Some(snapshot);
            }
            ServerMessage::Update(delta) => {
                let Some(world) = world.as_mut() else {
                    continue;
                };
                bytes += frame.len();
                frames += 1;
                largest = largest.max(frame.len());
                let expected = delta.hash;
                protocol::apply(world, delta);
                if let Some(expected) = expected {
                    if world.compute_hash() != expected {
                        return Err(format!(
                            "tick {}: my world differs from the server's",
                            world.tick
                        )
                        .into());
                    }
                    hashes += 1;
                }

                if Instant::now() >= report_at {
                    report_at += Duration::from_secs(1);
                    println!(
                        "tick {:>6}  {:>4} entities  {:>3} updates  {:>6} bytes/s  largest {:>5}  {} hashes ok",
                        world.tick,
                        world.entities.len(),
                        frames,
                        bytes,
                        largest,
                        hashes
                    );
                    (bytes, frames, largest) = (0, 0, 0);

                    // Every five seconds, send a citizen the other way.
                    if world.tick % 100 < 20 {
                        let citizen = world.entities.iter().find(|entity| {
                            entity.owner == Some(me)
                                && entity.entity_type == EntityType::Unit(UnitType::Citizen)
                        });
                        if let Some(citizen) = citizen {
                            let step = if heading_west { -8.0 } else { 8.0 };
                            heading_west = !heading_west;
                            socket
                                .send(send(ClientMessage::Command(GameCommand::Move {
                                    entities: vec![citizen.id],
                                    target_x: citizen.position[0] + step,
                                    target_z: citizen.position[2],
                                    facing: None,
                                })))
                                .await?;
                        }
                    }
                }
                if ends_at.is_some_and(|at| Instant::now() >= at) {
                    socket.send(send(ClientMessage::LeaveLobby)).await?;
                    ends_at = None;
                }
            }
            ServerMessage::LeftLobby => {
                println!("left");
                break;
            }
            ServerMessage::MatchEnded { reason } => {
                println!("match ended: {reason:?}");
                break;
            }
            ServerMessage::Error { code, message } => {
                println!("refused ({code:?}): {message}");
                if !started {
                    break;
                }
            }
            _ => {}
        }
    }
    Ok(())
}
