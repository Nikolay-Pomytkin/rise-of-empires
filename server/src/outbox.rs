//! The queue of frames waiting to be written to one connection.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use bytes::Bytes;
use protocol::ServerMessage;
use tokio::sync::mpsc::{self, error::TrySendError};
use tokio::sync::Notify;

/// Frames a connection may have waiting. At 20 updates a second this is
/// several seconds of a match; a client further behind than that is not
/// keeping up and is disconnected, so it can reconnect to a fresh keyframe.
const CAPACITY: usize = 256;

/// What the connection's writer is handed.
pub enum Out {
    Frame(Bytes),
    /// Write what is queued, then close the connection.
    Close,
}

/// The sending side of a connection. Cheap to clone; never blocks, so it is
/// safe to use from a match thread or while holding the hub's lock.
#[derive(Clone)]
pub struct Outbox {
    frames: mpsc::Sender<Out>,
    kicked: Arc<Notify>,
    slow: Arc<AtomicBool>,
}

/// The connection's side: the frames to write, and the signal to give up.
pub struct Inbox {
    pub frames: mpsc::Receiver<Out>,
    pub kicked: Arc<Notify>,
    /// Set when the connection was kicked because its outbox filled up.
    pub slow: Arc<AtomicBool>,
}

impl Outbox {
    pub fn new() -> (Self, Inbox) {
        let (tx, rx) = mpsc::channel(CAPACITY);
        let kicked = Arc::new(Notify::new());
        let slow = Arc::new(AtomicBool::new(false));
        (
            Self {
                frames: tx,
                kicked: kicked.clone(),
                slow: slow.clone(),
            },
            Inbox {
                frames: rx,
                kicked,
                slow,
            },
        )
    }

    /// Queue an encoded frame. Returns false if the connection is gone or
    /// too far behind; in the second case it is also told to close.
    pub fn send_frame(&self, frame: Bytes) -> bool {
        match self.frames.try_send(Out::Frame(frame)) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                self.slow.store(true, Ordering::Relaxed);
                self.kick();
                false
            }
            Err(TrySendError::Closed(_)) => false,
        }
    }

    /// Encode and queue a message.
    pub fn send(&self, message: &ServerMessage) -> bool {
        self.send_frame(Bytes::from(protocol::encode(message)))
    }

    /// Close the connection once everything queued so far is written.
    pub fn finish(&self) {
        if self.frames.try_send(Out::Close).is_err() {
            self.kick();
        }
    }

    /// Close the connection now, dropping whatever is queued.
    pub fn kick(&self) {
        self.kicked.notify_one();
    }
}
