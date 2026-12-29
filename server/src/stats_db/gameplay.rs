//! Breakdowns for clients that report match rules, feature observations and
//! strategic decisions. Absent fields carry no evidence either way.
use std::collections::{BTreeMap, HashMap};

use protocol::telemetry::observed::*;
use serde::Serialize;
use shared::{MatchRules, Peace, StartingStock};
use sqlx::{postgres::PgRow, Row};

type Counts = BTreeMap<String, i64>;

#[derive(Debug, Clone, Default, Serialize)]
pub struct GameplayActivity {
    pub matches: i64,
    pub sampled: i64,
    pub features: Counts,
    pub classic_wins: Counts,
    pub setups: i64,
    pub start_ages: Counts,
    pub final_ages: Counts,
    pub stock: Counts,
    pub peace: Counts,
    pub economy: Counts,
}

#[derive(Debug, Clone, Serialize)]
pub struct CampaignDiscovery {
    pub reporting: i64,
    pub supported: i64,
    pub setup: i64,
    pub started: i64,
    pub resumed: i64,
    pub first_order: i64,
    pub first_order_after_resume: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CampaignStat {
    pub action: String,
    pub events: i64,
    pub installs: i64,
    pub median_turn: Option<f64>,
}

#[derive(Default)]
struct Seen<'a> {
    observations: Option<u32>,
    classic_win: Option<&'a str>,
    rules: Option<MatchRules>,
}

fn increment(counts: &mut Counts, key: &str) {
    *counts.entry(key.to_owned()).or_default() += 1;
}

pub(super) fn activity(rows: &[PgRow]) -> GameplayActivity {
    let mut matches = HashMap::<&str, Seen>::new();
    for row in rows {
        let mode: &str = row.get("mode");
        if mode.is_empty() || mode == "tutorial" {
            continue;
        }
        // A second player can be the first to report a feature, a newer
        // version or the final result. Merge before counting any of them.
        let seen = matches.entry(row.get("match_key")).or_default();
        if let Some(bits) = row.get::<Option<i64>, _>("observed") {
            *seen.observations.get_or_insert(0) |= bits as u32;
        }
        if row.get::<&str, _>("victory") == "classic" {
            if let Some(route) = row.get::<Option<&str>, _>("classic_win") {
                seen.classic_win = Some(route);
            }
        }
        // Campaign and loaded matches inherit rules instead of choosing them.
        if seen.rules.is_none() && matches!(mode, "skirmish" | "multiplayer") {
            seen.rules = row
                .get::<Option<&str>, _>("setup_rules")
                .and_then(|text| serde_json::from_str(text).ok());
        }
    }
    let mut activity = GameplayActivity {
        matches: matches.len() as i64,
        ..GameplayActivity::default()
    };
    for seen in matches.into_values() {
        if let Some(bits) = seen.observations {
            activity.sampled += 1;
            for (flag, key) in [
                (RUINS, "ruins"),
                (SHELTER, "shelter"),
                (CARAVAN, "caravan"),
                (MERCHANT, "merchant"),
                (SIGNATURE, "signature"),
                (MODERN_SIGNATURE, "modern_signature"),
                (AIRCRAFT, "aircraft"),
                (SILO, "silo"),
                (LAUNCH, "launch"),
                (NUCLEAR_DRAW, "nuclear_draw"),
                (SHIELD, "strategic_shield"),
                (FEDERATION, "world_federation"),
                (PROSPERITY, "global_prosperity"),
                (AUTOMATION, "automation"),
            ] {
                if bits & flag != 0 {
                    increment(&mut activity.features, key);
                }
            }
        }
        if let Some(route) = seen.classic_win {
            increment(&mut activity.classic_wins, route);
        }
        if let Some(rules) = seen.rules {
            activity.setups += 1;
            increment(&mut activity.start_ages, &rules.start_age.to_string());
            increment(&mut activity.final_ages, &rules.final_age.to_string());
            increment(
                &mut activity.stock,
                match rules.stock {
                    StartingStock::Standard => "standard",
                    StartingStock::Stocked => "stocked",
                    StartingStock::Rich => "rich",
                },
            );
            increment(
                &mut activity.peace,
                match rules.peace {
                    Peace::Off => "off",
                    Peace::FiveMinutes => "five",
                    Peace::TenMinutes => "ten",
                },
            );
            increment(
                &mut activity.economy,
                if rules.fast_economy { "fast" } else { "normal" },
            );
        }
    }
    activity
}

/// One outcome per reporting player who started a match in the window.
/// Two people in the same multiplayer match can have different outcomes.
#[derive(Debug, Default, Clone, Serialize)]
pub struct DropOff {
    pub modes: BTreeMap<String, Outcomes>,
    pub placements: BTreeMap<String, Placements>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct Outcomes {
    pub starts: i64,
    pub sampled: i64,
    pub decided: i64,
    pub resigned: i64,
    pub intentional: i64,
    pub part_complete: i64,
    pub fatal: i64,
    pub unexplained: i64,
    pub missing_end: i64,
    /// A skip leaves the match running. It is independent of the outcome.
    pub skipped: i64,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct Placements {
    pub attempts: i64,
    pub rejected: i64,
    pub affected: i64,
    pub reasons: Counts,
}

pub(super) fn drop_off(rows: &[PgRow]) -> Result<DropOff, String> {
    use protocol::telemetry::PlacementOutcome;
    let mut report = DropOff::default();
    for row in rows {
        // Exclude orphans and starts before the period. Otherwise there is
        // no reliable mode or denominator for interpreting an absent end.
        if !row.get::<bool, _>("started_in_window") {
            continue;
        }
        let mode = row.get::<&str, _>("mode");
        let group = match mode {
            "skirmish" if row.get::<bool, _>("quick_battle") => "quick_battle",
            "skirmish" if row.get::<Option<&str>, _>("setup_rules").is_some() => "custom",
            "skirmish" | "tutorial" | "loaded" | "campaign" | "multiplayer" => mode,
            _ => "unknown",
        };
        let counts = report.modes.entry(group.to_owned()).or_default();
        counts.starts += 1;
        // Prefer an actual decision or a known choice over incidental
        // errors. Never promote a plain "left" or a missing end to either.
        let result = row.get::<Option<&str>, _>("result");
        let exit = row.get::<Option<&str>, _>("exit_action");
        if row.get::<bool, _>("resigned") {
            counts.resigned += 1;
        } else if matches!(result, Some("won" | "lost" | "draw")) {
            counts.decided += 1;
        } else if exit == Some("part_complete") && mode == "tutorial" {
            counts.part_complete += 1;
        } else if matches!(exit, Some("menu" | "desktop" | "load")) {
            counts.intentional += 1;
        } else if row.get::<bool, _>("fatal") {
            counts.fatal += 1;
        } else if result.is_some() {
            counts.unexplained += 1;
        } else {
            counts.missing_end += 1;
        }
        let Some(skipped) = row.get::<Option<bool>, _>("skipped_tutorial") else {
            continue;
        };
        counts.sampled += 1;
        counts.skipped += i64::from(mode == "tutorial" && skipped);
        if let Some(clicks) = row.get::<Option<&str>, _>("clicks") {
            let mut affected = std::collections::HashSet::new();
            let counters: Vec<(&str, PlacementOutcome, i64)> =
                serde_json::from_str(clicks).map_err(|err| err.to_string())?;
            for (building, outcome, n) in counters {
                let totals = report.placements.entry(building.to_owned()).or_default();
                totals.attempts += n;
                if outcome != PlacementOutcome::Issued {
                    totals.rejected += n;
                    totals.affected += i64::from(affected.insert(building));
                    *totals.reasons.entry(outcome.key().to_owned()).or_default() += n;
                }
            }
        }
    }
    Ok(report)
}
