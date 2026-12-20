//! Accept manual game feedback. Report contents are read by operators in Postgres.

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
use protocol::feedback::{Receipt, Report, MAX_BODY_BYTES, PATH};
use sqlx::PgPool;

use crate::{api, events, http, AppState};

pub(crate) const RATES: events::Rates = events::Rates {
    address_burst: 4.0,
    address_per_second: 12.0 / 3600.0,
    overall_burst: 60.0,
    overall_per_second: 60.0 / 3600.0,
};
const DB_TIMEOUT: Duration = Duration::from_secs(5);

// As with the other server tables, provision this additively on startup.
const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS player_feedback (
        id          TEXT PRIMARY KEY CHECK (id ~ '^[0-9a-f]{32}$'),
        received_at TIMESTAMPTZ NOT NULL DEFAULT now(),
        message     TEXT NOT NULL CHECK (octet_length(message) BETWEEN 1 AND 2000),
        context     JSONB NOT NULL CHECK (jsonb_typeof(context) = 'object')
    );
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
    let Ok(report) = serde_json::from_slice::<Report>(&body) else {
        return api::refuse(
            StatusCode::BAD_REQUEST,
            "invalid_feedback",
            "Invalid feedback report.",
        );
    };
    if let Err(message) = report.validate() {
        return api::refuse(StatusCode::BAD_REQUEST, "invalid_feedback", message);
    }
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

fn unavailable() -> Response {
    api::refuse(
        StatusCode::SERVICE_UNAVAILABLE,
        "feedback_unavailable",
        "Feedback storage is unavailable. Try again later.",
    )
}

/// A committed insert or an identical earlier submission confirms this report.
/// A separate read sees the winning row even if concurrent inserts raced.
async fn keep(pool: &PgPool, report: &Report) -> Result<Option<bool>, sqlx::Error> {
    let context =
        serde_json::to_string(&report.context).map_err(|err| sqlx::Error::Encode(Box::new(err)))?;
    let inserted = sqlx::query(
        "INSERT INTO player_feedback (id, message, context) VALUES ($1, $2, $3::jsonb)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(&report.id)
    .bind(&report.message)
    .bind(&context)
    .execute(pool)
    .await?;
    if inserted.rows_affected() == 1 {
        return Ok(Some(true));
    }
    sqlx::query_scalar(
        "SELECT message = $2 AND context = $3::jsonb FROM player_feedback WHERE id = $1",
    )
    .bind(&report.id)
    .bind(&report.message)
    .bind(context)
    .fetch_optional(pool)
    .await
}
