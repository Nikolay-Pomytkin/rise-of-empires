//! Changes to the strategic board only. Battle resolution, the turn order
//! and the decision to commit an expedition belong to the campaign.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use shared::EmpireId;

use super::{Board, Neutral, Route, Starts};

/// Original seats never move. Losing Gaul eliminates France once. Later
/// battles for Gaul can change its owner without eliminating that owner.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub(super) capitals: BTreeMap<String, EmpireId>,
    pub(super) owners: BTreeMap<String, EmpireId>,
    // An army is a marker in an owned province, not a set of battle units.
    pub(super) armies: BTreeSet<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Target {
    Neutral(Neutral),
    Rival {
        owner: EmpireId,
        /// Even a former seat counts towards victory and can't be overrun.
        capital_site: bool,
        /// Capturing a former seat does not eliminate its new owner.
        annexes_empire: bool,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Expedition {
    pub from: String,
    pub to: String,
    pub route: Route,
    pub attacker: EmpireId,
    pub target: Target,
    pub attacking_support: Vec<String>,
    pub defending_support: Vec<String>,
    pub defended_by_army: bool,
}

impl Position {
    pub fn new(board: &Board, starts: Starts, seed: u64) -> Self {
        let capitals = board.capitals(starts, seed);
        Self {
            owners: capitals.clone(),
            armies: capitals.keys().cloned().collect(),
            capitals,
        }
    }

    pub fn owner(&self, province: &str) -> Option<&EmpireId> {
        self.owners.get(province)
    }

    pub fn capital_of(&self, province: &str) -> Option<&EmpireId> {
        self.capitals.get(province)
    }

    pub fn has_army(&self, province: &str) -> bool {
        self.armies.contains(province)
    }

    pub fn winner(&self) -> Option<&EmpireId> {
        let mut seats = self.capitals.keys();
        let first = self.owner(seats.next()?)?;
        seats
            .all(|id| self.owner(id) == Some(first))
            .then_some(first)
    }

    /// Inspect an attack without spending a move. A neighboring army can
    /// support its side exactly once. The invading army cannot support itself.
    pub fn preview(&self, board: &Board, from: &str, to: &str) -> Option<Expedition> {
        let province = board.provinces().get(to)?;
        let route = *province.routes.get(from)?;
        let attacker = self.owner(from)?;
        let defender = self.owner(to);
        if !self.has_army(from) || defender == Some(attacker) || self.winner().is_some() {
            return None;
        }
        let target = match defender {
            Some(owner) => Target::Rival {
                owner: owner.clone(),
                capital_site: self.capital_of(to).is_some(),
                annexes_empire: self.capital_of(to) == Some(owner),
            },
            None => Target::Neutral(province.neutral),
        };
        let mut attacking_support = Vec::new();
        let mut defending_support = Vec::new();
        for id in province.routes.keys() {
            if id == from || !self.has_army(id) {
                continue;
            }
            if self.owner(id) == Some(attacker) {
                attacking_support.push(id.clone());
            } else if defender.is_some() && self.owner(id) == defender {
                defending_support.push(id.clone());
            }
        }
        Some(Expedition {
            from: from.to_owned(),
            to: to.to_owned(),
            route,
            attacker: attacker.clone(),
            target,
            attacking_support,
            defending_support,
            defended_by_army: self.has_army(to),
        })
    }

    /// Apply an already won attack or free claim. An obsolete preview must
    /// never transfer a different province or move someone else's army.
    pub fn capture(&mut self, board: &Board, attack: &Expedition) -> bool {
        if self.preview(board, &attack.from, &attack.to).as_ref() != Some(attack) {
            return false;
        }
        if let Target::Rival {
            owner,
            annexes_empire: true,
            ..
        } = &attack.target
        {
            // Bonuses follow the owner of their province. No separate
            // copies to transfer or accidentally award a second time.
            for (id, held_by) in &mut self.owners {
                if held_by == owner {
                    *held_by = attack.attacker.clone();
                    self.armies.remove(id);
                }
            }
        }
        self.owners
            .insert(attack.to.clone(), attack.attacker.clone());
        self.armies.remove(&attack.from);
        self.armies.insert(attack.to.clone());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_army_supports_the_invasion_without_leaving_its_province() {
        let board = Board::world(&crate::load_empire_data()).unwrap();
        let mut map = Position::new(&board, Starts::Historical, 0);
        map.owners.insert("rhine".into(), EmpireId::from("romans"));
        map.armies.insert("rhine".into());
        let attack = map.preview(&board, "italy", "gaul").unwrap();
        assert_eq!(attack.attacking_support, ["rhine"]);
        assert!(attack.defended_by_army);
        map.armies.remove("rhine");
        let changed = map.clone();
        assert!(!map.capture(&board, &attack));
        assert_eq!(map, changed);
        map.armies.insert("rhine".into());
        assert!(map.capture(&board, &attack));
        assert!(map.has_army("rhine"));
        assert!(map.has_army("gaul"));
    }

    #[test]
    fn holding_the_last_capital_wins_with_neutral_land_left() {
        let board = Board::world(&crate::load_empire_data()).unwrap();
        let mut map = Position::new(&board, Starts::Historical, 0);
        let rome = EmpireId::from("romans");
        for (id, owner) in &mut map.owners {
            if id != "gaul" {
                *owner = rome.clone();
            }
        }
        assert!(map.winner().is_none());
        let attack = map.preview(&board, "italy", "gaul").unwrap();
        assert!(map.capture(&board, &attack));
        assert_eq!(map.winner(), Some(&rome));
        assert!(map.owner("rhine").is_none());
        assert!(map.preview(&board, "gaul", "rhine").is_none());
    }
}
