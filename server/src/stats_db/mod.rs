//! PostgreSQL-backed analytics and admin directory queries for `/stats/api/*`.
//!
//! Split across three files:
//! - `mod.rs`: shared response DTOs (matching `server/admin/src/lib/types.ts`),
//!   query filters, dev-exclusion resolution/CRUD, metadata & sample queries.
//! - `analytics.rs`: SQL aggregation for overview, retention, gameplay, and
//!   performance (fixing the 5 accuracy bugs and the 500k-row memory cliff).
//! - `records.rs`: admin directory & detail queries for matches, accounts, and
//!   sign-in audit logs.

pub mod analytics;
mod gameplay;
pub use gameplay::{CampaignDiscovery, CampaignStat, DropOff, GameplayActivity};
pub mod records;

use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::net::IpAddr;
use std::time::Duration;

use serde::Serialize;
use shared::figures::Timeline;
use sqlx::{PgPool, Row};

use crate::config::Config;
use crate::events;
use crate::stats::{self, DAY, DEFAULT_STRETCH};

pub use analytics::{gameplay, overview, performance, retention};
pub use records::{account_detail, accounts_list, match_detail, matches_list, signins};

/// Maximum time any single admin SQL query may run before giving up.
pub(crate) const QUERY_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) async fn within_db<T>(
    work: impl Future<Output = Result<T, sqlx::Error>>,
) -> Result<T, String> {
    match tokio::time::timeout(QUERY_TIMEOUT, work).await {
        Ok(Ok(val)) => Ok(val),
        Ok(Err(err)) => Err(err.to_string()),
        Err(_) => Err("the database took too long to answer".to_owned()),
    }
}

/// Returns `true` if a `sqlx::Error` indicates a missing relation (`42P01`),
/// e.g. when `accounts` tables have not finished preparing yet.
pub(crate) fn is_missing_table(err: &sqlx::Error) -> bool {
    matches!(
        err,
        sqlx::Error::Database(db) if db.code().as_deref() == Some("42P01")
    )
}

pub fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

pub fn pct(part: i64, whole: i64) -> Option<f64> {
    if whole <= 0 {
        None
    } else {
        Some(round1((part as f64) * 100.0 / (whole as f64)))
    }
}

pub fn kpi_metric(value: Option<f64>, prev: Option<f64>) -> KpiMetric {
    let delta_pct = match (value, prev) {
        (Some(v), Some(p)) if p.abs() > 1e-9 => Some(round1(((v - p) / p.abs()) * 100.0)),
        _ => None,
    };
    KpiMetric {
        value: value.map(round1),
        prev: prev.map(round1),
        delta_pct,
    }
}

pub fn kpi_count(value: i64, prev: i64) -> KpiMetric {
    let v = value as f64;
    let p = prev as f64;
    let delta_pct = if prev > 0 {
        Some(round1(((v - p) / p) * 100.0))
    } else {
        None
    };
    KpiMetric {
        value: Some(v),
        prev: Some(p),
        delta_pct,
    }
}

/// Global dashboard filters parsed from URL query parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryFilter {
    pub from: i64,
    pub to: i64,
    pub days: u32,
    pub platform: Option<String>,
    pub version: Option<String>,
    pub mode: Option<String>,
    pub country: Option<String>,
    pub exclude_dev: bool,
}

impl QueryFilter {
    pub fn from_params(params: &HashMap<String, String>, now: i64) -> Self {
        let non_empty = |key: &str| {
            params
                .get(key)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
        };
        let parsed_from = params
            .get("from")
            .and_then(|s| s.trim().parse::<i64>().ok());
        let parsed_to = params.get("to").and_then(|s| s.trim().parse::<i64>().ok());

        let (from, to, days) = match (parsed_from, parsed_to) {
            (Some(mut f), Some(mut t)) => {
                if t <= f {
                    t = f + DAY;
                }
                let max_span = 366 * DAY;
                if t - f > max_span {
                    f = t - max_span;
                }
                let d = ((t - f + DAY - 1) / DAY).clamp(1, 366) as u32;
                (f, t, d)
            }
            _ => {
                let d = params
                    .get("days")
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .map_or(DEFAULT_STRETCH, |d| d.clamp(1, 366));
                (stats::since(now, d), now, d)
            }
        };

        let exclude_dev = match params
            .get("exclude_dev")
            .map(|s| s.trim().to_ascii_lowercase())
        {
            Some(ref s) if s == "0" || s == "false" || s == "no" => false,
            _ => true,
        };

        Self {
            from,
            to,
            days,
            platform: non_empty("platform").map(|s| s.to_ascii_lowercase()),
            version: non_empty("version"),
            mode: non_empty("mode").map(|s| s.to_ascii_lowercase()),
            country: non_empty("country").map(|s| s.to_ascii_uppercase()),
            exclude_dev,
        }
    }

    pub fn cache_key(&self, endpoint: &str) -> String {
        // Bucket `from`/`to` to the minute when using rolling presets so cache
        // hits stay warm within the 60s TTL.
        format!(
            "{endpoint}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.from / 60,
            self.to / 60,
            self.days,
            self.platform.as_deref().unwrap_or(""),
            self.version.as_deref().unwrap_or(""),
            self.mode.as_deref().unwrap_or(""),
            self.country.as_deref().unwrap_or(""),
            self.exclude_dev
        )
    }
}

/// Dev/operator identifiers excluded when `exclude_dev = true`.
#[derive(Debug, Clone, Default)]
pub struct ResolvedExclusions {
    pub installs: Vec<String>,
    pub ip_hashes: Vec<String>,
    pub device_hashes: Vec<String>,
    pub account_ids: Vec<String>,
    pub emails: Vec<String>,
}

impl ResolvedExclusions {
    pub fn empty() -> Self {
        Self::default()
    }
}

/// Shared response DTOs matching `server/admin/src/lib/types.ts`.

#[derive(Debug, Clone, Serialize)]
pub struct KpiMetric {
    pub value: Option<f64>,
    pub prev: Option<f64>,
    pub delta_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExclusionEntry {
    pub id: i64,
    pub kind: String,
    pub value: String,
    pub note: String,
    pub source: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FilterOptions {
    pub versions: Vec<String>,
    pub platforms: Vec<String>,
    pub countries: Vec<String>,
    pub modes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TableStorage {
    pub name: String,
    pub rows: i64,
    pub bytes: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct StorageStats {
    pub total_events: i64,
    pub total_accounts: i64,
    pub signed_in_accounts: i64,
    pub total_matches: i64,
    pub tables: Vec<TableStorage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DateRange {
    pub from: i64,
    pub to: i64,
    pub days: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverviewDay {
    pub day: String,
    pub ts: i64,
    pub players: i64,
    pub new_players: i64,
    pub sessions: i64,
    pub matches: i64,
    pub hours: f64,
    pub dau_7d_avg: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionMarker {
    pub version: String,
    pub first_day: String,
    pub ts: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlertItem {
    pub severity: &'static str,
    pub title: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveSummary {
    pub connections: usize,
    pub sessions: usize,
    pub lobbies: usize,
    pub live_matches: usize,
    pub uptime_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverviewKpis {
    pub players: KpiMetric,
    pub new_players: KpiMetric,
    pub sessions: KpiMetric,
    pub matches_started: KpiMetric,
    pub matches_finished: KpiMetric,
    pub hours_played: KpiMetric,
    pub d1_retention_pct: KpiMetric,
    pub d7_retention_pct: KpiMetric,
    pub median_fps: KpiMetric,
    pub slow_fps_pct: KpiMetric,
    pub accounts_total: i64,
    pub signed_in_accounts: i64,
    pub emails_today: i64,
    pub emails_cap: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverviewResponse {
    pub range: DateRange,
    pub generated_at: i64,
    pub cached: bool,
    pub kpis: OverviewKpis,
    pub by_day: Vec<OverviewDay>,
    pub version_markers: Vec<VersionMarker>,
    pub alerts: Vec<AlertItem>,
    pub live_summary: LiveSummary,
}

#[derive(Debug, Clone, Serialize)]
pub struct PresencePeak {
    pub at: i64,
    pub total: i32,
    pub web: i32,
    pub native: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ServerSample {
    pub at: i64,
    pub connections: i32,
    pub sessions: i32,
    pub lobbies: i32,
    pub live_matches: i32,
    pub slow_ticks: i32,
    pub panics: i32,
    pub kicked_slow: i32,
    pub protocol_mismatches: i32,
    pub rate_limited: i32,
    pub mail_failures: i32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RetentionRate {
    pub returned: i64,
    pub eligible: i64,
    pub pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CohortRow {
    pub cohort: String,
    pub size: i64,
    pub d1: Option<f64>,
    pub d3: Option<f64>,
    pub d7: Option<f64>,
    pub d14: Option<f64>,
    pub d30: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Stickiness {
    pub dau: i64,
    pub wau: i64,
    pub mau: i64,
    pub dau_wau_pct: Option<f64>,
    pub dau_mau_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RetentionHeadline {
    pub d1: RetentionRate,
    pub d3: RetentionRate,
    pub d7: RetentionRate,
    pub d14: RetentionRate,
    pub d30: RetentionRate,
}

#[derive(Debug, Clone, Serialize)]
pub struct FunnelStep {
    pub stage: String,
    pub players: i64,
    pub pct_of_top: Option<f64>,
    pub step_conversion_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LobbyFunnelRow {
    pub action: String,
    pub players: i64,
    pub events: i64,
    pub empty_lobby_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TutorialStepRow {
    pub step: u8,
    pub title: String,
    pub players: i64,
    pub pct_of_started: Option<f64>,
    pub drop_from_prev_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TutorialFunnel {
    pub started: i64,
    pub steps: Vec<TutorialStepRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SurvivalBucket {
    pub bucket: String,
    pub min_seconds: i32,
    pub matches: i64,
    pub pct: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct HeatmapCell {
    pub dow: i32,
    pub hour: i32,
    pub players: i64,
    pub matches: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RetentionResponse {
    pub generated_at: i64,
    pub cached: bool,
    pub stickiness: Stickiness,
    pub headline: RetentionHeadline,
    pub cohorts: Vec<CohortRow>,
    pub funnel: Vec<FunnelStep>,
    pub lobby_funnel: Vec<LobbyFunnelRow>,
    pub tutorial: TutorialFunnel,
    pub match_survival: Vec<SurvivalBucket>,
    pub activity_heatmap: Vec<HeatmapCell>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TallyRow {
    pub key: String,
    pub label: String,
    pub started: i64,
    pub won: i64,
    pub lost: i64,
    pub drawn: i64,
    pub left: i64,
    pub open: i64,
    pub win_rate_pct: Option<f64>,
    pub median_minutes: Option<f64>,
    pub resign_rate_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EmpireLeaderRow {
    pub empire: String,
    pub leader: String,
    pub started: i64,
    pub won: i64,
    pub lost: i64,
    pub win_rate_pct: Option<f64>,
    pub median_minutes: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RulesBreakdown {
    pub requirements_on: i64,
    pub requirements_off: i64,
    pub goals_on: i64,
    pub goals_off: i64,
    pub quick_battle: i64,
    pub custom_setup: i64,
    pub console_used: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgeRow {
    pub age: u8,
    pub name: String,
    pub matches: i64,
    pub pct: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthBalanceRow {
    pub empire: String,
    pub leader: String,
    pub matches: i64,
    pub wins: i64,
    pub defeats: i64,
    pub resigned: i64,
    pub left: i64,
    pub win_rate_pct: Option<f64>,
    pub resign_pct: Option<f64>,
    pub avg_minutes: Option<f64>,
    pub avg_age: Option<f64>,
    pub avg_population: Option<f64>,
    pub avg_army: Option<f64>,
    pub avg_land: Option<f64>,
    pub avg_income: Option<f64>,
    pub avg_wonders: Option<f64>,
    pub avg_goals: Option<f64>,
    pub avg_loot: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthEndingRow {
    pub kind: String,
    pub ending: String,
    pub matches: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct GameplayResponse {
    pub generated_at: i64,
    pub cached: bool,
    pub modes: Vec<TallyRow>,
    pub maps: Vec<TallyRow>,
    pub openings: Vec<TallyRow>,
    pub difficulties: Vec<TallyRow>,
    pub victories: Vec<TallyRow>,
    pub opponents: Vec<TallyRow>,
    pub humans: Vec<TallyRow>,
    pub empires: Vec<TallyRow>,
    pub leaders: Vec<TallyRow>,
    pub empire_leaders: Vec<EmpireLeaderRow>,
    pub rules: RulesBreakdown,
    pub activity: GameplayActivity,
    pub drop_off: DropOff,
    pub campaign: Vec<CampaignStat>,
    pub campaign_discovery: CampaignDiscovery,
    pub ages: Vec<AgeRow>,
    pub authoritative_pvp: Vec<AuthBalanceRow>,
    pub authoritative_pve: Vec<AuthBalanceRow>,
    pub authoritative_endings: Vec<AuthEndingRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FpsGroup {
    pub key: String,
    pub label: String,
    pub players: i64,
    pub sessions: i64,
    pub matches_with_fps: i64,
    pub p10: Option<f64>,
    pub p25: Option<f64>,
    pub p50: Option<f64>,
    pub p90: Option<f64>,
    pub slow_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AudienceMetrics {
    /// Distinct reporting installs, called players elsewhere on the dashboard.
    pub players: i64,
    pub sessions: i64,
    pub matches: i64,
    pub new_installs: i64,
    pub activated: i64,
    pub activation_pct: Option<f64>,
    pub starters: i64,
    pub return_eligible: i64,
    pub returned: i64,
    pub return_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CountryRow {
    pub country: String,
    #[serde(flatten)]
    pub metrics: AudienceMetrics,
}

#[derive(Debug, Clone, Serialize)]
pub struct LanguageRow {
    pub lang: String,
    pub players: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttributionRow {
    pub referrer: String,
    pub utm_source: String,
    pub utm_campaign: String,
    pub players: i64,
    pub played_match: i64,
    pub d7_returned: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientErrorSummaryRow {
    pub source: String,
    pub message: String,
    pub count: i64,
    pub players: i64,
    pub last_seen: i64,
    pub platforms: Vec<String>,
    pub versions: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientErrorRecentRow {
    pub at: i64,
    pub source: String,
    pub message: String,
    pub platform: String,
    pub agent: String,
    pub version: String,
    pub country: String,
    pub install: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PerformanceResponse {
    pub generated_at: i64,
    pub cached: bool,
    pub by_platform: Vec<FpsGroup>,
    pub by_agent: Vec<FpsGroup>,
    pub by_version: Vec<FpsGroup>,
    pub by_age: Vec<FpsGroup>,
    pub by_gpu: Vec<FpsGroup>,
    pub by_render_scale: Vec<FpsGroup>,
    pub audience: AudienceMetrics,
    pub countries: Vec<CountryRow>,
    pub languages: Vec<LanguageRow>,
    pub attribution: Vec<AttributionRow>,
    pub client_errors_summary: Vec<ClientErrorSummaryRow>,
    pub client_errors_recent: Vec<ClientErrorRecentRow>,
}

#[derive(Debug, Clone, Default)]
pub struct MatchesQuery {
    pub kind: Option<String>,
    pub ending: Option<String>,
    pub map: Option<String>,
    pub empire: Option<String>,
    pub version: Option<String>,
    pub console: Option<String>,
    pub q: Option<String>,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdminMatchPlayerBrief {
    pub player: i16,
    pub name: String,
    pub email: Option<String>,
    pub account_id: Option<String>,
    pub human: bool,
    pub empire: String,
    pub leader: String,
    pub outcome: String,
    pub resigned: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MatchReport {
    pub platform: String,
    pub empire: String,
    pub leader: String,
    pub result: Option<String>,
    pub exit: Option<String>,
    pub skipped_tutorial: bool,
    /// Last completed tutorial step, total and offset from a later start.
    pub step: Option<i32>,
    pub of: Option<i32>,
    pub skipped: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdminMatchRow {
    pub id: String,
    pub kind: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub seconds: Option<i32>,
    pub map: String,
    pub opening: String,
    pub victory: String,
    pub difficulty: String,
    pub ending: String,
    pub game_version: String,
    pub humans: i16,
    pub computers: i16,
    pub console_used: bool,
    pub has_timeline: bool,
    pub replay_bytes: Option<i32>,
    pub players: Vec<AdminMatchPlayerBrief>,
    /// Only tutorial and campaign attempts. No account or replay is attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<MatchReport>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MatchesListResponse {
    pub total: i64,
    pub items: Vec<AdminMatchRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdminMatchPlayer {
    pub player: i16,
    pub account_id: Option<String>,
    pub email: Option<String>,
    pub name: String,
    pub human: bool,
    pub empire: String,
    pub leader: String,
    pub colour: i16,
    pub outcome: String,
    pub resigned: bool,
    pub left_at: Option<i32>,
    pub defeated_at: Option<i32>,
    pub age: i16,
    pub population: i32,
    pub army: i32,
    pub land: i32,
    pub income: i32,
    pub wonders: i16,
    pub goals: i16,
    pub loot: i32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MatchTimelineAge {
    pub age: u8,
    pub at_seconds: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MatchTimelineSeries {
    pub player: u8,
    pub population: Vec<u32>,
    pub army: Vec<u32>,
    pub land: Vec<u32>,
    pub income: Vec<u32>,
    pub ages: Vec<MatchTimelineAge>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MatchTimeline {
    pub interval_seconds: u32,
    pub series: Vec<MatchTimelineSeries>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdminMatchDetail {
    pub id: String,
    pub kind: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub seconds: i32,
    pub map: String,
    pub opening: String,
    pub victory: String,
    pub difficulty: String,
    pub requirements: bool,
    pub goals: bool,
    pub ending: String,
    pub game_version: String,
    pub protocol_version: i32,
    pub humans: i16,
    pub computers: i16,
    pub console_used: bool,
    pub replay_bytes: Option<i32>,
    pub players: Vec<AdminMatchPlayer>,
    pub timeline: Option<MatchTimeline>,
}

#[derive(Debug, Clone, Default)]
pub struct AccountsQuery {
    pub q: Option<String>,
    pub kind: Option<String>,
    pub platform: Option<String>,
    pub exclude_dev: bool,
    pub sort: Option<String>,
    pub order: Option<String>,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdminAccountRow {
    pub id: String,
    pub email: Option<String>,
    pub email_verified_at: Option<i64>,
    pub created_at: i64,
    pub last_seen_at: i64,
    pub device_count: i64,
    pub platforms: Vec<String>,
    pub names: Vec<String>,
    pub matches_total: i64,
    pub mp_matches: i64,
    pub sp_matches: i64,
    pub wins: i64,
    pub seconds_played: i64,
    pub linked_events: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccountsListResponse {
    pub total: i64,
    pub items: Vec<AdminAccountRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdminDeviceRow {
    pub key_hash_prefix: String,
    pub platform: String,
    pub created_at: i64,
    pub last_seen_at: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AdminAccountTelemetry {
    pub installs: Vec<String>,
    pub total_events: i64,
    pub last_version: Option<String>,
    pub countries: Vec<String>,
    pub agents: Vec<String>,
    pub gpus: Vec<String>,
    pub median_fps: Option<f64>,
    pub recent_errors: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdminAccountDetail {
    pub account: AdminAccountRow,
    pub devices: Vec<AdminDeviceRow>,
    pub recent_matches: Vec<AdminMatchRow>,
    pub telemetry: AdminAccountTelemetry,
}

#[derive(Debug, Clone, Serialize)]
pub struct SigninDayRow {
    pub day: String,
    pub total: i64,
    pub used: i64,
    pub failed_attempts: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SigninRecentRow {
    pub id: i64,
    pub email: String,
    pub purpose: String,
    pub created_at: i64,
    pub expires_at: i64,
    pub used_at: Option<i64>,
    pub attempts: i16,
}

#[derive(Debug, Clone, Serialize)]
pub struct SigninsResponse {
    pub today_total: i64,
    pub today_signin: i64,
    pub today_change: i64,
    pub today_delete: i64,
    pub daily_cap: i64,
    pub by_day: Vec<SigninDayRow>,
    pub recent: Vec<SigninRecentRow>,
}

/// Transpose the game's `shared::figures::Timeline` into per-player chart series.
pub fn transpose_timeline(raw: &Timeline) -> MatchTimeline {
    let mut series: Vec<MatchTimelineSeries> = raw
        .players
        .iter()
        .map(|&player| MatchTimelineSeries {
            player,
            population: Vec::with_capacity(raw.samples.len()),
            army: Vec::with_capacity(raw.samples.len()),
            land: Vec::with_capacity(raw.samples.len()),
            income: Vec::with_capacity(raw.samples.len()),
            ages: Vec::new(),
        })
        .collect();

    for sample in &raw.samples {
        for (idx, s) in series.iter_mut().enumerate() {
            let vals = sample.values.get(idx).copied().unwrap_or([0, 0, 0, 0]);
            s.population.push(vals[0]);
            s.army.push(vals[1]);
            s.land.push(vals[2]);
            s.income.push(vals[3]);
        }
    }

    for mark in &raw.ages {
        if let Some(s) = series.iter_mut().find(|s| s.player == mark.player) {
            s.ages.push(MatchTimelineAge {
                age: mark.age,
                at_seconds: mark.at,
            });
        }
    }
    for s in &mut series {
        s.ages.sort_by_key(|a| (a.at_seconds, a.age));
    }

    MatchTimeline {
        interval_seconds: raw.every.max(1),
        series,
    }
}

/// Env exclusions (with negative synthetic IDs) followed by DB exclusions.
pub async fn load_exclusions(
    pool: &PgPool,
    config: &Config,
) -> Result<Vec<ExclusionEntry>, String> {
    let mut items = Vec::new();
    let salt = config.ip_salt();
    let mut env_id: i64 = -1;

    for email in &config.stats_exclude_emails {
        items.push(ExclusionEntry {
            id: env_id,
            kind: "email".to_owned(),
            value: email.clone(),
            note: "Configured via STATS_EXCLUDE_EMAILS".to_owned(),
            source: "env".to_owned(),
            created_at: 0,
        });
        env_id -= 1;
    }
    for install in &config.stats_exclude_installs {
        items.push(ExclusionEntry {
            id: env_id,
            kind: "install".to_owned(),
            value: install.clone(),
            note: "Configured via STATS_EXCLUDE_INSTALLS".to_owned(),
            source: "env".to_owned(),
            created_at: 0,
        });
        env_id -= 1;
    }
    for raw_ip in &config.stats_exclude_ips {
        let value = match raw_ip.parse::<IpAddr>() {
            Ok(ip) => events::hash_ip(ip, &salt),
            Err(_) => raw_ip.to_ascii_lowercase(),
        };
        items.push(ExclusionEntry {
            id: env_id,
            kind: "ip_hash".to_owned(),
            value,
            note: "Configured via STATS_EXCLUDE_IPS".to_owned(),
            source: "env".to_owned(),
            created_at: 0,
        });
        env_id -= 1;
    }

    let rows = match within_db(
        sqlx::query(
            "SELECT id, kind, value, note, EXTRACT(EPOCH FROM created_at)::bigint AS created_at
             FROM stats_exclusions
             ORDER BY created_at DESC, id DESC",
        )
        .fetch_all(pool),
    )
    .await
    {
        Ok(rows) => rows,
        Err(_) => Vec::new(),
    };

    for row in rows {
        items.push(ExclusionEntry {
            id: row.try_get("id").unwrap_or(0),
            kind: row.try_get("kind").unwrap_or_default(),
            value: row.try_get("value").unwrap_or_default(),
            note: row.try_get("note").unwrap_or_default(),
            source: "db".to_owned(),
            created_at: row.try_get("created_at").unwrap_or(0),
        });
    }
    Ok(items)
}

/// Resolve all configured env + DB exclusions, expanding excluded emails into
/// account UUIDs and device key hashes so telemetry events & matches are
/// filtered consistently.
pub async fn resolve_exclusions(
    pool: &PgPool,
    config: &Config,
) -> Result<ResolvedExclusions, String> {
    let entries = load_exclusions(pool, config).await?;
    let mut installs = BTreeSet::new();
    let mut ip_hashes = BTreeSet::new();
    let mut emails = BTreeSet::new();

    for entry in entries {
        match entry.kind.as_str() {
            "install" => {
                installs.insert(entry.value);
            }
            "ip_hash" => {
                ip_hashes.insert(entry.value);
            }
            "email" => {
                emails.insert(entry.value.to_ascii_lowercase());
            }
            _ => {}
        }
    }

    let emails_vec: Vec<String> = emails.into_iter().collect();
    let mut account_ids = BTreeSet::new();
    let mut device_hashes = BTreeSet::new();

    if !emails_vec.is_empty() {
        let res = tokio::time::timeout(
            QUERY_TIMEOUT,
            sqlx::query(
                "SELECT a.id::text AS account_id, encode(d.key_hash, 'hex') AS key_hex
                 FROM accounts a
                 LEFT JOIN devices d ON d.account_id = a.id
                 WHERE lower(a.email) = ANY($1)",
            )
            .bind(&emails_vec)
            .fetch_all(pool),
        )
        .await;
        if let Ok(Ok(rows)) = res {
            for row in rows {
                if let Ok(aid) = row.try_get::<String, _>("account_id") {
                    account_ids.insert(aid);
                }
                if let Ok(Some(hex)) = row.try_get::<Option<String>, _>("key_hex") {
                    if !hex.is_empty() {
                        device_hashes.insert(hex);
                    }
                }
            }
        }
    }

    Ok(ResolvedExclusions {
        installs: installs.into_iter().collect(),
        ip_hashes: ip_hashes.into_iter().collect(),
        device_hashes: device_hashes.into_iter().collect(),
        account_ids: account_ids.into_iter().collect(),
        emails: emails_vec,
    })
}

pub async fn add_exclusion(
    pool: &PgPool,
    kind: &str,
    value: &str,
    note: &str,
) -> Result<ExclusionEntry, String> {
    let row = within_db(
        sqlx::query(
            "INSERT INTO stats_exclusions (kind, value, note)
             VALUES ($1, $2, $3)
             ON CONFLICT (kind, value) DO UPDATE SET note = EXCLUDED.note
             RETURNING id, kind, value, note, EXTRACT(EPOCH FROM created_at)::bigint AS created_at",
        )
        .bind(kind)
        .bind(value)
        .bind(note)
        .fetch_one(pool),
    )
    .await?;

    Ok(ExclusionEntry {
        id: row.try_get("id").map_err(|e| e.to_string())?,
        kind: row.try_get("kind").map_err(|e| e.to_string())?,
        value: row.try_get("value").map_err(|e| e.to_string())?,
        note: row.try_get("note").map_err(|e| e.to_string())?,
        source: "db".to_owned(),
        created_at: row.try_get("created_at").map_err(|e| e.to_string())?,
    })
}

pub async fn remove_exclusion(pool: &PgPool, id: i64) -> Result<bool, String> {
    let done = within_db(
        sqlx::query("DELETE FROM stats_exclusions WHERE id = $1")
            .bind(id)
            .execute(pool),
    )
    .await?;
    Ok(done.rows_affected() > 0)
}

pub async fn filter_options(pool: &PgPool) -> Result<FilterOptions, String> {
    let versions: Vec<String> = within_db(
        sqlx::query_scalar(
            "SELECT DISTINCT version FROM events
             WHERE at >= now() - interval '365 days' AND version <> ''
             ORDER BY version DESC LIMIT 64",
        )
        .fetch_all(pool),
    )
    .await?;
    let platforms: Vec<String> = within_db(
        sqlx::query_scalar(
            "SELECT DISTINCT platform FROM events
             WHERE at >= now() - interval '365 days' AND platform <> ''
             ORDER BY platform ASC LIMIT 32",
        )
        .fetch_all(pool),
    )
    .await?;
    let countries: Vec<String> = within_db(
        sqlx::query_scalar(
            "SELECT DISTINCT country FROM events
             WHERE at >= now() - interval '365 days' AND country <> ''
             ORDER BY country ASC LIMIT 250",
        )
        .fetch_all(pool),
    )
    .await?;
    let modes: Vec<String> = within_db(
        sqlx::query_scalar(
            "SELECT DISTINCT CASE WHEN kind = 'campaign' THEN 'campaign' ELSE data->>'mode' END FROM events
             WHERE at >= now() - interval '365 days'
               AND (kind = 'campaign' OR (kind = 'match_start' AND COALESCE(data->>'mode', '') <> ''))
             ORDER BY 1 ASC LIMIT 16",
        )
        .fetch_all(pool),
    )
    .await?;

    Ok(FilterOptions {
        versions,
        platforms,
        countries,
        modes,
    })
}

pub async fn storage_stats(pool: &PgPool) -> Result<StorageStats, String> {
    let total_events: i64 =
        within_db(sqlx::query_scalar("SELECT COUNT(*) FROM events").fetch_one(pool))
            .await
            .unwrap_or(0);

    let (total_accounts, signed_in_accounts): (i64, i64) = match tokio::time::timeout(
        QUERY_TIMEOUT,
        sqlx::query_as("SELECT COUNT(*), COUNT(email) FROM accounts").fetch_one(pool),
    )
    .await
    {
        Ok(Ok(pair)) => pair,
        _ => (0, 0),
    };

    let total_matches: i64 = match tokio::time::timeout(
        QUERY_TIMEOUT,
        sqlx::query_scalar("SELECT COUNT(*) FROM matches").fetch_one(pool),
    )
    .await
    {
        Ok(Ok(n)) => n,
        _ => 0,
    };

    const KNOWN_TABLES: [&str; 12] = [
        "events",
        "install_first_seen",
        "server_samples",
        "presence_peaks",
        "stats_exclusions",
        "accounts",
        "devices",
        "signin_codes",
        "matches",
        "match_players",
        "match_timelines",
        "match_replays",
    ];
    let rows = within_db(
        sqlx::query(
            "SELECT c.relname::text AS name,
                    GREATEST(c.reltuples, 0)::bigint AS rows,
                    pg_total_relation_size(c.oid)::bigint AS bytes
             FROM pg_class c
             JOIN pg_namespace n ON n.oid = c.relnamespace
             WHERE n.nspname = current_schema()
               AND c.relname = ANY($1)
             ORDER BY pg_total_relation_size(c.oid) DESC",
        )
        .bind(&KNOWN_TABLES[..])
        .fetch_all(pool),
    )
    .await
    .unwrap_or_default();

    let mut tables = Vec::with_capacity(rows.len());
    for row in rows {
        let name: String = row.try_get("name").unwrap_or_default();
        let mut r: i64 = row.try_get("rows").unwrap_or(0);
        // Use exact counts for headline tables where `reltuples` may still be 0
        // before the first ANALYZE.
        if name == "events" {
            r = total_events;
        } else if name == "accounts" {
            r = total_accounts;
        } else if name == "matches" {
            r = total_matches;
        }
        tables.push(TableStorage {
            name,
            rows: r,
            bytes: row.try_get("bytes").unwrap_or(0),
        });
    }

    Ok(StorageStats {
        total_events,
        total_accounts,
        signed_in_accounts,
        total_matches,
        tables,
    })
}

/// The last 24 hours of five-minute intervals and 30 UTC days, including
/// the two in progress. Leave gaps where there were no observations.
pub async fn presence_history(
    pool: &PgPool,
    now: i64,
) -> Result<(Vec<PresencePeak>, Vec<PresencePeak>), String> {
    let first_bucket =
        crate::presence::bucket_start(now) - DAY + crate::SAMPLE_EVERY.as_secs() as i64;
    let first_day = now - now.rem_euclid(DAY) - 29 * DAY;
    let rows: Vec<(bool, i64, i32, i32)> = within_db(
        sqlx::query_as(
            "WITH daily AS (
                 SELECT DISTINCT ON ((bucket AT TIME ZONE 'UTC')::date)
                     observed_at, web, native
                 FROM presence_peaks
                 WHERE bucket >= to_timestamp($1::bigint) AND observed_at <= to_timestamp($3::bigint)
                 ORDER BY (bucket AT TIME ZONE 'UTC')::date, web + native DESC, observed_at
             )
             SELECT true, EXTRACT(EPOCH FROM observed_at)::bigint AS at, web, native FROM daily
             UNION ALL
             SELECT false, EXTRACT(EPOCH FROM observed_at)::bigint AS at, web, native
             FROM presence_peaks
             WHERE bucket >= to_timestamp($2::bigint) AND observed_at <= to_timestamp($3::bigint)
             ORDER BY at",
        )
        .bind(first_day)
        .bind(first_bucket)
        .bind(now)
        .fetch_all(pool),
    ).await?;
    let mut history = Vec::new();
    let mut daily = Vec::new();
    for (day, at, web, native) in rows {
        let peak = PresencePeak {
            at,
            total: web + native,
            web,
            native,
        };
        if day {
            daily.push(peak);
        } else {
            history.push(peak);
        }
    }
    Ok((history, daily))
}

pub async fn server_samples(
    pool: &PgPool,
    from: i64,
    to: i64,
) -> Result<Vec<ServerSample>, String> {
    let rows = within_db(
        sqlx::query(
            "SELECT EXTRACT(EPOCH FROM at)::bigint AS at,
                    connections, sessions, lobbies, live_matches,
                    slow_ticks, panics, kicked_slow, protocol_mismatches,
                    rate_limited, mail_failures
             FROM server_samples
             WHERE at >= to_timestamp($1::bigint) AND at <= to_timestamp($2::bigint)
             ORDER BY at ASC
             LIMIT 2000",
        )
        .bind(from)
        .bind(to)
        .fetch_all(pool),
    )
    .await?;

    let mut samples = Vec::with_capacity(rows.len());
    for row in rows {
        samples.push(ServerSample {
            at: row.try_get("at").unwrap_or(0),
            connections: row.try_get("connections").unwrap_or(0),
            sessions: row.try_get("sessions").unwrap_or(0),
            lobbies: row.try_get("lobbies").unwrap_or(0),
            live_matches: row.try_get("live_matches").unwrap_or(0),
            slow_ticks: row.try_get("slow_ticks").unwrap_or(0),
            panics: row.try_get("panics").unwrap_or(0),
            kicked_slow: row.try_get("kicked_slow").unwrap_or(0),
            protocol_mismatches: row.try_get("protocol_mismatches").unwrap_or(0),
            rate_limited: row.try_get("rate_limited").unwrap_or(0),
            mail_failures: row.try_get("mail_failures").unwrap_or(0),
        });
    }
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::figures::{AgeMark, Sample};

    #[test]
    fn query_filter_parses_presets_custom_ranges_and_exclusions() {
        let now = 1_765_000_000;
        let def = QueryFilter::from_params(&HashMap::new(), now);
        assert_eq!(def.days, DEFAULT_STRETCH);
        assert!(def.exclude_dev);
        assert_eq!(def.to, now);

        let params = HashMap::from([
            ("days".to_owned(), "7".to_owned()),
            ("platform".to_owned(), "Web".to_owned()),
            ("country".to_owned(), "us".to_owned()),
            ("exclude_dev".to_owned(), "0".to_owned()),
        ]);
        let f = QueryFilter::from_params(&params, now);
        assert_eq!(f.days, 7);
        assert_eq!(f.platform.as_deref(), Some("web"));
        assert_eq!(f.country.as_deref(), Some("US"));
        assert!(!f.exclude_dev);

        let custom = HashMap::from([
            ("from".to_owned(), (now - 10 * DAY).to_string()),
            ("to".to_owned(), now.to_string()),
        ]);
        let c = QueryFilter::from_params(&custom, now);
        assert_eq!(c.from, now - 10 * DAY);
        assert_eq!(c.to, now);
        assert_eq!(c.days, 10);
    }

    #[test]
    fn transpose_timeline_groups_samples_and_ages_per_player() {
        let raw = Timeline {
            every: 30,
            players: vec![1, 2],
            samples: vec![
                Sample {
                    at: 0,
                    values: vec![[5, 0, 10, 20], [5, 0, 10, 18]],
                },
                Sample {
                    at: 30,
                    values: vec![[8, 2, 15, 45], [7, 1, 14, 30]],
                },
            ],
            ages: vec![
                AgeMark {
                    player: 1,
                    at: 180,
                    age: 2,
                },
                AgeMark {
                    player: 2,
                    at: 210,
                    age: 2,
                },
            ],
        };
        let out = transpose_timeline(&raw);
        assert_eq!(out.interval_seconds, 30);
        assert_eq!(out.series.len(), 2);
        assert_eq!(out.series[0].player, 1);
        assert_eq!(out.series[0].population, vec![5, 8]);
        assert_eq!(out.series[0].income, vec![20, 45]);
        assert_eq!(
            out.series[0].ages,
            vec![MatchTimelineAge {
                age: 2,
                at_seconds: 180
            }]
        );
        assert_eq!(out.series[1].army, vec![0, 1]);
    }

    #[test]
    fn kpi_metric_computes_prior_period_deltas() {
        let up = kpi_count(150, 100);
        assert_eq!(up.value, Some(150.0));
        assert_eq!(up.prev, Some(100.0));
        assert_eq!(up.delta_pct, Some(50.0));

        let zero_prev = kpi_count(10, 0);
        assert_eq!(zero_prev.delta_pct, None);
    }
}
