//! SQL aggregation for overview, retention, gameplay, and performance.
//!
//! Queries stay parameterized (`$1, $2, …`) and every `AVG` / `SUM` /
//! `percentile_cont` / `EXTRACT(EPOCH …)` is cast to `float8` or `bigint` so
//! sqlx never sees a `NUMERIC`. Matches are reconstructed in Postgres (24h
//! `match_start` lookback, multiplayer `match_id` dedup, per-match median FPS)
//! instead of loading every event row into memory.

use std::collections::{HashMap, HashSet};

use sqlx::postgres::{PgArguments, PgRow};
use sqlx::query::Query;
use sqlx::{AssertSqlSafe, PgPool, Postgres, Row};

use super::{
    is_missing_table, kpi_count, kpi_metric, pct, round1, within_db, AgeRow, AlertItem,
    AttributionRow, AudienceMetrics, AuthBalanceRow, AuthEndingRow, ClientErrorRecentRow,
    ClientErrorSummaryRow, CohortRow, CountryRow, DateRange, EmpireLeaderRow, FpsGroup, FunnelStep,
    GameplayResponse, HeatmapCell, LanguageRow, LiveSummary, LobbyFunnelRow, OverviewDay,
    OverviewKpis, OverviewResponse, PerformanceResponse, QueryFilter, ResolvedExclusions,
    RetentionHeadline, RetentionRate, RetentionResponse, RulesBreakdown, Stickiness,
    SurvivalBucket, TallyRow, TutorialFunnel, TutorialStepRow, VersionMarker,
};
use crate::stats::DAY;

const EMPTY: &[String] = &[];

/// Platform / version / country / exclusion predicates. Mode is `$6` and is
/// applied by the caller (session EXISTS on events, `mode = $6` on match CTEs).
pub(super) const FILTER_CORE: &str = r#"
    AND ($3::text IS NULL OR e.platform = $3)
    AND ($4::text IS NULL OR e.version = $4)
    AND ($5::text IS NULL OR e.country = $5)
    AND (cardinality($7::text[]) = 0 OR NOT (e.install = ANY($7::text[])))
    AND (cardinality($8::text[]) = 0 OR NOT (e.ip_hash = ANY($8::text[])))
    AND (cardinality($9::text[]) = 0 OR NOT (e.device_hash = ANY($9::text[])))
"#;

/// Include sessions with the selected mode. A turn on the strategic map
/// also qualifies a session for campaign mode, even before its first battle.
const FILTER_MODE: &str = r#"
    AND (
        $6::text IS NULL
        OR EXISTS (
            SELECT 1 FROM events ms
            WHERE ms.install = e.install
              AND ms.session = e.session
              AND ((ms.kind = 'match_start' AND ms.data->>'mode' = $6)
                   OR (ms.kind = 'campaign' AND $6 = 'campaign'))
        )
    )
"#;

fn excl_slice<'a>(filter: &QueryFilter, vals: &'a [String]) -> &'a [String] {
    if filter.exclude_dev {
        vals
    } else {
        EMPTY
    }
}

fn query_sql(sql: String) -> Query<'static, Postgres, PgArguments> {
    sqlx::query(AssertSqlSafe(sql))
}

pub(super) fn bind_filters<'q>(
    query: Query<'q, Postgres, PgArguments>,
    from: i64,
    to: i64,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Query<'q, Postgres, PgArguments> {
    query
        .bind(from)
        .bind(to)
        .bind(filter.platform.as_deref())
        .bind(filter.version.as_deref())
        .bind(filter.country.as_deref())
        .bind(filter.mode.as_deref())
        .bind(excl_slice(filter, &excl.installs))
        .bind(excl_slice(filter, &excl.ip_hashes))
        .bind(excl_slice(filter, &excl.device_hashes))
}

fn i64_col(row: &PgRow, col: &str) -> i64 {
    row.try_get::<i64, _>(col).unwrap_or(0)
}

fn f64_opt(row: &PgRow, col: &str) -> Option<f64> {
    row.try_get::<Option<f64>, _>(col).ok().flatten()
}

fn str_col(row: &PgRow, col: &str) -> String {
    row.try_get::<String, _>(col).unwrap_or_default()
}

fn bool_col(row: &PgRow, col: &str) -> bool {
    row.try_get::<bool, _>(col).unwrap_or(false)
}

/// Reconstructed per-player matches plus `unique_matches` (deduped by
/// `match_id` / `install:session:num`). Binds `$1..$9`.
pub(super) fn with_matches(extra: &str) -> String {
    format!(
        r#"
WITH match_src AS (
    SELECT
        e.id,
        e.install,
        e.session,
        e.platform,
        e.agent,
        e.version,
        e.kind,
        e.data,
        e.at,
        COALESCE(NULLIF(e.data->>'number', '')::bigint, 0) AS num
    FROM events e
    WHERE e.kind IN ('match_start', 'match_progress', 'match_end')
      AND (
            (e.kind = 'match_start'
             AND e.at >= to_timestamp(($1::bigint) - 86400)
             AND e.at <= to_timestamp($2::bigint))
         OR (e.kind IN ('match_progress', 'match_end')
             AND e.at >= to_timestamp($1::bigint)
             AND e.at <= to_timestamp($2::bigint))
      )
      {FILTER_CORE}
),
player_matches AS (
    SELECT
        install,
        session,
        num,
        MAX(platform) AS platform,
        MAX(agent) AS agent,
        MAX(version) AS version,
        COALESCE(
            NULLIF(
                MAX(NULLIF(data->>'match_id', ''))
                    FILTER (WHERE kind IN ('match_start', 'match_end')),
                ''
            ),
            install || ':' || session || ':' || num::text
        ) AS match_key,
        MAX(data->>'mode') FILTER (WHERE kind = 'match_start') AS mode,
        MAX(data->>'map') FILTER (WHERE kind = 'match_start') AS map,
        MAX(data->>'opening') FILTER (WHERE kind = 'match_start') AS opening,
        MAX(data->>'difficulty') FILTER (WHERE kind = 'match_start') AS difficulty,
        MAX(data->>'victory') FILTER (WHERE kind = 'match_start') AS victory,
        MAX((data->'rules')::text) FILTER (WHERE kind = 'match_start') AS setup_rules,
        BIT_OR((data->>'observed')::bigint) AS observed,
        MAX(NULLIF(data->>'classic_win', '')) FILTER (WHERE kind = 'match_end' AND data->>'result' IN ('won', 'lost')) AS classic_win,
        MAX(data->>'empire') FILTER (WHERE kind = 'match_start') AS empire,
        MAX(data->>'leader') FILTER (WHERE kind = 'match_start') AS leader,
        COALESCE(
            MAX(NULLIF(data->>'opponents', '')::int) FILTER (WHERE kind = 'match_start'),
            0
        ) AS opponents,
        COALESCE(
            MAX(NULLIF(data->>'humans', '')::int) FILTER (WHERE kind = 'match_start'),
            0
        ) AS humans,
        COALESCE(
            BOOL_OR((data->>'requirements')::boolean) FILTER (WHERE kind = 'match_start'),
            FALSE
        ) AS requirements,
        COALESCE(
            BOOL_OR((data->>'goals')::boolean) FILTER (WHERE kind = 'match_start'),
            FALSE
        ) AS goals,
        COALESCE(
            BOOL_OR((data->>'quick_battle')::boolean) FILTER (WHERE kind = 'match_start'),
            FALSE
        ) AS quick_battle,
        COALESCE(BOOL_OR((data->>'console')::boolean), FALSE) AS console,
        COALESCE(BOOL_OR((data->>'resigned')::boolean), FALSE) AS resigned,
        -- A resumed page can have both a legacy "left" and a decision.
        COALESCE(MAX(data->>'result') FILTER (WHERE kind = 'match_end'
                    AND data->>'result' IN ('won', 'lost', 'draw')),
                 MAX(data->>'result') FILTER (WHERE kind = 'match_end')) AS result,
        MAX(data->>'exit') FILTER (WHERE kind = 'match_end' AND data->>'result' = 'left') AS exit_action,
        BOOL_OR((data->'interactions'->>'skipped_tutorial')::boolean) AS skipped_tutorial,
        COALESCE(
            MAX(
                GREATEST(
                    COALESCE(NULLIF(data->>'played', '')::int, 0),
                    COALESCE(NULLIF(data->>'clock', '')::int, 0)
                )
            ),
            0
        ) AS max_played,
        COALESCE(MAX(NULLIF(data->>'age', '')::int), 0) AS max_age,
        (
            ARRAY_AGG(NULLIF(data->>'render_scale_x100', '')::int ORDER BY at DESC)
            FILTER (WHERE COALESCE(NULLIF(data->>'render_scale_x100', '')::int, 0) > 0)
        )[1] AS render_scale_x100,
        MIN(id) FILTER (WHERE kind = 'match_start') AS start_event_id,
        MIN(at) FILTER (WHERE kind = 'match_start') AS started_at,
        MAX(at) FILTER (WHERE kind = 'match_end') AS ended_at,
        -- Attempt duration excludes time already on the clock in a save.
        MAX((data->>'played')::int) AS played_seconds,
        MAX(at) FILTER (WHERE kind IN ('match_progress', 'match_end')) AS activity_at,
        BOOL_OR(
            kind = 'match_start'
            AND at >= to_timestamp($1::bigint)
            AND at <= to_timestamp($2::bigint)
        ) AS started_in_window,
        BOOL_OR(
            kind IN ('match_progress', 'match_end')
            AND at >= to_timestamp($1::bigint)
            AND at <= to_timestamp($2::bigint)
        ) AS activity_in_window
    FROM match_src
    GROUP BY install, session, num
),
windowed_matches AS (
    SELECT *
    FROM player_matches
    WHERE (started_in_window OR activity_in_window)
      AND ($6::text IS NULL OR mode = $6)
),
unique_matches AS (
    SELECT
        match_key,
        MAX(mode) AS mode,
        MAX(map) AS map,
        MAX(opening) AS opening,
        MAX(difficulty) AS difficulty,
        MAX(victory) AS victory,
        MAX(opponents) AS opponents,
        MAX(humans) AS humans,
        BOOL_OR(requirements) AS requirements,
        BOOL_OR(goals) AS goals,
        BOOL_OR(quick_battle) AS quick_battle,
        BOOL_OR(console) AS console,
        BOOL_OR(resigned) AS resigned,
        BOOL_OR(result IN ('won', 'lost', 'draw')) AS finished,
        MAX(result) AS result,
        MAX(max_played)::int AS max_played,
        MAX(max_age)::int AS max_age,
        MIN(started_at) AS started_at,
        MAX(activity_at) AS activity_at,
        (ARRAY_AGG(install ORDER BY install))[1] AS install,
        (ARRAY_AGG(session ORDER BY install))[1] AS session
    FROM windowed_matches
    GROUP BY match_key
)
{extra}
"#
    )
}

fn retention_lookback(from: i64, to: i64, days: u32, horizon_days: i64) -> i64 {
    let widen = i64::from(days.max(7));
    from.min(to - (horizon_days + widen) * DAY)
}

fn retention_eligible_until(to: i64, horizon_days: i64) -> i64 {
    to - horizon_days * DAY
}

fn rate(returned: i64, eligible: i64) -> RetentionRate {
    RetentionRate {
        returned,
        eligible,
        pct: pct(returned, eligible),
    }
}

fn empty_key(value: &str) -> String {
    if value.is_empty() {
        "(none)".to_owned()
    } else {
        value.to_owned()
    }
}

fn median_minutes(mut minutes: Vec<f64>) -> Option<f64> {
    if minutes.is_empty() {
        return None;
    }
    minutes.sort_by(f64::total_cmp);
    let n = minutes.len();
    let mid = if n % 2 == 1 {
        minutes[n / 2]
    } else {
        (minutes[n / 2 - 1] + minutes[n / 2]) / 2.0
    };
    Some(round1(mid))
}

#[derive(Default)]
struct TallyAcc {
    started: i64,
    won: i64,
    lost: i64,
    drawn: i64,
    left: i64,
    resigned: i64,
    minutes: Vec<f64>,
}

impl TallyAcc {
    fn add(&mut self, result: Option<&str>, played: i32, resigned: bool) {
        self.started += 1;
        match result {
            Some("won") => self.won += 1,
            Some("lost") => self.lost += 1,
            Some("draw") => self.drawn += 1,
            Some(_) => self.left += 1,
            None => {}
        }
        if resigned {
            self.resigned += 1;
        }
        if played > 0 {
            self.minutes.push(played as f64 / 60.0);
        }
    }

    fn into_row(self, key: String) -> TallyRow {
        let won = self.won;
        let lost = self.lost;
        let started = self.started;
        TallyRow {
            open: (started - won - lost - self.drawn - self.left).max(0),
            win_rate_pct: pct(won, won + lost),
            median_minutes: median_minutes(self.minutes),
            resign_rate_pct: pct(self.resigned, started),
            label: key.clone(),
            key,
            started,
            won,
            lost,
            drawn: self.drawn,
            left: self.left,
        }
    }
}

#[test]
fn a_missile_draw_is_finished_without_a_win_loss_or_departure() {
    let mut tally = TallyAcc::default();
    tally.add(Some("draw"), 300, false);
    let row = tally.into_row(String::new());
    assert_eq!((row.started, row.drawn), (1, 1));
    assert_eq!((row.won, row.lost, row.left, row.open), (0, 0, 0, 0));
    assert_eq!(row.win_rate_pct, None);
}

fn finish_tallies(map: HashMap<String, TallyAcc>, numeric_keys: bool) -> Vec<TallyRow> {
    let mut rows: Vec<TallyRow> = map
        .into_iter()
        .map(|(key, acc)| acc.into_row(key))
        .collect();
    if numeric_keys {
        rows.sort_by(|a, b| {
            let an = a.key.parse::<i64>().ok();
            let bn = b.key.parse::<i64>().ok();
            match (an, bn) {
                (Some(x), Some(y)) => x.cmp(&y).then(a.key.cmp(&b.key)),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => b.started.cmp(&a.started).then(a.key.cmp(&b.key)),
            }
        });
    } else {
        rows.sort_by(|a, b| b.started.cmp(&a.started).then(a.key.cmp(&b.key)));
    }
    rows
}

fn pretty_agent(agent: &str) -> String {
    fn pretty_part(part: &str) -> String {
        match part.to_ascii_lowercase().as_str() {
            "ios" => "iOS".to_owned(),
            "macos" => "macOS".to_owned(),
            "chromeos" => "ChromeOS".to_owned(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                }
            }
        }
    }
    let parts: Vec<&str> = agent.split('/').filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        [browser, version, system] => {
            format!(
                "{} {} · {}",
                pretty_part(browser),
                version,
                pretty_part(system)
            )
        }
        [browser, system] => format!("{} · {}", pretty_part(browser), pretty_part(system)),
        [one] => pretty_part(one),
        _ => pretty_part(agent),
    }
}

fn drop_from_prev(prev: i64, current: i64) -> Option<f64> {
    if prev <= 0 {
        None
    } else {
        Some(round1(
            ((prev - current).max(0) as f64) * 100.0 / prev as f64,
        ))
    }
}

fn funnel_from(stages: &[(&str, i64)]) -> Vec<FunnelStep> {
    let top = stages.first().map(|(_, n)| *n).unwrap_or(0);
    stages
        .iter()
        .enumerate()
        .map(|(idx, (stage, players))| {
            let prev = if idx == 0 {
                *players
            } else {
                stages[idx - 1].1
            };
            FunnelStep {
                stage: (*stage).to_owned(),
                players: *players,
                pct_of_top: pct(*players, top),
                step_conversion_pct: if idx == 0 { None } else { pct(*players, prev) },
            }
        })
        .collect()
}

fn fps_group_from_row(row: &PgRow, label: String) -> FpsGroup {
    FpsGroup {
        key: str_col(row, "key"),
        label,
        players: i64_col(row, "players"),
        sessions: i64_col(row, "sessions"),
        matches_with_fps: i64_col(row, "matches_with_fps"),
        p10: f64_opt(row, "p10").map(round1),
        p25: f64_opt(row, "p25").map(round1),
        p50: f64_opt(row, "p50").map(round1),
        p90: f64_opt(row, "p90").map(round1),
        slow_pct: f64_opt(row, "slow_pct").map(round1),
    }
}

fn auth_row_from(row: &PgRow) -> AuthBalanceRow {
    let matches = i64_col(row, "matches");
    let wins = i64_col(row, "wins");
    let defeats = i64_col(row, "defeats");
    let resigned = i64_col(row, "resigned");
    AuthBalanceRow {
        empire: empty_key(&str_col(row, "empire")),
        leader: empty_key(&str_col(row, "leader")),
        matches,
        wins,
        defeats,
        resigned,
        left: i64_col(row, "left_n"),
        win_rate_pct: pct(wins, wins + defeats),
        resign_pct: pct(resigned, matches),
        avg_minutes: f64_opt(row, "avg_minutes").map(round1),
        avg_age: f64_opt(row, "avg_age").map(round1),
        avg_population: f64_opt(row, "avg_population").map(round1),
        avg_army: f64_opt(row, "avg_army").map(round1),
        avg_land: f64_opt(row, "avg_land").map(round1),
        avg_income: f64_opt(row, "avg_income").map(round1),
        avg_wonders: f64_opt(row, "avg_wonders").map(round1),
        avg_goals: f64_opt(row, "avg_goals").map(round1),
        avg_loot: f64_opt(row, "avg_loot").map(round1),
    }
}

// ---------------------------------------------------------------------------
// overview
// ---------------------------------------------------------------------------

pub async fn overview(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
    now: i64,
    live_summary: LiveSummary,
    counters: crate::metrics::CountersSnapshot,
    emails_cap: i64,
) -> Result<OverviewResponse, String> {
    let span = (filter.to - filter.from).max(DAY);
    let prev_from = filter.from - span;
    let prev_to = filter.from;

    let (
        curr_events,
        prev_events,
        curr_matches,
        prev_matches,
        curr_d1,
        prev_d1,
        curr_d7,
        prev_d7,
        curr_fps,
        prev_fps,
        mut by_day,
        version_markers,
        accounts,
        emails_today,
        client_errors,
    ) = tokio::try_join!(
        event_kpis(pool, filter, excl, filter.from, filter.to),
        event_kpis(pool, filter, excl, prev_from, prev_to - 1),
        match_kpis(pool, filter, excl, filter.from, filter.to),
        match_kpis(pool, filter, excl, prev_from, prev_to - 1),
        retention_horizon(pool, filter, excl, filter.from, filter.to, 1, 2),
        retention_horizon(pool, filter, excl, prev_from, prev_to, 1, 2),
        retention_horizon(pool, filter, excl, filter.from, filter.to, 7, 7),
        retention_horizon(pool, filter, excl, prev_from, prev_to, 7, 7),
        fps_kpis(pool, filter, excl, filter.from, filter.to),
        fps_kpis(pool, filter, excl, prev_from, prev_to - 1),
        overview_by_day(pool, filter, excl),
        version_markers(pool, filter, excl),
        accounts_summary(pool),
        emails_today(pool, now),
        client_error_count(pool, filter, excl),
    )?;

    for idx in 0..by_day.len() {
        let start = idx.saturating_sub(6);
        let window = &by_day[start..=idx];
        let sum: f64 = window.iter().map(|d| d.players as f64).sum();
        by_day[idx].dau_7d_avg = round1(sum / window.len() as f64);
    }

    let slow_fps_pct = curr_fps.1;
    let kpis = OverviewKpis {
        players: kpi_count(curr_events.0, prev_events.0),
        new_players: kpi_count(curr_events.1, prev_events.1),
        sessions: kpi_count(curr_events.2, prev_events.2),
        matches_started: kpi_count(curr_matches.0, prev_matches.0),
        matches_finished: kpi_count(curr_matches.1, prev_matches.1),
        hours_played: kpi_metric(Some(curr_matches.2), Some(prev_matches.2)),
        d1_retention_pct: kpi_metric(curr_d1.pct, prev_d1.pct),
        d7_retention_pct: kpi_metric(curr_d7.pct, prev_d7.pct),
        median_fps: kpi_metric(curr_fps.0, prev_fps.0),
        slow_fps_pct: kpi_metric(slow_fps_pct, prev_fps.1),
        accounts_total: accounts.0,
        signed_in_accounts: accounts.1,
        emails_today,
        emails_cap,
    };

    let mut alerts = Vec::new();
    if counters.match_panics > 0 {
        alerts.push(AlertItem {
            severity: "error",
            title: "Simulation panics detected".to_owned(),
            detail: format!(
                "{} simulation panic{} since the process started",
                counters.match_panics,
                if counters.match_panics == 1 { "" } else { "s" }
            ),
            link: Some("/live"),
        });
    }
    if emails_cap > 0 && emails_today * 100 >= emails_cap * 75 {
        alerts.push(AlertItem {
            severity: "warn",
            title: "Sign-in email quota high".to_owned(),
            detail: format!("{emails_today} of {emails_cap} daily emails used"),
            link: Some("/accounts"),
        });
    }
    if slow_fps_pct >= Some(25.0) {
        let shown = slow_fps_pct.unwrap_or(0.0);
        alerts.push(AlertItem {
            severity: "warn",
            title: "High share of low-FPS matches".to_owned(),
            detail: format!("{shown}% of matches averaged under 30 FPS"),
            link: Some("/performance"),
        });
    }
    if client_errors >= 10 {
        alerts.push(AlertItem {
            severity: "warn",
            title: "Client errors reported".to_owned(),
            detail: format!("{client_errors} client errors in selected window"),
            link: Some("/performance"),
        });
    }
    if counters.dropped_records > 0 {
        alerts.push(AlertItem {
            severity: "info",
            title: "Dropped match records".to_owned(),
            detail: format!(
                "{} records dropped while database was unavailable",
                counters.dropped_records
            ),
            link: Some("/live"),
        });
    }

    Ok(OverviewResponse {
        range: DateRange {
            from: filter.from,
            to: filter.to,
            days: filter.days,
        },
        generated_at: now,
        cached: false,
        kpis,
        by_day,
        version_markers,
        alerts,
        live_summary,
    })
}

async fn event_kpis(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
    from: i64,
    to: i64,
) -> Result<(i64, i64, i64), String> {
    let sql = format!(
        r#"
        SELECT
            COUNT(DISTINCT e.install)::bigint AS players,
            COUNT(DISTINCT e.install) FILTER (
                WHERE ifs.first_at >= to_timestamp($1::bigint)
                  AND ifs.first_at <= to_timestamp($2::bigint)
            )::bigint AS new_players,
            COUNT(DISTINCT (e.install, e.session))::bigint AS sessions
        FROM events e
        LEFT JOIN install_first_seen ifs ON ifs.install = e.install
        WHERE e.at >= to_timestamp($1::bigint)
          AND e.at <= to_timestamp($2::bigint)
          {FILTER_CORE}
          {FILTER_MODE}
        "#
    );
    let row =
        within_db(bind_filters(query_sql(sql), from, to, filter, excl).fetch_one(pool)).await?;
    Ok((
        i64_col(&row, "players"),
        i64_col(&row, "new_players"),
        i64_col(&row, "sessions"),
    ))
}

async fn match_kpis(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
    from: i64,
    to: i64,
) -> Result<(i64, i64, f64), String> {
    let sql = with_matches(
        r#"
        SELECT
            COUNT(*)::bigint AS matches_started,
            COUNT(*) FILTER (WHERE finished)::bigint AS matches_finished,
            (COALESCE(SUM(max_played), 0)::float8 / 3600.0)::float8 AS hours_played
        FROM unique_matches
        "#,
    );
    let row =
        within_db(bind_filters(query_sql(sql), from, to, filter, excl).fetch_one(pool)).await?;
    Ok((
        i64_col(&row, "matches_started"),
        i64_col(&row, "matches_finished"),
        f64_opt(&row, "hours_played").unwrap_or(0.0),
    ))
}

/// Bounded return window `[first_at + H d, first_at + (H + span) d)`.
async fn retention_horizon(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
    from: i64,
    to: i64,
    horizon_days: i64,
    return_span_days: i64,
) -> Result<RetentionRate, String> {
    let lookback = retention_lookback(from, to, filter.days, horizon_days);
    let eligible_until = retention_eligible_until(to, horizon_days);
    let return_end_days = horizon_days + return_span_days;
    let sql = format!(
        r#"
        SELECT
            COUNT(*)::bigint AS eligible,
            COUNT(*) FILTER (WHERE returned)::bigint AS returned
        FROM (
            SELECT EXISTS (
                SELECT 1 FROM events e
                WHERE e.install = ifs.install
                  AND e.at >= ifs.first_at + make_interval(days => $10::int)
                  AND e.at <  ifs.first_at + make_interval(days => $11::int)
                  {FILTER_CORE}
                  {FILTER_MODE}
            ) AS returned
            FROM install_first_seen ifs
            WHERE ifs.first_at >= to_timestamp($12::bigint)
              AND ifs.first_at <= to_timestamp($13::bigint)
              AND (cardinality($7::text[]) = 0 OR NOT (ifs.install = ANY($7::text[])))
              AND EXISTS (
                  SELECT 1 FROM events e
                  WHERE e.install = ifs.install
                    {FILTER_CORE}
                    {FILTER_MODE}
              )
        ) s
        "#
    );
    let row = within_db(
        bind_filters(query_sql(sql), from, to, filter, excl)
            .bind(horizon_days as i32)
            .bind(return_end_days as i32)
            .bind(lookback)
            .bind(eligible_until)
            .fetch_one(pool),
    )
    .await?;
    Ok(rate(i64_col(&row, "returned"), i64_col(&row, "eligible")))
}

async fn fps_kpis(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
    from: i64,
    to: i64,
) -> Result<(Option<f64>, Option<f64>), String> {
    let sql = with_matches(
        r#"
        , player_fps AS (
            SELECT
                install,
                session,
                num,
                percentile_cont(0.5) WITHIN GROUP (ORDER BY fps)::float8 AS median_fps
            FROM (
                SELECT
                    install,
                    session,
                    num,
                    NULLIF(data->>'fps', '')::float8 AS fps
                FROM match_src
                WHERE kind IN ('match_progress', 'match_end')
                  AND COALESCE(NULLIF(data->>'fps', '')::float8, 0) > 0
            ) s
            GROUP BY install, session, num
        ),
        match_fps AS (
            SELECT
                wm.match_key,
                AVG(pf.median_fps)::float8 AS median_fps
            FROM windowed_matches wm
            JOIN player_fps pf
              ON pf.install = wm.install
             AND pf.session = wm.session
             AND pf.num = wm.num
            GROUP BY wm.match_key
        )
        SELECT
            percentile_cont(0.5) WITHIN GROUP (ORDER BY median_fps)::float8 AS median_fps,
            (
                COUNT(*) FILTER (WHERE median_fps < 30.0)::float8 * 100.0
                / NULLIF(COUNT(*), 0)::float8
            )::float8 AS slow_fps_pct
        FROM match_fps
        "#,
    );
    let row =
        within_db(bind_filters(query_sql(sql), from, to, filter, excl).fetch_one(pool)).await?;
    Ok((f64_opt(&row, "median_fps"), f64_opt(&row, "slow_fps_pct")))
}

async fn overview_by_day(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<Vec<OverviewDay>, String> {
    let sql = with_matches(&format!(
        r#"
        , days AS (
            SELECT generate_series(
                date_trunc('day', to_timestamp($1::bigint) AT TIME ZONE 'UTC'),
                date_trunc('day', to_timestamp($2::bigint) AT TIME ZONE 'UTC'),
                interval '1 day'
            ) AS day_utc
        ),
        event_days AS (
            SELECT
                date_trunc('day', e.at AT TIME ZONE 'UTC') AS day_utc,
                COUNT(DISTINCT e.install)::bigint AS players,
                COUNT(DISTINCT e.install) FILTER (
                    WHERE ifs.first_at >= date_trunc('day', e.at AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'
                      AND ifs.first_at <  date_trunc('day', e.at AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'
                                          + interval '1 day'
                )::bigint AS new_players,
                COUNT(DISTINCT (e.install, e.session))::bigint AS sessions
            FROM events e
            LEFT JOIN install_first_seen ifs ON ifs.install = e.install
            WHERE e.at >= to_timestamp($1::bigint)
              AND e.at <= to_timestamp($2::bigint)
              {FILTER_CORE}
              {FILTER_MODE}
            GROUP BY 1
        ),
        match_days AS (
            SELECT
                date_trunc(
                    'day',
                    COALESCE(started_at, activity_at) AT TIME ZONE 'UTC'
                ) AS day_utc,
                COUNT(*)::bigint AS matches,
                (COALESCE(SUM(max_played), 0)::float8 / 3600.0)::float8 AS hours
            FROM unique_matches
            GROUP BY 1
        )
        SELECT
            to_char(d.day_utc, 'YYYY-MM-DD') AS day,
            EXTRACT(EPOCH FROM (d.day_utc AT TIME ZONE 'UTC'))::bigint AS ts,
            COALESCE(ed.players, 0)::bigint AS players,
            COALESCE(ed.new_players, 0)::bigint AS new_players,
            COALESCE(ed.sessions, 0)::bigint AS sessions,
            COALESCE(md.matches, 0)::bigint AS matches,
            COALESCE(md.hours, 0)::float8 AS hours
        FROM days d
        LEFT JOIN event_days ed ON ed.day_utc = d.day_utc
        LEFT JOIN match_days md ON md.day_utc = d.day_utc
        ORDER BY d.day_utc ASC
        "#
    ));
    let rows = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_all(pool),
    )
    .await?;
    Ok(rows
        .iter()
        .map(|row| OverviewDay {
            day: str_col(row, "day"),
            ts: i64_col(row, "ts"),
            players: i64_col(row, "players"),
            new_players: i64_col(row, "new_players"),
            sessions: i64_col(row, "sessions"),
            matches: i64_col(row, "matches"),
            hours: round1(f64_opt(row, "hours").unwrap_or(0.0)),
            dau_7d_avg: 0.0,
        })
        .collect())
}

async fn version_markers(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<Vec<VersionMarker>, String> {
    let sql = format!(
        r#"
        SELECT
            version,
            to_char(MIN(at) AT TIME ZONE 'UTC', 'YYYY-MM-DD') AS first_day,
            EXTRACT(
                EPOCH FROM date_trunc('day', MIN(at) AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'
            )::bigint AS ts
        FROM events e
        WHERE e.at >= to_timestamp($1::bigint)
          AND e.at <= to_timestamp($2::bigint)
          AND e.version <> ''
          {FILTER_CORE}
          {FILTER_MODE}
        GROUP BY version
        ORDER BY MIN(at) ASC
        "#
    );
    let rows = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_all(pool),
    )
    .await?;
    Ok(rows
        .iter()
        .map(|row| VersionMarker {
            version: str_col(row, "version"),
            first_day: str_col(row, "first_day"),
            ts: i64_col(row, "ts"),
        })
        .collect())
}

async fn accounts_summary(pool: &PgPool) -> Result<(i64, i64), String> {
    match tokio::time::timeout(
        super::QUERY_TIMEOUT,
        sqlx::query(
            "SELECT COUNT(*)::bigint AS total, COUNT(email)::bigint AS signed_in FROM accounts",
        )
        .fetch_one(pool),
    )
    .await
    {
        Ok(Ok(row)) => Ok((i64_col(&row, "total"), i64_col(&row, "signed_in"))),
        Ok(Err(err)) if is_missing_table(&err) => Ok((0, 0)),
        Ok(Err(err)) => Err(err.to_string()),
        Err(_) => Err("the database took too long to answer".to_owned()),
    }
}

async fn emails_today(pool: &PgPool, now: i64) -> Result<i64, String> {
    match tokio::time::timeout(
        super::QUERY_TIMEOUT,
        sqlx::query(
            r#"
            SELECT COUNT(*)::bigint AS n
            FROM signin_codes
            WHERE created_at >= date_trunc('day', to_timestamp($1::bigint) AT TIME ZONE 'UTC')
                                  AT TIME ZONE 'UTC'
            "#,
        )
        .bind(now)
        .fetch_one(pool),
    )
    .await
    {
        Ok(Ok(row)) => Ok(i64_col(&row, "n")),
        Ok(Err(err)) if is_missing_table(&err) => Ok(0),
        Ok(Err(err)) => Err(err.to_string()),
        Err(_) => Err("the database took too long to answer".to_owned()),
    }
}

async fn client_error_count(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<i64, String> {
    let sql = format!(
        r#"
        SELECT COUNT(*)::bigint AS n
        FROM events e
        WHERE e.kind = 'client_error'
          AND COALESCE(e.data->>'source', '') NOT IN ('page', 'teardown')
          AND e.at >= to_timestamp($1::bigint)
          AND e.at <= to_timestamp($2::bigint)
          {FILTER_CORE}
          {FILTER_MODE}
        "#
    );
    let row = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_one(pool),
    )
    .await?;
    Ok(i64_col(&row, "n"))
}

// ---------------------------------------------------------------------------
// retention
// ---------------------------------------------------------------------------

pub async fn retention(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
    now: i64,
    tutorial_titles: &[(u8, &'static str)],
) -> Result<RetentionResponse, String> {
    let (
        stickiness,
        d1,
        d3,
        d7,
        d14,
        d30,
        cohorts,
        funnel,
        lobby_funnel,
        tutorial,
        match_survival,
        activity_heatmap,
    ) = tokio::try_join!(
        stickiness(pool, filter, excl),
        retention_horizon(pool, filter, excl, filter.from, filter.to, 1, 2),
        retention_horizon(pool, filter, excl, filter.from, filter.to, 3, 3),
        retention_horizon(pool, filter, excl, filter.from, filter.to, 7, 7),
        retention_horizon(pool, filter, excl, filter.from, filter.to, 14, 7),
        retention_horizon(pool, filter, excl, filter.from, filter.to, 30, 7),
        cohorts(pool, filter, excl, now),
        funnel(pool, filter, excl),
        lobby_funnel(pool, filter, excl),
        tutorial_funnel(pool, filter, excl, tutorial_titles),
        match_survival(pool, filter, excl),
        activity_heatmap(pool, filter, excl),
    )?;

    Ok(RetentionResponse {
        generated_at: now,
        cached: false,
        stickiness,
        headline: RetentionHeadline {
            d1,
            d3,
            d7,
            d14,
            d30,
        },
        cohorts,
        funnel,
        lobby_funnel,
        tutorial,
        match_survival,
        activity_heatmap,
    })
}

async fn stickiness(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<Stickiness, String> {
    let sql = format!(
        r#"
        SELECT
            COUNT(DISTINCT e.install) FILTER (
                WHERE e.at >= to_timestamp(($2::bigint) - 86400)
            )::bigint AS dau,
            COUNT(DISTINCT e.install) FILTER (
                WHERE e.at >= to_timestamp(($2::bigint) - 7 * 86400)
            )::bigint AS wau,
            COUNT(DISTINCT e.install) FILTER (
                WHERE e.at >= to_timestamp(($2::bigint) - 30 * 86400)
            )::bigint AS mau
        FROM events e
        WHERE e.at >= to_timestamp(($2::bigint) - 30 * 86400)
          AND e.at <= to_timestamp($2::bigint)
          {FILTER_CORE}
          {FILTER_MODE}
        "#
    );
    let row = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_one(pool),
    )
    .await?;
    let dau = i64_col(&row, "dau");
    let wau = i64_col(&row, "wau");
    let mau = i64_col(&row, "mau");
    Ok(Stickiness {
        dau,
        wau,
        mau,
        dau_wau_pct: pct(dau, wau),
        dau_mau_pct: pct(dau, mau),
    })
}

async fn cohorts(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
    now: i64,
) -> Result<Vec<CohortRow>, String> {
    let weekly = filter.days > 31;
    let trunc = if weekly { "week" } else { "day" };
    let sql = format!(
        r#"
        SELECT
            to_char(bucket, 'YYYY-MM-DD') AS cohort,
            EXTRACT(EPOCH FROM (bucket AT TIME ZONE 'UTC'))::bigint AS cohort_start,
            COUNT(*)::bigint AS size,
            COUNT(*) FILTER (WHERE d1)::bigint AS d1_n,
            COUNT(*) FILTER (WHERE d3)::bigint AS d3_n,
            COUNT(*) FILTER (WHERE d7)::bigint AS d7_n,
            COUNT(*) FILTER (WHERE d14)::bigint AS d14_n,
            COUNT(*) FILTER (WHERE d30)::bigint AS d30_n
        FROM (
            SELECT
                date_trunc('{trunc}', ifs.first_at AT TIME ZONE 'UTC') AS bucket,
                EXISTS (
                    SELECT 1 FROM events e
                    WHERE e.install = ifs.install
                      AND e.at >= ifs.first_at + interval '1 day'
                      AND e.at <  ifs.first_at + interval '3 days'
                      {FILTER_CORE} {FILTER_MODE}
                ) AS d1,
                EXISTS (
                    SELECT 1 FROM events e
                    WHERE e.install = ifs.install
                      AND e.at >= ifs.first_at + interval '3 days'
                      AND e.at <  ifs.first_at + interval '6 days'
                      {FILTER_CORE} {FILTER_MODE}
                ) AS d3,
                EXISTS (
                    SELECT 1 FROM events e
                    WHERE e.install = ifs.install
                      AND e.at >= ifs.first_at + interval '7 days'
                      AND e.at <  ifs.first_at + interval '14 days'
                      {FILTER_CORE} {FILTER_MODE}
                ) AS d7,
                EXISTS (
                    SELECT 1 FROM events e
                    WHERE e.install = ifs.install
                      AND e.at >= ifs.first_at + interval '14 days'
                      AND e.at <  ifs.first_at + interval '21 days'
                      {FILTER_CORE} {FILTER_MODE}
                ) AS d14,
                EXISTS (
                    SELECT 1 FROM events e
                    WHERE e.install = ifs.install
                      AND e.at >= ifs.first_at + interval '30 days'
                      AND e.at <  ifs.first_at + interval '37 days'
                      {FILTER_CORE} {FILTER_MODE}
                ) AS d30
            FROM install_first_seen ifs
            WHERE ifs.first_at >= to_timestamp($1::bigint)
              AND ifs.first_at <= to_timestamp($2::bigint)
              AND (cardinality($7::text[]) = 0 OR NOT (ifs.install = ANY($7::text[])))
              AND EXISTS (
                  SELECT 1 FROM events e
                  WHERE e.install = ifs.install
                    {FILTER_CORE} {FILTER_MODE}
              )
        ) s
        GROUP BY bucket
        ORDER BY bucket DESC
        LIMIT 31
        "#
    );
    let rows = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_all(pool),
    )
    .await?;
    let horizon_end = |start: i64, days: i64| -> i64 {
        let width = if weekly { 7 * DAY } else { DAY };
        start + width + days * DAY
    };
    let mut out: Vec<CohortRow> = rows
        .iter()
        .map(|row| {
            let start = i64_col(row, "cohort_start");
            let size = i64_col(row, "size");
            let mature = |h: i64, n: i64| -> Option<f64> {
                if horizon_end(start, h) > now {
                    None
                } else {
                    pct(n, size)
                }
            };
            CohortRow {
                cohort: str_col(row, "cohort"),
                size,
                d1: mature(1, i64_col(row, "d1_n")),
                d3: mature(3, i64_col(row, "d3_n")),
                d7: mature(7, i64_col(row, "d7_n")),
                d14: mature(14, i64_col(row, "d14_n")),
                d30: mature(30, i64_col(row, "d30_n")),
            }
        })
        .collect();
    out.reverse();
    Ok(out)
}

async fn funnel(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<Vec<FunnelStep>, String> {
    let sql = with_matches(&format!(
        r#"
        SELECT
            (SELECT COUNT(DISTINCT e.install)::bigint
             FROM events e
             WHERE e.at >= to_timestamp($1::bigint)
               AND e.at <= to_timestamp($2::bigint)
               {FILTER_CORE} {FILTER_MODE}
            ) AS launched,
            COUNT(DISTINCT install) FILTER (WHERE mode IS NOT NULL)::bigint AS started,
            COUNT(DISTINCT install) FILTER (WHERE max_played >= 300)::bigint AS played_5m,
            COUNT(DISTINCT install) FILTER (WHERE max_played >= 1200)::bigint AS played_20m,
            COUNT(DISTINCT install) FILTER (WHERE result IN ('won', 'lost', 'draw'))::bigint AS finished
        FROM windowed_matches
        "#
    ));
    let row = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_one(pool),
    )
    .await?;
    Ok(funnel_from(&[
        ("Launched", i64_col(&row, "launched")),
        ("Started a match", i64_col(&row, "started")),
        ("Played 5m+", i64_col(&row, "played_5m")),
        ("Played 20m+", i64_col(&row, "played_20m")),
        ("Finished a match", i64_col(&row, "finished")),
    ]))
}

async fn lobby_funnel(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<Vec<LobbyFunnelRow>, String> {
    let sql = format!(
        r#"
        SELECT
            COALESCE(data->>'action', '') AS action,
            COUNT(DISTINCT install)::bigint AS players,
            COUNT(*)::bigint AS events,
            CASE
                WHEN COUNT(*) FILTER (
                    WHERE COALESCE(data->>'action', '') = 'open_screen'
                       OR data ? 'public_lobbies'
                ) = 0 THEN NULL
                ELSE (
                    COUNT(*) FILTER (
                        WHERE COALESCE(NULLIF(data->>'public_lobbies', '')::int, 0) = 0
                    )::float8 * 100.0 / NULLIF(COUNT(*), 0)::float8
                )::float8
            END AS empty_lobby_pct
        FROM events e
        WHERE e.kind = 'lobby'
          AND e.at >= to_timestamp($1::bigint)
          AND e.at <= to_timestamp($2::bigint)
          {FILTER_CORE}
          {FILTER_MODE}
        GROUP BY 1
        ORDER BY CASE COALESCE(data->>'action', '')
            WHEN 'open_screen' THEN 0
            WHEN 'create' THEN 1
            WHEN 'join' THEN 2
            WHEN 'join_failed' THEN 3
            WHEN 'leave_before_start' THEN 4
            WHEN 'disconnect' THEN 5
            ELSE 6
        END,
        1
        "#
    );
    let rows = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_all(pool),
    )
    .await?;
    Ok(rows
        .iter()
        .map(|row| LobbyFunnelRow {
            action: str_col(row, "action"),
            players: i64_col(row, "players"),
            events: i64_col(row, "events"),
            empty_lobby_pct: f64_opt(row, "empty_lobby_pct").map(round1),
        })
        .collect())
}

async fn tutorial_funnel(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
    tutorial_titles: &[(u8, &'static str)],
) -> Result<TutorialFunnel, String> {
    let started_sql = format!(
        r#"
        SELECT COUNT(DISTINCT e.install)::bigint AS n
        FROM events e
        WHERE e.kind = 'match_start'
          AND e.data->>'mode' = 'tutorial'
          AND e.at >= to_timestamp($1::bigint)
          AND e.at <= to_timestamp($2::bigint)
          {FILTER_CORE}
          {FILTER_MODE}
        "#
    );
    let started_row = within_db(
        bind_filters(query_sql(started_sql), filter.from, filter.to, filter, excl).fetch_one(pool),
    )
    .await?;
    let started = i64_col(&started_row, "n");

    if tutorial_titles.is_empty() {
        return Ok(TutorialFunnel {
            started,
            steps: Vec::new(),
        });
    }

    // A report says its step and every one before it are done, except the
    // `skipped` ones before the part of the tutorial its match started from.
    let steps: Vec<i32> = tutorial_titles.iter().map(|(s, _)| i32::from(*s)).collect();
    let reach_sql = format!(
        r#"
        SELECT
            step_n::int AS step,
            COUNT(DISTINCT e.install)::bigint AS players
        FROM unnest($10::int[]) AS step_n
        LEFT JOIN events e
          ON e.kind = 'tutorial_step'
         AND COALESCE(NULLIF(e.data->>'step', '')::int, 0) >= step_n
         AND COALESCE(NULLIF(e.data->>'skipped', '')::int, 0) < step_n
         AND e.at >= to_timestamp($1::bigint)
         AND e.at <= to_timestamp($2::bigint)
         {FILTER_CORE}
         {FILTER_MODE}
        GROUP BY step_n
        "#
    );
    let rows = within_db(
        bind_filters(query_sql(reach_sql), filter.from, filter.to, filter, excl)
            .bind(&steps)
            .fetch_all(pool),
    )
    .await?;
    let mut reached: HashMap<u8, i64> = HashMap::new();
    for row in &rows {
        let step = row.try_get::<i32, _>("step").unwrap_or(0);
        if (1..=255).contains(&step) {
            reached.insert(step as u8, i64_col(row, "players"));
        }
    }

    let mut prev_players = started;
    let mut out = Vec::with_capacity(tutorial_titles.len());
    for (idx, (step, title)) in tutorial_titles.iter().enumerate() {
        let players = reached.get(step).copied().unwrap_or(0);
        let drop_from = if idx == 0 { started } else { prev_players };
        out.push(TutorialStepRow {
            step: *step,
            title: (*title).to_owned(),
            players,
            pct_of_started: pct(players, started),
            drop_from_prev_pct: drop_from_prev(drop_from, players),
        });
        prev_players = players;
    }
    Ok(TutorialFunnel {
        started,
        steps: out,
    })
}

async fn match_survival(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<Vec<SurvivalBucket>, String> {
    let sql = with_matches(
        r#"
        SELECT
            COUNT(*)::bigint AS total,
            COUNT(*) FILTER (WHERE max_played < 60)::bigint AS lt_1m,
            COUNT(*) FILTER (WHERE max_played >= 60)::bigint AS gte_1m,
            COUNT(*) FILTER (WHERE max_played >= 180)::bigint AS gte_3m,
            COUNT(*) FILTER (WHERE max_played >= 300)::bigint AS gte_5m,
            COUNT(*) FILTER (WHERE max_played >= 600)::bigint AS gte_10m,
            COUNT(*) FILTER (WHERE max_played >= 1200)::bigint AS gte_20m,
            COUNT(*) FILTER (WHERE max_played >= 1800)::bigint AS gte_30m,
            COUNT(*) FILTER (WHERE max_played >= 3600)::bigint AS gte_60m
        FROM unique_matches
        "#,
    );
    let row = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_one(pool),
    )
    .await?;
    let total = i64_col(&row, "total");
    if total <= 0 {
        return Ok(Vec::new());
    }
    let bucket = |name: &str, min_seconds: i32, matches: i64| SurvivalBucket {
        bucket: name.to_owned(),
        min_seconds,
        matches,
        pct: pct(matches, total).unwrap_or(0.0),
    };
    Ok(vec![
        bucket("< 1m", 0, i64_col(&row, "lt_1m")),
        bucket("1m+", 60, i64_col(&row, "gte_1m")),
        bucket("3m+", 180, i64_col(&row, "gte_3m")),
        bucket("5m+", 300, i64_col(&row, "gte_5m")),
        bucket("10m+", 600, i64_col(&row, "gte_10m")),
        bucket("20m+", 1200, i64_col(&row, "gte_20m")),
        bucket("30m+", 1800, i64_col(&row, "gte_30m")),
        bucket("60m+", 3600, i64_col(&row, "gte_60m")),
    ])
}

async fn activity_heatmap(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<Vec<HeatmapCell>, String> {
    let sql = format!(
        r#"
        SELECT
            EXTRACT(DOW FROM at AT TIME ZONE 'UTC')::int AS dow,
            EXTRACT(HOUR FROM at AT TIME ZONE 'UTC')::int AS hour,
            COUNT(DISTINCT install)::bigint AS players,
            COUNT(*) FILTER (WHERE kind = 'match_start')::bigint AS matches
        FROM events e
        WHERE e.at >= to_timestamp($1::bigint)
          AND e.at <= to_timestamp($2::bigint)
          {FILTER_CORE}
          {FILTER_MODE}
        GROUP BY 1, 2
        ORDER BY 1, 2
        "#
    );
    let rows = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_all(pool),
    )
    .await?;
    Ok(rows
        .iter()
        .map(|row| HeatmapCell {
            dow: row.try_get::<i32, _>("dow").unwrap_or(0),
            hour: row.try_get::<i32, _>("hour").unwrap_or(0),
            players: i64_col(row, "players"),
            matches: i64_col(row, "matches"),
        })
        .collect())
}

// ---------------------------------------------------------------------------
// gameplay
// ---------------------------------------------------------------------------

pub async fn gameplay(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
    age_names: &HashMap<u8, String>,
) -> Result<GameplayResponse, String> {
    let sql = with_matches(&format!(
        r#"
        , failures AS (
            SELECT DISTINCT e.install, e.session, (e.data->>'number')::bigint AS num, TRUE AS fatal
            FROM events e
            WHERE e.kind = 'client_error'
              AND e.at BETWEEN to_timestamp($1::bigint) AND to_timestamp($2::bigint)
              AND e.data->>'source' IN ('panic', 'fatal', 'graphics')
              AND e.data->>'number' IS NOT NULL
              {FILTER_CORE}
        ), counters AS (
            -- Samples are cumulative and may be delivered more than once,
            -- in any order. Take each counter's maximum for this player.
            SELECT install, session, num, building, outcome, MAX(n::int) AS attempts
            FROM match_src
            CROSS JOIN LATERAL jsonb_each((data->'interactions') - 'skipped_tutorial') AS groups(building, counts)
            CROSS JOIN LATERAL jsonb_each_text(counts) AS values_by_outcome(outcome, n)
            WHERE data ? 'interactions'
            GROUP BY install, session, num, building, outcome
        ), placements AS (
            SELECT install, session, num,
                   jsonb_agg(jsonb_build_array(building, outcome, attempts))::text AS clicks
            FROM counters GROUP BY install, session, num
        )
        SELECT
            install,
            match_key,
            started_in_window,
            exit_action,
            skipped_tutorial,
            COALESCE(fatal, FALSE) AS fatal,
            clicks,
            COALESCE(mode, '') AS mode,
            COALESCE(map, '') AS map,
            COALESCE(opening, '') AS opening,
            COALESCE(difficulty, '') AS difficulty,
            COALESCE(victory, '') AS victory,
            setup_rules,
            observed,
            classic_win,
            COALESCE(empire, '') AS empire,
            COALESCE(leader, '') AS leader,
            opponents,
            humans,
            requirements,
            goals,
            quick_battle,
            console,
            resigned,
            result,
            max_played,
            max_age
        FROM windowed_matches
        LEFT JOIN failures USING (install, session, num)
        LEFT JOIN placements USING (install, session, num)
        "#,
    ));
    let rows = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_all(pool),
    )
    .await?;

    let mut modes: HashMap<String, TallyAcc> = HashMap::new();
    let mut maps: HashMap<String, TallyAcc> = HashMap::new();
    let mut openings: HashMap<String, TallyAcc> = HashMap::new();
    let mut difficulties: HashMap<String, TallyAcc> = HashMap::new();
    let mut victories: HashMap<String, TallyAcc> = HashMap::new();
    let mut opponents: HashMap<String, TallyAcc> = HashMap::new();
    let mut humans: HashMap<String, TallyAcc> = HashMap::new();
    let mut empires: HashMap<String, TallyAcc> = HashMap::new();
    let mut leaders: HashMap<String, TallyAcc> = HashMap::new();
    let mut empire_leaders: HashMap<(String, String), TallyAcc> = HashMap::new();
    let mut seen_modes: HashSet<String> = HashSet::new();
    let mut seen_rest: HashSet<String> = HashSet::new();
    let mut rules = RulesBreakdown::default();
    let mut age_counts: HashMap<u8, i64> = HashMap::new();
    let mut aged_matches: i64 = 0;
    let mut rules_seen: HashSet<String> = HashSet::new();
    let mut age_seen: HashSet<String> = HashSet::new();

    for row in &rows {
        let match_key = str_col(row, "match_key");
        let mode = str_col(row, "mode");
        let result = row.try_get::<Option<String>, _>("result").ok().flatten();
        let result_ref = result.as_deref();
        let played = row.try_get::<i32, _>("max_played").unwrap_or(0);
        let resigned = bool_col(row, "resigned");
        let tutorial = mode == "tutorial";

        if seen_modes.insert(match_key.clone()) {
            modes
                .entry(empty_key(&mode))
                .or_default()
                .add(result_ref, played, resigned);
        }

        if !tutorial && seen_rest.insert(match_key.clone()) {
            maps.entry(empty_key(&str_col(row, "map")))
                .or_default()
                .add(result_ref, played, resigned);
            openings
                .entry(empty_key(&str_col(row, "opening")))
                .or_default()
                .add(result_ref, played, resigned);
            difficulties
                .entry(empty_key(&str_col(row, "difficulty")))
                .or_default()
                .add(result_ref, played, resigned);
            victories
                .entry(empty_key(&str_col(row, "victory")))
                .or_default()
                .add(result_ref, played, resigned);
            opponents
                .entry(row.try_get::<i32, _>("opponents").unwrap_or(0).to_string())
                .or_default()
                .add(result_ref, played, resigned);
            humans
                .entry(row.try_get::<i32, _>("humans").unwrap_or(0).to_string())
                .or_default()
                .add(result_ref, played, resigned);
        }

        if !tutorial {
            let empire = empty_key(&str_col(row, "empire"));
            let leader = empty_key(&str_col(row, "leader"));
            empires
                .entry(empire.clone())
                .or_default()
                .add(result_ref, played, resigned);
            leaders
                .entry(leader.clone())
                .or_default()
                .add(result_ref, played, resigned);
            empire_leaders
                .entry((empire, leader))
                .or_default()
                .add(result_ref, played, resigned);
        }

        if !tutorial && rules_seen.insert(match_key.clone()) {
            if !mode.is_empty() {
                if bool_col(row, "requirements") {
                    rules.requirements_on += 1;
                } else {
                    rules.requirements_off += 1;
                }
                if bool_col(row, "goals") {
                    rules.goals_on += 1;
                } else {
                    rules.goals_off += 1;
                }
                if matches!(mode.as_str(), "skirmish" | "multiplayer") {
                    if bool_col(row, "quick_battle") {
                        rules.quick_battle += 1;
                    } else {
                        rules.custom_setup += 1;
                    }
                }
            }
            if bool_col(row, "console") {
                rules.console_used += 1;
            }
        }

        if !tutorial && age_seen.insert(match_key) {
            let age = row.try_get::<i32, _>("max_age").unwrap_or(0);
            if age > 0 {
                aged_matches += 1;
                let age = u8::try_from(age).unwrap_or(u8::MAX);
                *age_counts.entry(age).or_default() += 1;
            }
        }
    }

    let mut empire_leader_rows: Vec<EmpireLeaderRow> = empire_leaders
        .into_iter()
        .map(|((empire, leader), acc)| {
            let started = acc.started;
            let won = acc.won;
            let lost = acc.lost;
            EmpireLeaderRow {
                empire,
                leader,
                started,
                won,
                lost,
                win_rate_pct: pct(won, won + lost),
                median_minutes: median_minutes(acc.minutes),
            }
        })
        .collect();
    empire_leader_rows.sort_by(|a, b| {
        b.started
            .cmp(&a.started)
            .then(a.empire.cmp(&b.empire))
            .then(a.leader.cmp(&b.leader))
    });

    let mut ages: Vec<AgeRow> = age_counts
        .into_iter()
        .map(|(age, matches)| AgeRow {
            name: age_names
                .get(&age)
                .cloned()
                .unwrap_or_else(|| format!("Age {age}")),
            pct: pct(matches, aged_matches).unwrap_or(0.0),
            age,
            matches,
        })
        .collect();
    ages.sort_by_key(|a| a.age);

    let (campaign, campaign_discovery, authoritative_pvp, authoritative_pve, authoritative_endings) =
        tokio::try_join!(
            campaign_actions(pool, filter, excl),
            campaign_discovery(pool, filter, excl),
            authoritative_balance(pool, filter, excl, true),
            authoritative_balance(pool, filter, excl, false),
            authoritative_endings(pool, filter, excl),
        )?;

    Ok(GameplayResponse {
        generated_at: crate::unix_now(),
        cached: false,
        modes: finish_tallies(modes, false),
        maps: finish_tallies(maps, false),
        openings: finish_tallies(openings, false),
        difficulties: finish_tallies(difficulties, false),
        victories: finish_tallies(victories, false),
        opponents: finish_tallies(opponents, true),
        humans: finish_tallies(humans, true),
        empires: finish_tallies(empires, false),
        leaders: finish_tallies(leaders, false),
        empire_leaders: empire_leader_rows,
        rules,
        activity: super::gameplay::activity(&rows),
        drop_off: super::gameplay::drop_off(&rows)?,
        campaign,
        campaign_discovery,
        ages,
        authoritative_pvp,
        authoritative_pve,
        authoritative_endings,
    })
}

// Reach among installations, independent of event order, session or campaign.
// Include a launch even without any play. In campaign-only mode the base is
// map reporters. Never promote an older report because the same install later
// launched an updated build, or infer setup or an order from a battle.
async fn campaign_discovery(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<super::CampaignDiscovery, String> {
    let sql = format!(
        r#"
        WITH reports AS (
            SELECT e.install, e.data->>'action' AS action,
                   e.data->>'campaign_discovery' = 'true' AS supported
            FROM events e
            WHERE e.at BETWEEN to_timestamp($1::bigint) AND to_timestamp($2::bigint)
              AND ((e.kind = 'launch' AND $6::text IS NULL)
                   OR (e.kind = 'campaign' AND ($6 IS NULL OR $6 = 'campaign')))
              {FILTER_CORE}
        )
        SELECT COUNT(DISTINCT install) AS reporting,
               COUNT(DISTINCT install) FILTER (WHERE supported) AS supported,
               COUNT(DISTINCT install) FILTER (WHERE supported AND action = 'setup') AS setup,
               COUNT(DISTINCT install) FILTER (WHERE supported AND action IN ('historical', 'shuffled')) AS started,
               COUNT(DISTINCT install) FILTER (WHERE supported AND action = 'resumed') AS resumed,
               COUNT(DISTINCT install) FILTER (WHERE supported AND action = 'first_order') AS first_order,
               COUNT(DISTINCT install) FILTER (WHERE supported AND action = 'first_order_after_resume') AS first_order_after_resume
        FROM reports
        "#
    );
    let row = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_one(pool),
    )
    .await?;
    Ok(super::CampaignDiscovery {
        reporting: i64_col(&row, "reporting"),
        supported: i64_col(&row, "supported"),
        setup: i64_col(&row, "setup"),
        started: i64_col(&row, "started"),
        resumed: i64_col(&row, "resumed"),
        first_order: i64_col(&row, "first_order"),
        first_order_after_resume: i64_col(&row, "first_order_after_resume"),
    })
}

// A campaign may have no battles in this window. Its strategic actions
// belong to campaign mode even in sessions that also played a skirmish.
async fn campaign_actions(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<Vec<super::CampaignStat>, String> {
    let sql = format!(
        r#"
        SELECT data->>'action' AS action, COUNT(*) AS events,
               COUNT(DISTINCT install) AS installs,
               percentile_cont(0.5) WITHIN GROUP (ORDER BY (data->>'turn')::float8) AS median_turn
        FROM events e
        WHERE kind = 'campaign'
          AND data->>'action' NOT IN ('setup', 'first_order', 'first_order_after_resume')
          AND e.at BETWEEN to_timestamp($1::bigint) AND to_timestamp($2::bigint)
          AND ($6::text IS NULL OR $6 = 'campaign')
          {FILTER_CORE}
        GROUP BY 1 ORDER BY 1
    "#
    );
    let rows = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_all(pool),
    )
    .await?;
    Ok(rows
        .iter()
        .map(|row| super::CampaignStat {
            action: str_col(row, "action"),
            events: i64_col(row, "events"),
            installs: i64_col(row, "installs"),
            median_turn: f64_opt(row, "median_turn"),
        })
        .collect())
}

async fn authoritative_balance(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
    pvp: bool,
) -> Result<Vec<AuthBalanceRow>, String> {
    let kind_pred = if pvp {
        "m.kind = 'multiplayer' AND m.humans >= 2"
    } else {
        "m.kind = 'single' OR m.humans = 1"
    };
    let sql = format!(
        r#"
        SELECT
            COALESCE(p.empire, '') AS empire,
            COALESCE(p.leader, '') AS leader,
            COUNT(*)::bigint AS matches,
            COUNT(*) FILTER (WHERE p.outcome = 'won')::bigint AS wins,
            COUNT(*) FILTER (WHERE p.outcome = 'defeated')::bigint AS defeats,
            COUNT(*) FILTER (WHERE p.resigned)::bigint AS resigned,
            COUNT(*) FILTER (WHERE p.outcome = 'left')::bigint AS left_n,
            AVG(m.seconds::float8 / 60.0)::float8 AS avg_minutes,
            AVG(p.age::float8)::float8 AS avg_age,
            AVG(p.population::float8)::float8 AS avg_population,
            AVG(p.army::float8)::float8 AS avg_army,
            AVG(p.land::float8)::float8 AS avg_land,
            AVG(p.income::float8)::float8 AS avg_income,
            AVG(p.wonders::float8)::float8 AS avg_wonders,
            AVG(p.goals::float8)::float8 AS avg_goals,
            AVG(p.loot::float8)::float8 AS avg_loot
        FROM matches m
        JOIN match_players p ON p.match_id = m.id
        WHERE m.started_at >= to_timestamp($1::bigint)
          AND m.started_at <= to_timestamp($2::bigint)
          AND NOT m.console_used
          AND p.human
          AND ({kind_pred})
          AND ($4::text IS NULL OR m.game_version = $4)
          AND (cardinality($10::text[]) = 0
               OR p.account_id IS NULL
               OR NOT (p.account_id::text = ANY($10::text[])))
        GROUP BY p.empire, p.leader
        ORDER BY matches DESC, empire, leader
        "#
    );
    let account_ids = excl_slice(filter, &excl.account_ids);
    match tokio::time::timeout(
        super::QUERY_TIMEOUT,
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl)
            .bind(account_ids)
            .fetch_all(pool),
    )
    .await
    {
        Ok(Ok(rows)) => Ok(rows.iter().map(auth_row_from).collect()),
        Ok(Err(err)) if is_missing_table(&err) => Ok(Vec::new()),
        Ok(Err(err)) => Err(err.to_string()),
        Err(_) => Err("the database took too long to answer".to_owned()),
    }
}

async fn authoritative_endings(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<Vec<AuthEndingRow>, String> {
    let sql = r#"
        SELECT
            m.kind,
            m.ending,
            COUNT(*)::bigint AS matches
        FROM matches m
        WHERE m.started_at >= to_timestamp($1::bigint)
          AND m.started_at <= to_timestamp($2::bigint)
          AND ($4::text IS NULL OR m.game_version = $4)
        GROUP BY m.kind, m.ending
        ORDER BY matches DESC, m.kind, m.ending
    "#;
    match tokio::time::timeout(
        super::QUERY_TIMEOUT,
        bind_filters(sqlx::query(sql), filter.from, filter.to, filter, excl).fetch_all(pool),
    )
    .await
    {
        Ok(Ok(rows)) => Ok(rows
            .iter()
            .map(|row| AuthEndingRow {
                kind: str_col(row, "kind"),
                ending: str_col(row, "ending"),
                matches: i64_col(row, "matches"),
            })
            .collect()),
        Ok(Err(err)) if is_missing_table(&err) => Ok(Vec::new()),
        Ok(Err(err)) => Err(err.to_string()),
        Err(_) => Err("the database took too long to answer".to_owned()),
    }
}

// ---------------------------------------------------------------------------
// performance
// ---------------------------------------------------------------------------

pub async fn performance(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
    age_names: &HashMap<u8, String>,
) -> Result<PerformanceResponse, String> {
    let (
        fps_rows,
        (audience, countries, languages),
        attribution,
        client_errors_summary,
        client_errors_recent,
    ) = tokio::try_join!(
        fps_groups(pool, filter, excl),
        audience(pool, filter, excl),
        attribution(pool, filter, excl),
        client_errors_summary(pool, filter, excl),
        client_errors_recent(pool, filter, excl),
    )?;

    let mut by_platform = Vec::new();
    let mut by_agent = Vec::new();
    let mut by_version = Vec::new();
    let mut by_age = Vec::new();
    let mut by_gpu = Vec::new();
    let mut by_render_scale = Vec::new();

    for row in &fps_rows {
        let slice = str_col(row, "slice");
        let key = str_col(row, "key");
        match slice.as_str() {
            "platform" => {
                let label = key.clone();
                by_platform.push(fps_group_from_row(row, label));
            }
            "agent" => {
                let label = pretty_agent(&key);
                by_agent.push(fps_group_from_row(row, label));
            }
            "version" => {
                let label = key.clone();
                by_version.push(fps_group_from_row(row, label));
            }
            "age" => {
                let age = key.parse::<u8>().unwrap_or(0);
                let label = age_names
                    .get(&age)
                    .cloned()
                    .unwrap_or_else(|| format!("Age {age}"));
                by_age.push(fps_group_from_row(row, label));
            }
            "gpu" => {
                let label = key.clone();
                by_gpu.push(fps_group_from_row(row, label));
            }
            "render_scale" => {
                let label = key.clone();
                by_render_scale.push(fps_group_from_row(row, label));
            }
            _ => {}
        }
    }

    by_platform.sort_by(|a, b| b.players.cmp(&a.players).then(a.key.cmp(&b.key)));
    by_agent.sort_by(|a, b| b.players.cmp(&a.players).then(a.key.cmp(&b.key)));
    by_version.sort_by(|a, b| b.players.cmp(&a.players).then(a.key.cmp(&b.key)));
    by_age.sort_by(|a, b| {
        let aa = a.key.parse::<u8>().unwrap_or(0);
        let bb = b.key.parse::<u8>().unwrap_or(0);
        aa.cmp(&bb)
    });
    by_gpu.sort_by(|a, b| b.players.cmp(&a.players).then(a.key.cmp(&b.key)));
    by_gpu.truncate(30);
    by_render_scale.sort_by(|a, b| b.players.cmp(&a.players).then(a.key.cmp(&b.key)));

    Ok(PerformanceResponse {
        generated_at: crate::unix_now(),
        cached: false,
        by_platform,
        by_agent,
        by_version,
        by_age,
        by_gpu,
        by_render_scale,
        audience,
        countries,
        languages,
        attribution,
        client_errors_summary,
        client_errors_recent,
    })
}

fn fps_select(slice: &str, key_expr: &str, extra_where: &str) -> String {
    format!(
        r#"
        SELECT
            '{slice}' AS slice,
            {key_expr} AS key,
            COUNT(DISTINCT install)::bigint AS players,
            COUNT(DISTINCT (install, session))::bigint AS sessions,
            COUNT(*) FILTER (WHERE median_fps IS NOT NULL)::bigint AS matches_with_fps,
            percentile_cont(0.10) WITHIN GROUP (ORDER BY median_fps)::float8 AS p10,
            percentile_cont(0.25) WITHIN GROUP (ORDER BY median_fps)::float8 AS p25,
            percentile_cont(0.50) WITHIN GROUP (ORDER BY median_fps)::float8 AS p50,
            percentile_cont(0.90) WITHIN GROUP (ORDER BY median_fps)::float8 AS p90,
            (
                COUNT(*) FILTER (WHERE median_fps < 30.0)::float8 * 100.0
                / NULLIF(COUNT(*) FILTER (WHERE median_fps IS NOT NULL), 0)::float8
            )::float8 AS slow_pct
        FROM match_fps_rows
        WHERE TRUE {extra_where}
        GROUP BY 1, 2
        "#
    )
}

async fn fps_groups(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<Vec<PgRow>, String> {
    let sql = with_matches(&format!(
        r#"
        , player_fps AS (
            SELECT
                install,
                session,
                num,
                percentile_cont(0.5) WITHIN GROUP (ORDER BY fps)::float8 AS median_fps
            FROM (
                SELECT
                    install,
                    session,
                    num,
                    NULLIF(data->>'fps', '')::float8 AS fps
                FROM match_src
                WHERE kind IN ('match_progress', 'match_end')
                  AND COALESCE(NULLIF(data->>'fps', '')::float8, 0) > 0
            ) s
            GROUP BY install, session, num
        ),
        launch AS (
            SELECT DISTINCT ON (e.install, e.session)
                e.install,
                e.session,
                COALESCE(e.data->>'gpu', '') AS gpu,
                COALESCE(e.data->>'render_scale', '') AS render_scale
            FROM events e
            WHERE e.kind = 'launch'
              AND e.at >= to_timestamp(($1::bigint) - 86400)
              AND e.at <= to_timestamp($2::bigint)
              {FILTER_CORE}
            ORDER BY e.install, e.session, e.at ASC
        ),
        match_fps_rows AS (
            SELECT
                wm.install,
                wm.session,
                wm.platform,
                COALESCE(NULLIF(wm.agent, ''), wm.platform) AS agent,
                wm.version,
                wm.max_age,
                pf.median_fps,
                COALESCE(l.gpu, '') AS gpu,
                CASE
                    WHEN COALESCE(wm.render_scale_x100, 0) > 0
                        THEN to_char(wm.render_scale_x100::float8 / 100.0, 'FM990.00') || 'x'
                    WHEN COALESCE(l.render_scale, '') <> '' THEN l.render_scale
                    ELSE '(unknown)'
                END AS render_scale
            FROM windowed_matches wm
            LEFT JOIN player_fps pf
              ON pf.install = wm.install
             AND pf.session = wm.session
             AND pf.num = wm.num
            LEFT JOIN launch l
              ON l.install = wm.install
             AND l.session = wm.session
        )
        {platform}
        UNION ALL
        {agent}
        UNION ALL
        {version}
        UNION ALL
        {age}
        UNION ALL
        {gpu}
        UNION ALL
        {render}
        "#,
        platform = fps_select("platform", "platform", "AND COALESCE(platform, '') <> ''"),
        agent = fps_select("agent", "agent", ""),
        version = fps_select("version", "version", "AND COALESCE(version, '') <> ''"),
        age = fps_select("age", "max_age::text", "AND COALESCE(max_age, 0) > 0",),
        gpu = fps_select("gpu", "gpu", "AND COALESCE(gpu, '') <> ''"),
        render = fps_select("render_scale", "render_scale", ""),
    ));
    within_db(bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_all(pool))
        .await
}

/// Attribute each install once per dimension, after applying the dashboard
/// filters. An empty value is an explicit unknown bucket. SQL NULL marks a
/// dimension outside the current grouping set (both NULL for the grand total).
async fn audience(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<(AudienceMetrics, Vec<CountryRow>, Vec<LanguageRow>), String> {
    let sql = format!(
        r#"
        WITH reports AS (
            SELECT e.install, e.session, e.at, e.id, e.country, e.lang,
                CASE WHEN e.kind = 'match_start'
                          AND ($6::text IS NULL OR e.data->>'mode' = $6)
                     THEN e.data->>'number' END AS match_num
            FROM events e
            WHERE e.at >= to_timestamp($1::bigint)
              AND e.at <= LEAST(to_timestamp($2::bigint), now())
              {FILTER_CORE}
              {FILTER_MODE}
        ),
        installs AS (
            SELECT install, COUNT(DISTINCT session) AS sessions,
                COALESCE((array_agg(country ORDER BY at, id)
                    FILTER (WHERE country <> ''))[1], '') AS country,
                COALESCE((array_agg(lang ORDER BY at, id)
                    FILTER (WHERE lang <> ''))[1], '') AS lang
            FROM reports
            GROUP BY install
        ),
        starts AS (
            SELECT install, session, match_num, MIN(at) AS started
            FROM reports
            WHERE match_num IS NOT NULL
            GROUP BY install, session, match_num
        ),
        play AS (
            SELECT install, COUNT(*) AS matches,
                MIN(started) AS first_start, MAX(started) AS last_start
            FROM starts
            GROUP BY install
        ),
        totals AS (
            SELECT country, lang, COUNT(*) AS players,
                COALESCE(SUM(sessions), 0)::bigint AS sessions,
                COALESCE(SUM(matches), 0)::bigint AS matches,
                COUNT(fs.first_at) AS new_installs,
                COUNT(fs.first_at) FILTER (WHERE first_start IS NOT NULL) AS activated,
                COUNT(first_start) AS starters,
                COUNT(*) FILTER (WHERE first_start + interval '24 hours'
                    <= LEAST(to_timestamp($2::bigint), now())) AS return_eligible,
                COUNT(*) FILTER (WHERE last_start >= first_start + interval '24 hours') AS returned
            FROM installs
            LEFT JOIN play USING (install)
            LEFT JOIN install_first_seen fs
              ON fs.install = installs.install
             AND fs.first_at BETWEEN to_timestamp($1::bigint) AND to_timestamp($2::bigint)
            GROUP BY GROUPING SETS ((), (country), (lang))
        )
        SELECT * FROM totals WHERE lang IS NULL OR lang = ''
        UNION ALL
        (SELECT * FROM totals
         WHERE lang <> ''
           AND (players >= 5 OR ($3 IS NULL AND $4 IS NULL AND $5 IS NULL AND $6 IS NULL))
         ORDER BY players DESC, lang LIMIT 50)
        ORDER BY players DESC, country, lang
        "#
    );
    let rows = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_all(pool),
    )
    .await?;
    let mut summary = None;
    let mut countries = Vec::new();
    let mut languages = Vec::new();
    for row in rows {
        let players = i64_col(&row, "players");
        if let Some(lang) = row.get::<Option<String>, _>("lang") {
            // Language is a separate distribution, never crossed with country
            // or play outcomes. Suppress rare tags in filtered breakdowns.
            languages.push(LanguageRow { lang, players });
            continue;
        }
        let new_installs = i64_col(&row, "new_installs");
        let activated = i64_col(&row, "activated");
        let return_eligible = i64_col(&row, "return_eligible");
        let returned = i64_col(&row, "returned");
        let metrics = AudienceMetrics {
            players,
            sessions: i64_col(&row, "sessions"),
            matches: i64_col(&row, "matches"),
            new_installs,
            activated,
            activation_pct: pct(activated, new_installs),
            starters: i64_col(&row, "starters"),
            return_eligible,
            returned,
            return_pct: pct(returned, return_eligible),
        };
        match row.get::<Option<String>, _>("country") {
            Some(country) => countries.push(CountryRow { country, metrics }),
            None => summary = Some(metrics),
        }
    }
    let summary = summary.ok_or("missing audience total")?;
    // Keep both the top-50 cut and the small filtered groups in the denominator.
    let other = summary.players - languages.iter().map(|row| row.players).sum::<i64>();
    if other > 0 {
        languages.push(LanguageRow {
            lang: "(other)".to_owned(),
            players: other,
        });
    }
    Ok((summary, countries, languages))
}

async fn attribution(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<Vec<AttributionRow>, String> {
    let sql = format!(
        r#"
        WITH active AS (
            SELECT DISTINCT e.install
            FROM events e
            WHERE e.at >= to_timestamp($1::bigint)
              AND e.at <= to_timestamp($2::bigint)
              {FILTER_CORE}
              {FILTER_MODE}
        ),
        first_launch AS (
            SELECT DISTINCT ON (e.install)
                e.install,
                COALESCE(e.data->>'referrer', '') AS referrer,
                COALESCE(e.data->>'utm_source', '') AS utm_source,
                COALESCE(e.data->>'utm_campaign', '') AS utm_campaign,
                e.at AS first_at
            FROM events e
            JOIN active a ON a.install = e.install
            WHERE e.kind = 'launch'
            ORDER BY e.install, e.at ASC
        )
        SELECT
            CASE
                WHEN referrer = '' AND utm_source = '' AND utm_campaign = '' THEN '(direct)'
                ELSE referrer
            END AS referrer,
            CASE
                WHEN referrer = '' AND utm_source = '' AND utm_campaign = '' THEN ''
                ELSE utm_source
            END AS utm_source,
            CASE
                WHEN referrer = '' AND utm_source = '' AND utm_campaign = '' THEN ''
                ELSE utm_campaign
            END AS utm_campaign,
            COUNT(*)::bigint AS players,
            COUNT(*) FILTER (
                WHERE EXISTS (
                    SELECT 1 FROM events m
                    WHERE m.install = fl.install AND m.kind = 'match_start'
                )
            )::bigint AS played_match,
            COUNT(*) FILTER (
                WHERE EXISTS (
                    SELECT 1 FROM events r
                    WHERE r.install = fl.install
                      AND r.at >= fl.first_at + interval '7 days'
                )
            )::bigint AS d7_returned
        FROM first_launch fl
        GROUP BY 1, 2, 3
        ORDER BY players DESC, referrer, utm_source, utm_campaign
        LIMIT 50
        "#
    );
    let rows = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_all(pool),
    )
    .await?;
    Ok(rows
        .iter()
        .map(|row| AttributionRow {
            referrer: str_col(row, "referrer"),
            utm_source: str_col(row, "utm_source"),
            utm_campaign: str_col(row, "utm_campaign"),
            players: i64_col(row, "players"),
            played_match: i64_col(row, "played_match"),
            d7_returned: i64_col(row, "d7_returned"),
        })
        .collect())
}

async fn client_errors_summary(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<Vec<ClientErrorSummaryRow>, String> {
    let sql = format!(
        r#"
        SELECT
            COALESCE(data->>'source', '') AS source,
            concat_ws(' · ', COALESCE(data->>'message', ''), data->>'site') AS message,
            COUNT(*)::bigint AS count,
            COUNT(DISTINCT install)::bigint AS players,
            EXTRACT(EPOCH FROM MAX(at))::bigint AS last_seen,
            COALESCE(array_agg(DISTINCT platform) FILTER (WHERE platform <> ''), ARRAY[]::text[]) AS platforms,
            COALESCE(array_agg(DISTINCT version) FILTER (WHERE version <> ''), ARRAY[]::text[]) AS versions
        FROM events e
        WHERE e.kind = 'client_error'
          AND e.at >= to_timestamp($1::bigint)
          AND e.at <= to_timestamp($2::bigint)
          {FILTER_CORE}
          {FILTER_MODE}
        GROUP BY 1, 2
        ORDER BY count DESC, source, message
        LIMIT 100
        "#
    );
    let rows = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_all(pool),
    )
    .await?;
    Ok(rows
        .iter()
        .map(|row| ClientErrorSummaryRow {
            source: str_col(row, "source"),
            message: str_col(row, "message"),
            count: i64_col(row, "count"),
            players: i64_col(row, "players"),
            last_seen: i64_col(row, "last_seen"),
            platforms: row
                .try_get::<Vec<String>, _>("platforms")
                .unwrap_or_default(),
            versions: row
                .try_get::<Vec<String>, _>("versions")
                .unwrap_or_default(),
        })
        .collect())
}

async fn client_errors_recent(
    pool: &PgPool,
    filter: &QueryFilter,
    excl: &ResolvedExclusions,
) -> Result<Vec<ClientErrorRecentRow>, String> {
    let sql = format!(
        r#"
        SELECT
            EXTRACT(EPOCH FROM at)::bigint AS at,
            COALESCE(data->>'source', '') AS source,
            concat_ws(' · ', COALESCE(data->>'message', ''), data->>'site') AS message,
            platform,
            agent,
            version,
            country,
            install
        FROM events e
        WHERE e.kind = 'client_error'
          AND e.at >= to_timestamp($1::bigint)
          AND e.at <= to_timestamp($2::bigint)
          {FILTER_CORE}
          {FILTER_MODE}
        ORDER BY at DESC, id DESC
        LIMIT 100
        "#
    );
    let rows = within_db(
        bind_filters(query_sql(sql), filter.from, filter.to, filter, excl).fetch_all(pool),
    )
    .await?;
    Ok(rows
        .iter()
        .map(|row| ClientErrorRecentRow {
            at: i64_col(row, "at"),
            source: str_col(row, "source"),
            message: str_col(row, "message"),
            platform: str_col(row, "platform"),
            agent: str_col(row, "agent"),
            version: str_col(row, "version"),
            country: str_col(row, "country"),
            install: str_col(row, "install"),
        })
        .collect())
}
