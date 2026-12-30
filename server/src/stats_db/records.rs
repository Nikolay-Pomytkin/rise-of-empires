//! Admin directory queries: matches, accounts, and sign-in audit logs.

use std::collections::HashMap;
use std::future::Future;

use protocol::history::MatchId;
use shared::figures::Timeline;
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row};

use super::analytics::{bind_filters, with_matches, FILTER_CORE};
use super::{
    is_missing_table, round1, AccountsListResponse, AccountsQuery, AdminAccountDetail,
    AdminAccountRow, AdminAccountTelemetry, AdminDeviceRow, AdminMatchDetail, AdminMatchPlayer,
    AdminMatchPlayerBrief, AdminMatchRow, MatchReport, MatchesListResponse, MatchesQuery,
    QueryFilter, ResolvedExclusions, SigninDayRow, SigninRecentRow, SigninsResponse, QUERY_TIMEOUT,
};

const TIMEOUT_MSG: &str = "the database took too long to answer";

// $1..$9 are shared with analytics::with_matches. Match history has no
// platform, country or loaded/skirmish flag. Those filters require a report
// linked to the exact history UUID. Multiplayer is known even without one.
const HISTORY_FILTERS: &str = "
    m.started_at >= to_timestamp($1::bigint)
    AND m.started_at <= to_timestamp($2::bigint)
    AND ($4::text IS NULL OR m.game_version = $4)
    AND ($6::text IS NULL
         OR ($6 = 'multiplayer' AND m.kind = 'multiplayer')
         OR ($6 IN ('skirmish', 'loaded') AND m.kind = 'single'))
    AND (($3::text IS NULL AND $5::text IS NULL AND ($6 IS NULL OR $6 = 'multiplayer'))
         OR m.id::text IN (SELECT match_key FROM windowed_matches
                           WHERE mode IN ('multiplayer', 'skirmish', 'loaded')))
    AND ($10::text IS NULL OR m.kind = $10)
    AND ($11::text IS NULL OR m.ending = $11)
    AND ($12::text IS NULL OR m.map = $12)
    AND ($13::bool IS NULL OR m.console_used = $13)
    AND ($14::text IS NULL OR EXISTS (
        SELECT 1 FROM match_players mp WHERE mp.match_id = m.id AND mp.empire = $14
    ))
    AND ($15::text IS NULL
         OR position(lower($15) in lower(m.id::text)) > 0
         OR EXISTS (
             SELECT 1 FROM match_players mp
             LEFT JOIN accounts a ON a.id = mp.account_id
             WHERE mp.match_id = m.id
               AND (
                   position(lower($15) in lower(mp.name)) > 0
                   OR position(lower($15) in lower(COALESCE(a.email, ''))) > 0
               )
         ))
    AND (
        cardinality($16::text[]) = 0
        OR NOT (
            EXISTS (
                SELECT 1 FROM match_players mp
                WHERE mp.match_id = m.id
                  AND mp.human
                  AND mp.account_id::text = ANY($16::text[])
            )
            AND NOT EXISTS (
                SELECT 1 FROM match_players mp
                WHERE mp.match_id = m.id
                  AND mp.human
                  AND (mp.account_id IS NULL OR NOT (mp.account_id::text = ANY($16::text[])))
            )
        )
    )";

const MATCH_ROW_SELECT: &str = "
    m.id::text AS id,
    m.kind,
    EXTRACT(EPOCH FROM m.started_at)::bigint AS started_at,
    EXTRACT(EPOCH FROM m.ended_at)::bigint AS ended_at,
    m.seconds,
    m.map,
    m.opening,
    m.victory,
    m.difficulty,
    m.ending,
    m.game_version,
    m.humans,
    m.computers,
    m.console_used,
    t.match_id IS NOT NULL AS has_timeline,
    r.bytes AS replay_bytes";

const MATCH_ROW_JOINS: &str = "
    LEFT JOIN match_timelines t ON t.match_id = m.id AND t.expires_at > now()
    LEFT JOIN match_replays r ON r.match_id = m.id AND r.expires_at > now()";

const ACCOUNT_FILTERS: &str = "
    ($1::text IS NULL
     OR ($1 = 'signed_in' AND a.email IS NOT NULL)
     OR ($1 = 'guest' AND a.email IS NULL))
    AND ($2::text IS NULL OR EXISTS (
        SELECT 1 FROM devices d WHERE d.account_id = a.id AND d.platform = $2
    ))
    AND ($3::text IS NULL
         OR position(lower($3) in lower(a.id::text)) > 0
         OR position(lower($3) in lower(COALESCE(a.email, ''))) > 0
         OR EXISTS (
             SELECT 1 FROM match_players mp
             WHERE mp.account_id = a.id
               AND position(lower($3) in lower(mp.name)) > 0
         ))
    AND (NOT $4::bool OR NOT (a.id::text = ANY($5::text[])))";

const ACCOUNT_STATS_SELECT: &str = "
    (SELECT COUNT(*)::bigint FROM devices d WHERE d.account_id = a.id) AS device_count,
    COALESCE(
        (SELECT array_agg(DISTINCT d.platform) FROM devices d WHERE d.account_id = a.id),
        ARRAY[]::text[]
    ) AS platforms,
    COALESCE(
        (
            SELECT array_agg(n.name ORDER BY n.seen DESC)
            FROM (
                SELECT mp.name, MAX(m.started_at) AS seen
                FROM match_players mp
                JOIN matches m ON m.id = mp.match_id
                WHERE mp.account_id = a.id AND mp.name <> ''
                GROUP BY mp.name
                ORDER BY MAX(m.started_at) DESC
                LIMIT 5
            ) n
        ),
        ARRAY[]::text[]
    ) AS names,
    (SELECT COUNT(DISTINCT mp.match_id)::bigint
     FROM match_players mp WHERE mp.account_id = a.id) AS matches_total,
    (SELECT COUNT(DISTINCT mp.match_id)::bigint
     FROM match_players mp
     JOIN matches m ON m.id = mp.match_id
     WHERE mp.account_id = a.id AND m.kind = 'multiplayer') AS mp_matches,
    (SELECT COUNT(DISTINCT mp.match_id)::bigint
     FROM match_players mp
     JOIN matches m ON m.id = mp.match_id
     WHERE mp.account_id = a.id AND m.kind = 'single') AS sp_matches,
    (SELECT COUNT(DISTINCT mp.match_id)::bigint
     FROM match_players mp
     WHERE mp.account_id = a.id AND mp.outcome = 'won') AS wins,
    COALESCE(
        (
            SELECT SUM(s.seconds)::bigint
            FROM (
                SELECT DISTINCT ON (mp.match_id) m.seconds
                FROM match_players mp
                JOIN matches m ON m.id = mp.match_id
                WHERE mp.account_id = a.id
                ORDER BY mp.match_id
            ) s
        ),
        0
    )::bigint AS seconds_played";

enum RunErr {
    Missing,
    Timeout,
    Db(String),
}

impl RunErr {
    fn into_string(self) -> String {
        match self {
            Self::Missing => "missing relation".to_owned(),
            Self::Timeout => TIMEOUT_MSG.to_owned(),
            Self::Db(msg) => msg,
        }
    }
}

async fn timed<T>(work: impl Future<Output = Result<T, sqlx::Error>>) -> Result<T, RunErr> {
    match tokio::time::timeout(QUERY_TIMEOUT, work).await {
        Ok(Ok(val)) => Ok(val),
        Ok(Err(err)) if is_missing_table(&err) => Err(RunErr::Missing),
        Ok(Err(err)) => Err(RunErr::Db(err.to_string())),
        Err(_) => Err(RunErr::Timeout),
    }
}

fn empty_on_missing<T>(err: RunErr, empty: T) -> Result<T, String> {
    match err {
        RunErr::Missing => Ok(empty),
        other => Err(other.into_string()),
    }
}

fn none_on_missing<T>(err: RunErr) -> Result<Option<T>, String> {
    match err {
        RunErr::Missing => Ok(None),
        other => Err(other.into_string()),
    }
}

fn clamp_page(limit: i64, offset: i64) -> (i64, i64) {
    let limit = if limit <= 0 { 25 } else { limit.clamp(1, 100) };
    (limit, offset.max(0))
}

fn trimmed(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|s| !s.is_empty())
}

fn vec_col(row: &PgRow, name: &str) -> Vec<String> {
    row.try_get::<Vec<String>, _>(name).unwrap_or_default()
}

fn admin_match_row(row: &PgRow) -> AdminMatchRow {
    let kind: String = row.get("kind");
    let report = matches!(kind.as_str(), "tutorial" | "campaign").then(|| MatchReport {
        platform: row.get("platform"),
        empire: row.try_get("empire").unwrap_or_default(),
        leader: row.try_get("leader").unwrap_or_default(),
        result: row.get("result"),
        exit: row.get("exit_action"),
        skipped_tutorial: row.get("skipped_tutorial"),
        step: row.get("step"),
        of: row.get("step_total"),
        skipped: row.get("skipped"),
    });
    AdminMatchRow {
        id: row.get("id"),
        kind,
        report,
        started_at: row.try_get("started_at").unwrap_or(0),
        ended_at: row.try_get("ended_at").unwrap_or(None),
        seconds: row.get("seconds"),
        map: row.try_get("map").unwrap_or_default(),
        opening: row.try_get("opening").unwrap_or_default(),
        victory: row.try_get("victory").unwrap_or_default(),
        difficulty: row.try_get("difficulty").unwrap_or_default(),
        ending: row.try_get("ending").unwrap_or_default(),
        game_version: row.try_get("game_version").unwrap_or_default(),
        humans: row.try_get("humans").unwrap_or(0),
        computers: row.try_get("computers").unwrap_or(0),
        console_used: row.try_get("console_used").unwrap_or(false),
        has_timeline: row.try_get("has_timeline").unwrap_or(false),
        replay_bytes: row.try_get("replay_bytes").unwrap_or(None),
        players: Vec::new(),
    }
}

fn admin_account_row(row: &PgRow) -> AdminAccountRow {
    AdminAccountRow {
        id: row.try_get("id").unwrap_or_default(),
        email: row.try_get("email").unwrap_or(None),
        email_verified_at: row.try_get("email_verified_at").unwrap_or(None),
        created_at: row.try_get("created_at").unwrap_or(0),
        last_seen_at: row.try_get("last_seen_at").unwrap_or(0),
        device_count: row.try_get("device_count").unwrap_or(0),
        platforms: vec_col(row, "platforms"),
        names: vec_col(row, "names"),
        matches_total: row.try_get("matches_total").unwrap_or(0),
        mp_matches: row.try_get("mp_matches").unwrap_or(0),
        sp_matches: row.try_get("sp_matches").unwrap_or(0),
        wins: row.try_get("wins").unwrap_or(0),
        seconds_played: row.try_get("seconds_played").unwrap_or(0),
        linked_events: 0,
    }
}

fn accounts_order_by(sort: Option<&str>, order: Option<&str>) -> &'static str {
    let desc = !matches!(
        order.map(|s| s.trim().to_ascii_lowercase()).as_deref(),
        Some("asc")
    );
    match (
        sort.map(|s| s.trim().to_ascii_lowercase()).as_deref(),
        desc,
    ) {
        (Some("created"), true) => "a.created_at DESC, a.id DESC",
        (Some("created"), false) => "a.created_at ASC, a.id ASC",
        (Some("matches"), true) => {
            "(SELECT COUNT(DISTINCT mp.match_id) FROM match_players mp WHERE mp.account_id = a.id) DESC, a.id DESC"
        }
        (Some("matches"), false) => {
            "(SELECT COUNT(DISTINCT mp.match_id) FROM match_players mp WHERE mp.account_id = a.id) ASC, a.id ASC"
        }
        (Some("wins"), true) => {
            "(SELECT COUNT(DISTINCT mp.match_id) FROM match_players mp WHERE mp.account_id = a.id AND mp.outcome = 'won') DESC, a.id DESC"
        }
        (Some("wins"), false) => {
            "(SELECT COUNT(DISTINCT mp.match_id) FROM match_players mp WHERE mp.account_id = a.id AND mp.outcome = 'won') ASC, a.id ASC"
        }
        (Some("seconds"), true) => {
            "(SELECT COALESCE(SUM(s.seconds), 0) FROM (SELECT DISTINCT ON (mp.match_id) m.seconds FROM match_players mp JOIN matches m ON m.id = mp.match_id WHERE mp.account_id = a.id ORDER BY mp.match_id) s) DESC, a.id DESC"
        }
        (Some("seconds"), false) => {
            "(SELECT COALESCE(SUM(s.seconds), 0) FROM (SELECT DISTINCT ON (mp.match_id) m.seconds FROM match_players mp JOIN matches m ON m.id = mp.match_id WHERE mp.account_id = a.id ORDER BY mp.match_id) s) ASC, a.id ASC"
        }
        (Some("email"), true) => "a.email DESC NULLS LAST, a.id DESC",
        (Some("email"), false) => "a.email ASC NULLS LAST, a.id ASC",
        (_, true) => "a.last_seen_at DESC, a.id DESC",
        (_, false) => "a.last_seen_at ASC, a.id ASC",
    }
}

async fn load_players_brief(
    pool: &PgPool,
    match_ids: &[String],
) -> Result<HashMap<String, Vec<AdminMatchPlayerBrief>>, String> {
    if match_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = match timed(
        sqlx::query(
            "SELECT mp.match_id::text AS match_id, mp.player, mp.name, a.email,
                    mp.account_id::text AS account_id, mp.human, mp.empire, mp.leader,
                    mp.outcome, mp.resigned
             FROM match_players mp
             LEFT JOIN accounts a ON a.id = mp.account_id
             WHERE mp.match_id::text = ANY($1::text[])
             ORDER BY mp.match_id, mp.player ASC",
        )
        .bind(match_ids.to_vec())
        .fetch_all(pool),
    )
    .await
    {
        Ok(rows) => rows,
        Err(err) => return empty_on_missing(err, HashMap::new()),
    };

    let mut by_match: HashMap<String, Vec<AdminMatchPlayerBrief>> = HashMap::new();
    for row in rows {
        let match_id: String = row.try_get("match_id").unwrap_or_default();
        by_match
            .entry(match_id)
            .or_default()
            .push(AdminMatchPlayerBrief {
                player: row.try_get("player").unwrap_or(0),
                name: row.try_get("name").unwrap_or_default(),
                email: row.try_get("email").unwrap_or(None),
                account_id: row.try_get("account_id").unwrap_or(None),
                human: row.try_get("human").unwrap_or(false),
                empire: row.try_get("empire").unwrap_or_default(),
                leader: row.try_get("leader").unwrap_or_default(),
                outcome: row.try_get("outcome").unwrap_or_default(),
                resigned: row.try_get("resigned").unwrap_or(false),
            });
    }
    Ok(by_match)
}

async fn attach_players(pool: &PgPool, items: &mut [AdminMatchRow]) -> Result<(), String> {
    let ids: Vec<String> = items
        .iter()
        .filter(|row| row.report.is_none())
        .map(|row| row.id.clone())
        .collect();
    let mut by_match = load_players_brief(pool, &ids).await?;
    for item in items {
        item.players = by_match.remove(&item.id).unwrap_or_default();
    }
    Ok(())
}

async fn fill_linked_events(pool: &PgPool, items: &mut [AdminAccountRow]) -> Result<(), String> {
    if items.is_empty() {
        return Ok(());
    }
    let ids: Vec<String> = items.iter().map(|row| row.id.clone()).collect();
    let rows = match timed(
        sqlx::query(
            "SELECT d.account_id::text AS account_id, COUNT(e.id)::bigint AS linked_events
             FROM devices d
             LEFT JOIN events e ON e.device_hash = encode(d.key_hash, 'hex')
             WHERE d.account_id::text = ANY($1::text[])
             GROUP BY d.account_id",
        )
        .bind(&ids)
        .fetch_all(pool),
    )
    .await
    {
        Ok(rows) => rows,
        Err(RunErr::Missing) => return Ok(()),
        Err(err) => return Err(err.into_string()),
    };
    let counts: HashMap<String, i64> = rows
        .iter()
        .filter_map(|row| {
            Some((
                row.try_get::<String, _>("account_id").ok()?,
                row.try_get::<i64, _>("linked_events").ok()?,
            ))
        })
        .collect();
    for item in items {
        if let Some(&n) = counts.get(&item.id) {
            item.linked_events = n;
        }
    }
    Ok(())
}

pub async fn matches_list(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
    q: &MatchesQuery,
) -> Result<MatchesListResponse, String> {
    let (limit, offset) = clamp_page(q.limit, q.offset);
    let kind = trimmed(q.kind.as_deref()).and_then(|s| {
        let s = s.to_ascii_lowercase();
        matches!(
            s.as_str(),
            "multiplayer" | "single" | "tutorial" | "campaign"
        )
        .then_some(s)
    });
    let ending = trimmed(q.ending.as_deref()).and_then(|s| {
        let s = s.to_ascii_lowercase();
        matches!(
            s.as_str(),
            "decided"
                | "abandoned"
                | "unfinished"
                | "running"
                | "server_error"
                | "server_shutdown"
                | "left"
                | "part_complete"
                | "resigned"
                | "no_end"
        )
        .then_some(s)
    });
    let map = trimmed(q.map.as_deref()).map(str::to_owned);
    let mut filter = filter.clone();
    if let Some(version) = trimmed(q.version.as_deref()) {
        filter.version = Some(version.to_owned());
    }
    let console =
        trimmed(q.console.as_deref()).and_then(|s| match s.to_ascii_lowercase().as_str() {
            "true" | "1" | "only" => Some(true),
            "false" | "0" | "none" => Some(false),
            _ => None,
        });
    let empire = trimmed(q.empire.as_deref()).map(str::to_owned);
    let search = trimmed(q.q.as_deref()).map(str::to_owned);
    let excluded_accounts = if filter.exclude_dev {
        excl.account_ids.as_slice()
    } else {
        &[]
    };

    // Only these two modes deliberately bypass profile history. Use their
    // start event as an opaque row key, never an install, session or UUID.
    // Page both sources together, then look up steps only for visible rows.
    let sql = with_matches(&format!(
        r#"
        , attempts AS (
            SELECT start_event_id, install, session, num, mode, started_at, ended_at,
                   played_seconds, map, opening, victory, difficulty, version,
                   humans, opponents, console, platform, empire, leader, result,
                   exit_action, skipped_tutorial,
                CASE WHEN resigned THEN 'resigned'
                     WHEN result IN ('won', 'lost', 'draw') THEN 'decided'
                     WHEN mode = 'tutorial' AND exit_action = 'part_complete' THEN 'part_complete'
                     WHEN ended_at IS NULL THEN 'no_end'
                     ELSE 'left' END AS ending
            FROM windowed_matches
            WHERE started_in_window AND mode IN ('tutorial', 'campaign')
              AND ($10::text IS NULL OR mode = $10)
              AND ($12::text IS NULL OR map = $12)
              AND ($13::bool IS NULL OR (ended_at IS NOT NULL AND console = $13))
              AND ($14::text IS NULL OR empire = $14)
              AND $15::text IS NULL
        ), matching AS (
            SELECT {MATCH_ROW_SELECT}, NULL::bigint AS report_id
            FROM matches m
            {MATCH_ROW_JOINS}
            WHERE {HISTORY_FILTERS}
            UNION ALL
            SELECT 'report-' || start_event_id, mode,
                   EXTRACT(EPOCH FROM started_at)::bigint, EXTRACT(EPOCH FROM ended_at)::bigint,
                   played_seconds, map, opening, victory, difficulty, ending, version,
                   humans::smallint, opponents::smallint, console, FALSE, NULL::int, start_event_id
            FROM attempts
            WHERE $11 IS NULL OR ending = $11
        ), page AS (
            SELECT * FROM matching ORDER BY started_at DESC, id DESC LIMIT $17 OFFSET $18
        )
        SELECT n.total, p.*, a.platform, a.empire, a.leader, a.result,
               CASE WHEN a.result = 'left' THEN a.exit_action END AS exit_action,
               COALESCE(a.skipped_tutorial, FALSE) AS skipped_tutorial,
               step.step, step.step_total, step.skipped
        FROM (SELECT COUNT(*) AS total FROM matching) n
        LEFT JOIN page p ON TRUE
        LEFT JOIN attempts a ON a.start_event_id = p.report_id
        LEFT JOIN LATERAL (
            SELECT (e.data->>'step')::int AS step, (e.data->>'of')::int AS step_total,
                   COALESCE((e.data->>'skipped')::int, 0) AS skipped
            FROM events e
            WHERE a.mode = 'tutorial' AND e.kind = 'tutorial_step'
              AND e.install = a.install AND e.session = a.session
              AND e.at BETWEEN to_timestamp($1) AND to_timestamp($2)
              {FILTER_CORE}
              AND (e.data->>'number' = a.num::text OR (
                  -- Old clients sent no number. Another tutorial anywhere
                  -- in this session makes its unnumbered steps ambiguous.
                  e.data->>'number' IS NULL AND e.at >= a.started_at
                  AND NOT EXISTS (
                      SELECT 1 FROM events other
                      WHERE other.install = a.install AND other.session = a.session
                        AND other.kind = 'match_start' AND other.data->>'mode' = 'tutorial'
                        AND other.data->>'number' IS DISTINCT FROM a.num::text
                  )
              ))
            ORDER BY step DESC, e.id DESC LIMIT 1
        ) step ON TRUE
        ORDER BY p.started_at DESC, p.id DESC
        "#
    ));
    let query = bind_filters(
        sqlx::query(sqlx::AssertSqlSafe(sql)),
        filter.from,
        filter.to,
        &filter,
        excl,
    )
    .bind(kind.as_deref())
    .bind(ending.as_deref())
    .bind(map.as_deref())
    .bind(console)
    .bind(empire.as_deref())
    .bind(search.as_deref())
    .bind(excluded_accounts)
    .bind(limit)
    .bind(offset);
    let rows = match timed(query.fetch_all(pool)).await {
        Ok(rows) => rows,
        Err(err) => {
            return empty_on_missing(
                err,
                MatchesListResponse {
                    total: 0,
                    items: Vec::new(),
                },
            )
        }
    };
    // The count survives a page past the last item, with a single NULL id.
    let total = rows[0].get("total");
    let mut items: Vec<_> = rows
        .iter()
        .filter(|row| row.get::<Option<&str>, _>("id").is_some())
        .map(admin_match_row)
        .collect();
    attach_players(pool, &mut items).await?;
    Ok(MatchesListResponse { total, items })
}

pub async fn match_detail(
    pool: &PgPool,
    match_id: &str,
) -> Result<Option<AdminMatchDetail>, String> {
    if MatchId::parse(match_id).is_none() {
        return Ok(None);
    }

    let row = match timed(
        sqlx::query(
            "SELECT m.id::text AS id, m.kind,
                    EXTRACT(EPOCH FROM m.started_at)::bigint AS started_at,
                    EXTRACT(EPOCH FROM m.ended_at)::bigint AS ended_at,
                    m.seconds, m.map, m.opening, m.victory, m.difficulty,
                    m.requirements, m.goals, m.ending, m.game_version,
                    m.protocol_version, m.humans, m.computers, m.console_used
             FROM matches m
             WHERE m.id = $1::uuid",
        )
        .bind(match_id)
        .fetch_optional(pool),
    )
    .await
    {
        Ok(row) => row,
        Err(err) => return none_on_missing(err),
    };
    let Some(row) = row else {
        return Ok(None);
    };

    let timeline_json: Option<String> = match timed(
        sqlx::query_scalar::<_, String>(
            "SELECT data::text FROM match_timelines
             WHERE match_id = $1::uuid AND expires_at > now()",
        )
        .bind(match_id)
        .fetch_optional(pool),
    )
    .await
    {
        Ok(data) => data,
        Err(RunErr::Missing) => None,
        Err(err) => return Err(err.into_string()),
    };

    let replay_bytes: Option<i32> = match timed(
        sqlx::query_scalar::<_, i32>(
            "SELECT bytes FROM match_replays
             WHERE match_id = $1::uuid AND expires_at > now()",
        )
        .bind(match_id)
        .fetch_optional(pool),
    )
    .await
    {
        Ok(bytes) => bytes,
        Err(RunErr::Missing) => None,
        Err(err) => return Err(err.into_string()),
    };

    let player_rows = match timed(
        sqlx::query(
            "SELECT mp.player, mp.account_id::text AS account_id, a.email, mp.name, mp.human,
                    mp.empire, mp.leader, mp.colour, mp.outcome, mp.resigned,
                    mp.left_at_seconds AS left_at, mp.defeated_at_seconds AS defeated_at,
                    mp.age, mp.population, mp.army, mp.land, mp.income,
                    mp.wonders, mp.goals, mp.loot
             FROM match_players mp
             LEFT JOIN accounts a ON a.id = mp.account_id
             WHERE mp.match_id = $1::uuid
             ORDER BY mp.player ASC",
        )
        .bind(match_id)
        .fetch_all(pool),
    )
    .await
    {
        Ok(rows) => rows,
        Err(RunErr::Missing) => Vec::new(),
        Err(err) => return Err(err.into_string()),
    };

    let players = player_rows
        .iter()
        .map(|p| AdminMatchPlayer {
            player: p.try_get("player").unwrap_or(0),
            account_id: p.try_get("account_id").unwrap_or(None),
            email: p.try_get("email").unwrap_or(None),
            name: p.try_get("name").unwrap_or_default(),
            human: p.try_get("human").unwrap_or(false),
            empire: p.try_get("empire").unwrap_or_default(),
            leader: p.try_get("leader").unwrap_or_default(),
            colour: p.try_get("colour").unwrap_or(0),
            outcome: p.try_get("outcome").unwrap_or_default(),
            resigned: p.try_get("resigned").unwrap_or(false),
            left_at: p.try_get("left_at").unwrap_or(None),
            defeated_at: p.try_get("defeated_at").unwrap_or(None),
            age: p.try_get("age").unwrap_or(0),
            population: p.try_get("population").unwrap_or(0),
            army: p.try_get("army").unwrap_or(0),
            land: p.try_get("land").unwrap_or(0),
            income: p.try_get("income").unwrap_or(0),
            wonders: p.try_get("wonders").unwrap_or(0),
            goals: p.try_get("goals").unwrap_or(0),
            loot: p.try_get("loot").unwrap_or(0),
        })
        .collect();

    let timeline = timeline_json.and_then(|data| {
        serde_json::from_str::<Timeline>(&data)
            .ok()
            .map(|tl| super::transpose_timeline(&tl))
    });

    Ok(Some(AdminMatchDetail {
        id: row.try_get("id").unwrap_or_default(),
        kind: row.try_get("kind").unwrap_or_default(),
        started_at: row.try_get("started_at").unwrap_or(0),
        ended_at: row.try_get("ended_at").unwrap_or(None),
        seconds: row.try_get("seconds").unwrap_or(0),
        map: row.try_get("map").unwrap_or_default(),
        opening: row.try_get("opening").unwrap_or_default(),
        victory: row.try_get("victory").unwrap_or_default(),
        difficulty: row.try_get("difficulty").unwrap_or_default(),
        requirements: row.try_get("requirements").unwrap_or(false),
        goals: row.try_get("goals").unwrap_or(false),
        ending: row.try_get("ending").unwrap_or_default(),
        game_version: row.try_get("game_version").unwrap_or_default(),
        protocol_version: row.try_get("protocol_version").unwrap_or(0),
        humans: row.try_get("humans").unwrap_or(0),
        computers: row.try_get("computers").unwrap_or(0),
        console_used: row.try_get("console_used").unwrap_or(false),
        replay_bytes,
        players,
        timeline,
    }))
}

pub async fn accounts_list(
    pool: &PgPool,
    excl: &ResolvedExclusions,
    q: &AccountsQuery,
) -> Result<AccountsListResponse, String> {
    let (limit, offset) = clamp_page(q.limit, q.offset);
    let kind = trimmed(q.kind.as_deref()).and_then(|s| {
        let s = s.to_ascii_lowercase();
        matches!(s.as_str(), "signed_in" | "guest").then_some(s)
    });
    let platform = trimmed(q.platform.as_deref()).map(str::to_owned);
    let search = trimmed(q.q.as_deref()).map(str::to_owned);
    let exclude_dev = q.exclude_dev && !excl.account_ids.is_empty();
    let order_by = accounts_order_by(q.sort.as_deref(), q.order.as_deref());

    let count_sql = format!("SELECT COUNT(*)::bigint FROM accounts a WHERE {ACCOUNT_FILTERS}");
    let total: i64 = match timed(
        sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_sql))
            .bind(kind.as_deref())
            .bind(platform.as_deref())
            .bind(search.as_deref())
            .bind(exclude_dev)
            .bind(&excl.account_ids)
            .fetch_one(pool),
    )
    .await
    {
        Ok(n) => n,
        Err(err) => {
            return empty_on_missing(
                err,
                AccountsListResponse {
                    total: 0,
                    items: Vec::new(),
                },
            )
        }
    };

    let list_sql = format!(
        "WITH page AS (
             SELECT a.id, a.email, a.email_verified_at, a.created_at, a.last_seen_at,
                    row_number() OVER (ORDER BY {order_by}) AS _rn
             FROM accounts a
             WHERE {ACCOUNT_FILTERS}
             ORDER BY {order_by}
             LIMIT $6 OFFSET $7
         )
         SELECT
             a.id::text AS id,
             a.email,
             EXTRACT(EPOCH FROM a.email_verified_at)::bigint AS email_verified_at,
             EXTRACT(EPOCH FROM a.created_at)::bigint AS created_at,
             EXTRACT(EPOCH FROM a.last_seen_at)::bigint AS last_seen_at,
             {ACCOUNT_STATS_SELECT}
         FROM page a
         ORDER BY a._rn ASC"
    );
    let rows = match timed(
        sqlx::query(sqlx::AssertSqlSafe(list_sql))
            .bind(kind.as_deref())
            .bind(platform.as_deref())
            .bind(search.as_deref())
            .bind(exclude_dev)
            .bind(&excl.account_ids)
            .bind(limit)
            .bind(offset)
            .fetch_all(pool),
    )
    .await
    {
        Ok(rows) => rows,
        Err(err) => {
            return empty_on_missing(
                err,
                AccountsListResponse {
                    total: 0,
                    items: Vec::new(),
                },
            )
        }
    };

    let mut items: Vec<AdminAccountRow> = rows.iter().map(admin_account_row).collect();
    fill_linked_events(pool, &mut items).await?;
    Ok(AccountsListResponse { total, items })
}

pub async fn account_detail(
    pool: &PgPool,
    account_id: &str,
) -> Result<Option<AdminAccountDetail>, String> {
    if MatchId::parse(account_id).is_none() {
        return Ok(None);
    }

    let sql = format!(
        "SELECT
             a.id::text AS id,
             a.email,
             EXTRACT(EPOCH FROM a.email_verified_at)::bigint AS email_verified_at,
             EXTRACT(EPOCH FROM a.created_at)::bigint AS created_at,
             EXTRACT(EPOCH FROM a.last_seen_at)::bigint AS last_seen_at,
             {ACCOUNT_STATS_SELECT}
         FROM accounts a
         WHERE a.id = $1::uuid"
    );
    let row = match timed(
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(account_id)
            .fetch_optional(pool),
    )
    .await
    {
        Ok(row) => row,
        Err(err) => return none_on_missing(err),
    };
    let Some(row) = row else {
        return Ok(None);
    };
    let mut account = admin_account_row(&row);
    fill_linked_events(pool, std::slice::from_mut(&mut account)).await?;

    let device_rows = match timed(
        sqlx::query(
            "SELECT LEFT(encode(key_hash, 'hex'), 12) AS key_hash_prefix,
                    encode(key_hash, 'hex') AS key_hex,
                    platform,
                    EXTRACT(EPOCH FROM created_at)::bigint AS created_at,
                    EXTRACT(EPOCH FROM last_seen_at)::bigint AS last_seen_at
             FROM devices
             WHERE account_id = $1::uuid
             ORDER BY last_seen_at DESC",
        )
        .bind(account_id)
        .fetch_all(pool),
    )
    .await
    {
        Ok(rows) => rows,
        Err(RunErr::Missing) => Vec::new(),
        Err(err) => return Err(err.into_string()),
    };

    let mut device_hexes = Vec::new();
    let mut devices = Vec::with_capacity(device_rows.len());
    for row in &device_rows {
        if let Ok(hex) = row.try_get::<String, _>("key_hex") {
            if !hex.is_empty() {
                device_hexes.push(hex);
            }
        }
        devices.push(AdminDeviceRow {
            key_hash_prefix: row.try_get("key_hash_prefix").unwrap_or_default(),
            platform: row.try_get("platform").unwrap_or_default(),
            created_at: row.try_get("created_at").unwrap_or(0),
            last_seen_at: row.try_get("last_seen_at").unwrap_or(0),
        });
    }

    let recent_sql = format!(
        "SELECT {MATCH_ROW_SELECT}
         FROM matches m
         {MATCH_ROW_JOINS}
         WHERE EXISTS (
             SELECT 1 FROM match_players mp
             WHERE mp.match_id = m.id AND mp.account_id = $1::uuid
         )
         ORDER BY m.started_at DESC, m.id DESC
         LIMIT 50"
    );
    let recent_rows = match timed(
        sqlx::query(sqlx::AssertSqlSafe(recent_sql))
            .bind(account_id)
            .fetch_all(pool),
    )
    .await
    {
        Ok(rows) => rows,
        Err(RunErr::Missing) => Vec::new(),
        Err(err) => return Err(err.into_string()),
    };
    let mut recent_matches: Vec<AdminMatchRow> = recent_rows.iter().map(admin_match_row).collect();
    attach_players(pool, &mut recent_matches).await?;

    let telemetry = if device_hexes.is_empty() {
        AdminAccountTelemetry::default()
    } else {
        match timed(
            sqlx::query(
                "SELECT
                     COUNT(*)::bigint AS total_events,
                     COUNT(*) FILTER (WHERE kind = 'client_error')::bigint AS recent_errors,
                     (ARRAY_AGG(version ORDER BY at DESC))[1] AS last_version,
                     COALESCE(
                         ARRAY_AGG(DISTINCT install) FILTER (WHERE install <> ''),
                         ARRAY[]::text[]
                     ) AS installs,
                     COALESCE(
                         ARRAY_AGG(DISTINCT country) FILTER (WHERE country <> ''),
                         ARRAY[]::text[]
                     ) AS countries,
                     COALESCE(
                         ARRAY_AGG(DISTINCT agent) FILTER (WHERE agent <> ''),
                         ARRAY[]::text[]
                     ) AS agents,
                     COALESCE(
                         ARRAY_AGG(DISTINCT data->>'gpu') FILTER (
                             WHERE kind = 'launch' AND COALESCE(data->>'gpu', '') <> ''
                         ),
                         ARRAY[]::text[]
                     ) AS gpus,
                     percentile_cont(0.5) WITHIN GROUP (
                         ORDER BY CASE
                             WHEN (data->>'fps') ~ '^[0-9]+(\\.[0-9]+)?$'
                                  AND (data->>'fps')::float8 > 0
                             THEN (data->>'fps')::float8
                         END
                     )::float8 AS median_fps
                 FROM events
                 WHERE device_hash = ANY($1::text[])",
            )
            .bind(&device_hexes)
            .fetch_one(pool),
        )
        .await
        {
            Ok(tel) => {
                let last_version: Option<String> = tel.try_get("last_version").unwrap_or(None);
                let last_version = last_version.filter(|v| !v.is_empty());
                let mut installs = vec_col(&tel, "installs");
                installs.truncate(20);
                let median_fps: Option<f64> = tel.try_get("median_fps").unwrap_or(None);
                AdminAccountTelemetry {
                    installs,
                    total_events: tel.try_get("total_events").unwrap_or(0),
                    last_version,
                    countries: vec_col(&tel, "countries"),
                    agents: vec_col(&tel, "agents"),
                    gpus: vec_col(&tel, "gpus"),
                    median_fps: median_fps.map(round1),
                    recent_errors: tel.try_get("recent_errors").unwrap_or(0),
                }
            }
            Err(RunErr::Missing) => AdminAccountTelemetry::default(),
            Err(err) => return Err(err.into_string()),
        }
    };

    Ok(Some(AdminAccountDetail {
        account,
        devices,
        recent_matches,
        telemetry,
    }))
}

pub async fn signins(pool: &PgPool, days: u32, daily_cap: i64) -> Result<SigninsResponse, String> {
    let days = days.clamp(1, 366) as i32;
    let empty = || SigninsResponse {
        today_total: 0,
        today_signin: 0,
        today_change: 0,
        today_delete: 0,
        daily_cap,
        by_day: Vec::new(),
        recent: Vec::new(),
    };

    let today = match timed(
        sqlx::query(
            "SELECT
                 COUNT(*)::bigint AS today_total,
                 COUNT(*) FILTER (WHERE purpose = 'signin')::bigint AS today_signin,
                 COUNT(*) FILTER (WHERE purpose = 'change')::bigint AS today_change,
                 COUNT(*) FILTER (WHERE purpose = 'delete')::bigint AS today_delete
             FROM signin_codes
             WHERE created_at >= date_trunc('day', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'",
        )
        .fetch_one(pool),
    )
    .await
    {
        Ok(row) => row,
        Err(err) => return empty_on_missing(err, empty()),
    };

    let by_day_rows = match timed(
        sqlx::query(
            "SELECT
                 to_char(d.day, 'YYYY-MM-DD') AS day,
                 COUNT(s.id)::bigint AS total,
                 COUNT(s.id) FILTER (WHERE s.used_at IS NOT NULL)::bigint AS used,
                 COALESCE(SUM(s.attempts), 0)::bigint AS failed_attempts
             FROM generate_series(
                 date_trunc('day', timezone('UTC', now())) - make_interval(days => $1::int - 1),
                 date_trunc('day', timezone('UTC', now())),
                 interval '1 day'
             ) AS d(day)
             LEFT JOIN signin_codes s
               ON s.created_at >= (d.day AT TIME ZONE 'UTC')
              AND s.created_at < ((d.day + interval '1 day') AT TIME ZONE 'UTC')
             GROUP BY d.day
             ORDER BY d.day ASC",
        )
        .bind(days)
        .fetch_all(pool),
    )
    .await
    {
        Ok(rows) => rows,
        Err(err) => return empty_on_missing(err, empty()),
    };

    let recent_rows = match timed(
        sqlx::query(
            "SELECT id, email, purpose,
                    EXTRACT(EPOCH FROM created_at)::bigint AS created_at,
                    EXTRACT(EPOCH FROM expires_at)::bigint AS expires_at,
                    EXTRACT(EPOCH FROM used_at)::bigint AS used_at,
                    attempts
             FROM signin_codes
             ORDER BY created_at DESC, id DESC
             LIMIT 100",
        )
        .fetch_all(pool),
    )
    .await
    {
        Ok(rows) => rows,
        Err(err) => return empty_on_missing(err, empty()),
    };

    Ok(SigninsResponse {
        today_total: today.try_get("today_total").unwrap_or(0),
        today_signin: today.try_get("today_signin").unwrap_or(0),
        today_change: today.try_get("today_change").unwrap_or(0),
        today_delete: today.try_get("today_delete").unwrap_or(0),
        daily_cap,
        by_day: by_day_rows
            .iter()
            .map(|row| SigninDayRow {
                day: row.try_get("day").unwrap_or_default(),
                total: row.try_get("total").unwrap_or(0),
                used: row.try_get("used").unwrap_or(0),
                failed_attempts: row.try_get("failed_attempts").unwrap_or(0),
            })
            .collect(),
        recent: recent_rows
            .iter()
            .map(|row| SigninRecentRow {
                id: row.try_get("id").unwrap_or(0),
                email: row.try_get("email").unwrap_or_default(),
                purpose: row.try_get("purpose").unwrap_or_default(),
                created_at: row.try_get("created_at").unwrap_or(0),
                expires_at: row.try_get("expires_at").unwrap_or(0),
                used_at: row.try_get("used_at").unwrap_or(None),
                attempts: row.try_get("attempts").unwrap_or(0),
            })
            .collect(),
    })
}
