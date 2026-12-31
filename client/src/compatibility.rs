//! Desktop multiplayer compatibility. Only the game's own server has a known
//! health endpoint. Other servers are checked by the WebSocket handshake.
//! Neither can name a download or choose the release the updater trusts.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use protocol::PROTOCOL_VERSION;
use serde::Deserialize;

use crate::net::{is_official, DEFAULT_SERVER_URL};

const TIMEOUT: Duration = Duration::from_secs(5);
const FRESH: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Open,
    Checking,
    Unreachable,
    ServerBehind,
    Update(u16),
    Incompatible,
}

impl Gate {
    pub fn notice(self) -> Option<&'static str> {
        match self {
            Self::Open | Self::Checking => None,
            Self::Unreachable => {
                Some("Could not check the server version. Try again or choose another server.")
            }
            Self::ServerBehind => Some(crate::net::SERVER_BEHIND),
            Self::Update(_) => Some(crate::net::OUTDATED),
            Self::Incompatible => Some("This server is incompatible with this copy of the game."),
        }
    }
}

/// One check at a time, owned by the current visit to the connection form.
/// Switching servers or leaving drops the slot a worker will write into.
#[derive(Default)]
pub enum Preflight {
    #[default]
    Idle,
    Checking {
        started: Instant,
        answer: Arc<OnceLock<Option<u16>>>,
    },
    Ready(Instant),
    Unreachable,
    Refused {
        address: String,
        reason: Gate,
    },
}

impl Preflight {
    /// Even after a successful check a deployment can change the answer.
    /// A refusal with no usable version cannot tell us which side is behind.
    pub fn refused(address: &str, version: Option<u16>) -> Self {
        let reason = match version {
            Some(v) if v > PROTOCOL_VERSION => Gate::Update(v),
            Some(v) if v < PROTOCOL_VERSION => Gate::ServerBehind,
            _ => Gate::Incompatible,
        };
        Self::Refused {
            address: address.to_owned(),
            reason,
        }
    }

    pub fn gate(&self, address: &str) -> Gate {
        if let Self::Refused {
            address: refused,
            reason,
        } = self
        {
            if refused == address || (is_official(refused) && is_official(address)) {
                return *reason;
            }
        }
        if !is_official(address) {
            return Gate::Open;
        }
        match self {
            Self::Ready(at) if at.elapsed() < FRESH => Gate::Open,
            Self::Unreachable => Gate::Unreachable,
            _ => Gate::Checking,
        }
    }

    /// Called while the form is visible and offline. Failed checks wait for
    /// Retry. A still-open form refreshes a successful check after a minute.
    pub fn poll(&mut self, address: &str) {
        if !is_official(address) {
            if self.gate(address) == Gate::Open {
                *self = Self::Idle;
            }
            return;
        }
        if self.gate(address) != Gate::Checking {
            return;
        }
        if let Self::Checking { started, answer } = self {
            if started.elapsed() >= TIMEOUT {
                *self = Self::Unreachable;
            } else if let Some(version) = answer.get().copied() {
                *self = match version {
                    Some(PROTOCOL_VERSION) => Self::Ready(Instant::now()),
                    Some(v) => Self::refused(DEFAULT_SERVER_URL, Some(v)),
                    None => Self::Unreachable,
                };
            }
            return;
        }

        let answer = Arc::new(OnceLock::new());
        let worker = answer.clone();
        let started = Instant::now();
        *self = match std::thread::Builder::new()
            .name("multiplayer compatibility".into())
            .spawn(move || {
                let _ = worker.set(server_protocol());
            }) {
            Ok(_) => Self::Checking { started, answer },
            Err(_) => Self::Unreachable,
        };
    }
}

/// No account key, session, player name or install ID. Don't follow a
/// redirect to a different server or read a replay-sized response.
fn server_protocol() -> Option<u16> {
    let url = crate::account::api_url("/healthz")?;
    probe(&url)
}

fn probe(url: &str) -> Option<u16> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .max_redirects(0)
        .build()
        .into();
    let mut response = agent
        .get(url)
        .header("Cache-Control", "no-cache")
        .call()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(8 * 1024)
        .read_to_vec()
        .ok()?;
    read_health(&bytes)
}

fn read_health(bytes: &[u8]) -> Option<u16> {
    #[derive(Deserialize)]
    struct Health {
        status: String,
        protocol_version: u16,
    }
    let health: Health = serde_json::from_slice(bytes).ok()?;
    (health.status == "ok" && health.protocol_version != 0).then_some(health.protocol_version)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUSTOM: &str = "wss://play.example/ws";

    #[test]
    fn only_the_wire_version_decides_who_needs_an_update() {
        for (version, expected) in [
            (Some(PROTOCOL_VERSION), Gate::Open),
            (
                Some(PROTOCOL_VERSION + 1),
                Gate::Update(PROTOCOL_VERSION + 1),
            ),
            (Some(PROTOCOL_VERSION - 1), Gate::ServerBehind),
            (None, Gate::Unreachable),
        ] {
            let answer = Arc::new(OnceLock::new());
            let mut check = Preflight::Checking {
                started: Instant::now(),
                answer: answer.clone(),
            };
            check.poll(DEFAULT_SERVER_URL);
            assert_eq!(check.gate(DEFAULT_SERVER_URL), Gate::Checking);
            answer.set(version).unwrap();
            check.poll(DEFAULT_SERVER_URL);
            assert_eq!(check.gate(DEFAULT_SERVER_URL), expected);
            assert_eq!(check.gate(CUSTOM), Gate::Open);
        }
        for unusable in [
            r#"{"status":"ok","game_version":"999.0.0"}"#,
            r#"{"status":"error","protocol_version":501}"#,
            r#"{"status":"ok","protocol_version":70000}"#,
            r#"{"status":"ok","protocol_version":0}"#,
            "no connection",
        ] {
            assert_eq!(read_health(unusable.as_bytes()), None);
        }
    }

    #[test]
    fn the_health_check_is_anonymous_and_ignores_the_release_number() {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/healthz", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut headers = Vec::new();
            for line in BufReader::new(&stream).lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                headers.push(line.to_lowercase());
            }
            let body = format!(
                r#"{{"status":"ok","game_version":"999.0.0","protocol_version":{PROTOCOL_VERSION},"accounts":"off"}}"#
            );
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            headers
        });
        assert_eq!(probe(&url), Some(PROTOCOL_VERSION));
        let headers = server.join().unwrap();
        assert_eq!(headers[0], "get /healthz http/1.1");
        assert!(headers
            .iter()
            .all(|line| !line.starts_with("authorization:") && !line.starts_with("cookie:")));
    }

    #[test]
    fn late_answers_and_refusals_cannot_follow_the_player_between_servers() {
        let answer = Arc::new(OnceLock::new());
        let mut check = Preflight::Checking {
            started: Instant::now(),
            answer: answer.clone(),
        };
        check.poll(CUSTOM);
        answer.set(Some(PROTOCOL_VERSION + 1)).unwrap();
        assert!(matches!(check, Preflight::Idle));
        assert_eq!(check.gate(CUSTOM), Gate::Open);
        assert_eq!(check.gate(DEFAULT_SERVER_URL), Gate::Checking);

        let mut check = Preflight::refused(CUSTOM, Some(PROTOCOL_VERSION + 1));
        check.poll(CUSTOM);
        assert_eq!(check.gate(CUSTOM), Gate::Update(PROTOCOL_VERSION + 1));
        assert_eq!(check.gate(DEFAULT_SERVER_URL), Gate::Checking);
        check.poll("wss://other.example/socket");
        assert_eq!(check.gate(CUSTOM), Gate::Open);
        for unknown in [None, Some(PROTOCOL_VERSION)] {
            assert_eq!(
                Preflight::refused(CUSTOM, unknown).gate(CUSTOM),
                Gate::Incompatible
            );
        }
    }

    #[test]
    fn a_timeout_never_authorizes_a_connection_even_if_the_worker_finishes() {
        let answer = Arc::new(OnceLock::new());
        let mut check = Preflight::Checking {
            started: Instant::now() - TIMEOUT,
            answer: answer.clone(),
        };
        check.poll(DEFAULT_SERVER_URL);
        answer.set(Some(PROTOCOL_VERSION)).unwrap();
        check.poll(DEFAULT_SERVER_URL);
        assert_eq!(check.gate(DEFAULT_SERVER_URL), Gate::Unreachable);
        assert_eq!(
            Preflight::Ready(Instant::now() - FRESH).gate(DEFAULT_SERVER_URL),
            Gate::Checking
        );
    }
}
