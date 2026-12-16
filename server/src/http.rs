//! The HTTP side: the WebSocket upgrade, the public lobby list, a health
//! check, the usage reports: taking them in (`/events`) and the page that
//! adds them up (`/stats`), and the accounts and histories (`api.rs`).

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use axum::body::Bytes;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Query, Request, State};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_ORIGIN, AUTHORIZATION, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE,
    ORIGIN, USER_AGENT, VARY, WWW_AUTHENTICATE,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use protocol::telemetry::{Report, EVENTS_PATH, MAX_REPORT_BYTES};
use protocol::MAX_CLIENT_FRAME_BYTES;
use serde::Serialize;

use crate::stats::{self, Stats};
use crate::{api, connection, edge, events, hub, unix_now, AppState, Events};

/// Most rows the CSV of reports holds.
const CSV_ROWS: u32 = 500_000;
/// Most reports the stats page adds up: they are all read into memory to
/// do it. A stretch with more is not added up; the page says so.
const STATS_ROWS: u32 = 500_000;
// However fast reports come, the limiter takes no more in a day than the
// page adds up: `/stats?days=1` always has an answer.
const _: () = assert!(
    events::Rates::REPORTS.overall_burst + events::Rates::REPORTS.overall_per_second * 86_400.0
        <= STATS_ROWS as f64
);

/// The one path answered whoever asks, with `CLOUDFLARE_ONLY` too: the
/// host's own health check comes from inside, through no proxy.
const HEALTH_PATH: &str = "/healthz";

pub fn router(state: AppState) -> Router {
    Router::new()
        .route(HEALTH_PATH, get(health))
        .route("/lobbies", get(lobbies))
        .route("/ws", get(websocket))
        .route(
            EVENTS_PATH,
            post(take_report).layer(DefaultBodyLimit::max(MAX_REPORT_BYTES)),
        )
        .route("/stats", get(stats_page))
        .route("/stats/events.csv", get(stats_csv))
        .merge(api::routes(state.clone()))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            through_cloudflare,
        ))
        .with_state(state)
}

/// The header Cloudflare is set to add to what it passes on from the
/// server's own name, carrying `EDGE_SECRET`.
const EDGE_SECRET_HEADER: &str = "x-edge-secret";
/// A mark this server puts on a request once it has seen the edge's secret
/// on it, for [`sender`]. Never taken from outside: whatever arrives under
/// this name is thrown away first.
const THROUGH_OUR_EDGE: &str = "x-rise-through-edge";

/// Whether a request carries `secret` as the edge would have added it.
fn carries(headers: &HeaderMap, secret: &str) -> bool {
    headers
        .get(EDGE_SECRET_HEADER)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|given| same(given, secret))
}

/// Turn away what did not come through Cloudflare, where the server is set
/// to: someone reaching it by its host's own name, past whatever Cloudflare
/// is set to stop. With `EDGE_SECRET` a request must carry the secret
/// Cloudflare adds under the server's own name; with `CLOUDFLARE_ONLY`
/// alone it must have reached the host from one of Cloudflare's addresses.
/// The health check is answered either way.
///
/// It also marks a request that carried the secret, so [`sender`] knows
/// `CF-Connecting-IP` on it is Cloudflare's word.
async fn through_cloudflare(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    request.headers_mut().remove(THROUGH_OUR_EDGE);
    let config = &state.config;
    let ours = config
        .edge_secret
        .as_deref()
        .is_some_and(|secret| carries(request.headers(), secret));
    if ours {
        request
            .headers_mut()
            .insert(THROUGH_OUR_EDGE, HeaderValue::from_static("1"));
    }
    if request.uri().path() != HEALTH_PATH {
        let passed_on = if config.edge_secret.is_some() {
            ours
        } else if config.cloudflare_only {
            let peer = request
                .extensions()
                .get::<ConnectInfo<SocketAddr>>()
                .map(|ConnectInfo(peer)| *peer);
            peer.is_some_and(|peer| edge::is_cloudflare(nearest(request.headers(), peer)))
        } else {
            true
        };
        if !passed_on {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    next.run(request).await
}

#[derive(Serialize)]
struct Health {
    status: &'static str,
    protocol_version: u16,
    connections: usize,
    sessions: usize,
    lobbies: usize,
    /// Match threads running.
    matches: usize,
    /// Whether usage reports are kept: `kept`, `off` (no `DATABASE_URL`)
    /// or `unavailable` (the database isn't answering, or its address
    /// can't be read).
    events: &'static str,
    /// Whether accounts and match histories are kept, in the same words.
    accounts: &'static str,
    /// Whether players can sign in by email: `on` or `off`.
    email: &'static str,
    /// Who sends those emails while they can: `cloudflare` or `resend`.
    #[serde(skip_serializing_if = "Option::is_none")]
    email_by: Option<&'static str>,
}

async fn health(State(state): State<AppState>) -> Json<Health> {
    let (lobbies, sessions) = hub::lock(&state.hub).counts();
    Json(Health {
        status: "ok",
        protocol_version: protocol::PROTOCOL_VERSION,
        connections: state.config.max_connections - state.connections.available_permits(),
        sessions,
        lobbies,
        matches: state.live_matches.load(Ordering::SeqCst),
        events: state.events.status(),
        accounts: state.accounts.status(),
        email: if state.signin_on() { "on" } else { "off" },
        email_by: state
            .mailer
            .as_ref()
            .filter(|_| state.signin_on())
            .map(|mailer| mailer.provider().label()),
    })
}

/// The public lobbies, as JSON. The game itself asks over its WebSocket;
/// this is for a web page or a look from the command line.
async fn lobbies(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let origin = origin_of(&headers);
    if !state.config.origin_allowed(origin) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let list = hub::lock(&state.hub).summaries();
    let mut response = Json(list).into_response();
    if let Some(origin) = origin.and_then(|origin| HeaderValue::from_str(origin).ok()) {
        let headers = response.headers_mut();
        headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        headers.insert(VARY, HeaderValue::from_static("Origin"));
    }
    response
}

async fn websocket(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if !state.config.origin_allowed(origin_of(&headers)) {
        return StatusCode::FORBIDDEN.into_response();
    }
    // One network's share first: someone at their limit takes none of
    // everyone's.
    let network = network_of(sender(&headers, peer));
    let most = state.config.max_connections_per_address;
    let Some(admitted) = state.callers.admit(network, most) else {
        warn_if_no_visitors(network);
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let Ok(permit) = state.connections.clone().try_acquire_owned() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    // A browser always says which page it is on; the desktop game never.
    let platform = if origin_of(&headers).is_some() {
        "web"
    } else {
        "desktop"
    };
    upgrade
        .max_message_size(MAX_CLIENT_FRAME_BYTES)
        .max_frame_size(MAX_CLIENT_FRAME_BYTES)
        .on_upgrade(move |socket| async move {
            connection::run(socket, state, platform, network).await;
            drop(permit);
            drop(admitted);
        })
}

/// The network an address is on, which is what a limit on connections
/// counts: an IPv4 address itself, and the first half of an IPv6 one, as
/// the second half is the sender's to choose (a home or a server is given
/// a whole /64).
pub(crate) fn network_of(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => IpAddr::V6((u128::from(address) & !u128::from(u64::MAX)).into()),
        v4 => v4,
    }
}

/// Whether `address` can be a visitor's own: not one of Cloudflare's, and
/// not one that only means something inside a network (loopback, private,
/// link-local, a carrier's shared range).
fn can_be_a_visitors(address: IpAddr) -> bool {
    if edge::is_cloudflare(address) {
        return false;
    }
    match address.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            let shared = a == 100 && (64..128).contains(&b);
            !(v4.is_loopback() || v4.is_private() || v4.is_link_local() || shared)
        }
        IpAddr::V6(v6) => {
            let first = v6.segments()[0];
            let (unique_local, link_local) = (first & 0xfe00 == 0xfc00, first & 0xffc0 == 0xfe80);
            !(v6.is_loopback() || unique_local || link_local)
        }
    }
}

/// A connection was turned away because `network` has its share open. If
/// that address is no visitor's, the server is being handed a proxy's
/// address for everyone, and all its visitors are sharing one share: say
/// so in the log, once, so whoever runs it can tell that from a crowd. The
/// address is not logged.
fn warn_if_no_visitors(network: IpAddr) {
    static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if can_be_a_visitors(network) || SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    tracing::warn!(
        "a connection was turned away because its address has its share open, and that \
         address is a proxy's or a private one, not a visitor's: the server may be counting \
         every visitor as one. Check that the proxy in front sends X-Real-IP (and Cloudflare \
         CF-Connecting-IP); until then, raise MAX_CONNECTIONS_PER_ADDRESS"
    );
}

/// How many connections each network has open, in memory only.
#[derive(Default)]
pub struct Callers {
    open: Mutex<HashMap<IpAddr, usize>>,
}

impl Callers {
    /// Count one more connection from `network`, unless it has `most`
    /// already. It is counted until what is returned is dropped.
    pub fn admit(self: &Arc<Self>, network: IpAddr, most: usize) -> Option<Admitted> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let count = open.entry(network).or_insert(0);
        if *count >= most {
            return None;
        }
        *count += 1;
        Some(Admitted {
            callers: self.clone(),
            network,
        })
    }

    #[cfg(test)]
    fn open(&self, network: IpAddr) -> usize {
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.get(&network).copied().unwrap_or(0)
    }
}

/// A connection counted against its network, for as long as this lives.
pub struct Admitted {
    callers: Arc<Callers>,
    network: IpAddr,
}

impl Drop for Admitted {
    fn drop(&mut self) {
        let mut open = self
            .callers
            .open
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = open.get_mut(&self.network) {
            *count = count.saturating_sub(1);
            // Nothing is kept of a network with no connection open.
            if *count == 0 {
                open.remove(&self.network);
            }
        }
    }
}

fn origin_of(headers: &HeaderMap) -> Option<&str> {
    headers.get(ORIGIN).and_then(|value| value.to_str().ok())
}

/// Take a usage report from a game. The answer says only whether it was
/// taken: a game never waits for it or reads it.
async fn take_report(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    if !state.config.origin_allowed(origin_of(&headers)) {
        return StatusCode::FORBIDDEN;
    }
    if !state.limiter.allow(sender(&headers, peer), Instant::now()) {
        return StatusCode::TOO_MANY_REQUESTS;
    }
    // A browser sends it as plain text, the desktop game as JSON: read
    // either as what it is.
    let Ok(report) = serde_json::from_slice::<Report>(&body) else {
        return StatusCode::BAD_REQUEST;
    };
    if report.validate().is_err() {
        return StatusCode::BAD_REQUEST;
    }
    let store = match &state.events {
        // Nowhere to keep it. The game is not told: it has done its part.
        Events::Off => return StatusCode::NO_CONTENT,
        Events::Unavailable => return StatusCode::SERVICE_UNAVAILABLE,
        Events::Kept(store) => store.clone(),
    };
    let agent = if report.platform == "web" {
        headers
            .get(USER_AGENT)
            .and_then(|value| value.to_str().ok())
            .map(events::agent_of)
            .unwrap_or_default()
    } else {
        String::new()
    };
    // The store says so itself, once, when the database stops answering.
    match store.keep(unix_now(), &agent, &report).await {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(_) => StatusCode::SERVICE_UNAVAILABLE,
    }
}

/// The address a header names: the first, of a list.
fn named(headers: &HeaderMap, name: &str) -> Option<IpAddr> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .and_then(|list| list.split(',').next())
        .and_then(|address| address.trim().parse().ok())
}

/// The address that reached the host the server runs on: Railway's
/// `X-Real-IP`, which its proxy sets itself, else the first of
/// `X-Forwarded-For`; with no proxy it is the connection's own. Behind
/// Cloudflare this is Cloudflare's address, not the visitor's.
fn nearest(headers: &HeaderMap, peer: SocketAddr) -> IpAddr {
    named(headers, "x-real-ip")
        .or_else(|| named(headers, "x-forwarded-for"))
        .unwrap_or_else(|| peer.ip())
}

/// The address a request came from, for the limiter and nothing else.
/// Each proxy in front says whose request it is passing on, and the
/// outermost knows the visitor: Cloudflare's `CF-Connecting-IP` where the
/// request came through Cloudflare, else whoever reached the host
/// ([`nearest`]).
///
/// `CF-Connecting-IP` is believed only from one of Cloudflare's own
/// addresses (`edge::is_cloudflare`), or on a request that carried the
/// edge's secret ([`through_cloudflare`] marks those). The server can also
/// be reached by its host's name, past Cloudflare, and a request sent that
/// way may carry any header its sender likes: one naming a new visitor each
/// time would otherwise have every limit by address to itself.
pub(crate) fn sender(headers: &HeaderMap, peer: SocketAddr) -> IpAddr {
    let nearest = nearest(headers, peer);
    named(headers, "cf-connecting-ip")
        .filter(|_| headers.contains_key(THROUGH_OUR_EDGE) || edge::is_cloudflare(nearest))
        .unwrap_or(nearest)
}

/// The stretch of days a stats request asks for.
fn days_asked(query: &HashMap<String, String>) -> u32 {
    query
        .get("days")
        .and_then(|days| days.parse::<u32>().ok())
        .map_or(stats::DEFAULT_STRETCH, |days| days.clamp(1, 366))
}

/// Whether a request carries the stats password: as HTTP Basic's password
/// (a browser asks for it; any user name does) or as a bearer token.
fn authorized(headers: &HeaderMap, token: &str) -> bool {
    let Some(given) = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    if let Some(bearer) = given.strip_prefix("Bearer ") {
        return same(bearer.trim(), token);
    }
    let Some(basic) = given.strip_prefix("Basic ") else {
        return false;
    };
    let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(basic.trim()) else {
        return false;
    };
    let Ok(pair) = String::from_utf8(decoded) else {
        return false;
    };
    pair.split_once(':')
        .is_some_and(|(_, password)| same(password, token))
}

/// Whether two texts are the same, taking as long to say so wherever they
/// first differ.
fn same(given: &str, wanted: &str) -> bool {
    let (given, wanted) = (given.as_bytes(), wanted.as_bytes());
    let mut differs = given.len() ^ wanted.len();
    for index in 0..wanted.len() {
        differs |= usize::from(given.get(index).copied().unwrap_or(0) ^ wanted[index]);
    }
    differs == 0
}

/// What a stats request is answered with before any figures: nothing at
/// all where there is no page, a request for the password without it, and
/// with it, word that there is no database to read where that is so.
fn stats_gate(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<std::sync::Arc<events::Store>, Response> {
    let token = match (&state.config.stats_token, &state.events) {
        (None, _) | (_, Events::Off) => return Err(StatusCode::NOT_FOUND.into_response()),
        (Some(token), _) => token,
    };
    if !authorized(headers, token) {
        let ask = HeaderValue::from_static("Basic realm=\"Rise RTS stats\", charset=\"UTF-8\"");
        return Err((StatusCode::UNAUTHORIZED, [(WWW_AUTHENTICATE, ask)]).into_response());
    }
    match &state.events {
        Events::Kept(store) => Ok(store.clone()),
        Events::Off | Events::Unavailable => Err(no_database(
            "DATABASE_URL can't be read, so no usage reports are kept. The server's log says what is wrong with it.",
        )),
    }
}

/// The answer when the reports can't be read: said in words, since it is
/// their owner who is asking.
fn no_database(why: &str) -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        private("text/plain; charset=utf-8"),
        why.to_owned(),
    )
        .into_response()
}

/// Headers of a private answer: not to be kept by anything on the way.
fn private(content_type: &'static str) -> [(axum::http::HeaderName, HeaderValue); 2] {
    [
        (CONTENT_TYPE, HeaderValue::from_static(content_type)),
        (CACHE_CONTROL, HeaderValue::from_static("no-store")),
    ]
}

/// The stats page, behind the password.
async fn stats_page(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let store = match stats_gate(&state, &headers) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let days = days_asked(&query);
    let keep_days = state.config.events_keep_days;
    let now = unix_now();
    let since = stats::since(now, days);
    let read = async {
        let Some(reports) = store.since(since, STATS_ROWS).await? else {
            return Ok(None);
        };
        Ok::<_, String>(Some((
            reports,
            store.first_seen(since).await?,
            store.count().await?,
        )))
    };
    // Counts only, and only where the accounts are answering.
    let accounts = match state.accounts.store() {
        Some(store) => store.counts().await.ok(),
        None => None,
    };
    let (reports, first_seen, held) = match read.await {
        Ok(Some(read)) => read,
        Ok(None) => {
            return (
                private("text/plain; charset=utf-8"),
                format!(
                    "More than {STATS_ROWS} usage reports arrived in the last {days} days: \
                     too many to add up at once. Ask for a shorter stretch \
                     (/stats?days=1), or take them as they are (/stats/events.csv?days=1)."
                ),
            )
                .into_response();
        }
        Err(err) => {
            tracing::warn!("the stats page could not be made: {err}");
            return no_database("The database isn't answering. The server's log says more.");
        }
    };
    // Adding a long stretch up takes a while: not on the threads that
    // carry the matches' messages.
    let page = tokio::task::spawn_blocking(move || {
        let stats = Stats::of(&reports, &first_seen, now, days);
        stats::page(&stats, held, keep_days, accounts.as_ref())
    })
    .await;
    match page {
        Ok(page) => (private("text/html; charset=utf-8"), page).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// The reports themselves as CSV, behind the same password.
async fn stats_csv(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let store = match stats_gate(&state, &headers) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let since = stats::since(unix_now(), days_asked(&query));
    match store.csv(since, CSV_ROWS).await {
        Ok(csv) => (
            private("text/csv; charset=utf-8"),
            [(
                CONTENT_DISPOSITION,
                HeaderValue::from_static("attachment; filename=\"rise-events.csv\""),
            )],
            csv,
        )
            .into_response(),
        Err(err) => {
            tracing::warn!("the reports could not be read: {err}");
            no_database("The database isn't answering. The server's log says more.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(name: &'static str, value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(name, HeaderValue::from_str(value).unwrap());
        headers
    }

    #[test]
    fn the_password_is_taken_as_basic_or_bearer_and_nothing_else() {
        let token = "correct-horse-battery";
        let basic = |pair: &str| {
            let encoded = base64::engine::general_purpose::STANDARD.encode(pair);
            with("authorization", &format!("Basic {encoded}"))
        };
        assert!(authorized(&basic("me:correct-horse-battery"), token));
        assert!(authorized(&basic(":correct-horse-battery"), token));
        assert!(authorized(
            &with("authorization", "Bearer correct-horse-battery"),
            token
        ));

        assert!(!authorized(&HeaderMap::new(), token));
        assert!(!authorized(&basic("me:wrong"), token));
        assert!(!authorized(&basic("correct-horse-battery"), token));
        assert!(!authorized(
            &basic("me:correct-horse-battery-and-more"),
            token
        ));
        assert!(!authorized(&basic("me:correct-horse"), token));
        assert!(!authorized(
            &with("authorization", "Basic not base64!"),
            token
        ));
        assert!(!authorized(
            &with("authorization", "correct-horse-battery"),
            token
        ));
        assert!(!authorized(&with("authorization", "Bearer "), token));
    }

    #[test]
    fn a_request_is_counted_against_the_visitor_not_the_proxy() {
        let peer: SocketAddr = "10.0.0.9:4000".parse().unwrap();
        let visitor: IpAddr = "203.0.113.7".parse().unwrap();
        assert_eq!(sender(&HeaderMap::new(), peer), peer.ip());
        assert_eq!(sender(&with("x-real-ip", "203.0.113.7"), peer), visitor);
        assert_eq!(
            sender(&with("x-forwarded-for", "203.0.113.7, 10.0.0.1"), peer),
            visitor
        );
        assert_eq!(
            sender(&with("x-real-ip", "not an address"), peer),
            peer.ip()
        );
        // Behind Cloudflare, Railway's header names Cloudflare.
        let mut both = with("x-real-ip", "172.70.1.1");
        both.insert("cf-connecting-ip", HeaderValue::from_static("2001:db8::7"));
        assert_eq!(
            sender(&both, peer),
            "2001:db8::7".parse::<IpAddr>().unwrap()
        );
    }

    #[test]
    fn cloudflare_s_header_is_believed_only_from_cloudflare() {
        let peer: SocketAddr = "10.0.0.9:4000".parse().unwrap();
        let made_up = HeaderValue::from_static("198.51.100.1");
        // Straight to the host, past Cloudflare: Railway names who it was.
        let mut past = with("x-real-ip", "203.0.113.7");
        past.insert("cf-connecting-ip", made_up.clone());
        assert_eq!(
            sender(&past, peer),
            "203.0.113.7".parse::<IpAddr>().unwrap()
        );
        // With no proxy at all, it is the connection's own address.
        assert_eq!(
            sender(&with("cf-connecting-ip", "198.51.100.1"), peer),
            peer.ip()
        );
        // Through Cloudflare over IPv6.
        let mut through = with("x-real-ip", "2606:4700::6810:1");
        through.insert("cf-connecting-ip", made_up);
        assert_eq!(
            sender(&through, peer),
            "198.51.100.1".parse::<IpAddr>().unwrap()
        );
        // A header that names nobody leaves Cloudflare's own address.
        let mut odd = with("x-real-ip", "172.70.1.1");
        odd.insert("cf-connecting-ip", HeaderValue::from_static("nobody"));
        assert_eq!(sender(&odd, peer), "172.70.1.1".parse::<IpAddr>().unwrap());
        // One that carried the edge's secret is Cloudflare's word wherever
        // it reached the host from.
        let mut marked = with("cf-connecting-ip", "198.51.100.1");
        marked.insert(THROUGH_OUR_EDGE, HeaderValue::from_static("1"));
        assert_eq!(
            sender(&marked, peer),
            "198.51.100.1".parse::<IpAddr>().unwrap()
        );
    }

    #[test]
    fn the_edges_secret_is_one_header_and_all_of_it() {
        let secret = "test-only-xxxxxxxxxxxxxxxxxxxxxxxx";
        let with = |name: &'static str, value: &'static str| {
            let mut headers = HeaderMap::new();
            headers.insert(name, HeaderValue::from_static(value));
            headers
        };
        assert!(carries(&with(EDGE_SECRET_HEADER, secret), secret));
        assert!(!carries(&HeaderMap::new(), secret));
        assert!(!carries(&with(EDGE_SECRET_HEADER, "test-only"), secret));
        assert!(!carries(
            &with(EDGE_SECRET_HEADER, "test-only-xxxxxxxxxxxxxxxxxxxxxxxx!"),
            secret
        ));
        assert!(!carries(&with("x-other", secret), secret));
    }

    #[test]
    fn a_proxys_address_is_told_from_a_visitors() {
        let visitors = |text: &str| can_be_a_visitors(text.parse().unwrap());
        assert!(visitors("203.0.113.7"));
        assert!(visitors("2001:db8::1"));
        // Cloudflare's, Railway's inside address, and ones that mean
        // something only inside a network.
        for no_ones in [
            "172.70.1.1",
            "2606:4700::1",
            "100.64.0.3",
            "10.0.0.4",
            "192.168.1.1",
            "127.0.0.1",
            "::ffff:10.0.0.4",
            "::1",
            "fd12:3456::1",
            "fe80::1",
        ] {
            assert!(!visitors(no_ones), "{no_ones}");
        }
    }

    #[test]
    fn each_network_has_a_share_of_the_connections() {
        let callers = Arc::new(Callers::default());
        let home: IpAddr = "203.0.113.7".parse().unwrap();
        let other: IpAddr = "203.0.113.8".parse().unwrap();
        let first = callers.admit(home, 2).unwrap();
        let second = callers.admit(home, 2).unwrap();
        assert!(callers.admit(home, 2).is_none());
        // Someone else is not kept out with them.
        let theirs = callers.admit(other, 2).unwrap();
        // A connection closed makes room for another.
        drop(first);
        let third = callers.admit(home, 2).unwrap();
        assert!(callers.admit(home, 2).is_none());
        drop((second, third, theirs));
        assert_eq!((callers.open(home), callers.open(other)), (0, 0));
        assert!(callers.open.lock().unwrap().is_empty());
    }

    #[test]
    fn an_ipv6_network_is_counted_as_one() {
        let network = |text: &str| network_of(text.parse().unwrap());
        assert_eq!(
            network("203.0.113.7"),
            "203.0.113.7".parse::<IpAddr>().unwrap()
        );
        assert_eq!(network("::ffff:203.0.113.7"), network("203.0.113.7"));
        assert_eq!(
            network("2001:db8:1:2:aaaa:bbbb:cccc:dddd"),
            "2001:db8:1:2::".parse::<IpAddr>().unwrap()
        );
        assert_eq!(network("2001:db8:1:2::1"), network("2001:db8:1:2:ffff::9"));
        assert_ne!(network("2001:db8:1:2::1"), network("2001:db8:1:3::1"));
    }

    #[test]
    fn a_stretch_asked_for_is_kept_within_reason() {
        let asked = |days: &str| days_asked(&HashMap::from([("days".to_owned(), days.to_owned())]));
        assert_eq!(days_asked(&HashMap::new()), stats::DEFAULT_STRETCH);
        assert_eq!(asked("7"), 7);
        assert_eq!(asked("0"), 1);
        assert_eq!(asked("100000"), 366);
        assert_eq!(asked("a week"), stats::DEFAULT_STRETCH);
    }
}
