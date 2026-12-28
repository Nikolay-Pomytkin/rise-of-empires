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
