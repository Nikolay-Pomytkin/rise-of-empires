//! Accounts and match histories, kept in the same Postgres database as the
//! usage reports (`events.rs`) in tables of their own, and never joined
//! with them: the reports name nobody, and these must not change that.
//!
//! A copy of the game is known by the SHA-256 of its key ([`key_hash`]);
//! the key itself is never kept, nor logged. An account is made the first
//! time there is something to keep for a copy: a match recorded, or a
//! sign-in (`signin.rs`).
//!
//! Matches reach the database through one writer task ([`write`]), which
//! the match threads hand their records to (`record.rs`): writing never
//! holds a match up, and while the database is away the records wait in
//! memory, up to a limit.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use protocol::history::{
    AccountInfo, DeviceKey, Ending, Entry, HistoryPage, Kind, MatchDetail, MatchId, Outcome,
    PlayerResult, Rival, SingleReport, Summary, Totals, FORMER_PLAYER, PAGE_ENTRIES,
};
use shared::figures::{Figures, Timeline};
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions, PgRow};
use sqlx::{PgConnection, Row};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::metrics::Metrics;
use crate::record::{Finished, KeyHash, Record, Started};

/// How long a match's timeline and replay are kept.
pub const KEEP_DAYS: i32 = 90;
/// A guest account not used for this long is removed, with its history.
pub const GUEST_DAYS: i32 = 365;
/// Single-player matches one account may report in an hour.
pub const SINGLE_PER_HOUR: i64 = 30;
/// The most single-player matches one account holds, many more than anyone
/// plays: past it the oldest go.
pub const MOST_SINGLE: i64 = 10_000;
/// How many of them have their timeline, the newest.
pub const MOST_TIMELINES: i64 = 1000;
/// How long before it arrives a single-player match is taken to have been
/// played, at most: the game keeps reports it could not send, and sends
/// them when it next starts.
pub const LATE_REPORT_SECONDS: i64 = 30 * 24 * 60 * 60;

/// The tables, made if they are not there. A match's players point at
/// their accounts; an account deleted leaves its rows in others' matches,
/// with no name (`FORMER_PLAYER`) and no account.
const SCHEMA: [&str; 16] = [
    "CREATE TABLE IF NOT EXISTS accounts (
        id                UUID PRIMARY KEY,
        created_at        TIMESTAMPTZ NOT NULL,
        last_seen_at      TIMESTAMPTZ NOT NULL,
        email             TEXT UNIQUE,
        email_verified_at TIMESTAMPTZ
    )",
    "CREATE TABLE IF NOT EXISTS devices (
        key_hash     BYTEA PRIMARY KEY,
        account_id   UUID NOT NULL REFERENCES accounts ON DELETE CASCADE,
        created_at   TIMESTAMPTZ NOT NULL,
        last_seen_at TIMESTAMPTZ NOT NULL,
        platform     TEXT NOT NULL
    )",
    "CREATE INDEX IF NOT EXISTS devices_account ON devices (account_id)",
    "CREATE TABLE IF NOT EXISTS signin_codes (
        id         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
        key_hash   BYTEA NOT NULL,
        email      TEXT NOT NULL,
        purpose    TEXT NOT NULL,
        code_hash  BYTEA NOT NULL,
        created_at TIMESTAMPTZ NOT NULL,
        expires_at TIMESTAMPTZ NOT NULL,
        attempts   SMALLINT NOT NULL DEFAULT 0,
        used_at    TIMESTAMPTZ
    )",
    "CREATE INDEX IF NOT EXISTS signin_codes_key ON signin_codes (key_hash, created_at)",
    "CREATE INDEX IF NOT EXISTS signin_codes_email ON signin_codes (email, created_at)",
    "CREATE INDEX IF NOT EXISTS signin_codes_created ON signin_codes (created_at DESC)",
    "CREATE TABLE IF NOT EXISTS matches (
        id               UUID PRIMARY KEY,
        kind             TEXT NOT NULL,
        started_at       TIMESTAMPTZ NOT NULL,
        ended_at         TIMESTAMPTZ,
        game_version     TEXT NOT NULL,
        protocol_version INT NOT NULL,
        map              TEXT NOT NULL,
        opening          TEXT NOT NULL DEFAULT '',
        victory          TEXT NOT NULL,
        difficulty       TEXT NOT NULL,
        requirements     BOOL NOT NULL,
        goals            BOOL NOT NULL,
        humans           SMALLINT NOT NULL,
        computers        SMALLINT NOT NULL,
        seconds          INT NOT NULL DEFAULT 0,
        ending           TEXT NOT NULL,
        console_used     BOOL NOT NULL DEFAULT FALSE,
        touched_at       TIMESTAMPTZ NOT NULL DEFAULT now()
    )",
    "ALTER TABLE matches ADD COLUMN IF NOT EXISTS opening TEXT NOT NULL DEFAULT ''",
    "CREATE TABLE IF NOT EXISTS match_players (
        match_id            UUID NOT NULL REFERENCES matches ON DELETE CASCADE,
        player              SMALLINT NOT NULL,
        account_id          UUID REFERENCES accounts ON DELETE SET NULL,
        human               BOOL NOT NULL,
        name                TEXT NOT NULL,
        empire              TEXT NOT NULL,
        leader              TEXT NOT NULL,
        colour              SMALLINT NOT NULL,
        outcome             TEXT NOT NULL DEFAULT 'unfinished',
        resigned            BOOL NOT NULL DEFAULT FALSE,
        left_at_seconds     INT,
        defeated_at_seconds INT,
        age                 SMALLINT NOT NULL DEFAULT 0,
        population          INT NOT NULL DEFAULT 0,
        army                INT NOT NULL DEFAULT 0,
        land                INT NOT NULL DEFAULT 0,
        income              INT NOT NULL DEFAULT 0,
        wonders             SMALLINT NOT NULL DEFAULT 0,
        goals               SMALLINT NOT NULL DEFAULT 0,
        loot                INT NOT NULL DEFAULT 0,
        PRIMARY KEY (match_id, player)
    )",
    "CREATE INDEX IF NOT EXISTS match_players_account ON match_players (account_id, match_id)",
    "CREATE TABLE IF NOT EXISTS match_timelines (
        match_id   UUID PRIMARY KEY REFERENCES matches ON DELETE CASCADE,
        data       JSONB NOT NULL,
        expires_at TIMESTAMPTZ NOT NULL
    )",
    "CREATE TABLE IF NOT EXISTS match_replays (
        match_id   UUID PRIMARY KEY REFERENCES matches ON DELETE CASCADE,
        data       BYTEA NOT NULL,
        bytes      INT NOT NULL,
        expires_at TIMESTAMPTZ NOT NULL
    )",
    "CREATE INDEX IF NOT EXISTS matches_running ON matches (touched_at) WHERE ending = 'running'",
    "CREATE INDEX IF NOT EXISTS matches_kind_started ON matches (kind, started_at DESC)",
    "CREATE INDEX IF NOT EXISTS matches_kind_ended ON matches (kind, ended_at DESC)",
];

/// Connections to the database at most.
const CONNECTIONS: u32 = 8;
/// How long one piece of work may take before it is given up.
const WITHIN: Duration = Duration::from_secs(10);
/// How long of that it may wait for a connection: one that can't be had says
/// that the database has gone, one that is slow says nothing about the rest.
const CONNECT_WITHIN: Duration = Duration::from_secs(5);
/// How often old things are let go.
const FORGET_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// How often matches nobody runs any more are looked for.
const SWEEP_EVERY: Duration = Duration::from_secs(60);
/// A running match not heard of for this long (it writes how long it has
/// gone on every minute) has stopped with a server that never said so.
const ORPHANED_AFTER_SECONDS: i32 = 180;
/// Records held while the database is away, in bytes about, before the
/// oldest are dropped.
const MOST_HELD_BYTES: usize = 64 * 1024 * 1024;

/// The SHA-256 of a copy's key: all that is kept of it.
pub fn key_hash(key: &DeviceKey) -> KeyHash {
    key.key_hash()
}

/// A new random id for an account, as a UUID.
pub fn new_id() -> String {
    MatchId::from_random(rand::random()).to_string()
}

/// Why something could not be written or read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// The database can't be reached: worth trying again. Nothing else asks
    /// it until it answers ([`Store::noted`]).
    Away(String),
    /// The database is there, and this one piece of work was given up: it
    /// took too long, or was in another's way. Worth trying again, and
    /// nobody else's trouble.
    Again(String),
    /// The database refused it: trying again would be refused again.
    Refused(String),
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Trouble::Away(why) | Trouble::Again(why) | Trouble::Refused(why) => f.write_str(why),
        }
    }
}

impl From<sqlx::Error> for Trouble {
    fn from(err: sqlx::Error) -> Self {
        match &err {
            // The database said no. Connection trouble, a server going down
            // and a lack of room are worth another try, and so is one
            // statement stopped (57014) or given up for another's sake (40);
            // the rest are not.
            sqlx::Error::Database(db) => {
                let code = db.code().unwrap_or_default();
                match code.get(..2) {
                    Some("40") => Trouble::Again(err.to_string()),
                    Some("57") if code == "57014" => Trouble::Again(err.to_string()),
                    Some("08" | "53" | "57") => Trouble::Away(err.to_string()),
                    _ => Trouble::Refused(err.to_string()),
                }
            }
            // It answered, with something else than was asked for: a row that
            // has gone meanwhile, or a column that can't be read.
            sqlx::Error::RowNotFound
            | sqlx::Error::TypeNotFound { .. }
            | sqlx::Error::ColumnIndexOutOfBounds { .. }
            | sqlx::Error::ColumnNotFound(_)
            | sqlx::Error::ColumnDecode { .. }
            | sqlx::Error::Encode(_)
            | sqlx::Error::Decode(_) => Trouble::Refused(err.to_string()),
            _ => Trouble::Away(err.to_string()),
        }
    }
}

impl From<serde_json::Error> for Trouble {
    fn from(err: serde_json::Error) -> Self {
        Trouble::Refused(err.to_string())
    }
}

/// `work`, given up after `limit`.
async fn within<T>(
    limit: Duration,
    work: impl Future<Output = Result<T, Trouble>>,
) -> Result<T, Trouble> {
    match tokio::time::timeout(limit, work).await {
        Ok(done) => done,
        Err(_) => Err(Trouble::Again(
            "the database took too long to answer".to_owned(),
        )),
    }
}

/// An account, as a request finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// A UUID.
    pub id: String,
    pub email: Option<String>,
    /// Seconds since 1970.
    pub created_at: i64,
}

/// What became of a single-player report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingleKept {
    Kept,
    /// An undecided report of a match already kept decided: the decided
    /// one stands.
    Behind,
    /// The id is another account's, or a multiplayer match's.
    NotYours,
    /// Too many this hour.
    TooMany,
}

/// The accounts and histories, in a Postgres database.
pub struct Store {
    pub(crate) pool: PgPool,
    /// Whether the tables are there and the database answered last time.
    /// While it is not, nothing asks it: `tend` does, until it answers.
    answering: AtomicBool,
}

impl Store {
    /// The store in the database at `url`. Nothing is connected yet:
    /// `prepare` does that, and `tend` calls it. Must be called on the
    /// async runtime.
    pub fn new(url: &str) -> Result<Self, String> {
        // The error names what is wrong with the address, never the address.
        let options = PgConnectOptions::from_str(url).map_err(|err| err.to_string())?;
        let pool = PgPoolOptions::new()
            .max_connections(CONNECTIONS)
            .acquire_timeout(CONNECT_WITHIN)
            .idle_timeout(Duration::from_secs(10 * 60))
            .connect_lazy_with(options);
        Ok(Self {
            pool,
            answering: AtomicBool::new(false),
        })
    }

    pub fn answering(&self) -> bool {
        self.answering.load(Ordering::Relaxed)
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Make the tables if they are not there.
    pub async fn prepare(&self) -> Result<(), String> {
        let made = within(WITHIN, async {
            for statement in SCHEMA {
                sqlx::query(statement).execute(&self.pool).await?;
            }
            Ok(())
        })
        .await;
        self.answering.store(made.is_ok(), Ordering::Relaxed);
        made.map_err(|err| err.to_string())
    }

    /// Fails at once while the database isn't answering.
    fn ready(&self) -> Result<(), Trouble> {
        if self.answering() {
            Ok(())
        } else {
            Err(Trouble::Away("the database is not answering".to_owned()))
        }
    }

    /// `result`, noting a database gone away.
    fn noted<T>(&self, result: Result<T, Trouble>) -> Result<T, Trouble> {
        if let Err(Trouble::Away(why)) = &result {
            // Said once: what follows doesn't get this far.
            if self.answering.swap(false, Ordering::Relaxed) {
                tracing::warn!("accounts and histories are not being kept: {why}");
            }
        }
        result
    }

    /// Run `work` if the database is answering, within the time allowed.
    pub(crate) async fn run<T>(
        &self,
        work: impl Future<Output = Result<T, Trouble>>,
    ) -> Result<T, Trouble> {
        self.ready()?;
        let done = within(WITHIN, work).await;
        self.noted(done)
    }

    /// Write what a match handed over.
    pub async fn write(&self, record: &Record) -> Result<(), Trouble> {
        match record {
            Record::Started(started) => self.run(self.started(started)).await,
            Record::Progress {
                id,
                seconds,
                console,
            } => self.run(self.progress(*id, *seconds, *console)).await,
            Record::Finished(finished) => self.run(self.finished(finished)).await,
            Record::Discard { id } => self.run(self.discard(*id)).await,
            Record::Flush(_) => Ok(()),
        }
    }

    async fn started(&self, started: &Started) -> Result<(), Trouble> {
        let mut tx = self.pool.begin().await?;
        let id = started.id.to_string();
        sqlx::query(
            "INSERT INTO matches (id, kind, started_at, game_version, protocol_version, map,
                                  opening, victory, difficulty, requirements, goals, humans,
                                  computers, seconds, ending, console_used)
             VALUES ($1::uuid, 'multiplayer', to_timestamp($2::bigint), $3, $4, $5, $6, $7, $8,
                     $9, $10, $11, $12, 0, 'running', FALSE)
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(&id)
        .bind(started.started_at)
        .bind(&started.game_version)
        .bind(i32::from(started.protocol_version))
        .bind(&started.map)
        .bind(&started.opening)
        .bind(&started.victory)
        .bind(&started.difficulty)
        .bind(started.requirements)
        .bind(started.goals)
        .bind(i16::from(started.humans))
        .bind(i16::from(started.computers))
        .execute(&mut *tx)
        .await?;
        for player in &started.players {
            let account = match &player.device {
                Some(device) => Some(account_for(&mut tx, device, player.platform).await?),
                None => None,
            };
            sqlx::query(
                "INSERT INTO match_players (match_id, player, account_id, human, name, empire,
                                            leader, colour)
                 VALUES ($1::uuid, $2, $3::uuid, $4, $5, $6, $7, $8)
                 ON CONFLICT (match_id, player) DO NOTHING",
            )
            .bind(&id)
            .bind(i16::from(player.player))
            .bind(account)
            .bind(player.human)
            .bind(&player.name)
            .bind(&player.empire)
            .bind(&player.leader)
            .bind(i16::from(player.colour))
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn progress(&self, id: MatchId, seconds: u32, console: bool) -> Result<(), Trouble> {
        sqlx::query(
            "UPDATE matches SET seconds = $2, console_used = console_used OR $3,
                    touched_at = now()
             WHERE id = $1::uuid AND ending = 'running'",
        )
        .bind(id.to_string())
        .bind(int(seconds))
        .bind(console)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn finished(&self, finished: &Finished) -> Result<(), Trouble> {
        let mut tx = self.pool.begin().await?;
        let id = finished.id.to_string();
        let updated = sqlx::query(
            "UPDATE matches SET ended_at = to_timestamp($2::bigint), seconds = $3, ending = $4,
                    console_used = console_used OR $5
             WHERE id = $1::uuid",
        )
        .bind(&id)
        .bind(finished.ended_at)
        .bind(int(finished.seconds))
        .bind(finished.ending.label())
        .bind(finished.console)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(Trouble::Refused(
                "the end of a match whose start was not kept".to_owned(),
            ));
        }
        for player in &finished.players {
            let figures = &player.figures;
            sqlx::query(
                "UPDATE match_players SET outcome = $3, resigned = $4, left_at_seconds = $5,
                        defeated_at_seconds = $6, age = $7, population = $8, army = $9,
                        land = $10, income = $11, wonders = $12, goals = $13, loot = $14
                 WHERE match_id = $1::uuid AND player = $2",
            )
            .bind(&id)
            .bind(i16::from(player.player))
            .bind(player.outcome.label())
            .bind(player.resigned)
            .bind(player.left_at.map(int))
            .bind(player.defeated_at.map(int))
            .bind(i16::from(figures.age))
            .bind(int(figures.population))
            .bind(int(figures.army))
            .bind(int(figures.land))
            .bind(int(figures.income))
            .bind(small(figures.wonders))
            .bind(small(figures.goals))
            .bind(int(figures.loot))
            .execute(&mut *tx)
            .await?;
        }
        keep_timeline(&mut tx, &id, &finished.timeline).await?;
        if let Some(replay) = &finished.replay {
            sqlx::query(
                "INSERT INTO match_replays (match_id, data, bytes, expires_at)
                 VALUES ($1::uuid, $2, $3, now() + make_interval(days => $4))
                 ON CONFLICT (match_id) DO UPDATE
                 SET data = EXCLUDED.data, bytes = EXCLUDED.bytes, expires_at = EXCLUDED.expires_at",
            )
            .bind(&id)
            .bind(replay.as_slice())
            .bind(i32::try_from(replay.len()).unwrap_or(i32::MAX))
            .bind(KEEP_DAYS)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn discard(&self, id: MatchId) -> Result<(), Trouble> {
        sqlx::query("DELETE FROM matches WHERE id = $1::uuid AND kind = 'multiplayer'")
            .bind(id.to_string())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Close the multiplayer matches a server stopped without a chance to
    /// say so (it was killed): running, and not heard of for
    /// [`ORPHANED_AFTER_SECONDS`]. Their players' outcomes stay unfinished.
    /// Another server may still be running a match while a new one starts,
    /// so a match that is heard of again is not closed.
    pub async fn sweep_orphans(&self) -> Result<u64, Trouble> {
        self.run(async {
            let done = sqlx::query(
                "UPDATE matches SET ending = 'server_shutdown', ended_at = touched_at
                 WHERE ending = 'running' AND kind = 'multiplayer'
                   AND touched_at < now() - make_interval(secs => $1)",
            )
            .bind(ORPHANED_AFTER_SECONDS)
            .execute(&self.pool)
            .await?;
            Ok(done.rows_affected())
        })
        .await
    }

    /// Remove the sign-in codes asked for over a day ago. Until then a code's
    /// row counts toward the limits on asking for codes, even once its
    /// account is deleted: deleting one must not make room for more.
    pub async fn forget_codes(&self) -> Result<u64, Trouble> {
        self.run(async {
            let done =
                sqlx::query("DELETE FROM signin_codes WHERE created_at < now() - interval '1 day'")
                    .execute(&self.pool)
                    .await?;
            Ok(done.rows_affected())
        })
        .await
    }

    /// The account a copy's key belongs to, if it has one; noted as seen.
    pub async fn account(&self, device: &KeyHash) -> Result<Option<Account>, Trouble> {
        self.run(async {
            let mut tx = self.pool.begin().await?;
            let found = sqlx::query(
                "UPDATE accounts a SET last_seen_at = now()
                 FROM devices d
                 WHERE d.key_hash = $1 AND a.id = d.account_id
                 RETURNING a.id::text AS id, a.email,
                           EXTRACT(EPOCH FROM a.created_at)::bigint AS created_at",
            )
            .bind(device.as_slice())
            .fetch_optional(&mut *tx)
            .await?;
            if found.is_some() {
                sqlx::query("UPDATE devices SET last_seen_at = now() WHERE key_hash = $1")
                    .bind(device.as_slice())
                    .execute(&mut *tx)
                    .await?;
            }
            tx.commit().await?;
            found
                .map(|row| {
                    Ok(Account {
                        id: row.try_get("id")?,
                        email: row.try_get("email")?,
                        created_at: row.try_get("created_at")?,
                    })
                })
                .transpose()
        })
        .await
    }

    /// What the game is told of an account.
    pub fn info(account: Option<&Account>, signin: bool) -> AccountInfo {
        AccountInfo {
            email: account.and_then(|account| account.email.clone()),
            since: account.map(|account| account.created_at),
            signin,
        }
    }

    /// An account's summary and a page of its entries, newest first.
    pub async fn history(
        &self,
        account: &str,
        kind: Option<Kind>,
        offset: u32,
    ) -> Result<HistoryPage, Trouble> {
        self.run(async {
            let summary = self.summary(account).await?;
            let rows = sqlx::query(
                "WITH mine AS (
                     SELECT DISTINCT ON (match_id) match_id, player FROM match_players
                     WHERE account_id = $1::uuid ORDER BY match_id, player
                 )
                 SELECT m.id::text AS id, m.kind, EXTRACT(EPOCH FROM m.started_at)::bigint AS started,
                        m.seconds, m.map, m.opening, m.victory, m.difficulty, m.ending, m.console_used,
                        p.player, p.outcome, p.resigned, p.empire, p.leader
                 FROM mine
                 JOIN matches m ON m.id = mine.match_id
                 JOIN match_players p ON p.match_id = mine.match_id AND p.player = mine.player
                 WHERE $2::text IS NULL OR m.kind = $2::text
                 ORDER BY m.started_at DESC, m.id
                 LIMIT $3 OFFSET $4",
            )
            .bind(account)
            .bind(kind.map(Kind::label))
            .bind(PAGE_ENTRIES as i64 + 1)
            .bind(i64::from(offset))
            .fetch_all(&self.pool)
            .await?;
            let more = rows.len() > PAGE_ENTRIES;
            let mut entries = rows
                .iter()
                .take(PAGE_ENTRIES)
                .map(entry_of)
                .collect::<Result<Vec<Entry>, Trouble>>()?;
            let ids: Vec<String> = entries.iter().map(|entry| entry.id.to_string()).collect();
            let mut rivals = self.rivals(account, &ids).await?;
            for entry in &mut entries {
                entry.rivals = rivals.remove(&entry.id).unwrap_or_default();
            }
            Ok(HistoryPage {
                summary,
                entries,
                more,
            })
        })
        .await
    }

    /// Everyone else in each of `matches`, by match.
    async fn rivals(
        &self,
        account: &str,
        matches: &[String],
    ) -> Result<BTreeMap<MatchId, Vec<Rival>>, Trouble> {
        let rows = sqlx::query(
            "SELECT match_id::text AS match_id, human, name, empire, outcome
             FROM match_players
             WHERE match_id = ANY($1::uuid[]) AND account_id IS DISTINCT FROM $2::uuid
             ORDER BY match_id, player",
        )
        .bind(matches)
        .bind(account)
        .fetch_all(&self.pool)
        .await?;
        let mut rivals: BTreeMap<MatchId, Vec<Rival>> = BTreeMap::new();
        for row in rows {
            let id: String = row.try_get("match_id")?;
            let Some(id) = MatchId::parse(&id) else {
                continue;
            };
            let human: bool = row.try_get("human")?;
            rivals.entry(id).or_default().push(Rival {
                name: shown_name(human, row.try_get("name")?),
                human,
                empire: row.try_get("empire")?,
                outcome: outcome_of(&row)?,
            });
        }
        Ok(rivals)
    }

    async fn summary(&self, account: &str) -> Result<Summary, Trouble> {
        let rows = sqlx::query(
            "WITH mine AS (
                 SELECT DISTINCT ON (match_id) match_id, player FROM match_players
                 WHERE account_id = $1::uuid ORDER BY match_id, player
             ),
             played AS (
                 SELECT m.kind, m.seconds, p.outcome, p.empire
                 FROM mine
                 JOIN matches m ON m.id = mine.match_id
                 JOIN match_players p ON p.match_id = mine.match_id AND p.player = mine.player
                 WHERE m.ending <> 'running' AND NOT m.console_used
             )
             SELECT kind, COUNT(*) AS matches,
                    COUNT(*) FILTER (WHERE outcome = 'won') AS wins,
                    COALESCE(SUM(seconds), 0)::bigint AS seconds,
                    (SELECT q.empire FROM played q WHERE q.kind = played.kind AND q.empire <> ''
                     GROUP BY q.empire ORDER BY COUNT(*) DESC, q.empire LIMIT 1) AS empire
             FROM played GROUP BY kind",
        )
        .bind(account)
        .fetch_all(&self.pool)
        .await?;
        let mut summary = Summary::default();
        for row in rows {
            let kind: String = row.try_get("kind")?;
            let totals = Totals {
                matches: count(row.try_get::<i64, _>("matches")?),
                wins: count(row.try_get::<i64, _>("wins")?),
                seconds: row.try_get::<i64, _>("seconds")?.max(0) as u64,
                empire: row.try_get("empire")?,
            };
            match Kind::from_label(&kind) {
                Some(Kind::Multiplayer) => summary.multiplayer = totals,
                Some(Kind::Single) => summary.single = totals,
                None => {}
            }
        }
        Ok(summary)
    }

    /// One match of an account's, opened.
    pub async fn detail(&self, account: &str, id: MatchId) -> Result<Option<MatchDetail>, Trouble> {
        self.run(async {
            let id_text = id.to_string();
            let rows = sqlx::query(
                "SELECT player, account_id::text AS account, human, name, empire, leader, colour,
                        outcome, resigned, left_at_seconds, defeated_at_seconds, age, population,
                        army, land, income, wonders, goals, loot
                 FROM match_players WHERE match_id = $1::uuid ORDER BY player",
            )
            .bind(&id_text)
            .fetch_all(&self.pool)
            .await?;
            let mut players = Vec::with_capacity(rows.len());
            for row in &rows {
                let owner: Option<String> = row.try_get("account")?;
                let mut result = result_of(row)?;
                result.you = owner.as_deref() == Some(account);
                players.push(result);
            }
            // Only the first seat of the account's is it: one account in a
            // match twice is shown once.
            let Some(you) = players.iter().position(|player| player.you) else {
                return Ok(None);
            };
            for (index, player) in players.iter_mut().enumerate() {
                player.you = index == you;
            }
            let Some(row) = sqlx::query(
                "SELECT id::text AS id, kind, EXTRACT(EPOCH FROM started_at)::bigint AS started,
                        seconds, map, opening, victory, difficulty, ending, console_used,
                        requirements, goals, game_version
                 FROM matches WHERE id = $1::uuid",
            )
            .bind(&id_text)
            .fetch_optional(&self.pool)
            .await?
            else {
                return Ok(None);
            };
            let mine = &players[you];
            let entry = Entry {
                id,
                kind: Kind::from_label(&row.try_get::<String, _>("kind")?)
                    .unwrap_or(Kind::Multiplayer),
                started_at: row.try_get("started")?,
                seconds: count(i64::from(row.try_get::<i32, _>("seconds")?)),
                map: row.try_get("map")?,
                opening: row.try_get("opening")?,
                victory: row.try_get("victory")?,
                difficulty: row.try_get("difficulty")?,
                outcome: mine.outcome,
                resigned: mine.resigned,
                empire: mine.empire.clone(),
                leader: mine.leader.clone(),
                rivals: players
                    .iter()
                    .zip(&rows)
                    .filter(|(_, row)| {
                        row.try_get::<Option<String>, _>("account")
                            .ok()
                            .flatten()
                            .as_deref()
                            != Some(account)
                    })
                    .map(|(player, _)| Rival {
                        name: player.name.clone(),
                        human: player.human,
                        empire: player.empire.clone(),
                        outcome: player.outcome,
                    })
                    .collect(),
                console: row.try_get("console_used")?,
                ending: ending_of(&row)?,
            };
            let timeline: Option<String> = sqlx::query_scalar(
                "SELECT data::text FROM match_timelines
                 WHERE match_id = $1::uuid AND expires_at > now()",
            )
            .bind(&id_text)
            .fetch_optional(&self.pool)
            .await?;
            let replay_bytes: Option<i32> = sqlx::query_scalar(
                "SELECT bytes FROM match_replays WHERE match_id = $1::uuid AND expires_at > now()",
            )
            .bind(&id_text)
            .fetch_optional(&self.pool)
            .await?;
            Ok(Some(MatchDetail {
                entry,
                requirements: row.try_get("requirements")?,
                goals: row.try_get("goals")?,
                game_version: row.try_get("game_version")?,
                players,
                timeline: timeline.and_then(|data| serde_json::from_str::<Timeline>(&data).ok()),
                replay_bytes: replay_bytes.map(|bytes| count(i64::from(bytes))),
            }))
        })
        .await
    }

    /// A match's replay, for an account that was in it, while it is kept.
    pub async fn replay(&self, account: &str, id: MatchId) -> Result<Option<Vec<u8>>, Trouble> {
        self.run(async {
            let data: Option<Vec<u8>> = sqlx::query_scalar(
                "SELECT r.data FROM match_replays r
                 WHERE r.match_id = $1::uuid AND r.expires_at > now()
                   AND EXISTS (SELECT 1 FROM match_players p
                               WHERE p.match_id = r.match_id AND p.account_id = $2::uuid)",
            )
            .bind(id.to_string())
            .bind(account)
            .fetch_optional(&self.pool)
            .await?;
            Ok(data)
        })
        .await
    }

    /// A match's replay, for the admin dashboard, while it is kept.
    pub async fn admin_replay(&self, id: MatchId) -> Result<Option<Vec<u8>>, Trouble> {
        self.run(async {
            let data: Option<Vec<u8>> = sqlx::query_scalar(
                "SELECT data FROM match_replays
                 WHERE match_id = $1::uuid AND expires_at > now()",
            )
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await?;
            Ok(data)
        })
        .await
    }

    /// Keep a single-player match a game reported, for the account its key
    /// belongs to (made if it has none). `report` has been validated.
    pub async fn keep_single(
        &self,
        device: &KeyHash,
        platform: &str,
        report: &SingleReport,
        now: i64,
    ) -> Result<SingleKept, Trouble> {
        self.run(async {
            let mut tx = self.pool.begin().await?;
            let account = account_for(&mut tx, device, platform).await?;
            let id = report.id.to_string();
            let existing = sqlx::query(
                "SELECT m.kind, m.ending, EXTRACT(EPOCH FROM m.started_at)::bigint AS started,
                        EXISTS (SELECT 1 FROM match_players p
                                WHERE p.match_id = m.id AND p.account_id = $2::uuid) AS mine
                 FROM matches m WHERE m.id = $1::uuid FOR UPDATE",
            )
            .bind(&id)
            .bind(&account)
            .fetch_optional(&mut *tx)
            .await?;
            // When the game says it was played, within reason: a report
            // kept while the server was away arrives later.
            let ended = report
                .ended_at
                .map_or(now, |at| at.clamp(now - LATE_REPORT_SECONDS, now));
            let started = match existing {
                None => ended - i64::from(report.seconds),
                Some(row) => {
                    let kind: String = row.try_get("kind")?;
                    let mine: bool = row.try_get("mine")?;
                    if kind != Kind::Single.label() || !mine {
                        return Ok(SingleKept::NotYours);
                    }
                    let ending: String = row.try_get("ending")?;
                    if ending == Ending::Decided.label() && !report.decided {
                        return Ok(SingleKept::Behind);
                    }
                    sqlx::query("DELETE FROM matches WHERE id = $1::uuid")
                        .bind(&id)
                        .execute(&mut *tx)
                        .await?;
                    row.try_get("started")?
                }
            };
            let (held, recent): (i64, i64) = sqlx::query_as(
                "SELECT COUNT(*),
                        COUNT(*) FILTER (WHERE m.touched_at > now() - interval '1 hour')
                 FROM matches m JOIN match_players p ON p.match_id = m.id
                 WHERE p.account_id = $1::uuid AND m.kind = 'single'",
            )
            .bind(&account)
            .fetch_one(&mut *tx)
            .await?;
            if recent >= SINGLE_PER_HOUR {
                return Ok(SingleKept::TooMany);
            }
            let ending = if report.decided {
                Ending::Decided
            } else {
                Ending::Unfinished
            };
            let computers = report.players.iter().filter(|p| !p.human).count();
            sqlx::query(
                "INSERT INTO matches (id, kind, started_at, ended_at, game_version, protocol_version,
                                      map, opening, victory, difficulty, requirements, goals, humans,
                                      computers, seconds, ending, console_used)
                 VALUES ($1::uuid, 'single', to_timestamp($2::bigint), to_timestamp($3::bigint),
                         $4, $5, $6, $7, $8, $9, $10, $11, 1, $12, $13, $14, $15)",
            )
            .bind(&id)
            .bind(started.min(ended))
            .bind(ended)
            .bind(&report.game_version)
            .bind(i32::from(protocol::PROTOCOL_VERSION))
            .bind(&report.map)
            .bind(&report.opening)
            .bind(&report.victory)
            .bind(&report.difficulty)
            .bind(report.requirements)
            .bind(report.goals)
            .bind(i16::try_from(computers).unwrap_or(i16::MAX))
            .bind(int(report.seconds))
            .bind(ending.label())
            .bind(report.console)
            .execute(&mut *tx)
            .await?;
            for player in &report.players {
                let figures = &player.figures;
                sqlx::query(
                    "INSERT INTO match_players (match_id, player, account_id, human, name, empire,
                                                leader, colour, outcome, resigned, left_at_seconds,
                                                defeated_at_seconds, age, population, army, land,
                                                income, wonders, goals, loot)
                     VALUES ($1::uuid, $2, $3::uuid, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13,
                             $14, $15, $16, $17, $18, $19, $20)",
                )
                .bind(&id)
                .bind(i16::from(player.player))
                .bind(player.you.then_some(account.as_str()))
                .bind(player.human)
                .bind(&player.name)
                .bind(&player.empire)
                .bind(&player.leader)
                .bind(i16::from(player.colour))
                .bind(player.outcome.label())
                .bind(player.resigned)
                .bind(player.left_at.map(int))
                .bind(player.defeated_at.map(int))
                .bind(i16::from(figures.age))
                .bind(int(figures.population))
                .bind(int(figures.army))
                .bind(int(figures.land))
                .bind(int(figures.income))
                .bind(small(figures.wonders))
                .bind(small(figures.goals))
                .bind(int(figures.loot))
                .execute(&mut *tx)
                .await?;
            }
            if let Some(timeline) = &report.timeline {
                keep_timeline(&mut tx, &id, timeline).await?;
            }
            if held >= MOST_TIMELINES {
                let_oldest_go(&mut tx, &account).await?;
            }
            tx.commit().await?;
            Ok(SingleKept::Kept)
        })
        .await
    }

    /// Let go of what is kept no longer: timelines and replays past their
    /// time, sign-in codes long expired, guest accounts unused for a year
    /// (their names blanked in others' matches first), and matches nobody's
    /// history holds any more. Returns how many rows of each went.
    pub async fn forget(&self) -> Result<Forgotten, Trouble> {
        self.run(async {
            let mut tx = self.pool.begin().await?;
            let mut forgotten = Forgotten::default();
            forgotten.timelines =
                sqlx::query("DELETE FROM match_timelines WHERE expires_at <= now()")
                    .execute(&mut *tx)
                    .await?
                    .rows_affected();
            forgotten.replays = sqlx::query("DELETE FROM match_replays WHERE expires_at <= now()")
                .execute(&mut *tx)
                .await?
                .rows_affected();
            sqlx::query(
                "UPDATE match_players SET name = '', account_id = NULL
                 WHERE account_id IN (SELECT id FROM accounts
                                      WHERE email IS NULL
                                        AND last_seen_at < now() - make_interval(days => $1))",
            )
            .bind(GUEST_DAYS)
            .execute(&mut *tx)
            .await?;
            forgotten.guests = sqlx::query(
                "DELETE FROM accounts
                 WHERE email IS NULL AND last_seen_at < now() - make_interval(days => $1)",
            )
            .bind(GUEST_DAYS)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            forgotten.matches = forget_unheld(&mut tx).await?;
            tx.commit().await?;
            Ok(forgotten)
        })
        .await
    }
}

/// What [`Store::forget`] let go of.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Forgotten {
    pub timelines: u64,
    pub replays: u64,
    pub guests: u64,
    pub matches: u64,
}

impl Forgotten {
    pub fn any(&self) -> bool {
        *self != Self::default()
    }
}

/// Remove the matches over that no account's history holds.
pub async fn forget_unheld(conn: &mut PgConnection) -> Result<u64, sqlx::Error> {
    Ok(sqlx::query(
        "DELETE FROM matches m
         WHERE m.ending <> 'running'
           AND NOT EXISTS (SELECT 1 FROM match_players p
                           WHERE p.match_id = m.id AND p.account_id IS NOT NULL)",
    )
    .execute(conn)
    .await?
    .rows_affected())
}

/// Let go of an account's oldest single-player matches past [`MOST_SINGLE`],
/// and of the timelines of those past [`MOST_TIMELINES`].
pub async fn let_oldest_go(conn: &mut PgConnection, account: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM matches WHERE id IN (
             SELECT m.id FROM matches m JOIN match_players p ON p.match_id = m.id
             WHERE p.account_id = $1::uuid AND m.kind = 'single'
             ORDER BY m.started_at DESC, m.id OFFSET $2)",
    )
    .bind(account)
    .bind(MOST_SINGLE)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "DELETE FROM match_timelines WHERE match_id IN (
             SELECT m.id FROM matches m JOIN match_players p ON p.match_id = m.id
             WHERE p.account_id = $1::uuid AND m.kind = 'single'
             ORDER BY m.started_at DESC, m.id OFFSET $2)",
    )
    .bind(account)
    .bind(MOST_TIMELINES)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The account a copy's key belongs to, made if it has none, and noted
/// as seen.
pub async fn account_for(
    conn: &mut PgConnection,
    device: &KeyHash,
    platform: &str,
) -> Result<String, sqlx::Error> {
    // The account before the copy, as every request takes them
    // ([`Store::account`]): two of one player's wait for each other.
    let found: Option<String> = sqlx::query_scalar(
        "UPDATE accounts a SET last_seen_at = now() FROM devices d
         WHERE d.key_hash = $1 AND a.id = d.account_id RETURNING a.id::text",
    )
    .bind(device.as_slice())
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(account) = found {
        sqlx::query("UPDATE devices SET last_seen_at = now() WHERE key_hash = $1")
            .bind(device.as_slice())
            .execute(&mut *conn)
            .await?;
        return Ok(account);
    }
    let account = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, created_at, last_seen_at) VALUES ($1::uuid, now(), now())",
    )
    .bind(&account)
    .execute(&mut *conn)
    .await?;
    let made = sqlx::query(
        "INSERT INTO devices (key_hash, account_id, created_at, last_seen_at, platform)
         VALUES ($1, $2::uuid, now(), now(), $3)
         ON CONFLICT (key_hash) DO NOTHING",
    )
    .bind(device.as_slice())
    .bind(&account)
    .bind(platform)
    .execute(&mut *conn)
    .await?;
    if made.rows_affected() == 1 {
        return Ok(account);
    }
    // Another request made it meanwhile: that one stands.
    sqlx::query("DELETE FROM accounts WHERE id = $1::uuid")
        .bind(&account)
        .execute(&mut *conn)
        .await?;
    sqlx::query_scalar("SELECT account_id::text FROM devices WHERE key_hash = $1")
        .bind(device.as_slice())
        .fetch_one(&mut *conn)
        .await
}

async fn keep_timeline(
    conn: &mut PgConnection,
    id: &str,
    timeline: &Timeline,
) -> Result<(), Trouble> {
    let data = serde_json::to_string(timeline)?;
    sqlx::query(
        "INSERT INTO match_timelines (match_id, data, expires_at)
         VALUES ($1::uuid, $2::jsonb, now() + make_interval(days => $3))
         ON CONFLICT (match_id) DO UPDATE
         SET data = EXCLUDED.data, expires_at = EXCLUDED.expires_at",
    )
    .bind(id)
    .bind(data)
    .bind(KEEP_DAYS)
    .execute(conn)
    .await?;
    Ok(())
}

/// A name as a history shows it: a human's left blank is a deleted one's.
fn shown_name(human: bool, name: String) -> String {
    if human && name.is_empty() {
        FORMER_PLAYER.to_owned()
    } else {
        name
    }
}

fn outcome_of(row: &PgRow) -> Result<Outcome, Trouble> {
    let label: String = row.try_get("outcome")?;
    Ok(Outcome::from_label(&label).unwrap_or(Outcome::Unfinished))
}

fn ending_of(row: &PgRow) -> Result<Ending, Trouble> {
    let label: String = row.try_get("ending")?;
    Ok(Ending::from_label(&label).unwrap_or(Ending::Running))
}

/// A row of the history's list.
fn entry_of(row: &PgRow) -> Result<Entry, Trouble> {
    let id: String = row.try_get("id")?;
    let kind: String = row.try_get("kind")?;
    Ok(Entry {
        id: MatchId::parse(&id).ok_or_else(|| Trouble::Refused("a match id".to_owned()))?,
        kind: Kind::from_label(&kind).unwrap_or(Kind::Multiplayer),
        started_at: row.try_get("started")?,
        seconds: count(i64::from(row.try_get::<i32, _>("seconds")?)),
        map: row.try_get("map")?,
        opening: row.try_get("opening")?,
        victory: row.try_get("victory")?,
        difficulty: row.try_get("difficulty")?,
        outcome: outcome_of(row)?,
        resigned: row.try_get("resigned")?,
        empire: row.try_get("empire")?,
        leader: row.try_get("leader")?,
        rivals: Vec::new(),
        console: row.try_get("console_used")?,
        ending: ending_of(row)?,
    })
}

/// A player's line in a match's results.
fn result_of(row: &PgRow) -> Result<PlayerResult, Trouble> {
    let human: bool = row.try_get("human")?;
    let seconds = |name: &str| -> Result<Option<u32>, Trouble> {
        Ok(row
            .try_get::<Option<i32>, _>(name)?
            .map(|seconds| count(i64::from(seconds))))
    };
    let number =
        |name: &str| -> Result<u32, Trouble> { Ok(count(i64::from(row.try_get::<i32, _>(name)?))) };
    let little =
        |name: &str| -> Result<u32, Trouble> { Ok(count(i64::from(row.try_get::<i16, _>(name)?))) };
    Ok(PlayerResult {
        player: u8::try_from(row.try_get::<i16, _>("player")?).unwrap_or(0),
        name: shown_name(human, row.try_get("name")?),
        human,
        you: false,
        empire: row.try_get("empire")?,
        leader: row.try_get("leader")?,
        colour: u8::try_from(row.try_get::<i16, _>("colour")?).unwrap_or(0),
        outcome: outcome_of(row)?,
        resigned: row.try_get("resigned")?,
        left_at: seconds("left_at_seconds")?,
        defeated_at: seconds("defeated_at_seconds")?,
        figures: Figures {
            age: u8::try_from(row.try_get::<i16, _>("age")?).unwrap_or(0),
            population: number("population")?,
            army: number("army")?,
            land: number("land")?,
            income: number("income")?,
            wonders: little("wonders")?,
            goals: little("goals")?,
            loot: number("loot")?,
        },
    })
}

/// A count as the database keeps it.
fn int(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

fn small(value: u32) -> i16 {
    i16::try_from(value).unwrap_or(i16::MAX)
}

/// A count read back.
fn count(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(u32::MAX)
}

/// Write what the matches hand over, in the order they hand it, for as
/// long as the server runs. While the database is away records wait, up to
/// [`MOST_HELD_BYTES`], and are tried again every `retry`; past that the
/// oldest are dropped. One the database refuses is dropped at once.
pub async fn write(
    store: Arc<Store>,
    mut records: UnboundedReceiver<Record>,
    retry: Duration,
    metrics: Arc<Metrics>,
) {
    let mut held: VecDeque<Record> = VecDeque::new();
    let mut held_bytes = 0usize;
    let mut told = false;
    loop {
        // Wait for something only when there is nothing to write.
        if held.is_empty() {
            match records.recv().await {
                Some(record) => hold(&mut held, &mut held_bytes, record, &metrics),
                None => return,
            }
        }
        while let Ok(record) = records.try_recv() {
            hold(&mut held, &mut held_bytes, record, &metrics);
        }
        while let Some(record) = held.front() {
            if let Record::Flush(_) = record {
                if let Some(Record::Flush(done)) = held.pop_front() {
                    let _ = done.send(());
                }
                continue;
            }
            match store.write(record).await {
                Ok(()) => {
                    told = false;
                }
                Err(Trouble::Refused(why)) => {
                    tracing::warn!(
                        "a match's record ({}) was refused by the database and is lost: {why}",
                        what(record)
                    );
                }
                Err(Trouble::Away(why) | Trouble::Again(why)) => {
                    if !std::mem::replace(&mut told, true) {
                        tracing::warn!(
                            held = held.len(),
                            "match records are waiting for the database: {why}"
                        );
                    }
                    break;
                }
            }
            if let Some(record) = held.pop_front() {
                held_bytes = held_bytes.saturating_sub(weight(&record));
            }
        }
        if held.is_empty() {
            continue;
        }
        // The database is away. Everything waiting for a flush has been
        // tried, so it is answered; the rest waits.
        let mut kept = VecDeque::with_capacity(held.len());
        for record in held.drain(..) {
            match record {
                Record::Flush(done) => {
                    let _ = done.send(());
                }
                other => kept.push_back(other),
            }
        }
        held = kept;
        tokio::select! {
            _ = tokio::time::sleep(retry) => {}
            more = records.recv() => match more {
                Some(record) => hold(&mut held, &mut held_bytes, record, &metrics),
                // Nothing more will come: what is held can only be lost.
                None => return,
            },
        }
    }
}

/// Hold `record` to be written, dropping the oldest held past the limit.
fn hold(held: &mut VecDeque<Record>, held_bytes: &mut usize, record: Record, metrics: &Metrics) {
    *held_bytes += weight(&record);
    held.push_back(record);
    while *held_bytes > MOST_HELD_BYTES && held.len() > 1 {
        let Some(oldest) = held.pop_front() else {
            break;
        };
        *held_bytes = held_bytes.saturating_sub(weight(&oldest));
        match oldest {
            Record::Flush(done) => {
                let _ = done.send(());
            }
            lost => {
                metrics.inc_dropped_records();
                tracing::warn!(
                    still_held = held.len(),
                    "a match's record ({}) was dropped: the database has been away too long",
                    what(&lost)
                );
            }
        }
    }
}

/// Which record, for the log: what of a match it is, and the match.
fn what(record: &Record) -> String {
    match record {
        Record::Started(started) => format!("the start of {}", started.id),
        Record::Progress { id, .. } => format!("how long {id} has gone on"),
        Record::Finished(finished) => format!("the end of {}", finished.id),
        Record::Discard { id } => format!("the discarding of {id}"),
        Record::Flush(_) => "a flush".to_owned(),
    }
}

/// About how much memory a record holds.
fn weight(record: &Record) -> usize {
    match record {
        Record::Finished(finished) => {
            2048 + finished.replay.as_ref().map_or(0, Vec::len)
                + finished.timeline.samples.len() * 64
        }
        _ => 512,
    }
}

/// Look after `store` for as long as the server runs: make its tables
/// once the database answers, ask again every `ask_again` while it
/// doesn't, close the matches a stopped server left running, and let go of
/// what is kept no longer.
pub async fn tend(store: Arc<Store>, ask_again: Duration) {
    let mut told = false;
    let mut swept: Option<Instant> = None;
    let mut forgot: Option<Instant> = None;
    let mut ticker = tokio::time::interval(ask_again);
    loop {
        ticker.tick().await;
        if !store.answering() {
            match store.prepare().await {
                Ok(()) => {
                    tracing::info!("accounts and histories are being kept");
                    told = false;
                }
                Err(err) => {
                    if !std::mem::replace(&mut told, true) {
                        tracing::warn!("accounts and histories are not being kept: {err}");
                    }
                    continue;
                }
            }
        }
        if swept.is_none_or(|at| at.elapsed() >= SWEEP_EVERY) {
            swept = Some(Instant::now());
            match store.sweep_orphans().await {
                Ok(0) => {}
                Ok(matches) => {
                    tracing::info!(matches, "matches a stopped server left running were closed");
                }
                Err(err) => tracing::warn!("could not close the matches left running: {err}"),
            }
            if let Err(err) = store.forget_codes().await {
                tracing::warn!("could not let old sign-in codes go: {err}");
            }
        }
        if forgot.is_none_or(|at| at.elapsed() >= FORGET_EVERY) {
            forgot = Some(Instant::now());
            match store.forget().await {
                Ok(forgotten) if forgotten.any() => {
                    tracing::info!(?forgotten, "old histories let go");
                }
                Ok(_) => {}
                Err(err) => tracing::warn!("could not let old histories go: {err}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a database that can't be reached is left alone for a while; what
    /// went wrong with one request is that request's own.
    #[tokio::test]
    async fn a_failed_query_is_told_from_a_database_that_is_away() {
        for own in [
            sqlx::Error::RowNotFound,
            sqlx::Error::ColumnNotFound("email".to_owned()),
            sqlx::Error::Decode("not a number".into()),
        ] {
            let trouble = Trouble::from(own);
            assert!(matches!(trouble, Trouble::Refused(_)), "{trouble:?}");
        }
        let slow = within(Duration::ZERO, std::future::pending::<Result<(), _>>()).await;
        assert!(matches!(slow, Err(Trouble::Again(_))), "{slow:?}");
        for away in [
            sqlx::Error::PoolTimedOut,
            sqlx::Error::Io(std::io::ErrorKind::ConnectionReset.into()),
        ] {
            let trouble = Trouble::from(away);
            assert!(matches!(trouble, Trouble::Away(_)), "{trouble:?}");
        }
    }
}
