//! The browser's end of the connection.
//!
//! `ewebsock` has one too, but from the first message it sends it has the
//! browser hand over every frame as a blob, which can only be read a moment
//! later. What a server says just before it closes (that it won't have this
//! version of the game, that the match is over) was then read after the
//! close, when nobody listened any more. It also kept every frame it had
//! read for as long as the page was open.

use std::rc::Rc;

use bevy::log::warn;
use ewebsock::{Options, WsEvent, WsMessage, WsReceiver};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{BinaryType, MessageEvent, WebSocket};

/// What the browser calls when something happens on the connection.
type Heard = Closure<dyn Fn(JsValue)>;

/// Sends messages. The connection closes with it.
pub struct WsSender {
    socket: WebSocket,
    /// The browser calls these for as long as the connection is there.
    _heard: [Heard; 4],
}

/// Open a connection to `url`. What happens on it comes out of the receiver
/// in the order it happened.
pub fn connect(url: &str, _: Options) -> ewebsock::Result<(WsSender, WsReceiver)> {
    let socket = WebSocket::new(url).map_err(words)?;
    // A buffer is there with its frame, a blob has to be read first.
    socket.set_binary_type(BinaryType::Arraybuffer);

    let (receiver, tell) = WsReceiver::new();
    let tell = Rc::new(tell);
    let hear = |event: fn(JsValue) -> WsEvent| {
        let tell = tell.clone();
        Heard::new(move |said| {
            let _ = tell(event(said));
        })
    };
    let heard = [
        hear(|_| WsEvent::Opened),
        hear(|said| WsEvent::Message(frame(&said))),
        // A browser doesn't say what went wrong.
        hear(|_| WsEvent::Error("Unknown error".to_owned())),
        hear(|_| WsEvent::Closed),
    ];
    let [opened, message, error, closed] = &heard;
    socket.set_onopen(Some(opened.as_ref().unchecked_ref()));
    socket.set_onmessage(Some(message.as_ref().unchecked_ref()));
    socket.set_onerror(Some(error.as_ref().unchecked_ref()));
    socket.set_onclose(Some(closed.as_ref().unchecked_ref()));
    let sender = WsSender {
        socket,
        _heard: heard,
    };
    Ok((sender, receiver))
}

/// What a message event brought.
fn frame(event: &JsValue) -> WsMessage {
    let data = event.unchecked_ref::<MessageEvent>().data();
    match data.dyn_into::<js_sys::ArrayBuffer>() {
        Ok(buffer) => WsMessage::Binary(js_sys::Uint8Array::new(&buffer).to_vec()),
        Err(other) => WsMessage::Text(other.as_string().unwrap_or_default()),
    }
}

/// An error from the browser, in words.
fn words(error: JsValue) -> String {
    error
        .dyn_ref::<js_sys::Error>()
        .map_or_else(|| format!("{error:?}"), |error| error.message().into())
}

impl WsSender {
    pub fn send(&mut self, message: WsMessage) {
        let sent = match &message {
            WsMessage::Binary(frame) => self.socket.send_with_u8_array(frame),
            WsMessage::Text(text) => self.socket.send_with_str(text),
            _ => Ok(()),
        };
        if let Err(error) = sent {
            warn!("Could not send a message: {}", words(error));
        }
    }

    pub fn close(&mut self) {
        // Closing one that is closed does nothing.
        let _ = self.socket.close();
    }
}

impl Drop for WsSender {
    fn drop(&mut self) {
        // What the browser would call goes with this.
        self.socket.set_onopen(None);
        self.socket.set_onmessage(None);
        self.socket.set_onerror(None);
        self.socket.set_onclose(None);
        self.close();
    }
}
