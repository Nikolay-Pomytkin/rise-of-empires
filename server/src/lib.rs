//! Multiplayer match server for Rise RTS.
//!
//! Players connect over a WebSocket, gather in lobbies, and play matches
//! the server runs: it owns the simulation, decides who each order is from
//! and when it happens, and sends every player the state of the world. The
//! messages are defined by the `protocol` crate in this workspace.
//!
//! Lobbies, sessions and matches live in memory and end with the process.
//! What is kept is in a Postgres database, when `DATABASE_URL` names one:
//! the players' accounts and match histories (`accounts`, recorded by
//! `record` and asked for through `api`), and apart from them the usage
//! reports games send (`events`), which the stats page (`stats`) adds up.

pub mod accounts;
pub mod api;
pub mod config;
pub mod connection;
pub mod edge;
pub mod events;
mod feedback;
pub mod http;
pub mod hub;
pub mod mail;
pub mod match_runner;
pub mod metrics;
pub mod outbox;
mod presence;
pub mod record;
pub mod signin;
pub mod stats;
pub mod stats_api;
pub mod stats_db;

use std::future::Future;
use std::net::SocketAddr;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot, Semaphore};

pub use config::Config;

/// What every request handler shares.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub hub: Arc<Mutex<hub::Hub>>,
    /// One permit per open connection.
    pub connections: Arc<Semaphore>,
    /// How many of them each network address has.
    pub callers: Arc<http::Callers>,
    /// Match threads running.
    pub live_matches: Arc<AtomicUsize>,
    /// Where usage reports are kept, if they are.
    pub events: Events,
    /// How fast they are taken.
    pub limiter: Arc<events::Limiter>,
    /// Only aggregate totals from these short-lived reports reach the database.
    presence: Arc<presence::Registry>,
    presence_limiter: Arc<events::Limiter>,
    /// Manual feedback has its own network and global quotas.
    feedback_limiter: Arc<events::Limiter>,
    /// Where accounts and match histories are kept, if they are.
    pub accounts: Accounts,
    /// How fast requests about them are taken.
    pub api_limiter: Arc<events::Limiter>,
    /// How much of single-player matches reported is taken, by weight.
    pub single_limiter: Arc<events::Limiter>,
    /// Sends sign-in emails, where the server can.
    pub mailer: Option<Arc<mail::Mailer>>,
    /// How many sign-in codes each network address has asked for.
    pub senders: Arc<signin::Senders>,
    /// The downloads of everything held about an account.
    pub exports: Arc<signin::Exports>,
    /// Runtime operational counters and boot timestamp.
    pub metrics: Arc<metrics::Metrics>,
    /// Rate limiter for failed `/stats` authentication attempts.
    pub auth_limiter: Arc<events::Limiter>,
    /// Short-lived JSON cache for `/stats/api/*` dashboard queries.
    pub stats_cache: Arc<stats_api::StatsCache>,
}

impl AppState {
    /// Whether players can sign in: there is somewhere to keep accounts and
    /// a way to email them codes.
    pub fn signin_on(&self) -> bool {
        self.mailer.is_some() && self.accounts.store().is_some()
    }
}

/// Whether accounts and match histories are kept.
#[derive(Clone)]
pub enum Accounts {
    /// No `DATABASE_URL`: nothing is recorded.
    Off,
    /// A `DATABASE_URL` that can't be read.
    Unavailable,
    /// In a database, which may or may not be answering right now.
    Kept(Arc<accounts::Store>),
}

impl Accounts {
    /// The word for it in the health check.
    pub fn status(&self) -> &'static str {
        match self {
            Accounts::Off => "off",
            Accounts::Kept(store) if store.answering() => "kept",
            Accounts::Unavailable | Accounts::Kept(_) => "unavailable",
        }
    }

    pub fn store(&self) -> Option<&Arc<accounts::Store>> {
        match self {
            Accounts::Kept(store) => Some(store),
            Accounts::Off | Accounts::Unavailable => None,
        }
    }
}

/// Whether usage reports are kept.
#[derive(Clone)]
pub enum Events {
    /// No `DATABASE_URL`: reports are taken and dropped.
    Off,
    /// A `DATABASE_URL` that can't be read: none are kept, and the health
    /// check says so.
    Unavailable,
    /// In a database, which may or may not be answering right now.
    Kept(Arc<events::Store>),
}

impl Events {
    /// The word for it in the health check.
    pub fn status(&self) -> &'static str {
        match self {
            Events::Off => "off",
            Events::Kept(store) if store.answering() => "kept",
            Events::Unavailable | Events::Kept(_) => "unavailable",
        }
    }

    pub fn store(&self) -> Option<&Arc<events::Store>> {
        match self {
            Events::Kept(store) => Some(store),
            Events::Off | Events::Unavailable => None,
        }
    }
}

/// Seconds since 1970 by this machine's clock.
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// How often a concurrency and operational sample is written to `server_samples`.
const SAMPLE_EVERY: Duration = Duration::from_secs(300);

/// How much time is left when the players of a match on a stopping server
/// are told again that it is.
const TOLD_AGAIN: [Duration; 3] = [
    Duration::from_secs(600),
    Duration::from_secs(300),
    Duration::from_secs(60),
];

/// What they are told with `left` to go.
fn stopping_notice(left: Duration) -> String {
    let more = match (left.as_secs() + 30) / 60 {
        0 => "less than a minute".to_owned(),
        1 => "one more minute".to_owned(),
        minutes => format!("{minutes} more minutes"),
    };
    format!("The server is being updated. This match can go on for {more}, then it ends.")
}

/// Once the server is asked to stop: let the matches it runs go on for
/// `most`, tell their players how long that is, and be done sooner if
/// nobody plays any more. Nothing new begins meanwhile.
async fn drain(hub: &Mutex<hub::Hub>, most: Duration) {
    let ends = Instant::now() + most;
    let playing = {
        let mut hub = hub::lock(hub);
        hub.retire();
        hub.playing()
    };
    tracing::info!(
        matches = playing,
        seconds = most.as_secs(),
        "asked to stop: matches running may go on this long"
    );
    let mut told: Option<Duration> = None;
    loop {
        let left = ends.saturating_duration_since(Instant::now());
        {
            let hub = hub::lock(hub);
            if left.is_zero() || hub.playing() == 0 {
                return;
            }
            let again = |before: Duration| TOLD_AGAIN.iter().any(|at| left <= *at && before > *at);
            if told.is_none_or(again) {
                hub.announce(&stopping_notice(left));
                told = Some(left);
            }
        }
        tokio::time::sleep(left.min(Duration::from_millis(500))).await;
    }
}

/// Serve on `listener` until `shutdown` completes, then let the matches go
/// on for as long as [`Config::drain`] says, end them and close every
/// connection.
///
/// The listener is passed in bound, so a caller can pick the port, or let
/// the system pick one and read it back.
pub async fn serve(
    listener: TcpListener,
    config: Config,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let config = Arc::new(config);
    let live_matches = Arc::new(AtomicUsize::new(0));
    let metrics = Arc::new(metrics::Metrics::new(unix_now()));
    // Matches come first: nothing about the reports' database may keep
    // anyone from playing. It is not connected to here, and an address that
    // can't be read is told and passed over.
    let events = match &config.database_url {
        None => Events::Off,
        Some(url) => match events::Store::new(url) {
            Ok(store) => Events::Kept(Arc::new(store)),
            Err(err) => {
                tracing::error!("usage reports will not be kept: DATABASE_URL: {err}");
                Events::Unavailable
            }
        },
    };
    // The same database keeps accounts and histories, in tables of their
    // own, which matches write through one writer task.
    let accounts = match &config.database_url {
        None => Accounts::Off,
        Some(url) => match accounts::Store::new(url) {
            Ok(store) => Accounts::Kept(Arc::new(store)),
            Err(_) => Accounts::Unavailable,
        },
    };
    let (records, writer) = match accounts.store() {
        Some(store) => {
            let (records, taken) = mpsc::unbounded_channel();
            let writer = tokio::spawn(accounts::write(
                store.clone(),
                taken,
                config.database_retry,
                metrics.clone(),
            ));
            (Some(records), Some(writer))
        }
        None => (None, None),
    };
    let state = AppState {
        hub: hub::Hub::new(
            config.clone(),
            live_matches.clone(),
            records.clone(),
            metrics.clone(),
        ),
        connections: Arc::new(Semaphore::new(config.max_connections)),
        callers: Arc::new(http::Callers::default()),
        live_matches: live_matches.clone(),
        events,
        limiter: Arc::new(events::Limiter::default()),
        presence: Arc::new(presence::Registry::default()),
        presence_limiter: Arc::new(events::Limiter::new(presence::RATES)),
        feedback_limiter: Arc::new(events::Limiter::new(feedback::RATES)),
        accounts,
        api_limiter: Arc::new(events::Limiter::new(events::Rates::REQUESTS)),
        single_limiter: Arc::new(events::Limiter::new(events::Rates::SINGLE_KILOBYTES)),
        mailer: mail::Mailer::new(&config).map(Arc::new),
        senders: Arc::new(signin::Senders::default()),
        exports: Arc::new(signin::Exports::default()),
        metrics,
        auth_limiter: Arc::new(events::Limiter::new(events::Rates::STATS_AUTH)),
        stats_cache: Arc::new(stats_api::StatsCache::default()),
        config: config.clone(),
    };

    // Make the reports' table once the database answers, and let go of
    // reports older than they are kept for.
    let tending = state.events.store().cloned().map(|store| {
        let config = &state.config;
        tokio::spawn(events::tend(
            store,
            config.events_keep_days,
            config.database_retry,
        ))
    });

    let tending_accounts = state
        .accounts
        .store()
        .cloned()
        .map(|store| tokio::spawn(accounts::tend(store, state.config.database_retry)));
    let preparing_feedback = state
        .events
        .store()
        .cloned()
        .map(|store| tokio::spawn(feedback::prepare(store, state.config.database_retry)));

    // Record concurrency and operational deltas every 5 minutes when the
    // events database is answering.
    let sampler = state.events.store().cloned().map(|store| {
        let state = state.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(SAMPLE_EVERY);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                if !store.answering() {
                    continue;
                }
                let (lobbies, sessions) = hub::lock(&state.hub).counts();
                let connections =
                    state.config.max_connections - state.connections.available_permits();
                let live_matches = state.live_matches.load(std::sync::atomic::Ordering::SeqCst);
                let delta = state.metrics.take_sample_delta();
                if let Err(err) = store
                    .keep_sample(
                        unix_now(),
                        connections.min(i32::MAX as usize) as i32,
                        sessions.min(i32::MAX as usize) as i32,
                        lobbies.min(i32::MAX as usize) as i32,
                        live_matches.min(i32::MAX as usize) as i32,
                        delta,
                    )
                    .await
                {
                    tracing::warn!("could not record server sample: {err}");
                }
            }
        })
    });

    let presence_sampler = state
        .events
        .store()
        .filter(|_| state.config.stats_token.is_some())
        .map(|store| tokio::spawn(presence::sample(state.presence.clone(), store.clone())));

    // Give up held seats and game-open reports once their grace runs out.
    let reaper = {
        let hub = state.hub.clone();
        let presence = state.presence.clone();
        let every = (state.config.reconnect_grace / 4)
            .clamp(Duration::from_millis(50), Duration::from_secs(5));
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            loop {
                ticker.tick().await;
                hub::lock(&hub).reap(Instant::now());
                presence.reap(Instant::now());
            }
        })
    };

    let hub = state.hub.clone();
    let most = config.drain;
    // With each request's address: usage reports are limited by it.
    let app = http::router(state).into_make_service_with_connect_info::<SocketAddr>();
    let result = axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown.await;
            drain(&hub, most).await;
            hub::lock(&hub).shutdown();
        })
        .await;
    reaper.abort();
    if let Some(sampler) = sampler {
        sampler.abort();
    }
    if let Some(sampler) = presence_sampler {
        sampler.abort();
    }
    // The matches stopped hand in their records as they end: wait for
    // them, and for the writer to have tried them, within the time allowed.
    let deadline = tokio::time::Instant::now() + config.shutdown_wait;
    while live_matches.load(std::sync::atomic::Ordering::SeqCst) > 0
        && tokio::time::Instant::now() < deadline
    {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    if let Some(records) = &records {
        let (done, written) = oneshot::channel();
        if records.send(record::Record::Flush(done)).is_ok() {
            let _ = tokio::time::timeout_at(deadline, written).await;
        }
    }
    if let Some(tending) = tending {
        tending.abort();
    }
    if let Some(tending) = tending_accounts {
        tending.abort();
    }
    if let Some(preparing) = preparing_feedback {
        preparing.abort();
    }
    if let Some(writer) = writer {
        writer.abort();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_are_told_how_long_their_match_can_go_on() {
        let told = |seconds| stopping_notice(Duration::from_secs(seconds));
        assert!(told(590).contains("for 10 more minutes,"));
        assert!(told(299).contains("for 5 more minutes,"));
        assert!(told(59).contains("for one more minute,"));
        assert!(told(20).contains("for less than a minute,"));
        // It fits a line of chat.
        assert_eq!(protocol::clean_chat(&told(6000)), Some(told(6000)));
    }
}
