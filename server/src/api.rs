//! Accounts and histories over HTTP: what the game's Account panel and
//! History screen ask for. `protocol::history` has the paths and the JSON.
//!
//! Every request names its copy of the game by the copy's key, as
//! `Authorization: Bearer`, and the server goes by the key's hash. The
//! browser game asks from another origin, so every answer carries what a
//! browser needs to let the page read it, and a browser's preflight is
//! answered. Answers are private: nothing on the way may keep them.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use axum::body::Bytes;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Query, Request, State};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    ACCESS_CONTROL_MAX_AGE, AUTHORIZATION, CACHE_CONTROL, CONTENT_TYPE, ORIGIN, VARY,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use protocol::history::{
    ApiError, DeviceKey, HistoryPage, Kind, MatchId, SingleReport, ACCOUNT_PATH, DELETE_START_PATH,
    EMAIL_FINISH_PATH, EMAIL_START_PATH, EXPORT_PATH, HISTORY_PATH, MAX_ACCOUNT_BYTES,
    MAX_SINGLE_BYTES, SIGNIN_FINISH_PATH, SIGNIN_START_PATH, SIGNOUT_PATH, SINGLE_PATH,
};
use serde::{Deserialize, Serialize};

use crate::accounts::{self, Account, SingleKept, Store, Trouble};
use crate::record::KeyHash;
use crate::{http, signin, unix_now, AppState};

/// The routes, behind the origins allowed.
pub fn routes(state: AppState) -> Router<AppState> {
    let small = || DefaultBodyLimit::max(MAX_ACCOUNT_BYTES);
    Router::new()
        .route(
            ACCOUNT_PATH,
            get(account)
                .delete(signin::delete)
                .options(preflight)
                .layer(small()),
        )
        .route(
            SIGNIN_START_PATH,
            post(signin::signin_start).options(preflight).layer(small()),
        )
        .route(
            SIGNIN_FINISH_PATH,
            post(signin::signin_finish)
                .options(preflight)
                .layer(small()),
        )
        .route(
            EMAIL_START_PATH,
            post(signin::change_start).options(preflight).layer(small()),
        )
        .route(
            EMAIL_FINISH_PATH,
            post(signin::change_finish)
                .options(preflight)
                .layer(small()),
        )
        .route(
            SIGNOUT_PATH,
            post(signin::sign_out).options(preflight).layer(small()),
        )
        .route(
            DELETE_START_PATH,
            post(signin::delete_start).options(preflight).layer(small()),
        )
        .route(EXPORT_PATH, get(signin::export).options(preflight))
        .route(HISTORY_PATH, get(history).options(preflight))
        .route(
            SINGLE_PATH,
            post(single)
                .options(preflight)
                .layer(DefaultBodyLimit::max(MAX_SINGLE_BYTES)),
        )
        .route("/history/{id}", get(detail).options(preflight))
        .route("/history/{id}/replay", get(replay).options(preflight))
        .layer(middleware::from_fn_with_state(state, cross_origin))
}

/// Let the pages allowed read the answers, and answer a browser asking
/// whether it may send a request with a key.
pub(crate) async fn cross_origin(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let origin = request
        .headers()
        .get(ORIGIN)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    if !state.config.origin_allowed(origin.as_deref()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let asking = request.method() == Method::OPTIONS;
    let mut response = if asking {
        StatusCode::NO_CONTENT.into_response()
    } else {
        next.run(request).await
    };
    if let Some(origin) = origin.and_then(|origin| HeaderValue::from_str(&origin).ok()) {
        let headers = response.headers_mut();
        headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        headers.insert(VARY, HeaderValue::from_static("Origin"));
        if asking {
            headers.insert(
                ACCESS_CONTROL_ALLOW_METHODS,
                HeaderValue::from_static("GET, POST, DELETE"),
            );
            headers.insert(
                ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("authorization, content-type"),
            );
            headers.insert(ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("600"));
        }
    }
    response
}

/// Answered by `cross_origin` before it gets here.
pub(crate) async fn preflight() -> StatusCode {
    StatusCode::NO_CONTENT
}

/// A refusal: a word for the game and a sentence for the player.
pub fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        [(CACHE_CONTROL, HeaderValue::from_static("no-store"))],
        Json(ApiError {
            code: code.to_owned(),
            message: message.to_owned(),
        }),
    )
        .into_response()
}

/// A private answer, as JSON.
pub fn answer<T: Serialize>(body: &T) -> Response {
    (
        [(CACHE_CONTROL, HeaderValue::from_static("no-store"))],
        Json(body),
    )
        .into_response()
}

/// The database could not be asked.
pub fn away(trouble: &Trouble) -> Response {
    match trouble {
        // The database is there and said no: a fault of this server's, and
        // the only word of it.
        Trouble::Refused(why) => {
            tracing::warn!("an account request was refused by the database: {why}")
        }
        // The database is away, which the store says once when it finds
        // out; every request it then fails would only say it again. One
        // given up is only to be sent again.
        Trouble::Away(why) | Trouble::Again(why) => {
            tracing::debug!("an account request could not be answered: {why}")
        }
    }
    refuse(
        StatusCode::SERVICE_UNAVAILABLE,
        "unavailable",
        "Match history can't be reached right now. Try again later.",
    )
}

/// The key a request carries, by its hash.
pub fn device_of(headers: &HeaderMap) -> Option<KeyHash> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    DeviceKey::from_bearer(value).map(|key| accounts::key_hash(&key))
}

/// Where a request came from: the browser game always says, the desktop
/// game never.
pub fn platform_of(headers: &HeaderMap) -> &'static str {
    if headers.contains_key(ORIGIN) {
        "web"
    } else {
        "desktop"
    }
}

/// What every request needs: a store to ask, a sender within its limit,
/// and a key. Anything missing is answered here.
pub fn gate(
    state: &AppState,
    headers: &HeaderMap,
    peer: SocketAddr,
) -> Result<(Arc<Store>, KeyHash), Response> {
    let Some(store) = state.accounts.store() else {
        return Err(refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            "off",
            "This server keeps no match history.",
        ));
    };
    if !state
        .api_limiter
        .allow(http::sender(headers, peer), Instant::now())
    {
        state.metrics.inc_rate_limited_api();
        return Err(refuse(
            StatusCode::TOO_MANY_REQUESTS,
            "slow_down",
            "Too many requests. Wait a moment.",
        ));
    }
    let Some(device) = device_of(headers) else {
        return Err(refuse(
            StatusCode::UNAUTHORIZED,
            "no_key",
            "This copy of the game has no key.",
        ));
    };
    Ok((store.clone(), device))
}

/// The account behind a request's key, if it has one.
async fn account_of(store: &Store, device: &KeyHash) -> Result<Option<Account>, Response> {
    store
        .account(device)
        .await
        .map_err(|trouble| away(&trouble))
}

async fn account(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let (store, device) = match gate(&state, &headers, peer) {
        Ok(gated) => gated,
        Err(response) => return response,
    };
    match account_of(&store, &device).await {
        Ok(account) => answer(&Store::info(account.as_ref(), state.signin_on())),
        Err(response) => response,
    }
}

#[derive(Deserialize)]
struct HistoryQuery {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    offset: Option<u32>,
}

async fn history(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<HistoryQuery>,
) -> Response {
    let (store, device) = match gate(&state, &headers, peer) {
        Ok(gated) => gated,
        Err(response) => return response,
    };
    let kind = match query.kind.as_deref() {
        None | Some("" | "all") => None,
        Some(label) => match Kind::from_label(label) {
            Some(kind) => Some(kind),
            None => return refuse(StatusCode::BAD_REQUEST, "bad_request", "No such kind."),
        },
    };
    let account = match account_of(&store, &device).await {
        Ok(Some(account)) => account,
        // Nothing kept for this copy yet.
        Ok(None) => return answer(&HistoryPage::default()),
        Err(response) => return response,
    };
    let offset = query.offset.unwrap_or(0).min(1_000_000);
    match store.history(&account.id, kind, offset).await {
        Ok(page) => answer(&page),
        Err(trouble) => away(&trouble),
    }
}

/// A match the request's account was in: its id, if the path has one.
fn match_in(id: &str) -> Result<MatchId, Response> {
    MatchId::parse(id).ok_or_else(|| not_found())
}

fn not_found() -> Response {
    refuse(
        StatusCode::NOT_FOUND,
        "not_found",
        "That match is not in your history.",
    )
}

async fn detail(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let (store, device) = match gate(&state, &headers, peer) {
        Ok(gated) => gated,
        Err(response) => return response,
    };
    let id = match match_in(&id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let account = match account_of(&store, &device).await {
        Ok(Some(account)) => account,
        Ok(None) => return not_found(),
        Err(response) => return response,
    };
    match store.detail(&account.id, id).await {
        Ok(Some(detail)) => answer(&detail),
        Ok(None) => not_found(),
        Err(trouble) => away(&trouble),
    }
}

async fn replay(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let (store, device) = match gate(&state, &headers, peer) {
        Ok(gated) => gated,
        Err(response) => return response,
    };
    let id = match match_in(&id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let account = match account_of(&store, &device).await {
        Ok(Some(account)) => account,
        Ok(None) => return not_found(),
        Err(response) => return response,
    };
    match store.replay(&account.id, id).await {
        Ok(Some(bytes)) => (
            [
                (
                    CONTENT_TYPE,
                    HeaderValue::from_static("application/octet-stream"),
                ),
                (CACHE_CONTROL, HeaderValue::from_static("no-store")),
            ],
            bytes,
        )
            .into_response(),
        Ok(None) => refuse(
            StatusCode::NOT_FOUND,
            "not_found",
            "That match has no replay kept.",
        ),
        Err(trouble) => away(&trouble),
    }
}

async fn single(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (store, device) = match gate(&state, &headers, peer) {
        Ok(gated) => gated,
        Err(response) => return response,
    };
    // Each is kept, under whatever key it came with: taken by weight, so
    // a flood of them has a limit on what it can add to the database.
    let kilobytes = body.len().div_ceil(1024).max(1) as f64;
    if !state
        .single_limiter
        .spend(http::sender(&headers, peer), Instant::now(), kilobytes)
    {
        state.metrics.inc_rate_limited_api();
        return refuse(
            StatusCode::TOO_MANY_REQUESTS,
            "slow_down",
            "Too many matches reported. Try again later.",
        );
    }
    let report = match serde_json::from_slice::<SingleReport>(&body) {
        Ok(report) => report,
        Err(_) => {
            return refuse(
                StatusCode::BAD_REQUEST,
                "bad_request",
                "That report could not be read.",
            )
        }
    };
    if let Err(why) = report.validate() {
        return refuse(StatusCode::BAD_REQUEST, "bad_request", &why);
    }
    match store
        .keep_single(&device, platform_of(&headers), &report, unix_now())
        .await
    {
        Ok(SingleKept::Kept | SingleKept::Behind) => StatusCode::NO_CONTENT.into_response(),
        Ok(SingleKept::NotYours) => refuse(
            StatusCode::CONFLICT,
            "not_yours",
            "That match is not yours to report.",
        ),
        Ok(SingleKept::TooMany) => refuse(
            StatusCode::TOO_MANY_REQUESTS,
            "slow_down",
            "Too many matches reported this hour.",
        ),
        Err(trouble) => away(&trouble),
    }
}
