//! Empire data loading
//!
//! Loads empire definitions from .roe files

use bevy_ecs::prelude::*;
use std::collections::HashMap;

use shared::{Effect, EmpireDef, EmpireId, LeaderDef, LeaderId, PlayerId, Ruler, SkirmishSetup};

use crate::rng::SplitMix;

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
    files.push(("chinese5", include_str!("../../../assets/data/empires/chinese5.roe").to_owned()));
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

/// What sets the deal of the empires apart from what else is drawn from a
/// match's seed.
const DEAL: u64 = 0x7275_6c65_7273;

/// Every player's empire and leader in the match `setup` describes, seeded
/// with `seed`, in player order (player 1 first): the humans' as they chose
/// (`None` for a choice that isn't in the data), then the computer
/// opponents', drawn from the empires nobody else leads (every empire, if
/// they are all taken), each under one of its leaders. With more opponents
/// than those empires, they come round again under their next leader. An
/// opponent whose ruler `setup` names ([`SkirmishSetup::rulers`]) leads
/// that one.
///
/// The seed puts every empire in one order, and whoever is taken is passed
/// over: a player who picks another empire meets the same rivals, but for
/// that one.
///
/// The sim, the server and every client deal them alike from this.
pub fn rulers_of(setup: &SkirmishSetup, seed: u64, data: &EmpireData) -> Vec<Option<Ruler>> {
    let humans = usize::from(setup.human_count());
    let players = usize::from(setup.player_count());
    let named = |index: usize| setup.rulers.get(index).cloned().flatten();
    let mut rulers: Vec<Option<Ruler>> = (0..players)
        .map(|index| named(index).filter(|ruler| data.is_ruler(ruler)))
        .collect();

    let mut draw = SplitMix(seed ^ DEAL);
    let led_by_someone = |empire: &&EmpireDef| !empire.leaders.is_empty();
    let mut order: Vec<&EmpireDef> = data.empires.values().filter(led_by_someone).collect();
    order.sort_by(|a, b| a.id.0.cmp(&b.id.0));
    for last in (1..order.len()).rev() {
        order.swap(last, draw.below(last + 1));
    }
    // Each with the leader who comes first.
    let order: Vec<(&EmpireDef, usize)> = order
        .into_iter()
        .map(|empire| (empire, draw.below(empire.leaders.len())))
        .collect();
    let taken = |empire: &EmpireDef| rulers.iter().flatten().any(|r| r.empire == empire.id);
    let mut free = order.clone();
    free.retain(|(empire, _)| !taken(empire));
    if free.is_empty() {
        free = order;
    }

    let opponents = rulers.iter_mut().skip(humans);
    for (index, ruler) in opponents.filter(|ruler| ruler.is_none()).enumerate() {
        // Without any empires in the data nobody leads one.
        *ruler = free.get(index % free.len().max(1)).map(|(empire, first)| {
            let round = index / free.len();
            let leader = &empire.leaders[(first + round) % empire.leaders.len()];
            Ruler {
                empire: empire.id.clone(),
                leader: leader.id.clone(),
            }
        });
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
