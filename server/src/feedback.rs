//! Keep manual feedback apart from usage reports and account data. Only the
//! authenticated stats inbox can read it. Never log a report or a SQL error
//! that could contain part of a row.

mod screenshot;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{ConnectInfo, DefaultBodyLimit, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use axum::response::Response;
use axum::routing::post;
use axum::Router;
use protocol::feedback::{Receipt, Report, MAX_BODY_BYTES, MAX_METADATA_BYTES, PATH};
use sqlx::PgPool;
use tokio::sync::Semaphore;

use crate::{api, events, http, AppState};

pub(crate) const RATES: events::Rates = events::Rates {
    address_burst: 4.0,
    address_per_second: 12.0 / 3600.0,
    overall_burst: 60.0,
    overall_per_second: 60.0 / 3600.0,
};
const DB_TIMEOUT: Duration = Duration::from_secs(5);
// Bound CPU and working memory even if a whole burst includes screenshots.
static REPORT_CHECKS: Semaphore = Semaphore::const_new(4);

// As with the other server tables, provision this additively on startup.
const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS player_feedback (
        id          TEXT PRIMARY KEY CHECK (id ~ '^[0-9a-f]{32}$'),
        received_at TIMESTAMPTZ NOT NULL DEFAULT now(),
        message     TEXT NOT NULL CHECK (octet_length(message) BETWEEN 1 AND 2000),
        context     JSONB NOT NULL CHECK (jsonb_typeof(context) = 'object')
    );
    ALTER TABLE player_feedback ADD COLUMN IF NOT EXISTS screenshot BYTEA
        CHECK (octet_length(screenshot) BETWEEN 1 AND 524288);
    REVOKE ALL ON TABLE player_feedback FROM PUBLIC;
    CREATE INDEX IF NOT EXISTS player_feedback_received_at ON player_feedback (received_at DESC);
";

pub(crate) async fn prepare(store: Arc<events::Store>, retry: Duration) {
    let mut told = false;
    loop {
        let work = sqlx::raw_sql(SCHEMA).execute(store.pool());
        if matches!(tokio::time::timeout(DB_TIMEOUT, work).await, Ok(Ok(_))) {
            return;
        }
        if !std::mem::replace(&mut told, true) {
            tracing::warn!("could not prepare the player feedback table");
        }
        tokio::time::sleep(retry).await;
    }
}

pub(crate) fn routes(state: AppState) -> Router<AppState> {
    Router::new()
        .route(
            PATH,
            post(submit)
                .options(api::preflight)
                .layer(DefaultBodyLimit::max(MAX_BODY_BYTES)),
        )
        .layer(middleware::from_fn_with_state(state, api::cross_origin))
}

async fn submit(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !state
        .feedback_limiter
        .allow(http::sender(&headers, peer), Instant::now())
    {
        return api::refuse(
            StatusCode::TOO_MANY_REQUESTS,
            "slow_down",
            "Too many feedback requests. Wait a few minutes.",
        );
    }
    // Keep decompression and parsing untrusted JSON off the async workers.
    let Ok(permit) = REPORT_CHECKS.acquire().await else {
        return unavailable();
    };
    let report = match tokio::task::spawn_blocking(move || {
        let _permit = permit;
        checked(&body)
    })
    .await
    {
        Ok(Ok(report)) => report,
        Ok(Err(response)) => return response,
        Err(_) => return unavailable(),
    };
    let Some(store) = state.events.store() else {
        return unavailable();
    };
    match tokio::time::timeout(DB_TIMEOUT, keep(store.pool(), &report)).await {
        Ok(Ok(Some(true))) => api::answer(&Receipt { id: report.id }),
        Ok(Ok(Some(false))) => api::refuse(
            StatusCode::CONFLICT,
            "feedback_id_conflict",
            "That feedback ID already belongs to a different report.",
        ),
        _ => {
            // SQL errors can include row contents. Keep the submitted text out of logs.
            tracing::warn!("could not confirm a player feedback write");
            unavailable()
        }
    }
}

struct Checked {
    id: String,
    message: String,
    context: String,
    screenshot: Option<Vec<u8>>,
}

fn checked(body: &[u8]) -> Result<Checked, Response> {
    let invalid = |message: &str| api::refuse(StatusCode::BAD_REQUEST, "invalid_feedback", message);
    let too_large = || {
        api::refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "invalid_feedback",
            "Feedback details are too large.",
        )
    };
    let report =
        serde_json::from_slice::<Report>(body).map_err(|_| invalid("Invalid feedback report."))?;
    let image_len = report.screenshot.as_ref().map_or(0, String::len);
    if body.len().saturating_sub(image_len) > MAX_METADATA_BYTES {
        return Err(too_large());
    }
    report.validate().map_err(invalid)?;
    // Store only the typed fields. Recheck after normalization (serde
    // defaults and number formatting can expand the original context).
    let context =
        serde_json::to_string(&report.context).map_err(|_| invalid("Invalid context."))?;
    if context.len() > MAX_METADATA_BYTES {
        return Err(too_large());
    }
    let screenshot = report
        .screenshot
        .as_deref()
        .map(|encoded| {
            screenshot::decode(encoded)
                .ok_or_else(|| invalid("Invalid screenshot. Remove it or take another."))
        })
        .transpose()?;
    Ok(Checked {
        id: report.id,
        message: report.message,
        context,
        screenshot,
    })
}

fn unavailable() -> Response {
    api::refuse(
        StatusCode::SERVICE_UNAVAILABLE,
        "feedback_unavailable",
        "Feedback storage is unavailable. Try again later.",
    )
}

/// A committed insert or an identical earlier submission confirms this report.
/// A separate read sees the winning row even if concurrent inserts raced.
async fn keep(pool: &PgPool, report: &Checked) -> Result<Option<bool>, sqlx::Error> {
    let inserted = sqlx::query(
        "INSERT INTO player_feedback (id, message, context, screenshot) VALUES ($1, $2, $3::jsonb, $4)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&report.id)
    .bind(&report.message)
    .bind(&report.context)
    .bind(report.screenshot.as_deref())
    .execute(pool)
    .await?;
    if inserted.rows_affected() == 1 {
        return Ok(Some(true));
    }
    sqlx::query_scalar(
        "SELECT message = $2 AND context = $3::jsonb AND screenshot IS NOT DISTINCT FROM $4
         FROM player_feedback WHERE id = $1",
    )
    .bind(&report.id)
    .bind(&report.message)
    .bind(&report.context)
    .bind(report.screenshot.as_deref())
    .fetch_optional(pool)
    .await
}

#[derive(serde::Serialize)]
pub(crate) struct Inbox {
    total: i64,
    items: Vec<Item>,
}

#[derive(serde::Serialize)]
struct Item {
    id: String,
    received_at: i64,
    message: String,
    context: serde_json::Value,
    has_screenshot: bool,
}

/// Keep the full u64 precision in the browser, including for older reports.
fn browser_context(raw: &str) -> Result<serde_json::Value, sqlx::Error> {
    fn decimal(value: &mut serde_json::Value, key: &str) {
        if let Some(n) = value.get(key).and_then(serde_json::Value::as_u64) {
            value[key] = serde_json::Value::String(n.to_string());
        }
    }
    let mut context =
        serde_json::from_str(raw).map_err(|err| sqlx::Error::Decode(Box::new(err)))?;
    decimal(&mut context, "seed");
    decimal(&mut context, "tick");
    if let Some(selected) = context
        .get_mut("selected")
        .and_then(serde_json::Value::as_array_mut)
    {
        for entry in selected {
            decimal(entry, "id");
        }
    }
    Ok(context)
}

pub(crate) async fn inbox(pool: &PgPool, limit: i64, offset: i64) -> Result<Inbox, sqlx::Error> {
    let total = sqlx::query_scalar("SELECT count(*) FROM player_feedback")
        .fetch_one(pool)
        .await?;
    let rows = sqlx::query_as::<_, (String, i64, String, String, bool)>(
        "SELECT id, EXTRACT(EPOCH FROM received_at)::bigint, message, context::text,
                screenshot IS NOT NULL
         FROM player_feedback ORDER BY received_at DESC, id DESC LIMIT $1 OFFSET $2",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for (id, received_at, message, raw, has_screenshot) in rows {
        items.push(Item {
            id,
            received_at,
            message,
            context: browser_context(&raw)?,
            has_screenshot,
        });
    }
    Ok(Inbox { total, items })
}

pub(crate) async fn attachment(pool: &PgPool, id: &str) -> Result<Option<Vec<u8>>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT screenshot FROM player_feedback WHERE id = $1 AND screenshot IS NOT NULL",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}
