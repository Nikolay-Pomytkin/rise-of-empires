//! Requests to the game's server that want an answer: the account, the
//! match history, a replay. On desktop each goes on a thread of its own, as
//! `update.rs` asks for the newest version; in the browser the browser makes
//! it (an `XMLHttpRequest`). Nothing waits on one: a request is a
//! [`Pending`], which whatever asked looks at once a frame.
//!
//! These go to the game's own server (`account::api_url`). Account and
//! history requests carry this copy's key. Manual feedback is anonymous;
//! usage reports have their own way out (`telemetry.rs`).

use std::sync::{Arc, Mutex};

use protocol::history::ApiError;
use serde::de::DeserializeOwned;

/// The most of an answer that is read: a replay is the largest, and a
/// server keeps none over `protocol::replay::MAX_REPLAY_BYTES`.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
const MOST_BYTES: u64 = protocol::replay::MAX_REPLAY_BYTES as u64 * 2;
/// Seconds a request may take before it is given up.
#[cfg(not(test))]
const TIMEOUT_SECONDS: u64 = 20;

/// The server's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The body, read as `T`.
    pub fn json<T: DeserializeOwned>(&self) -> Option<T> {
        serde_json::from_slice(&self.body).ok()
    }

    /// What the server said when it refused: a word for the game and a
    /// sentence for the player.
    pub fn refusal(&self) -> ApiError {
        self.json().unwrap_or_else(|| ApiError {
            code: format!("http_{}", self.status),
            message: match self.status {
                401 => "The server didn't know this copy of the game.".to_owned(),
                404 => "The server has nothing kept for that.".to_owned(),
                429 => "Too many requests. Try again in a while.".to_owned(),
                status if status >= 500 => {
                    "The server can't do that right now. Try again later.".to_owned()
                }
                status => format!("The server refused (status {status})."),
            },
        })
    }
}

/// How a request ended: an answer, or why there was none (no network, no
/// server, too slow).
pub type Outcome = Result<Answer, String>;

/// The words for a request that never got an answer.
pub const UNREACHABLE: &str = "The server can't be reached right now.";

/// A request on its way. Clones share it.
#[derive(Clone, Default)]
pub struct Pending(Arc<Mutex<Option<Outcome>>>);

impl Pending {
    /// How it ended, once it has: given once, and `None` after.
    pub fn take(&self) -> Option<Outcome> {
        self.0.lock().ok()?.take()
    }

    fn settle(&self, outcome: Outcome) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = Some(outcome);
        }
    }

    /// One already ended: for a request that could not be made at all.
    pub fn failed(why: &str) -> Self {
        let pending = Self::default();
        pending.settle(Err(why.to_owned()));
        pending
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Delete,
}

impl Method {
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn word(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Delete => "DELETE",
        }
    }
}

/// A request to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    /// The `Authorization` header: `Bearer` and this copy's key.
    pub bearer: Option<String>,
    /// A JSON body.
    pub json: Option<String>,
}

/// Make `request`, and come back for the answer.
pub fn send(request: Request) -> Pending {
    let pending = Pending::default();
    start(request, pending.clone());
    pending
}

/// Tests make no requests: one never ends.
#[cfg(test)]
fn start(_request: Request, _pending: Pending) {}

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
fn start(request: Request, pending: Pending) {
    let worker = pending.clone();
    let started = std::thread::Builder::new()
        .name("server request".to_owned())
        .spawn(move || worker.settle(call(&request)));
    if let Err(err) = started {
        pending.settle(Err(format!("could not start a request: {err}")));
    }
}

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
fn agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(TIMEOUT_SECONDS)))
            // A refusal is an answer: its body says why.
            .http_status_as_error(false)
            .user_agent(concat!("RiseOfEmpires/", env!("CARGO_PKG_VERSION")))
            .build()
            .into()
    })
}

#[cfg(all(not(target_arch = "wasm32"), not(test)))]
fn call(request: &Request) -> Outcome {
    fn signed<B>(builder: ureq::RequestBuilder<B>, request: &Request) -> ureq::RequestBuilder<B> {
        match &request.bearer {
            Some(bearer) => builder.header("Authorization", bearer),
            None => builder,
        }
    }
    let agent = agent();
    let body = request.json.as_deref();
    let sent = match request.method {
        Method::Get => signed(agent.get(&request.url), request).call(),
        Method::Post => signed(agent.post(&request.url), request)
            .header("Content-Type", "application/json")
            .send(body.unwrap_or("")),
        Method::Delete => {
            let builder = signed(agent.delete(&request.url), request);
            match body {
                Some(body) => builder
                    .force_send_body()
                    .header("Content-Type", "application/json")
                    .send(body),
                None => builder.call(),
            }
        }
    };
    let mut response = sent.map_err(|err| {
        bevy::log::debug!("A request to the server went unanswered: {err}");
        UNREACHABLE.to_owned()
    })?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .with_config()
        .limit(MOST_BYTES)
        .read_to_vec()
        .map_err(|err| format!("the server's answer could not be read: {err}"))?;
    Ok(Answer { status, body })
}

#[cfg(all(target_arch = "wasm32", not(test)))]
fn start(request: Request, pending: Pending) {
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;

    let Ok(xhr) = web_sys::XmlHttpRequest::new() else {
        pending.settle(Err(UNREACHABLE.to_owned()));
        return;
    };
    if xhr
        .open_with_async(request.method.word(), &request.url, true)
        .is_err()
    {
        pending.settle(Err(UNREACHABLE.to_owned()));
        return;
    }
    xhr.set_response_type(web_sys::XmlHttpRequestResponseType::Arraybuffer);
    xhr.set_timeout((TIMEOUT_SECONDS * 1000) as u32);
    if let Some(bearer) = &request.bearer {
        let _ = xhr.set_request_header("Authorization", bearer);
    }
    if request.json.is_some() {
        let _ = xhr.set_request_header("Content-Type", "application/json");
    }
    // `loadend` comes once, however the request ended; a status of 0 means
    // it never reached the server (or the browser would not let it).
    let ended = {
        let xhr = xhr.clone();
        let pending = pending.clone();
        Closure::once_into_js(move || {
            let status = xhr.status().unwrap_or(0);
            if status == 0 {
                pending.settle(Err(UNREACHABLE.to_owned()));
                return;
            }
            let body = xhr
                .response()
                .ok()
                .filter(|body| body.is_object())
                .map(|body| js_sys::Uint8Array::new(&body).to_vec())
                .unwrap_or_default();
            pending.settle(Ok(Answer { status, body }));
        })
    };
    xhr.set_onloadend(Some(ended.unchecked_ref()));
    let sent = match &request.json {
        Some(json) => xhr.send_with_opt_str(Some(json)),
        None => xhr.send(),
    };
    if sent.is_err() {
        pending.settle(Err(UNREACHABLE.to_owned()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_reads_the_servers_words_or_says_what_the_status_means() {
        let said = Answer {
            status: 429,
            body: br#"{"code":"slow_down","message":"Wait a minute."}"#.to_vec(),
        };
        assert_eq!(said.refusal().code, "slow_down");
        assert_eq!(said.refusal().message, "Wait a minute.");
        let bare = Answer {
            status: 503,
            body: b"<html>".to_vec(),
        };
        assert_eq!(bare.refusal().code, "http_503");
        assert!(bare.refusal().message.contains("later"));
        assert!(!bare.ok());
        assert!(Answer {
            status: 204,
            body: Vec::new()
        }
        .ok());
    }

    #[test]
    fn a_request_that_could_not_be_made_has_ended_already() {
        let pending = Pending::failed(UNREACHABLE);
        assert_eq!(pending.take(), Some(Err(UNREACHABLE.to_owned())));
        assert_eq!(pending.take(), None, "given once");
        let waiting = send(Request {
            method: Method::Get,
            url: "http://127.0.0.1:9/".to_owned(),
            bearer: None,
            json: None,
        });
        assert_eq!(waiting.take(), None);
    }
}
