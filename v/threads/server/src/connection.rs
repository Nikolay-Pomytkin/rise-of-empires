//! One WebSocket connection, from handshake to close.

use std::net::IpAddr;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket};
use bytes::Bytes;
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use protocol::{ClientMessage, ErrorCode, ServerMessage, PROTOCOL_VERSION};
use tokio::time::timeout;

use crate::outbox::{Inbox, Out, Outbox};
use crate::{accounts, hub, AppState};

/// How long a new connection has to say hello.
const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
/// How long one frame may take to write before the client is given up on.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// Largest command frame. An order for every unit a player could own is a
/// fraction of this.
const MAX_COMMAND_FRAME_BYTES: usize = 2048;
/// Messages a client may send in a burst, and per second after that. A
/// player giving orders as fast as they can click stays far below it.
const BURST: f64 = 60.0;
const PER_SECOND: f64 = 30.0;

/// What arrived on the socket.
enum Incoming {
    Frame(Bytes),
    /// Something a client of this protocol never sends.
    Unexpected,
    Closed,
}

/// Serve one connection until it closes. `platform` is where the game
/// runs: `web` or `desktop`; `network` is where it connects from
/// (`http::network_of`), for the hub to count the seats held for it.
pub async fn run(socket: WebSocket, state: AppState, platform: &'static str, network: IpAddr) {
    let (mut sink, mut stream) = socket.split();

    let hello = match timeout(HELLO_TIMEOUT, next(&mut stream)).await {
        Ok(Incoming::Frame(frame)) => protocol::decode::<ClientMessage>(&frame).ok(),
        Ok(Incoming::Unexpected) => None,
        Ok(Incoming::Closed) | Err(_) => return,
    };
    let (name, resume, device) = match hello {
        Some(ClientMessage::Hello {
            protocol_version,
            name,
            resume,
            device,
        }) if protocol_version == PROTOCOL_VERSION => (name, resume, device),
        Some(ClientMessage::Hello { .. }) => {
            state.metrics.inc_protocol_mismatches();
            let message =
                format!("This server speaks protocol version {PROTOCOL_VERSION}. Update the game.");
            refuse(&mut sink, ErrorCode::ProtocolMismatch, message).await;
            return;
        }
        _ => {
            refuse(&mut sink, ErrorCode::BadMessage, "Expected a hello.".into()).await;
            return;
        }
    };

    let (outbox, inbox) = Outbox::new();
    let kicked = inbox.kicked.clone();
    let slow = inbox.slow.clone();
    let mut writer = tokio::spawn(write(sink, inbox, state.config.keep_alive));
    // Only its hash is kept, and only where accounts are.
    let device = device
        .filter(|_| state.accounts.store().is_some())
        .map(|key| accounts::key_hash(&key));
    let (token, connection) =
        hub::lock(&state.hub).hello(&name, resume, device, platform, network, outbox.clone());

    let mut allowance = BURST;
    let mut refilled = Instant::now();
    let mut flush = false;
    loop {
        let frame = tokio::select! {
            incoming = next(&mut stream) => match incoming {
                Incoming::Frame(frame) => frame,
                Incoming::Unexpected => {
                    flush = fatal(&outbox, "Expected a binary frame.");
                    break;
                }
                Incoming::Closed => break,
            },
            _ = kicked.notified() => break,
            _ = &mut writer => break,
        };

        let now = Instant::now();
        allowance =
            (allowance + now.duration_since(refilled).as_secs_f64() * PER_SECOND).min(BURST);
        refilled = now;
        if allowance < 1.0 {
            outbox.send(&ServerMessage::Error {
                code: ErrorCode::RateLimited,
                message: "Too many messages. Slow down.".to_string(),
            });
            continue;
        }
        allowance -= 1.0;

        match protocol::decode::<ClientMessage>(&frame) {
            Ok(ClientMessage::Hello { .. }) => {
                flush = fatal(&outbox, "Already said hello.");
                break;
            }
            Ok(ClientMessage::Command(_)) if frame.len() > MAX_COMMAND_FRAME_BYTES => {
                flush = fatal(&outbox, "That command is too large.");
                break;
            }
            Ok(message) => hub::lock(&state.hub).handle(token, connection, message),
            Err(_) => {
                flush = fatal(&outbox, "That message could not be read.");
                break;
            }
        }
    }

    if slow.load(Ordering::Relaxed) {
        state.metrics.inc_kicked_slow();
    }
    hub::lock(&state.hub).disconnected(token, connection);
    if flush {
        // Let the error reach the client before the socket closes.
        let _ = timeout(WRITE_TIMEOUT, &mut writer).await;
    }
    writer.abort();
}

/// Queue the error that ends a connection, and the close behind it.
fn fatal(outbox: &Outbox, message: &str) -> bool {
    outbox.send(&ServerMessage::Error {
        code: ErrorCode::BadMessage,
        message: message.to_string(),
    });
    outbox.finish();
    true
}

/// Refuse a connection that has not got as far as a session.
async fn refuse(sink: &mut SplitSink<WebSocket, Message>, code: ErrorCode, message: String) {
    let frame = protocol::encode(&ServerMessage::Error { code, message });
    let _ = timeout(WRITE_TIMEOUT, async {
        let _ = sink.send(Message::Binary(frame.into())).await;
        let _ = sink.close().await;
    })
    .await;
}

/// The next frame of this protocol, skipping WebSocket keep-alives.
async fn next(stream: &mut SplitStream<WebSocket>) -> Incoming {
    loop {
        match stream.next().await {
            Some(Ok(Message::Binary(frame))) => return Incoming::Frame(frame),
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            Some(Ok(Message::Text(_))) => return Incoming::Unexpected,
            Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return Incoming::Closed,
        }
    }
}

/// Write queued frames to the socket until told to close, or until the
/// client stops taking them.
///
/// A connection with nothing queued for `keep_alive` is pinged. Something
/// on the way may close a WebSocket nothing has crossed for a while
/// (Cloudflare's proxy does, where the server's name goes through it), and
/// nothing crosses one whose player is waiting in a lobby. A client answers
/// a ping by itself, a browser's even from a tab in the background, where
/// the game itself is stopped.
async fn write(mut sink: SplitSink<WebSocket, Message>, mut inbox: Inbox, keep_alive: Duration) {
    loop {
        let out = match timeout(keep_alive, inbox.frames.recv()).await {
            Ok(Some(Out::Frame(frame))) => Message::Binary(frame),
            Ok(Some(Out::Close) | None) => break,
            Err(_) => Message::Ping(Bytes::new()),
        };
        match timeout(WRITE_TIMEOUT, sink.send(out)).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) | Err(_) => return,
        }
    }
    let _ = timeout(WRITE_TIMEOUT, sink.close()).await;
}
