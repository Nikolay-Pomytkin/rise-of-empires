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
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};

/// One report as kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    /// When it arrived, in seconds since 1970, by the server's clock.
    pub at: i64,
    pub install: String,
    pub session: String,
    pub version: String,
    pub platform: String,
    /// The browser and system a web game ran in (`chrome/windows`), from
    /// the request; empty for the desktop game.
    pub agent: String,
    pub event: Event,
}

/// The reports, in a Postgres database.
pub struct Store {
    pool: PgPool,
    /// Whether the table is there and the last report given to the
    /// database was taken. While it is not, `keep` doesn't try.
    answering: AtomicBool,
}

/// The table, made if it is not there. `at` is a time and `data` JSON as
/// the database knows them, so the rows can be asked about with plain SQL:
/// `SELECT data->>'map', count(*) FROM events WHERE kind = 'match_start'
/// GROUP BY 1`.
const SCHEMA: [&str; 3] = [
    "CREATE TABLE IF NOT EXISTS events (
        id       BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
        at       TIMESTAMPTZ NOT NULL,
        install  TEXT NOT NULL,
        session  TEXT NOT NULL,
        version  TEXT NOT NULL,
        platform TEXT NOT NULL,
        agent    TEXT NOT NULL,
        kind     TEXT NOT NULL,
        data     JSONB NOT NULL
    )",
    "CREATE INDEX IF NOT EXISTS events_at ON events (at)",
    "CREATE INDEX IF NOT EXISTS events_install_at ON events (install, at)",
];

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

    /// Make the table if it is not there. After this reports are kept.
    pub async fn prepare(&self) -> Result<(), String> {
        let made = within(KEEP_WITHIN, async {
            for statement in SCHEMA {
                sqlx::query(statement).execute(&self.pool).await?;
            }
            Ok(())
        })
        .await;
        self.answering.store(made.is_ok(), Ordering::Relaxed);
        made
    }

    /// Keep `report`, which arrived at `at` from `agent`. While the database
    /// isn't answering this fails at once, without asking it: reports go on
    /// arriving, and each would wait for nothing.
    pub async fn keep(&self, at: i64, agent: &str, report: &Report) -> Result<(), String> {
        if !self.answering() {
            return Err("the database is not answering".to_owned());
        }
        let data = serde_json::to_string(&report.event).map_err(|err| err.to_string())?;
        let kept = within(
            KEEP_WITHIN,
            sqlx::query(
                "INSERT INTO events (at, install, session, version, platform, agent, kind, data)
                 VALUES (to_timestamp($1::bigint), $2, $3, $4, $5, $6, $7, $8::jsonb)",
            )
            .bind(at)
            .bind(&report.install)
            .bind(&report.session)
            .bind(&report.version)
            .bind(&report.platform)
            .bind(agent)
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

    /// Every report that arrived at `since` or later, oldest first, or
    /// `None` where there are more than `most`: they are all read into
    /// memory, so there is a limit to how many. One whose event this build
    /// can't read is left out.
    pub async fn since(&self, since: i64, most: u32) -> Result<Option<Vec<Kept>>, String> {
        type Row = (i64, String, String, String, String, String, String);
        let rows: Vec<Row> = within(
            READ_WITHIN,
            sqlx::query_as(
                "SELECT EXTRACT(EPOCH FROM at)::bigint, install, session, version, platform,
                        agent, data::text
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

    fn kept(rows: Vec<(i64, String, String, String, String, String, String)>) -> Vec<Kept> {
        rows.into_iter()
            .filter_map(|(at, install, session, version, platform, agent, data)| {
                let event = serde_json::from_str::<Event>(&data).ok()?;
                Some(Kept {
                    at,
                    install,
                    session,
                    version,
                    platform,
                    agent,
                    event,
                })
            })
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

    /// Throw away what arrived before `before`; returns how many rows went.
    pub async fn forget_before(&self, before: i64) -> Result<u64, String> {
        within(
            READ_WITHIN,
            sqlx::query("DELETE FROM events WHERE at < to_timestamp($1::bigint)")
                .bind(before)
                .execute(&self.pool),
        )
        .await
        .map(|done| done.rows_affected())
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

/// The browser and system in a `User-Agent`, as `browser/system`. Only
/// the family of each: enough to see where the game is played and where it
/// runs badly, and nothing that picks one player out.
pub fn agent_of(user_agent: &str) -> String {
    let has = |text: &str| user_agent.contains(text);
    // Order matters: Edge and Opera also say Chrome, and Chrome says Safari.
    let browser = if has("Edg/") || has("EdgA/") || has("EdgiOS/") {
        "edge"
    } else if has("OPR/") || has("Opera") {
        "opera"
    } else if has("Firefox/") || has("FxiOS/") {
        "firefox"
    } else if has("Chrome/") || has("CriOS/") || has("Chromium/") {
        "chrome"
    } else if has("Safari/") {
        "safari"
    } else {
        "other"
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
    format!("{browser}/{system}")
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
        assert_eq!(agent_of(chrome), "chrome/windows");
        assert_eq!(agent_of(&format!("{chrome} Edg/130.0.0.0")), "edge/windows");
        let safari = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 \
                      (KHTML, like Gecko) Version/17.4 Safari/605.1.15";
        assert_eq!(agent_of(safari), "safari/macos");
        let firefox = "Mozilla/5.0 (X11; Linux x86_64; rv:131.0) Gecko/20100101 Firefox/131.0";
        assert_eq!(agent_of(firefox), "firefox/linux");
        let phone = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 \
                     (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36";
        assert_eq!(agent_of(phone), "chrome/android");
        let iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 \
                      (KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1";
        assert_eq!(agent_of(iphone), "safari/ios");
        assert_eq!(agent_of("curl/8.5.0"), "other/other");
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
