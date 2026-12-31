//! Cookie-authenticated JSON API, streamed CSV export, and admin SPA for `/stats`.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{ConnectInfo, Path as UrlPath, Query, Request, State};
use axum::http::header::{
    AUTHORIZATION, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE, COOKIE, SET_COOKIE,
    WWW_AUTHENTICATE,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use bytes::Bytes;
use futures_util::TryStreamExt;
use protocol::history::{difficulty_label, map_label, opening_label, victory_label, MatchId};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use shared::{AiDifficulty, MapKind, Opening, VictoryCondition};
use sqlx::Row;

use crate::config::Config;
use crate::stats_db::{
    self, AccountsQuery, ExclusionEntry, FilterOptions, LiveSummary, MatchesQuery, QueryFilter,
    ResolvedExclusions, StorageStats,
};
use crate::{accounts, events, http, hub, signin, stats, unix_now, AppState, Events};

const SESSION_COOKIE: &str = "rise_stats_session";
const SESSION_MAX_AGE: i64 = 7 * 86_400;
const HMAC_BLOCK: usize = 64;
/// The tutorial's steps by number, from 1, as the client counts them
/// (`STEPS` in `client/src/ui/tutorial/steps.rs`; a test there compares the
/// two). Reports already kept name steps by number: only ever add to the end.
const TUTORIAL_STEPS: [&str; 26] = [
    "Select your citizens",
    "Build a farm",
    "Cut wood",
    "Quarry stone",
    "Train citizens",
    "Build a barracks",
    "Raise an army",
    "Attack",
    "Build a library",
    "Start your research",
    "Send out a scout",
    "Enter a new age",
    "Found a second city",
    "Build a university",
    "Train scholars",
    "Build a market",
    "Sell at the market",
    "Work a rare resource",
    "Open a trade route",
    "Build a stable",
    "Set a rally point",
    "Raise a mixed army",
    "March on your rival",
    "Guard your home",
    "Take the capital",
    "Hold the city",
];
const FALLBACK_HTML: &str = concat!(
    "<!DOCTYPE html>\n",
    "<html lang=\"en\"><head><meta charset=\"utf-8\">",
    "<title>Rise of Empires Stats</title></head>",
    "<body><p>Rise of Empires Stats</p></body></html>\n"
);
const CSV_HEADER: &str =
    "at,install,session,version,platform,agent,country,lang,device_hash,kind,data\n";
const CSV_SQL: &str = "
    SELECT EXTRACT(EPOCH FROM at)::bigint AS at,
           install, session, version, platform, agent, country, lang,
           device_hash, kind, data::text AS data
    FROM events
    WHERE at >= to_timestamp($1::bigint)
      AND at <= to_timestamp($2::bigint)
      AND ($3::text IS NULL OR platform = $3)
      AND ($4::text IS NULL OR version = $4)
      AND ($5::text IS NULL OR country = $5)
      AND ($6::text IS NULL OR kind NOT IN ('match_start', 'campaign')
           OR (kind = 'campaign' AND $6 = 'campaign')
           OR (kind = 'match_start' AND lower(coalesce(data->>'mode', '')) = $6))
      AND (cardinality($7::text[]) = 0 OR install <> ALL ($7))
      AND (cardinality($8::text[]) = 0 OR ip_hash <> ALL ($8))
      AND (cardinality($9::text[]) = 0 OR device_hash <> ALL ($9))
    ORDER BY at, id
";

/// Short-lived JSON cache for dashboard endpoints.
#[derive(Default)]
pub struct StatsCache {
    entries: Mutex<HashMap<String, (Instant, serde_json::Value)>>,
}

impl StatsCache {
    const TTL: Duration = Duration::from_secs(60);
    const MAX_ENTRIES: usize = 128;

    pub fn get(&self, key: &str) -> Option<serde_json::Value> {
        let mut map = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        map.retain(|_, (at, _)| now.saturating_duration_since(*at) < Self::TTL);
        map.get(key).map(|(_, value)| value.clone())
    }

    pub fn put(&self, key: String, value: serde_json::Value) {
        self.put_at(key, value, Instant::now());
    }

    fn put_at(&self, key: String, value: serde_json::Value, at: Instant) {
        let mut map = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        map.retain(|_, (stored, _)| at.saturating_duration_since(*stored) < Self::TTL);
        if map.len() >= Self::MAX_ENTRIES && !map.contains_key(&key) {
            if let Some(oldest) = map
                .iter()
                .min_by_key(|(_, (stored, _))| *stored)
                .map(|(k, _)| k.clone())
            {
                map.remove(&oldest);
            }
        }
        map.insert(key, (at, value));
    }

    pub fn clear(&self) {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut key_block = [0u8; HMAC_BLOCK];
    if key.len() > HMAC_BLOCK {
        let hashed = Sha256::digest(key);
        key_block[..hashed.len()].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; HMAC_BLOCK];
    let mut opad = [0x5cu8; HMAC_BLOCK];
    for i in 0..HMAC_BLOCK {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let inner_hash = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    outer.finalize().into()
}

pub fn sign_session(token: &str, issued_at: i64) -> String {
    let mac = hmac_sha256(
        token.as_bytes(),
        format!("rise-stats-v1:{issued_at}").as_bytes(),
    );
    format!("{issued_at}.{}", protocol::history::hex(&mac))
}

pub fn verify_session(cookie_val: &str, token: &str, now: i64) -> bool {
    let Some((issued, mac)) = cookie_val.split_once('.') else {
        return false;
    };
    let Ok(issued_at) = issued.parse::<i64>() else {
        return false;
    };
    if issued_at > now.saturating_add(60) || now.saturating_sub(issued_at) > SESSION_MAX_AGE {
        return false;
    }
    let expected = protocol::history::hex(&hmac_sha256(
        token.as_bytes(),
        format!("rise-stats-v1:{issued_at}").as_bytes(),
    ));
    http::same(mac, &expected)
}

fn extract_cookie(headers: &HeaderMap) -> Option<&str> {
    let header = headers.get(COOKIE)?.to_str().ok()?;
    extract_cookie_value(header)
}

fn extract_cookie_value(header: &str) -> Option<&str> {
    header.split(';').find_map(|part| {
        let part = part.trim();
        part.strip_prefix(SESSION_COOKIE)
            .and_then(|rest| rest.strip_prefix('='))
            .map(str::trim)
            .filter(|value| !value.is_empty())
    })
}

struct AuthLook {
    method: Option<&'static str>,
    bad_authorization: bool,
}

fn look_auth(headers: &HeaderMap, token: &str, now: i64) -> AuthLook {
    if headers.contains_key(AUTHORIZATION) {
        match headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
        {
            Some(given) if given.starts_with("Bearer ") => {
                let bearer = given[7..].trim();
                if http::same(bearer, token) {
                    return AuthLook {
                        method: Some("bearer"),
                        bad_authorization: false,
                    };
                }
                return AuthLook {
                    method: None,
                    bad_authorization: true,
                };
            }
            Some(given) if given.starts_with("Basic ") => {
                if http::authorized(headers, token) {
                    return AuthLook {
                        method: Some("basic"),
                        bad_authorization: false,
                    };
                }
                return AuthLook {
                    method: None,
                    bad_authorization: true,
                };
            }
            _ => {
                return AuthLook {
                    method: None,
                    bad_authorization: true,
                };
            }
        }
    }
    if let Some(value) = extract_cookie(headers) {
        let good = verify_session(value, token, now);
        return AuthLook {
            method: good.then_some("cookie"),
            bad_authorization: !good,
        };
    }
    AuthLook {
        method: None,
        bad_authorization: false,
    }
}

enum Challenge {
    Json,
    Basic,
}

fn stats_enabled(state: &AppState) -> bool {
    state.config.stats_token.is_some() && !matches!(state.events, Events::Off)
}

fn stats_token(state: &AppState) -> Result<&str, Response> {
    state
        .config
        .stats_token
        .as_deref()
        .ok_or_else(|| StatusCode::NOT_FOUND.into_response())
}

fn db_ready(state: &AppState) -> bool {
    matches!(&state.events, Events::Kept(store) if store.answering())
}

fn json_error(status: StatusCode, message: &str) -> Response {
    let mut response = (status, Json(serde_json::json!({ "error": message }))).into_response();
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn json_ok(value: impl Serialize) -> Response {
    let mut response = Json(value).into_response();
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn no_content() -> Response {
    let mut response = StatusCode::NO_CONTENT.into_response();
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn unauthorized(challenge: Challenge) -> Response {
    match challenge {
        Challenge::Json => json_error(StatusCode::UNAUTHORIZED, "Unauthorized"),
        Challenge::Basic => {
            let ask = HeaderValue::from_static("Basic realm=\"Rise RTS stats\", charset=\"UTF-8\"");
            (
                StatusCode::UNAUTHORIZED,
                [
                    (WWW_AUTHENTICATE, ask),
                    (CACHE_CONTROL, HeaderValue::from_static("no-store")),
                ],
            )
                .into_response()
        }
    }
}

/// Refuses a network that has no tries left, whatever it brings.
fn has_tries(state: &AppState, from: IpAddr) -> Result<(), Response> {
    if !state.auth_limiter.is_spent(from, Instant::now()) {
        return Ok(());
    }
    state.metrics.inc_rate_limited_auth();
    Err(json_error(
        StatusCode::TOO_MANY_REQUESTS,
        "Too many failed attempts. Please wait and try again.",
    ))
}

/// Who asks ([`look_auth`]). A wrong password or cookie takes one of its
/// network's tries; bringing neither takes none.
fn look_limited(
    state: &AppState,
    headers: &HeaderMap,
    peer: SocketAddr,
) -> Result<AuthLook, Response> {
    let look = look_auth(headers, stats_token(state)?, unix_now());
    if look.method.is_some() || look.bad_authorization {
        let from = http::sender(headers, peer);
        has_tries(state, from)?;
        if look.bad_authorization {
            state.auth_limiter.allow(from, Instant::now());
        }
    }
    Ok(look)
}

fn require_auth(
    state: &AppState,
    headers: &HeaderMap,
    peer: SocketAddr,
    challenge: Challenge,
) -> Result<&'static str, Response> {
    let look = look_limited(state, headers, peer)?;
    look.method.ok_or_else(|| unauthorized(challenge))
}

fn require_store(state: &AppState) -> Result<std::sync::Arc<events::Store>, Response> {
    match &state.events {
        Events::Kept(store) if store.answering() => Ok(store.clone()),
        _ => Err(json_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "The database is not answering.",
        )),
    }
}

fn protect_json(
    state: &AppState,
    headers: &HeaderMap,
    peer: SocketAddr,
) -> Result<std::sync::Arc<events::Store>, Response> {
    require_auth(state, headers, peer, Challenge::Json)?;
    require_store(state)
}

async fn require_enabled(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if stats_enabled(&state) {
        next.run(request).await
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

pub fn routes(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/stats/api/auth/me", get(auth_me))
        .route("/stats/api/auth/login", post(auth_login))
        .route("/stats/api/auth/logout", post(auth_logout))
        .route("/stats/api/meta", get(meta))
        .route(
            "/stats/api/exclusions",
            get(list_exclusions).post(add_exclusion),
        )
        .route("/stats/api/exclusions/{id}", delete(delete_exclusion))
        .route("/stats/api/overview", get(overview))
        .route("/stats/api/live", get(live))
        .route("/stats/api/retention", get(retention))
        .route("/stats/api/gameplay", get(gameplay))
        .route("/stats/api/performance", get(performance))
        .route("/stats/api/matches/{id}/replay", get(match_replay))
        .route("/stats/api/matches/{id}", get(match_detail))
        .route("/stats/api/matches", get(matches_list))
        .route("/stats/api/accounts/{id}", get(account_detail))
        .route("/stats/api/accounts", get(accounts_list))
        .route("/stats/api/signins", get(signins))
        .route("/stats/api/feedback", get(feedback_list))
        .route(
            "/stats/api/feedback/{id}/screenshot",
            get(feedback_screenshot),
        )
        .route("/stats/events.csv", get(events_csv))
        .route("/stats", get(admin_root))
        .route("/stats/", get(admin_root))
        .route("/stats/{*path}", get(admin_path))
        .layer(middleware::from_fn_with_state(state, require_enabled))
}

#[derive(Serialize)]
struct AuthMeResponse {
    authenticated: bool,
    db_ready: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    method: Option<&'static str>,
}

#[derive(Deserialize)]
struct LoginBody {
    token: String,
}

#[derive(Deserialize)]
struct AddExclusionBody {
    kind: String,
    value: String,
    #[serde(default)]
    note: Option<String>,
}

#[derive(Serialize)]
struct ExclusionList {
    items: Vec<ExclusionEntry>,
}

#[derive(Serialize)]
struct IdName {
    id: String,
    name: String,
}

#[derive(Serialize)]
struct AgeMeta {
    order: u32,
    id: String,
    name: String,
}

#[derive(Serialize)]
struct LeaderMeta {
    id: String,
    name: String,
}

#[derive(Serialize)]
struct EmpireMeta {
    id: String,
    name: String,
    leaders: Vec<LeaderMeta>,
}

#[derive(Serialize)]
struct TutorialStepMeta {
    step: u8,
    title: String,
}

#[derive(Serialize)]
struct RetentionMeta {
    events_keep_days: u32,
    history_keep_days: i32,
    guest_keep_days: i32,
    email_daily_cap: i64,
}

#[derive(Serialize)]
struct ServerMeta {
    protocol_version: u16,
    started_at: i64,
    events_status: &'static str,
    accounts_status: &'static str,
    email_status: &'static str,
    email_by: Option<&'static str>,
}

#[derive(Serialize)]
struct MetaResponse {
    ages: Vec<AgeMeta>,
    empires: Vec<EmpireMeta>,
    maps: Vec<IdName>,
    openings: Vec<IdName>,
    difficulties: Vec<IdName>,
    victories: Vec<IdName>,
    tutorial_steps: Vec<TutorialStepMeta>,
    filter_options: FilterOptions,
    retention: RetentionMeta,
    storage: StorageStats,
    server: ServerMeta,
    exclusions: Vec<ExclusionEntry>,
}

#[derive(Serialize)]
struct LiveCounts {
    connections: usize,
    max_connections: usize,
    sessions: usize,
    lobbies: usize,
    max_lobbies: usize,
    live_matches: usize,
    max_matches: usize,
}

#[derive(Serialize)]
struct LiveResponse {
    now: i64,
    started_at: i64,
    uptime_secs: u64,
    counts: LiveCounts,
    presence: crate::presence::Counts,
    presence_history: Vec<stats_db::PresencePeak>,
    daily_peaks: Vec<stats_db::PresencePeak>,
    counters: crate::metrics::CountersSnapshot,
    lobbies: Vec<hub::LiveLobbySnapshot>,
    samples: Vec<stats_db::ServerSample>,
}

fn cookie_secure(headers: &HeaderMap) -> bool {
    headers.contains_key("x-rise-through-edge")
        || headers
            .get("x-forwarded-proto")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|proto| proto.eq_ignore_ascii_case("https"))
}

fn session_set_cookie(value: &str, max_age: i64, secure: bool) -> String {
    let mut cookie = format!(
        "{SESSION_COOKIE}={value}; HttpOnly; SameSite=Strict; Path=/stats; Max-Age={max_age}"
    );
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

fn append_set_cookie(response: &mut Response, cookie: String) {
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(SET_COOKIE, value);
    }
}

fn wants_refresh(params: &HashMap<String, String>) -> bool {
    params.get("refresh").is_some_and(|value| {
        let value = value.trim();
        value == "1" || value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("yes")
    })
}

fn opt_param(params: &HashMap<String, String>, key: &str) -> Option<String> {
    params
        .get(key)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn clamp_i64(params: &HashMap<String, String>, key: &str, default: i64, min: i64, max: i64) -> i64 {
    params
        .get(key)
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(default)
        .clamp(min, max)
}

fn parse_matches_query(params: &HashMap<String, String>) -> MatchesQuery {
    MatchesQuery {
        kind: opt_param(params, "kind"),
        ending: opt_param(params, "ending"),
        map: opt_param(params, "map"),
        empire: opt_param(params, "empire"),
        version: opt_param(params, "version"),
        console: opt_param(params, "console"),
        q: opt_param(params, "q"),
        limit: clamp_i64(params, "limit", 50, 1, 200),
        offset: clamp_i64(params, "offset", 0, 0, i64::MAX),
    }
}

fn parse_accounts_query(params: &HashMap<String, String>) -> AccountsQuery {
    let exclude_dev = match params
        .get("exclude_dev")
        .map(|value| value.trim().to_ascii_lowercase())
    {
        Some(ref value) if value == "0" || value == "false" || value == "no" => false,
        _ => true,
    };
    AccountsQuery {
        q: opt_param(params, "q"),
        kind: opt_param(params, "kind"),
        platform: opt_param(params, "platform"),
        exclude_dev,
        sort: opt_param(params, "sort"),
        order: opt_param(params, "order"),
        limit: clamp_i64(params, "limit", 50, 1, 200),
        offset: clamp_i64(params, "offset", 0, 0, i64::MAX),
    }
}

fn age_names() -> HashMap<u8, String> {
    sim::data::GameData::embedded()
        .tech_tree
        .ages
        .into_iter()
        .filter_map(|age| u8::try_from(age.order).ok().map(|order| (order, age.name)))
        .collect()
}

fn tutorial_titles() -> Vec<(u8, &'static str)> {
    TUTORIAL_STEPS
        .iter()
        .enumerate()
        .map(|(index, title)| ((index + 1) as u8, *title))
        .collect()
}

fn live_summary(state: &AppState) -> LiveSummary {
    let (lobbies, sessions) = hub::lock(&state.hub).counts();
    LiveSummary {
        connections: state.config.max_connections - state.connections.available_permits(),
        sessions,
        lobbies,
        live_matches: state.live_matches.load(Ordering::SeqCst),
        uptime_secs: unix_now().saturating_sub(state.metrics.started_at).max(0) as u64,
    }
}

async fn resolved(
    pool: &sqlx::PgPool,
    state: &AppState,
    exclude_dev: bool,
) -> Result<ResolvedExclusions, Response> {
    if !exclude_dev {
        return Ok(ResolvedExclusions::empty());
    }
    stats_db::resolve_exclusions(pool, &state.config)
        .await
        .map_err(|err| json_error(StatusCode::SERVICE_UNAVAILABLE, &err))
}

async fn cached_json(
    state: &AppState,
    key: String,
    refresh: bool,
    compute: impl std::future::Future<Output = Result<serde_json::Value, String>>,
) -> Result<(serde_json::Value, bool), Response> {
    if !refresh {
        if let Some(value) = state.stats_cache.get(&key) {
            return Ok((value, true));
        }
    }
    let value = compute
        .await
        .map_err(|err| json_error(StatusCode::SERVICE_UNAVAILABLE, &err))?;
    state.stats_cache.put(key, value.clone());
    Ok((value, false))
}

fn mark_cached(mut value: serde_json::Value, cached: bool) -> serde_json::Value {
    if let serde_json::Value::Object(map) = &mut value {
        map.insert("cached".to_owned(), serde_json::Value::Bool(cached));
    }
    value
}

fn hex_of_len(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn normalize_exclusion(kind: &str, value: &str, salt: &str) -> Result<(String, String), String> {
    let kind = kind.trim().to_ascii_lowercase();
    let value = value.trim();
    if value.is_empty() {
        return Err("Value is required".to_owned());
    }
    match kind.as_str() {
        "ip" => match value.parse::<IpAddr>() {
            Ok(ip) => Ok(("ip_hash".to_owned(), events::hash_ip(ip, salt))),
            Err(_) => Err("Invalid IP address".to_owned()),
        },
        "ip_hash" => match value.parse::<IpAddr>() {
            Ok(ip) => Ok(("ip_hash".to_owned(), events::hash_ip(ip, salt))),
            Err(_) => {
                let lower = value.to_ascii_lowercase();
                if hex_of_len(&lower, 64) {
                    Ok(("ip_hash".to_owned(), lower))
                } else {
                    Err("IP hash must be 64 hexadecimal characters".to_owned())
                }
            }
        },
        "email" => protocol::history::clean_email(value)
            .map(|email| ("email".to_owned(), email))
            .ok_or_else(|| "Invalid email address".to_owned()),
        "install" => {
            let lower = value.to_ascii_lowercase();
            if hex_of_len(&lower, 32) {
                Ok(("install".to_owned(), lower))
            } else {
                Err("Install ID must be 32 hexadecimal characters".to_owned())
            }
        }
        _ => Err("Kind must be email, install, ip_hash, or ip".to_owned()),
    }
}

fn canonical_meta() -> (
    Vec<AgeMeta>,
    Vec<EmpireMeta>,
    Vec<IdName>,
    Vec<IdName>,
    Vec<IdName>,
    Vec<IdName>,
) {
    let mut ages: Vec<AgeMeta> = sim::data::GameData::embedded()
        .tech_tree
        .ages
        .into_iter()
        .map(|age| AgeMeta {
            order: age.order,
            id: age.id,
            name: age.name,
        })
        .collect();
    ages.sort_by_key(|age| age.order);

    let empires = sim::data::load_empire_data()
        .all_empires()
        .into_iter()
        .map(|empire| EmpireMeta {
            id: empire.id.0.clone(),
            name: empire.name.clone(),
            leaders: empire
                .leaders
                .iter()
                .map(|leader| LeaderMeta {
                    id: leader.id.0.clone(),
                    name: leader.name.clone(),
                })
                .collect(),
        })
        .collect();

    let maps = MapKind::CHOICES
        .into_iter()
        .chain([MapKind::Open])
        .map(|map| IdName {
            id: map_label(map).to_owned(),
            name: map.label().to_owned(),
        })
        .collect();
    let openings = Opening::ALL
        .into_iter()
        .map(|opening| IdName {
            id: opening_label(opening).to_owned(),
            name: opening.label().to_owned(),
        })
        .collect();
    let difficulties = AiDifficulty::ALL
        .into_iter()
        .chain([AiDifficulty::Peaceful])
        .map(|difficulty| IdName {
            id: difficulty_label(difficulty).to_owned(),
            name: difficulty.label().to_owned(),
        })
        .collect();
    let victories = VictoryCondition::ALL
        .into_iter()
        .map(|victory| IdName {
            id: victory_label(victory).to_owned(),
            name: victory.label().to_owned(),
        })
        .collect();

    (ages, empires, maps, openings, difficulties, victories)
}

async fn auth_me(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let look = match look_limited(&state, &headers, peer) {
        Ok(look) => look,
        Err(response) => return response,
    };
    json_ok(AuthMeResponse {
        authenticated: look.method.is_some(),
        db_ready: db_ready(&state),
        method: look.method,
    })
}

async fn auth_login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> Response {
    let wanted = match stats_token(&state) {
        Ok(token) => token,
        Err(response) => return response,
    };
    let from = http::sender(&headers, peer);
    if let Err(response) = has_tries(&state, from) {
        return response;
    }
    if !http::same(body.token.trim(), wanted) {
        state.auth_limiter.allow(from, Instant::now());
        return json_error(StatusCode::UNAUTHORIZED, "Invalid token");
    }
    let issued_at = unix_now();
    let signed = sign_session(wanted, issued_at);
    let mut response = json_ok(AuthMeResponse {
        authenticated: true,
        db_ready: db_ready(&state),
        method: Some("cookie"),
    });
    append_set_cookie(
        &mut response,
        session_set_cookie(&signed, SESSION_MAX_AGE, cookie_secure(&headers)),
    );
    response
}

async fn auth_logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if stats_token(&state).is_err() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mut response = no_content();
    append_set_cookie(
        &mut response,
        session_set_cookie("", 0, cookie_secure(&headers)),
    );
    response
}

async fn meta(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let pool = store.pool();
    let (ages, empires, maps, openings, difficulties, victories) = canonical_meta();
    let filter_options = stats_db::filter_options(pool).await.unwrap_or_default();
    let storage = stats_db::storage_stats(pool).await.unwrap_or_default();
    let exclusions = stats_db::load_exclusions(pool, &state.config)
        .await
        .unwrap_or_default();
    json_ok(MetaResponse {
        ages,
        empires,
        maps,
        openings,
        difficulties,
        victories,
        tutorial_steps: TUTORIAL_STEPS
            .iter()
            .enumerate()
            .map(|(index, title)| TutorialStepMeta {
                step: (index + 1) as u8,
                title: (*title).to_owned(),
            })
            .collect(),
        filter_options,
        retention: RetentionMeta {
            events_keep_days: state.config.events_keep_days,
            history_keep_days: accounts::KEEP_DAYS,
            guest_keep_days: accounts::GUEST_DAYS,
            email_daily_cap: signin::ALL_PER_DAY,
        },
        storage,
        server: ServerMeta {
            protocol_version: protocol::PROTOCOL_VERSION,
            started_at: state.metrics.started_at,
            events_status: state.events.status(),
            accounts_status: state.accounts.status(),
            email_status: if state.signin_on() { "on" } else { "off" },
            email_by: state
                .mailer
                .as_ref()
                .filter(|_| state.signin_on())
                .map(|mailer| mailer.provider().label()),
        },
        exclusions,
    })
}

async fn list_exclusions(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    match stats_db::load_exclusions(store.pool(), &state.config).await {
        Ok(items) => json_ok(ExclusionList { items }),
        Err(err) => json_error(StatusCode::SERVICE_UNAVAILABLE, &err),
    }
}

async fn add_exclusion(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<AddExclusionBody>,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let (kind, value) = match normalize_exclusion(&body.kind, &body.value, &state.config.ip_salt())
    {
        Ok(pair) => pair,
        Err(err) => return json_error(StatusCode::BAD_REQUEST, &err),
    };
    let note = body.note.as_deref().unwrap_or("").trim();
    match stats_db::add_exclusion(store.pool(), &kind, &value, note).await {
        Ok(entry) => {
            state.stats_cache.clear();
            json_ok(entry)
        }
        Err(err) => json_error(StatusCode::SERVICE_UNAVAILABLE, &err),
    }
}

async fn delete_exclusion(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    UrlPath(id): UrlPath<i64>,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    if id <= 0 {
        return json_error(
            StatusCode::BAD_REQUEST,
            "Environment exclusions cannot be deleted from the UI",
        );
    }
    match stats_db::remove_exclusion(store.pool(), id).await {
        Ok(true) => {
            state.stats_cache.clear();
            no_content()
        }
        Ok(false) => json_error(StatusCode::NOT_FOUND, "Not found"),
        Err(err) => json_error(StatusCode::SERVICE_UNAVAILABLE, &err),
    }
}

async fn overview(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let now = unix_now();
    let filter = QueryFilter::from_params(&params, now);
    let refresh = wants_refresh(&params);
    let key = filter.cache_key("overview");
    let pool = store.pool().clone();
    let compute = async {
        let exclusions = if filter.exclude_dev {
            stats_db::resolve_exclusions(&pool, &state.config).await?
        } else {
            ResolvedExclusions::empty()
        };
        let mut body = stats_db::overview(
            &pool,
            &filter,
            &exclusions,
            now,
            live_summary(&state),
            state.metrics.snapshot(),
            signin::ALL_PER_DAY,
        )
        .await?;
        body.cached = false;
        body.live_summary = live_summary(&state);
        serde_json::to_value(&body).map_err(|err| err.to_string())
    };
    match cached_json(&state, key, refresh, compute).await {
        Ok((value, cached)) => {
            let mut value = mark_cached(value, cached);
            if let serde_json::Value::Object(map) = &mut value {
                if let Ok(summary) = serde_json::to_value(live_summary(&state)) {
                    map.insert("live_summary".to_owned(), summary);
                }
            }
            json_ok(value)
        }
        Err(response) => response,
    }
}

async fn live(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let now = unix_now();
    let has_range = params.contains_key("from") || params.contains_key("days");
    let filter = if has_range {
        QueryFilter::from_params(&params, now)
    } else {
        let mut filter = QueryFilter::from_params(&params, now);
        filter.from = now - stats::DAY;
        filter.to = now;
        filter.days = 1;
        filter
    };
    let samples = match stats_db::server_samples(store.pool(), filter.from, filter.to).await {
        Ok(samples) => samples,
        Err(err) => return json_error(StatusCode::SERVICE_UNAVAILABLE, &err),
    };
    let (presence_history, daily_peaks) = match stats_db::presence_history(store.pool(), now).await
    {
        Ok(history) => history,
        Err(err) => return json_error(StatusCode::SERVICE_UNAVAILABLE, &err),
    };
    let (lobby_count, session_count, lobbies) = {
        let hub = hub::lock(&state.hub);
        let (lobbies_n, sessions_n) = hub.counts();
        (lobbies_n, sessions_n, hub.live_snapshot(Instant::now()))
    };
    let connections = state.config.max_connections - state.connections.available_permits();
    let live_matches = state.live_matches.load(Ordering::SeqCst);
    json_ok(LiveResponse {
        now,
        started_at: state.metrics.started_at,
        uptime_secs: now.saturating_sub(state.metrics.started_at).max(0) as u64,
        presence: state.presence.counts(Instant::now()),
        presence_history,
        daily_peaks,
        counts: LiveCounts {
            connections,
            max_connections: state.config.max_connections,
            sessions: session_count,
            lobbies: lobby_count,
            max_lobbies: state.config.max_lobbies,
            live_matches,
            max_matches: state.config.max_matches,
        },
        counters: state.metrics.snapshot(),
        lobbies,
        samples,
    })
}

async fn retention(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let now = unix_now();
    let filter = QueryFilter::from_params(&params, now);
    let refresh = wants_refresh(&params);
    let key = filter.cache_key("retention");
    let pool = store.pool().clone();
    let titles = tutorial_titles();
    let work = async {
        let exclusions = if filter.exclude_dev {
            stats_db::resolve_exclusions(&pool, &state.config).await?
        } else {
            ResolvedExclusions::empty()
        };
        let mut body = stats_db::retention(&pool, &filter, &exclusions, now, &titles).await?;
        body.cached = false;
        serde_json::to_value(&body).map_err(|err| err.to_string())
    };
    match cached_json(&state, key, refresh, work).await {
        Ok((value, cached)) => json_ok(mark_cached(value, cached)),
        Err(response) => response,
    }
}

async fn gameplay(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let filter = QueryFilter::from_params(&params, unix_now());
    let refresh = wants_refresh(&params);
    let key = filter.cache_key("gameplay");
    let pool = store.pool().clone();
    let ages = age_names();
    let work = async {
        let exclusions = if filter.exclude_dev {
            stats_db::resolve_exclusions(&pool, &state.config).await?
        } else {
            ResolvedExclusions::empty()
        };
        let mut body = stats_db::gameplay(&pool, &filter, &exclusions, &ages).await?;
        body.cached = false;
        serde_json::to_value(&body).map_err(|err| err.to_string())
    };
    match cached_json(&state, key, refresh, work).await {
        Ok((value, cached)) => json_ok(mark_cached(value, cached)),
        Err(response) => response,
    }
}

async fn performance(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let filter = QueryFilter::from_params(&params, unix_now());
    let refresh = wants_refresh(&params);
    let key = filter.cache_key("performance");
    let pool = store.pool().clone();
    let ages = age_names();
    let work = async {
        let exclusions = if filter.exclude_dev {
            stats_db::resolve_exclusions(&pool, &state.config).await?
        } else {
            ResolvedExclusions::empty()
        };
        let mut body = stats_db::performance(&pool, &filter, &exclusions, &ages).await?;
        body.cached = false;
        serde_json::to_value(&body).map_err(|err| err.to_string())
    };
    match cached_json(&state, key, refresh, work).await {
        Ok((value, cached)) => json_ok(mark_cached(value, cached)),
        Err(response) => response,
    }
}

async fn matches_list(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let filter = QueryFilter::from_params(&params, unix_now());
    let query = parse_matches_query(&params);
    let exclusions = match resolved(store.pool(), &state, filter.exclude_dev).await {
        Ok(exclusions) => exclusions,
        Err(response) => return response,
    };
    match stats_db::matches_list(store.pool(), &filter, &exclusions, &query).await {
        Ok(body) => json_ok(body),
        Err(err) => json_error(StatusCode::SERVICE_UNAVAILABLE, &err),
    }
}

async fn match_detail(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    match stats_db::match_detail(store.pool(), &id).await {
        Ok(Some(body)) => json_ok(body),
        Ok(None) => json_error(StatusCode::NOT_FOUND, "Not found"),
        Err(err) => json_error(StatusCode::SERVICE_UNAVAILABLE, &err),
    }
}

async fn match_replay(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Response {
    if let Err(response) = require_auth(&state, &headers, peer, Challenge::Json) {
        return response;
    }
    let Some(match_id) = MatchId::parse(&id) else {
        return json_error(StatusCode::BAD_REQUEST, "Invalid match id");
    };
    let Some(accounts) = state.accounts.store() else {
        return json_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "The database is not answering.",
        );
    };
    match accounts.admin_replay(match_id).await {
        Ok(Some(bytes)) => {
            let mut response = bytes.into_response();
            let headers = response.headers_mut();
            headers.insert(
                CONTENT_TYPE,
                HeaderValue::from_static("application/octet-stream"),
            );
            headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
            if let Ok(disposition) =
                HeaderValue::from_str(&format!("attachment; filename=\"rise-{id}.rrpl\""))
            {
                headers.insert(CONTENT_DISPOSITION, disposition);
            }
            response
        }
        Ok(None) => json_error(StatusCode::NOT_FOUND, "Not found"),
        Err(_) => json_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "The database is not answering.",
        ),
    }
}

async fn accounts_list(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let query = parse_accounts_query(&params);
    let exclusions = match resolved(store.pool(), &state, query.exclude_dev).await {
        Ok(exclusions) => exclusions,
        Err(response) => return response,
    };
    match stats_db::accounts_list(store.pool(), &exclusions, &query).await {
        Ok(body) => json_ok(body),
        Err(err) => json_error(StatusCode::SERVICE_UNAVAILABLE, &err),
    }
}

async fn account_detail(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    match stats_db::account_detail(store.pool(), &id).await {
        Ok(Some(body)) => json_ok(body),
        Ok(None) => json_error(StatusCode::NOT_FOUND, "Not found"),
        Err(err) => json_error(StatusCode::SERVICE_UNAVAILABLE, &err),
    }
}

// Feedback isn't telemetry. Skip the shared dashboard cache and filters.
async fn feedback_list(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let limit = clamp_i64(&params, "limit", 25, 1, 50);
    let offset = clamp_i64(&params, "offset", 0, 0, i64::MAX);
    match stats_db::within_db(crate::feedback::inbox(store.pool(), limit, offset)).await {
        Ok(body) => json_ok(body),
        Err(_) => json_error(StatusCode::SERVICE_UNAVAILABLE, "Feedback is unavailable."),
    }
}

async fn feedback_screenshot(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Response {
    use base64::{engine::general_purpose::STANDARD, Engine};

    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    if !protocol::feedback::valid_id(&id) {
        return json_error(StatusCode::BAD_REQUEST, "Invalid report ID.");
    }
    match stats_db::within_db(crate::feedback::attachment(store.pool(), &id)).await {
        Ok(Some(bytes)) => json_ok(serde_json::json!({ "screenshot": STANDARD.encode(bytes) })),
        Ok(None) => json_error(StatusCode::NOT_FOUND, "Screenshot not found."),
        Err(_) => json_error(StatusCode::SERVICE_UNAVAILABLE, "Feedback is unavailable."),
    }
}

async fn signins(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let store = match protect_json(&state, &headers, peer) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let days = params
        .get("days")
        .and_then(|value| value.trim().parse::<u32>().ok())
        .unwrap_or(30)
        .clamp(1, 366);
    match stats_db::signins(store.pool(), days, signin::ALL_PER_DAY).await {
        Ok(body) => json_ok(body),
        Err(err) => json_error(StatusCode::SERVICE_UNAVAILABLE, &err),
    }
}

fn csv_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        if ch == '"' {
            out.push('"');
        }
        out.push(ch);
    }
    out.push('"');
    out
}

async fn events_csv(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    if let Err(response) = require_auth(&state, &headers, peer, Challenge::Basic) {
        return response;
    }
    let store = match require_store(&state) {
        Ok(store) => store,
        Err(response) => return response,
    };
    let filter = QueryFilter::from_params(&params, unix_now());
    let exclusions = match resolved(store.pool(), &state, filter.exclude_dev).await {
        Ok(exclusions) => exclusions,
        Err(response) => return response,
    };
    let pool = store.pool().clone();
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(32);
    tokio::spawn(async move {
        if tx
            .send(Ok(Bytes::from_static(CSV_HEADER.as_bytes())))
            .await
            .is_err()
        {
            return;
        }
        let mut rows = sqlx::query(CSV_SQL)
            .bind(filter.from)
            .bind(filter.to)
            .bind(filter.platform.as_deref())
            .bind(filter.version.as_deref())
            .bind(filter.country.as_deref())
            .bind(filter.mode.as_deref())
            .bind(&exclusions.installs)
            .bind(&exclusions.ip_hashes)
            .bind(&exclusions.device_hashes)
            .fetch(&pool);
        loop {
            match rows.try_next().await {
                Ok(Some(row)) => {
                    let at: i64 = row.try_get("at").unwrap_or(0);
                    let field = |name: &str| -> String {
                        csv_escape(&row.try_get::<String, _>(name).unwrap_or_default())
                    };
                    let line = format!(
                        "{},{},{},{},{},{},{},{},{},{},{}\n",
                        stats::timestamp(at),
                        field("install"),
                        field("session"),
                        field("version"),
                        field("platform"),
                        field("agent"),
                        field("country"),
                        field("lang"),
                        field("device_hash"),
                        field("kind"),
                        field("data"),
                    );
                    if tx.send(Ok(Bytes::from(line))).await.is_err() {
                        return;
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    let _ = tx.send(Err(std::io::Error::other(err.to_string()))).await;
                    return;
                }
            }
        }
    });
    let stream = futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|item| (item, rx))
    });
    (
        [
            (
                CONTENT_TYPE,
                HeaderValue::from_static("text/csv; charset=utf-8"),
            ),
            (CACHE_CONTROL, HeaderValue::from_static("no-store")),
            (
                CONTENT_DISPOSITION,
                HeaderValue::from_static("attachment; filename=\"rise-events.csv\""),
            ),
        ],
        Body::from_stream(stream),
    )
        .into_response()
}

fn sanitized_rel_path(path: &str) -> Option<PathBuf> {
    if path.contains('\\') || path.contains('\0') {
        return None;
    }
    let mut out = PathBuf::new();
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." || segment.contains('\0') || segment.contains('\\') {
            return None;
        }
        out.push(segment);
    }
    Some(out)
}

fn admin_dir(config: &Config) -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = &config.stats_admin_dir {
        dirs.push(PathBuf::from(dir));
    }
    dirs.push(PathBuf::from("/usr/share/rise-server/admin"));
    dirs.push(PathBuf::from("server/admin/dist"));
    dirs.push(PathBuf::from("admin/dist"));
    dirs.into_iter().find(|dir| dir.is_dir())
}

fn resolve_under(root: &Path, rel: &Path) -> Option<PathBuf> {
    let candidate = root.join(rel);
    if !candidate.is_file() {
        return None;
    }
    let canon = candidate.canonicalize().ok()?;
    let canon_root = root.canonicalize().ok()?;
    canon.starts_with(&canon_root).then_some(canon)
}

fn mime_of(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "json" => "application/json",
        "woff2" => "font/woff2",
        "html" | "htm" => "text/html; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn is_hashed_asset(rel: &Path) -> bool {
    rel.components()
        .next()
        .is_some_and(|component| component.as_os_str() == "assets")
}

async fn read_file(path: PathBuf) -> Option<Vec<u8>> {
    tokio::task::spawn_blocking(move || std::fs::read(path).ok())
        .await
        .ok()
        .flatten()
}

fn file_response(rel: &Path, bytes: Vec<u8>) -> Response {
    let cache = if is_hashed_asset(rel) {
        "public, max-age=31536000, immutable"
    } else {
        "no-store"
    };
    (
        [
            (CONTENT_TYPE, HeaderValue::from_static(mime_of(rel))),
            (CACHE_CONTROL, HeaderValue::from_static(cache)),
        ],
        bytes,
    )
        .into_response()
}

fn html_response(bytes: Vec<u8>) -> Response {
    (
        [
            (
                CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        bytes,
    )
        .into_response()
}

fn fallback_html() -> Response {
    html_response(FALLBACK_HTML.as_bytes().to_vec())
}

async fn serve_admin(
    state: AppState,
    headers: HeaderMap,
    peer: SocketAddr,
    path: &str,
) -> Response {
    if let Err(response) = stats_token(&state) {
        return response;
    }
    // The page is anyone's, and asks for the password itself; one brought
    // along has to be right.
    if headers.contains_key(AUTHORIZATION) {
        if let Err(response) = require_auth(&state, &headers, peer, Challenge::Basic) {
            return response;
        }
    }

    let rel = path.trim_start_matches('/');
    let Some(root) = admin_dir(&state.config) else {
        return fallback_html();
    };

    if !rel.is_empty() {
        let Some(rel_path) = sanitized_rel_path(rel) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        if !rel_path.as_os_str().is_empty() {
            if let Some(file) = resolve_under(&root, &rel_path) {
                if let Some(bytes) = read_file(file).await {
                    return file_response(&rel_path, bytes);
                }
            }
        }
    }

    if let Some(index) = resolve_under(&root, Path::new("index.html")) {
        if let Some(bytes) = read_file(index).await {
            return html_response(bytes);
        }
    }
    fallback_html()
}

async fn admin_root(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    serve_admin(state, headers, peer, "").await
}

async fn admin_path(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    UrlPath(path): UrlPath<String>,
) -> Response {
    serve_admin(state, headers, peer, &path).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn hmac_sha256_matches_rfc_4231_test_case_1() {
        let key = [0x0bu8; 20];
        let mac = hmac_sha256(&key, b"Hi There");
        assert_eq!(
            protocol::history::hex(&mac),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
    }

    #[test]
    fn sign_and_verify_session_accepts_valid_and_rejects_bad() {
        let token = "correct-horse-battery";
        let now = 1_700_000_000i64;
        let signed = sign_session(token, now);
        assert!(verify_session(&signed, token, now));
        assert!(verify_session(&signed, token, now + 30));
        assert!(!verify_session(&signed, "wrong-token-value", now));

        let tampered =
            format!("{now}.deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef");
        assert!(!verify_session(&tampered, token, now));

        assert!(!verify_session(&signed, token, now + SESSION_MAX_AGE + 1));
        let future = sign_session(token, now + 61);
        assert!(!verify_session(&future, token, now));
    }

    #[test]
    fn extract_cookie_reads_the_session_value() {
        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            HeaderValue::from_static("foo=bar; rise_stats_session=123.abc; other=1"),
        );
        assert_eq!(extract_cookie(&headers), Some("123.abc"));

        let mut missing = HeaderMap::new();
        missing.insert(COOKIE, HeaderValue::from_static("foo=bar"));
        assert_eq!(extract_cookie(&missing), None);
        assert_eq!(extract_cookie(&HeaderMap::new()), None);
        assert_eq!(
            extract_cookie_value("rise_stats_session_extra=nope; rise_stats_session=yes"),
            Some("yes")
        );
    }

    #[test]
    fn sanitized_paths_reject_traversal() {
        assert!(sanitized_rel_path("../etc/passwd").is_none());
        assert!(sanitized_rel_path("assets/../index.html").is_none());
        assert!(sanitized_rel_path("assets\\app.js").is_none());
        assert!(sanitized_rel_path("ok/\0/x").is_none());
        let clean = sanitized_rel_path("assets/app.js").expect("clean path");
        assert_eq!(clean, PathBuf::from("assets/app.js"));
        assert_eq!(
            sanitized_rel_path("/assets/app.js"),
            Some(PathBuf::from("assets/app.js"))
        );
    }

    #[test]
    fn stats_cache_hits_expires_clears_and_evicts() {
        let cache = StatsCache::default();
        cache.put("a".to_owned(), serde_json::json!(1));
        assert_eq!(cache.get("a"), Some(serde_json::json!(1)));

        let expired = Instant::now()
            .checked_sub(Duration::from_secs(61))
            .expect("clock");
        cache.put_at("b".to_owned(), serde_json::json!(2), expired);
        assert_eq!(cache.get("b"), None);

        cache.put("c".to_owned(), serde_json::json!(3));
        cache.clear();
        assert_eq!(cache.get("c"), None);

        let start = Instant::now()
            .checked_sub(Duration::from_secs(10))
            .expect("clock");
        for i in 0..StatsCache::MAX_ENTRIES {
            cache.put_at(
                format!("k{i}"),
                serde_json::json!(i),
                start + Duration::from_millis(i as u64),
            );
        }
        cache.put("newest".to_owned(), serde_json::json!("x"));
        assert_eq!(cache.get("k0"), None);
        assert_eq!(cache.get("newest"), Some(serde_json::json!("x")));
        assert_eq!(
            cache.get(&format!("k{}", StatsCache::MAX_ENTRIES - 1)),
            Some(serde_json::json!(StatsCache::MAX_ENTRIES - 1))
        );
    }
}
