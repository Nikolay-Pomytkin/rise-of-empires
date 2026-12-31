//! Usage reports: taking them in and keeping them.
//!
//! A copy of the game POSTs a small JSON report to `/events` when it
//! starts, when a match begins and as it goes (`protocol::telemetry` has
//! what one holds). They are kept in a Postgres database, one row each, and
//! read back for the stats page (`stats.rs`).
//!
//! The database is apart from the server and may be away: when the server
//! starts, or for a while later. Nothing here waits for it. A report that
//! arrives meanwhile is dropped, and `tend` keeps asking until it answers.
//!
//! A report carries no name and no address. The address a request comes
//! from is used to limit how many one sender may post, and is neither kept
//! nor logged.

use std::collections::HashMap;
use std::future::Future;
use std::net::IpAddr;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use protocol::telemetry::{Event, Report};
use sha2::{Digest, Sha256};
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};

use crate::metrics::SampleDelta;

/// One report as kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    /// When it arrived, in seconds since 1970, by the server's clock.
    pub at: i64,
    pub install: String,
    pub session: String,
    pub version: String,
    pub platform: String,
    /// The browser, major version, and system a web game ran in
    /// (`chrome/131/windows`), from the request; empty for the desktop game.
    pub agent: String,
    pub country: String,
    pub lang: String,
    pub ip_hash: String,
    pub device_hash: String,
    pub event: Event,
}

/// Request-derived metadata stored alongside a usage report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventMeta {
    pub agent: String,
    pub country: String,
    pub lang: String,
    pub ip_hash: String,
}

/// The reports, in a Postgres database.
pub struct Store {
    pool: PgPool,
    /// Whether the table is there and the last report given to the
    /// database was taken. While it is not, `keep` doesn't try.
    answering: AtomicBool,
}

/// The tables, made if they are not there. `at` is a time and `data` JSON as
/// the database knows them, so the rows can be asked about with plain SQL:
/// `SELECT data->>'map', count(*) FROM events WHERE kind = 'match_start'
/// GROUP BY 1`.
const SCHEMA: [&str; 15] = [
    "CREATE TABLE IF NOT EXISTS events (
        id          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
        at          TIMESTAMPTZ NOT NULL,
        install     TEXT NOT NULL,
        session     TEXT NOT NULL,
        version     TEXT NOT NULL,
        platform    TEXT NOT NULL,
        agent       TEXT NOT NULL,
        country     TEXT NOT NULL DEFAULT '',
        lang        TEXT NOT NULL DEFAULT '',
        ip_hash     TEXT NOT NULL DEFAULT '',
        device_hash TEXT NOT NULL DEFAULT '',
        kind        TEXT NOT NULL,
        data        JSONB NOT NULL
    )",
    "ALTER TABLE events ADD COLUMN IF NOT EXISTS country TEXT NOT NULL DEFAULT ''",
    "ALTER TABLE events ADD COLUMN IF NOT EXISTS lang TEXT NOT NULL DEFAULT ''",
    "ALTER TABLE events ADD COLUMN IF NOT EXISTS ip_hash TEXT NOT NULL DEFAULT ''",
    "ALTER TABLE events ADD COLUMN IF NOT EXISTS device_hash TEXT NOT NULL DEFAULT ''",
    "CREATE INDEX IF NOT EXISTS events_at ON events (at)",
    "CREATE INDEX IF NOT EXISTS events_install_at ON events (install, at)",
    "CREATE INDEX IF NOT EXISTS events_kind_at ON events (kind, at)",
    "CREATE INDEX IF NOT EXISTS events_country_at ON events (country, at)",
    "CREATE INDEX IF NOT EXISTS events_device_hash ON events (device_hash) WHERE device_hash <> ''",
    "CREATE TABLE IF NOT EXISTS install_first_seen (
        install  TEXT PRIMARY KEY,
        first_at TIMESTAMPTZ NOT NULL
    )",
    "CREATE INDEX IF NOT EXISTS install_first_seen_at ON install_first_seen (first_at)",
    "CREATE TABLE IF NOT EXISTS server_samples (
        at                  TIMESTAMPTZ PRIMARY KEY,
        connections         INT NOT NULL,
        sessions            INT NOT NULL,
        lobbies             INT NOT NULL,
        live_matches        INT NOT NULL,
        slow_ticks          INT NOT NULL DEFAULT 0,
        panics              INT NOT NULL DEFAULT 0,
        kicked_slow         INT NOT NULL DEFAULT 0,
        protocol_mismatches INT NOT NULL DEFAULT 0,
        rate_limited        INT NOT NULL DEFAULT 0,
        mail_failures       INT NOT NULL DEFAULT 0
    )",
    "CREATE TABLE IF NOT EXISTS presence_peaks (
        bucket      TIMESTAMPTZ PRIMARY KEY,
        observed_at TIMESTAMPTZ NOT NULL,
        web         INT NOT NULL CHECK (web >= 0),
        native      INT NOT NULL CHECK (native >= 0)
    )",
    "CREATE TABLE IF NOT EXISTS stats_exclusions (
        id         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
        kind       TEXT NOT NULL CHECK (kind IN ('email', 'install', 'ip_hash')),
        value      TEXT NOT NULL,
        note       TEXT NOT NULL DEFAULT '',
        created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
        UNIQUE (kind, value)
    )",
];

/// Backfill `install_first_seen` once on existing databases where it is empty.
const BACKFILL_FIRST_SEEN: &str = "
    INSERT INTO install_first_seen (install, first_at)
    SELECT install, MIN(at) FROM events
    WHERE NOT EXISTS (SELECT 1 FROM install_first_seen LIMIT 1)
    GROUP BY install
    ON CONFLICT (install) DO UPDATE
    SET first_at = LEAST(install_first_seen.first_at, EXCLUDED.first_at)
";

/// Connections to the database at most. A report is one small row, and the
/// stats page is opened by one person.
const CONNECTIONS: u32 = 4;
/// How long keeping a report may take before it is given up.
const KEEP_WITHIN: Duration = Duration::from_secs(5);
/// And reading a stretch of them back for the stats page.
const READ_WITHIN: Duration = Duration::from_secs(30);
/// How often reports past their keeping time are let go.
const FORGET_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// `work`, given up after `limit`.
async fn within<T>(
    limit: Duration,
    work: impl Future<Output = Result<T, sqlx::Error>>,
) -> Result<T, String> {
    match tokio::time::timeout(limit, work).await {
        Ok(done) => done.map_err(|err| err.to_string()),
        Err(_) => Err("the database took too long to answer".to_owned()),
    }
}

impl Store {
    /// The store in the database at `url` (`postgres://user:password@host/name`).
    /// Nothing is connected yet: `prepare` does that, and `tend` calls it.
    /// Must be called on the async runtime.
    pub fn new(url: &str) -> Result<Self, String> {
        // The error names what is wrong with the address, never the address:
        // it holds the password.
        let options = PgConnectOptions::from_str(url).map_err(|err| err.to_string())?;
        let pool = PgPoolOptions::new()
            .max_connections(CONNECTIONS)
            .acquire_timeout(KEEP_WITHIN)
            .idle_timeout(Duration::from_secs(10 * 60))
            .connect_lazy_with(options);
        Ok(Self {
            pool,
            answering: AtomicBool::new(false),
        })
    }

    /// Whether reports are being kept: the table is there and the last one
    /// went in.
    pub fn answering(&self) -> bool {
        self.answering.load(Ordering::Relaxed)
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Make the tables if they are not there. After this reports are kept.
    pub async fn prepare(&self) -> Result<(), String> {
        let made = within(READ_WITHIN, async {
            for statement in SCHEMA {
                sqlx::query(statement).execute(&self.pool).await?;
            }
            sqlx::query(BACKFILL_FIRST_SEEN).execute(&self.pool).await?;
            Ok(())
        })
        .await;
        self.answering.store(made.is_ok(), Ordering::Relaxed);
        made
    }

    /// Keep `report`, which arrived at `at` with request metadata `meta`.
    /// While the database isn't answering this fails at once, without asking
    /// it: reports go on arriving, and each would wait for nothing.
    pub async fn keep(&self, at: i64, meta: &EventMeta, report: &Report) -> Result<(), String> {
        if !self.answering() {
            return Err("the database is not answering".to_owned());
        }
        let data = serde_json::to_string(&report.event).map_err(|err| err.to_string())?;
        let device_hash = report.device_hash.as_deref().unwrap_or("");
        let kept = within(
            KEEP_WITHIN,
            sqlx::query(
                "WITH ins AS (
                     INSERT INTO events (
                         at, install, session, version, platform, agent,
                         country, lang, ip_hash, device_hash, kind, data
                     )
                     VALUES (
                         to_timestamp($1::bigint), $2, $3, $4, $5, $6,
                         $7, $8, $9, $10, $11, $12::jsonb
                     )
                     RETURNING install, at
                 )
                 INSERT INTO install_first_seen (install, first_at)
                 SELECT install, at FROM ins
                 ON CONFLICT (install) DO UPDATE
                 SET first_at = LEAST(install_first_seen.first_at, EXCLUDED.first_at)",
            )
            .bind(at)
            .bind(&report.install)
            .bind(&report.session)
            .bind(&report.version)
            .bind(&report.platform)
            .bind(&meta.agent)
            .bind(&meta.country)
            .bind(&meta.lang)
            .bind(&meta.ip_hash)
            .bind(device_hash)
            .bind(report.event.kind())
            .bind(data)
            .execute(&self.pool),
        )
        .await;
        match kept {
            Ok(_) => Ok(()),
            Err(err) => {
                // Said once: the reports after this one don't get this far.
                if self.answering.swap(false, Ordering::Relaxed) {
                    tracing::warn!("usage reports are not being kept: {err}");
                }
                Err(err)
            }
        }
    }

    /// Keep the simultaneous platform counts at the highest observed
    /// total. Never replace an earlier peak with a lower one on restart.
    pub async fn keep_presence_peak(&self, at: i64, web: i32, native: i32) -> Result<(), String> {
        within(
            KEEP_WITHIN,
            sqlx::query(
                "INSERT INTO presence_peaks (bucket, observed_at, web, native)
                 VALUES (to_timestamp($1::bigint), to_timestamp($2::bigint), $3, $4)
                 ON CONFLICT (bucket) DO UPDATE SET
                     observed_at = EXCLUDED.observed_at,
                     web = EXCLUDED.web,
                     native = EXCLUDED.native
                 WHERE EXCLUDED.web + EXCLUDED.native > presence_peaks.web + presence_peaks.native",
            )
            .bind(crate::presence::bucket_start(at))
            .bind(at)
            .bind(web)
            .bind(native)
            .execute(&self.pool),
        )
        .await
        .map(|_| ())
    }

    /// Record one 5-minute concurrency and operational sample.
    pub async fn keep_sample(
        &self,
        at: i64,
        connections: i32,
        sessions: i32,
        lobbies: i32,
        live_matches: i32,
        delta: SampleDelta,
    ) -> Result<(), String> {
        if !self.answering() {
            return Err("the database is not answering".to_owned());
        }
        let kept = within(
            KEEP_WITHIN,
            sqlx::query(
                "INSERT INTO server_samples (
                     at, connections, sessions, lobbies, live_matches,
                     slow_ticks, panics, kicked_slow, protocol_mismatches,
                     rate_limited, mail_failures
                 )
                 VALUES (
                     to_timestamp($1::bigint), $2, $3, $4, $5,
                     $6, $7, $8, $9, $10, $11
                 )
                 ON CONFLICT (at) DO UPDATE SET
                     connections = EXCLUDED.connections,
                     sessions = EXCLUDED.sessions,
                     lobbies = EXCLUDED.lobbies,
                     live_matches = EXCLUDED.live_matches,
                     slow_ticks = server_samples.slow_ticks + EXCLUDED.slow_ticks,
                     panics = server_samples.panics + EXCLUDED.panics,
                     kicked_slow = server_samples.kicked_slow + EXCLUDED.kicked_slow,
                     protocol_mismatches = server_samples.protocol_mismatches + EXCLUDED.protocol_mismatches,
                     rate_limited = server_samples.rate_limited + EXCLUDED.rate_limited,
                     mail_failures = server_samples.mail_failures + EXCLUDED.mail_failures",
            )
            .bind(at)
            .bind(connections)
            .bind(sessions)
            .bind(lobbies)
            .bind(live_matches)
            .bind(delta.slow_ticks)
            .bind(delta.panics)
            .bind(delta.kicked_slow)
            .bind(delta.protocol_mismatches)
            .bind(delta.rate_limited)
            .bind(delta.mail_failures)
            .execute(&self.pool),
        )
        .await;
        match kept {
            Ok(_) => Ok(()),
            Err(err) => {
                if self.answering.swap(false, Ordering::Relaxed) {
                    tracing::warn!("usage reports are not being kept: {err}");
                }
                Err(err)
            }
        }
    }

    /// Every report that arrived at `since` or later, oldest first, or
    /// `None` where there are more than `most`: they are all read into
    /// memory, so there is a limit to how many. One whose event this build
    /// can't read is left out.
    pub async fn since(&self, since: i64, most: u32) -> Result<Option<Vec<Kept>>, String> {
        type Row = (
            i64,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
        );
        let rows: Vec<Row> = within(
            READ_WITHIN,
            sqlx::query_as(
                "SELECT EXTRACT(EPOCH FROM at)::bigint, install, session, version, platform,
                        agent, country, lang, ip_hash, device_hash, data::text
                 FROM events WHERE at >= to_timestamp($1::bigint) ORDER BY at, id LIMIT $2",
            )
            .bind(since)
            // One more than may be added up, to know there are more.
            .bind(i64::from(most) + 1)
            .fetch_all(&self.pool),
        )
        .await?;
        if rows.len() > most as usize {
            return Ok(None);
        }
        Ok(Some(Self::kept(rows)))
    }

    #[allow(clippy::type_complexity)]
    fn kept(
        rows: Vec<(
            i64,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
        )>,
    ) -> Vec<Kept> {
        rows.into_iter()
            .filter_map(
                |(
                    at,
                    install,
                    session,
                    version,
                    platform,
                    agent,
                    country,
                    lang,
                    ip_hash,
                    device_hash,
                    data,
                )| {
                    let event = serde_json::from_str::<Event>(&data).ok()?;
                    Some(Kept {
                        at,
                        install,
                        session,
                        version,
                        platform,
                        agent,
                        country,
                        lang,
                        ip_hash,
                        device_hash,
                        event,
                    })
                },
            )
            .collect()
    }

    /// When each copy of the game was first heard from, among those heard
    /// from at `since` or later.
    pub async fn first_seen(&self, since: i64) -> Result<HashMap<String, i64>, String> {
        let rows: Vec<(String, i64)> = within(
            READ_WITHIN,
            sqlx::query_as(
                "SELECT install, EXTRACT(EPOCH FROM MIN(at))::bigint FROM events
                 WHERE install IN (
                     SELECT DISTINCT install FROM events WHERE at >= to_timestamp($1::bigint)
                 )
                 GROUP BY install",
            )
            .bind(since)
            .fetch_all(&self.pool),
        )
        .await?;
        Ok(rows.into_iter().collect())
    }

    /// The rows since `since` as CSV, oldest first, `limit` at most: for a
    /// spreadsheet, or anything the stats page doesn't answer.
    pub async fn csv(&self, since: i64, limit: u32) -> Result<String, String> {
        type Row = (i64, String, String, String, String, String, String, String);
        let rows: Vec<Row> = within(
            READ_WITHIN,
            sqlx::query_as(
                "SELECT EXTRACT(EPOCH FROM at)::bigint, install, session, version, platform,
                        agent, kind, data::text
                 FROM events WHERE at >= to_timestamp($1::bigint) ORDER BY at, id LIMIT $2",
            )
            .bind(since)
            .bind(i64::from(limit))
            .fetch_all(&self.pool),
        )
        .await?;
        let mut csv = String::from("at,install,session,version,platform,agent,kind,data\n");
        for (at, install, session, version, platform, agent, kind, data) in rows {
            csv.push_str(&crate::stats::timestamp(at));
            for text in [install, session, version, platform, agent, kind, data] {
                csv.push(',');
                csv.push('"');
                csv.push_str(&text.replace('"', "\"\""));
                csv.push('"');
            }
            csv.push('\n');
        }
        Ok(csv)
    }

    /// Throw away what arrived before `before`; returns how many event rows went.
    pub async fn forget_before(&self, before: i64) -> Result<u64, String> {
        within(READ_WITHIN, async {
            let done = sqlx::query("DELETE FROM events WHERE at < to_timestamp($1::bigint)")
                .bind(before)
                .execute(&self.pool)
                .await?;
            sqlx::query("DELETE FROM server_samples WHERE at < to_timestamp($1::bigint)")
                .bind(before)
                .execute(&self.pool)
                .await?;
            sqlx::query("DELETE FROM presence_peaks WHERE observed_at < to_timestamp($1::bigint)")
                .bind(before)
                .execute(&self.pool)
                .await?;
            Ok(done.rows_affected())
        })
        .await
    }

    /// How many reports are kept.
    pub async fn count(&self) -> Result<u64, String> {
        within(
            READ_WITHIN,
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM events").fetch_one(&self.pool),
        )
        .await
        .map(|rows| rows.max(0) as u64)
    }
}

/// Look after `store` for as long as the server runs: make its table once
/// the database answers, ask again every `ask_again` while it doesn't, and
/// let go of reports older than `keep_days` (0 keeps them for good).
pub async fn tend(store: Arc<Store>, keep_days: u32, ask_again: Duration) {
    let keep = i64::from(keep_days) * crate::stats::DAY;
    // Whether the trouble has been logged: once, not every time it is asked.
    let mut told = false;
    let mut forgot: Option<Instant> = None;
    let mut ticker = tokio::time::interval(ask_again);
    loop {
        ticker.tick().await;
        if !store.answering() {
            match store.prepare().await {
                Ok(()) => {
                    tracing::info!("usage reports are being kept");
                    told = false;
                }
                Err(err) => {
                    if !std::mem::replace(&mut told, true) {
                        tracing::warn!("usage reports are not being kept: {err}");
                    }
                    continue;
                }
            }
        }
        if keep > 0 && forgot.is_none_or(|at| at.elapsed() >= FORGET_EVERY) {
            forgot = Some(Instant::now());
            match store.forget_before(crate::unix_now() - keep).await {
                Ok(0) => {}
                Ok(rows) => tracing::info!(rows, "old usage reports let go"),
                Err(err) => tracing::warn!("could not let old usage reports go: {err}"),
            }
        }
    }
}

/// Hash a visitor's canonicalized network prefix (IPv4 itself, IPv6 `/64`)
/// with `salt`, returning 64 lower-case hexadecimal digits. The raw IP is
/// never stored.
pub fn hash_ip(ip: IpAddr, salt: &str) -> String {
    let network = network_of(ip);
    let digest: [u8; 32] = Sha256::digest(format!("{salt}:{network}").as_bytes()).into();
    protocol::history::hex(&digest)
}

/// Parse the primary language tag from an `Accept-Language` header, lowercased
/// and capped to 16 characters; empty if missing or invalid.
pub fn primary_lang(accept_language: &str) -> String {
    let first = accept_language
        .split(',')
        .next()
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if first.is_empty()
        || !first.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        || !first
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || first.split('-').any(str::is_empty)
    {
        return String::new();
    }
    let capped = if first.len() > 16 {
        &first[..16]
    } else {
        &first
    };
    capped.trim_end_matches('-').to_owned()
}

/// Clean a `CF-IPCountry` header into a two-letter uppercase ISO country code,
/// or empty if `"XX"` or invalid.
pub fn clean_country(cf_country: &str) -> String {
    let upper = cf_country.trim().to_ascii_uppercase();
    if upper.len() == 2 && upper.bytes().all(|b| b.is_ascii_uppercase()) && upper != "XX" {
        upper
    } else {
        String::new()
    }
}

fn major_after<'a>(user_agent: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    for prefix in prefixes {
        if let Some((_, rest)) = user_agent.split_once(prefix) {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if (1..=4).contains(&digits) {
                return Some(&rest[..digits]);
            }
        }
    }
    None
}

/// The browser, major version (when known), and system in a `User-Agent`, as
/// `browser/major/system` (or `browser/system` when no version digits are
/// present). Enough to see where the game is played and where it runs badly,
/// without fingerprinting individual players.
pub fn agent_of(user_agent: &str) -> String {
    let has = |text: &str| user_agent.contains(text);
    // Order matters: Edge and Opera also say Chrome, and Chrome says Safari.
    let (browser, major) = if has("Edg/") || has("EdgA/") || has("EdgiOS/") {
        (
            "edge",
            major_after(user_agent, &["Edg/", "EdgA/", "EdgiOS/"]),
        )
    } else if has("OPR/") || has("Opera") {
        (
            "opera",
            major_after(user_agent, &["OPR/", "Version/", "Opera/"]),
        )
    } else if has("Firefox/") || has("FxiOS/") {
        ("firefox", major_after(user_agent, &["Firefox/", "FxiOS/"]))
    } else if has("Chrome/") || has("CriOS/") || has("Chromium/") {
        (
            "chrome",
            major_after(user_agent, &["Chrome/", "CriOS/", "Chromium/"]),
        )
    } else if has("Safari/") {
        // Safari's real version is in `Version/17.4`, not `Safari/605.1.15`.
        ("safari", major_after(user_agent, &["Version/"]))
    } else {
        ("other", None)
    };
    let system = if has("Android") {
        "android"
    } else if has("iPhone") || has("iPad") || has("iPod") {
        "ios"
    } else if has("CrOS") {
        "chromeos"
    } else if has("Windows") {
        "windows"
    } else if has("Macintosh") || has("Mac OS X") {
        "macos"
    } else if has("Linux") || has("X11") {
        "linux"
    } else {
        "other"
    };
    match major {
        Some(major) => format!("{browser}/{major}/{system}"),
        None => format!("{browser}/{system}"),
    }
}

/// How many reports may come from one address: `BURST` at once, then
/// `PER_SECOND`. A game sends a handful as a match starts and one every
/// few minutes after, so even a school behind one address stays far under.
const ADDRESS_BURST: f64 = 40.0;
const ADDRESS_PER_SECOND: f64 = 0.5;
/// And from everywhere together, so no flood fills the database: five a
/// second is every report of some hundreds of people playing at once, and
/// at most 433,000 rows a day. That is fewer than the stats page will add
/// up (`http::STATS_ROWS`, which checks it), so a day of them is never too
/// many for the page, flood or no.
const OVERALL_BURST: f64 = 1000.0;
const OVERALL_PER_SECOND: f64 = 5.0;
/// Addresses remembered before the idle ones are forgotten.
const ADDRESSES_KEPT: usize = 50_000;

/// How much a [`Limiter`] lets through: from one network `address_burst`
/// at once and `address_per_second` after, and from everyone together
/// `overall_burst` and `overall_per_second`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rates {
    pub address_burst: f64,
    pub address_per_second: f64,
    pub overall_burst: f64,
    pub overall_per_second: f64,
}

impl Rates {
    /// Usage reports, one each.
    pub const REPORTS: Rates = Rates {
        address_burst: ADDRESS_BURST,
        address_per_second: ADDRESS_PER_SECOND,
        overall_burst: OVERALL_BURST,
        overall_per_second: OVERALL_PER_SECOND,
    };
    /// Requests about accounts and histories, one each. Most keep nothing,
    /// so everyone together may ask more.
    pub const REQUESTS: Rates = Rates {
        address_burst: ADDRESS_BURST,
        address_per_second: ADDRESS_PER_SECOND,
        overall_burst: 2000.0,
        overall_per_second: 50.0,
    };
    /// Single-player matches reported, by the kilobyte, since each is kept
    /// and may be a quarter of a megabyte (`MAX_SINGLE_BYTES`); anyone can
    /// report one, under a key made up on the spot. A long match's report
    /// is some tens of kilobytes. One network: 2 MB at once, then half a
    /// megabyte an hour. Everyone together: 20 MB at once, then 50 MB a
    /// day, which is the most a flood can add to the database.
    pub const SINGLE_KILOBYTES: Rates = Rates {
        address_burst: 2048.0,
        address_per_second: 512.0 / 3600.0,
        overall_burst: 20.0 * 1024.0,
        overall_per_second: 50.0 * 1024.0 / 86_400.0,
    };
    /// Failed `/stats` authentication attempts: 10 per 15 minutes per network.
    /// Everyone together has no limit, so that nobody's tries but their own
    /// keep the owner out.
    pub const STATS_AUTH: Rates = Rates {
        address_burst: 10.0,
        address_per_second: 10.0 / 900.0,
        overall_burst: f64::INFINITY,
        overall_per_second: 0.0,
    };
}

/// Limits how fast reports are taken, by network and overall. Addresses
/// live here only, in memory, for as long as they are being limited. An
/// IPv6 address is counted by its /64: the rest is its sender's to choose.
pub struct Limiter {
    rates: Rates,
    state: Mutex<Buckets>,
}

impl Default for Limiter {
    fn default() -> Self {
        Self::new(Rates::REPORTS)
    }
}

/// The network an address is on: itself, or the /64 of an IPv6 one.
fn network_of(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => IpAddr::V6((u128::from(address) & !u128::from(u64::MAX)).into()),
        v4 => v4,
    }
}

#[derive(Default)]
struct Buckets {
    each: HashMap<IpAddr, Bucket>,
    all: Option<Bucket>,
}

#[derive(Clone, Copy)]
struct Bucket {
    tokens: f64,
    at: Instant,
}

impl Bucket {
    fn full(burst: f64, now: Instant) -> Self {
        Self {
            tokens: burst,
            at: now,
        }
    }

    fn refill(&mut self, now: Instant, burst: f64, per_second: f64) {
        let waited = now.saturating_duration_since(self.at).as_secs_f64();
        self.tokens = (self.tokens + waited * per_second).min(burst);
        self.at = now;
    }
}

impl Limiter {
    pub fn new(rates: Rates) -> Self {
        Self {
            rates,
            state: Mutex::default(),
        }
    }

    /// Whether a report from `from` may be taken now; counts it if so.
    pub fn allow(&self, from: IpAddr, now: Instant) -> bool {
        self.spend(from, now, 1.0)
    }

    /// Whether `from` has nothing left at `now`. Counts nothing.
    pub fn is_spent(&self, from: IpAddr, now: Instant) -> bool {
        let rates = self.rates;
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.each.get(&network_of(from)).is_some_and(|bucket| {
            let mut bucket = *bucket;
            bucket.refill(now, rates.address_burst, rates.address_per_second);
            bucket.tokens < 1.0
        })
    }

    /// Whether something that costs `cost` may be taken from `from` now;
    /// counts it if so. Something that costs more than a network may ever
    /// have at once is taken from one that has all of it.
    pub fn spend(&self, from: IpAddr, now: Instant, cost: f64) -> bool {
        let rates = self.rates;
        let cost = cost.clamp(0.0, rates.address_burst.min(rates.overall_burst));
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.each.len() >= ADDRESSES_KEPT {
            // An address whose bucket would be full again has nothing held
            // against it.
            let idle = rates.address_burst / rates.address_per_second;
            state
                .each
                .retain(|_, bucket| now.saturating_duration_since(bucket.at).as_secs_f64() < idle);
        }
        let Buckets { each, all } = &mut *state;
        let own = each
            .entry(network_of(from))
            .or_insert_with(|| Bucket::full(rates.address_burst, now));
        own.refill(now, rates.address_burst, rates.address_per_second);
        if own.tokens < cost {
            return false;
        }
        let all = all.get_or_insert_with(|| Bucket::full(rates.overall_burst, now));
        all.refill(now, rates.overall_burst, rates.overall_per_second);
        if all.tokens < cost {
            return false;
        }
        own.tokens -= cost;
        all.tokens -= cost;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;
    use std::time::Duration;

    // The store itself is tested against a real database, in
    // `tests/e2e.rs`.

    #[test]
    fn browsers_and_systems_are_told_by_family() {
        let chrome = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                      (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36";
        assert_eq!(agent_of(chrome), "chrome/130/windows");
        assert_eq!(
            agent_of(&format!("{chrome} Edg/130.0.0.0")),
            "edge/130/windows"
        );
        assert_eq!(
            agent_of(&format!("{chrome} OPR/114.0.0.0")),
            "opera/114/windows"
        );
        let safari = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 \
                      (KHTML, like Gecko) Version/17.4 Safari/605.1.15";
        assert_eq!(agent_of(safari), "safari/17/macos");
        let safari_no_version = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) \
                                 AppleWebKit/605.1.15 (KHTML, like Gecko) Safari/605.1.15";
        assert_eq!(agent_of(safari_no_version), "safari/macos");
        let firefox = "Mozilla/5.0 (X11; Linux x86_64; rv:131.0) Gecko/20100101 Firefox/131.0";
        assert_eq!(agent_of(firefox), "firefox/131/linux");
        let phone = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 \
                     (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36";
        assert_eq!(agent_of(phone), "chrome/130/android");
        let iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 \
                      (KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1";
        assert_eq!(agent_of(iphone), "safari/17/ios");
        let ios_edge = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) \
                        AppleWebKit/605.1.15 EdgiOS/130.0.0.0 Mobile/15E148 Safari/605.1.15";
        assert_eq!(agent_of(ios_edge), "edge/130/ios");
        let ios_chrome = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) \
                          AppleWebKit/605.1.15 CriOS/131.0.0.0 Mobile/15E148 Safari/604.1";
        assert_eq!(agent_of(ios_chrome), "chrome/131/ios");
        let ios_firefox = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) \
                           AppleWebKit/605.1.15 FxiOS/131.0 Mobile/15E148 Safari/605.1.15";
        assert_eq!(agent_of(ios_firefox), "firefox/131/ios");
        assert_eq!(agent_of("curl/8.5.0"), "other/other");
    }

    #[test]
    fn primary_language_and_country_are_cleaned() {
        assert_eq!(primary_lang("en-US,en;q=0.9"), "en-us");
        assert_eq!(primary_lang("  DE;q=0.8, en;q=0.5 "), "de");
        assert_eq!(primary_lang("zh-Hans-CN,zh;q=0.9"), "zh-hans-cn");
        assert_eq!(primary_lang("en-us-extra-long-subtag"), "en-us-extra-long");
        assert_eq!(primary_lang("*"), "");
        assert_eq!(primary_lang(""), "");
        assert_eq!(primary_lang("en_US"), "");
        assert_eq!(primary_lang("en--us"), "");
        assert_eq!(primary_lang("<script>"), "");

        assert_eq!(clean_country("us"), "US");
        assert_eq!(clean_country(" de "), "DE");
        assert_eq!(clean_country("XX"), "");
        assert_eq!(clean_country("T1"), "");
        assert_eq!(clean_country("USA"), "");
        assert_eq!(clean_country("1"), "");
        assert_eq!(clean_country(""), "");
    }

    #[test]
    fn ip_hashes_canonicalize_networks_and_never_store_raw_ip() {
        let v4: IpAddr = "203.0.113.7".parse().unwrap();
        let v4_mapped: IpAddr = "::ffff:203.0.113.7".parse().unwrap();
        let hash = hash_ip(v4, "salt-a");
        assert_eq!(hash.len(), 64);
        assert!(hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert_eq!(hash, hash_ip(v4_mapped, "salt-a"));
        assert_ne!(hash, hash_ip(v4, "salt-b"));
        assert!(!hash.contains("203"));

        let v6_a: IpAddr = "2001:db8:1:2:aaaa::1".parse().unwrap();
        let v6_b: IpAddr = "2001:db8:1:2:bbbb::9".parse().unwrap();
        let v6_other: IpAddr = "2001:db8:1:3::1".parse().unwrap();
        assert_eq!(hash_ip(v6_a, "salt-a"), hash_ip(v6_b, "salt-a"));
        assert_ne!(hash_ip(v6_a, "salt-a"), hash_ip(v6_other, "salt-a"));
    }

    #[test]
    fn one_address_is_held_back_without_holding_the_others() {
        let limiter = Limiter::default();
        let start = Instant::now();
        let noisy = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1));
        let quiet = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2));
        let taken = (0..100).filter(|_| limiter.allow(noisy, start)).count();
        assert_eq!(taken, ADDRESS_BURST as usize);
        assert!(limiter.allow(quiet, start));
        // Ten seconds on, a few more.
        let later = start + Duration::from_secs(10);
        let taken = (0..100).filter(|_| limiter.allow(noisy, later)).count();
        assert_eq!(taken, (10.0 * ADDRESS_PER_SECOND) as usize);
    }

    #[test]
    fn everyone_together_is_held_back_too() {
        let limiter = Limiter::default();
        let now = Instant::now();
        let taken = (0..3000u32)
            .filter(|n| {
                let [a, b, c, d] = n.to_be_bytes();
                limiter.allow(IpAddr::V4(Ipv4Addr::new(a | 1, b, c, d)), now)
            })
            .count();
        assert_eq!(taken, OVERALL_BURST as usize);
    }

    #[test]
    fn the_addresses_of_one_ipv6_network_share_a_limit() {
        let limiter = Limiter::default();
        let now = Instant::now();
        let taken = (0..200u32)
            .filter(|host| {
                let from: IpAddr = format!("2001:db8:1:2:{host:x}::1").parse().unwrap();
                limiter.allow(from, now)
            })
            .count();
        assert_eq!(taken, ADDRESS_BURST as usize);
        assert!(limiter.allow("2001:db8:1:3::1".parse().unwrap(), now));
    }

    #[test]
    fn password_tries_are_counted_by_network() {
        let limiter = Limiter::new(Rates::STATS_AUTH);
        let now = Instant::now();
        let network = |n: u8| IpAddr::from([203, 0, 113, n]);
        for from in (0..50).map(network) {
            assert!(!limiter.is_spent(from, now));
            assert!((0..10).all(|_| limiter.allow(from, now)));
            assert!(limiter.is_spent(from, now));
        }
        let later = now + Duration::from_secs(91);
        assert!(!limiter.is_spent(network(0), later), "a try comes back");
    }

    #[test]
    fn single_player_reports_are_limited_by_what_they_weigh() {
        let rates = Rates::SINGLE_KILOBYTES;
        let limiter = Limiter::new(rates);
        let start = Instant::now();
        let here = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7));
        // The largest report there is, a quarter of a megabyte: eight at
        // once from one network, and no ninth.
        let taken = (0..20)
            .filter(|_| limiter.spend(here, start, 256.0))
            .count();
        assert_eq!(taken, 8);
        // A usual one is a few kilobytes: the same network has sent none of
        // those yet, and may not now either.
        assert!(!limiter.spend(here, start, 8.0));
        // An hour on, half a megabyte more.
        let later = start + Duration::from_secs(60 * 60);
        let taken = (0..200).filter(|_| limiter.spend(here, later, 8.0)).count();
        assert_eq!(taken, 64);
        // Everyone together: 20 MB at once, however many networks send it.
        let limiter = Limiter::new(rates);
        let taken = (0..200u8)
            .filter(|n| limiter.spend(IpAddr::V4(Ipv4Addr::new(198, 51, 100, *n)), start, 256.0))
            .count();
        assert_eq!(taken, 80);
        // And 50 MB over the day after.
        let day = start + Duration::from_secs(24 * 60 * 60);
        let taken = (0..200u8)
            .map(|n| IpAddr::V4(Ipv4Addr::new(192, 0, 2, n)))
            .flat_map(|from| [from; 4])
            .filter(|from| limiter.spend(*from, day, 256.0))
            .count();
        assert_eq!(taken, 80, "no more than the burst, however long the wait");
    }

    #[test]
    fn something_heavier_than_a_whole_allowance_takes_all_of_it() {
        let limiter = Limiter::new(Rates {
            address_burst: 10.0,
            address_per_second: 1.0,
            overall_burst: 100.0,
            overall_per_second: 1.0,
        });
        let now = Instant::now();
        let here = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7));
        assert!(limiter.spend(here, now, 50.0));
        assert!(!limiter.spend(here, now, 1.0));
    }
}
