//! Empire data loading
//!
//! Loads empire definitions from .roe files

use bevy_ecs::prelude::*;
use std::collections::HashMap;

use shared::{Effect, EmpireDef, EmpireId, LeaderDef, LeaderId, PlayerId, Ruler, SkirmishSetup};

/// Resource containing all loaded empire data
#[derive(Resource, Debug, Clone, Default)]
pub struct EmpireData {
    pub empires: HashMap<EmpireId, EmpireDef>,
}

impl EmpireData {
    /// Get an empire by ID
    pub fn get_empire(&self, id: &EmpireId) -> Option<&EmpireDef> {
        self.empires.get(id)
    }

    /// Get a leader by ID (searches all empires)
    pub fn get_leader(&self, leader_id: &LeaderId) -> Option<(&EmpireDef, &LeaderDef)> {
        for empire in self.empires.values() {
            for leader in &empire.leaders {
                if &leader.id == leader_id {
                    return Some((empire, leader));
                }
            }
        }
        None
    }

    /// Get all empires as a sorted list
    pub fn all_empires(&self) -> Vec<&EmpireDef> {
        let mut empires: Vec<_> = self.empires.values().collect();
        empires.sort_by(|a, b| a.name.cmp(&b.name));
        empires
    }

    /// The bonuses `ruler` gives: their empire's, then their leader's.
    /// None for an empire or leader that isn't in the data, or a leader of
    /// another empire.
    pub fn effects_of<'a>(&'a self, ruler: &Ruler) -> impl Iterator<Item = &'a Effect> + 'a {
        let empire = self.get_empire(&ruler.empire);
        let leader = empire.and_then(|empire| {
            empire
                .leaders
                .iter()
                .find(|leader| leader.id == ruler.leader)
        });
        let ours = leader.is_some();
        empire
            .filter(|_| ours)
            .into_iter()
            .flat_map(|empire| empire.effects.iter())
            .chain(leader.into_iter().flat_map(|leader| leader.effects.iter()))
    }

    /// Whether `ruler` names an empire in the data and one of its leaders.
    pub fn is_ruler(&self, ruler: &Ruler) -> bool {
        self.get_empire(&ruler.empire)
            .is_some_and(|empire| empire.leaders.iter().any(|l| l.id == ruler.leader))
    }

    /// Get leaders for a specific empire
    pub fn get_leaders_for_empire(&self, empire_id: &EmpireId) -> Vec<&LeaderDef> {
        self.empires
            .get(empire_id)
            .map(|e| e.leaders.iter().collect())
            .unwrap_or_default()
    }
}

// Embed empire data at compile time for WASM compatibility
const EMPIRE_DATA: &[(&str, &str)] = &[
    (
        "british",
        include_str!("../../../assets/data/empires/british.roe"),
    ),
    (
        "chinese",
        include_str!("../../../assets/data/empires/chinese.roe"),
    ),
    (
        "french",
        include_str!("../../../assets/data/empires/french.roe"),
    ),
    (
        "greeks",
        include_str!("../../../assets/data/empires/greeks.roe"),
    ),
    (
        "japanese",
        include_str!("../../../assets/data/empires/japanese.roe"),
    ),
    (
        "koreans",
        include_str!("../../../assets/data/empires/koreans.roe"),
    ),
    (
        "romans",
        include_str!("../../../assets/data/empires/romans.roe"),
    ),
    (
        "russians",
        include_str!("../../../assets/data/empires/russians.roe"),
    ),
    (
        "spanish",
        include_str!("../../../assets/data/empires/spanish.roe"),
    ),
];

/// The empires compiled into this build.
///
/// Panics if they do not parse or break a rule ([`parse_empires`]). They are
/// part of the binary, and the tests here keep them valid in CI.
pub fn load_empire_data() -> EmpireData {
    let mut files: Vec<(&str, String)> = EMPIRE_DATA.iter().map(|(name, text)| (*name, crate::data::game_data::lab_data(name, text))).collect();
    files.push(("lab", crate::data::game_data::lab_data("lab", include_str!("../../../lab.roe"))));
    let files: Vec<(&str, &str)> = files.iter().map(|(name, text)| (*name, text.as_str())).collect();
    parse_empires(&files).unwrap_or_else(|err| panic!("embedded empires are invalid: {err}"))
}

/// Empires from `(name, RON)` pairs, checked: ids unique, leaders' ids
/// unique across every empire, and bonuses only of the kinds that last a
/// whole match ([`standing_effect`]).
pub fn parse_empires(files: &[(&str, &str)]) -> Result<EmpireData, String> {
    let mut empires = HashMap::new();
    for (name, content) in files {
        let empire: EmpireDef =
            ron::from_str(content).map_err(|err| format!("empire {name}: {err}"))?;
        if empire.leaders.is_empty() {
            return Err(format!("empire {name}: it has no leader"));
        }
        let effects = empire.effects.iter().chain(
            empire
                .leaders
                .iter()
                .flat_map(|leader| leader.effects.iter()),
        );
        for effect in effects {
            if !standing_effect(effect) {
                return Err(format!(
                    "empire {name}: {effect:?} is not a bonus an empire or a leader can give"
                ));
            }
        }
        if empires.insert(empire.id.clone(), empire).is_some() {
            return Err(format!("empire {name}: another empire has its id"));
        }
    }
    let mut leaders: Vec<&LeaderId> = empires
        .values()
        .flat_map(|empire| empire.leaders.iter().map(|leader| &leader.id))
        .collect();
    leaders.sort();
    if let Some(twice) = leaders.windows(2).find(|pair| pair[0] == pair[1]) {
        return Err(format!("leader {} is in two empires", twice[0]));
    }
    Ok(EmpireData { empires })
}

/// Whether an empire or a leader may give `effect`: anything that is a
/// standing modifier, worked out afresh every tick. Not what happens once
/// (population, an upgrade, an unlock), what a building does (a free unit)
/// or what isn't applied anywhere (unit hit points).
pub fn standing_effect(effect: &Effect) -> bool {
    !matches!(
        effect,
        Effect::PopulationCapBonus { .. }
            | Effect::UnitHpBonus { .. }
            | Effect::UnlockUnit { .. }
            | Effect::UnlockBuilding { .. }
            | Effect::FreeUnit { .. }
            | Effect::UnitUpgrade { .. }
            | Effect::RevealMap
    )
}

/// Every player's empire and leader in the match `setup` describes, in
/// player order (player 1 first): the humans' as they chose (`None` for a
/// choice that isn't in the data), then the computer opponents', dealt
/// from the empires no human leads, in name order starting after player
/// 1's (every empire, if the humans lead them all). With more opponents
/// than those empires, they come round again under their next leader.
///
/// The sim, the server and every client deal them alike from this.
pub fn rulers_of(setup: &SkirmishSetup, data: &EmpireData) -> Vec<Option<Ruler>> {
    let humans = usize::from(setup.human_count());
    let players = usize::from(setup.player_count());
    let mut rulers: Vec<Option<Ruler>> = (0..humans)
        .map(|index| {
            setup
                .rulers
                .get(index)
                .cloned()
                .flatten()
                .filter(|ruler| data.is_ruler(ruler))
        })
        .collect();

    let all = data.all_empires();
    let first = rulers
        .first()
        .and_then(Option::as_ref)
        .and_then(|mine| all.iter().position(|empire| empire.id == mine.empire))
        .map_or(0, |index| index + 1);
    let taken = |empire: &EmpireDef| {
        rulers
            .iter()
            .flatten()
            .any(|ruler| ruler.empire == empire.id)
    };
    let mut others: Vec<&EmpireDef> = (0..all.len())
        .map(|offset| all[(first + offset) % all.len()])
        .filter(|empire| !taken(empire))
        .collect();
    if others.is_empty() {
        others = all;
    }
    for index in 0..players.saturating_sub(humans) {
        let ruler = (!others.is_empty()).then(|| {
            let empire = others[index % others.len()];
            // First time round the first leader, second time the second.
            let round = index / others.len();
            Ruler {
                empire: empire.id.clone(),
                leader: empire.leaders[round % empire.leaders.len()].id.clone(),
            }
        });
        rulers.push(ruler);
    }
    rulers
}

/// `player`'s empire and leader among `rulers` (from [`rulers_of`]).
pub fn ruler_of(rulers: &[Option<Ruler>], player: PlayerId) -> Option<&Ruler> {
    rulers
        .get(usize::from(player.0).checked_sub(1)?)
        .and_then(Option::as_ref)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empire_data_default() {
        let data = EmpireData::default();
        assert!(data.empires.is_empty());
    }

    #[test]
    fn test_load_embedded_empires() {
        let data = load_empire_data();
        let mut ids: Vec<&str> = data.empires.keys().map(|id| id.0.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(
            ids,
            [
                "british", "chinese", "french", "greeks", "japanese", "koreans", "romans",
                "russians", "spanish"
            ]
        );
        // Every culture is used, and each empire has two leaders.
        for culture in shared::Culture::ALL {
            assert!(data.empires.values().any(|e| e.culture == culture));
        }
        assert!(data.empires.values().all(|e| e.leaders.len() == 2));
    }
}
