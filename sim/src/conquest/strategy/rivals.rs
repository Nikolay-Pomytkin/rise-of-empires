//! A rival takes one strategic turn without running a hidden skirmish.
//! Use the same supply, movement, fortification and combat rules as the player.

use super::*;
use crate::conquest::TURNS_PER_AGE;

impl Campaign {
    /// Include fallen nations in the shuffle so a capitulation never moves
    /// a remaining turn across the cursor of a saved defensive battle.
    fn order(&self, board: &Board) -> Vec<EmpireId> {
        let mut order: Vec<_> = board
            .homelands
            .values()
            .filter(|e| **e != self.human)
            .cloned()
            .collect();
        let mut rng = SplitMix(self.seed ^ u64::from(self.completed_turns).rotate_left(32));
        for i in (1..order.len()).rev() {
            let other = rng.below(i + 1);
            order.swap(i, other);
        }
        order
    }

    pub(super) fn rivals(
        &mut self,
        board: &Board,
        after: Option<&EmpireId>,
        events: &mut Vec<TurnEvent>,
    ) {
        let order = self.order(board);
        let start = after
            .and_then(|last| order.iter().position(|id| id == last))
            .map_or(0, |i| i + 1);
        // The player gets at least one uninterrupted round between
        // invasions, even after an overrun or a lost province.
        let mut targeted = after.is_some();
        for empire in &order[start..] {
            if self.defeated() || self.winner().is_some() {
                return;
            }
            if !self.tribute.contains_key(&empire.0) {
                continue;
            }
            self.prepare(board, empire, events);
            if let Some(battle) = self.choose(board, empire, targeted || self.targeted_last_turn) {
                if battle.defending && battle.instant.is_none() {
                    events.push(self.event(
                        &battle.expedition.from,
                        &battle.expedition.to,
                        Action::Invasion,
                    ));
                    self.pending = Some(battle);
                    return;
                }
                targeted |= battle.defending;
                events.push(self.finish(board, &battle, battle.attacker_wins()));
            }
        }
        if self.defeated() || self.winner().is_some() {
            return;
        }
        for who in board.homelands.values() {
            let income = self.income(who);
            if let Some(purse) = self.tribute.get_mut(&who.0) {
                *purse = purse.saturating_add(income);
            }
        }
        self.moved = false;
        self.attacked = false;
        self.targeted_last_turn = targeted;
        self.completed_turns += 1;
        self.record(format!("Received {} tribute.", self.income(&self.human)));
    }

    fn prepare(&mut self, board: &Board, who: &EmpireId, events: &mut Vec<TurnEvent>) {
        let ours = |id: &str| self.position.owner(id) == Some(who);
        let frontier = |id: &str| {
            board.provinces[id]
                .routes
                .keys()
                .filter(|next| !ours(next))
                .count()
        };
        let priority =
            |id: &str| frontier(id) + 4 * usize::from(self.position.capital_of(id) == Some(who));
        let provinces = || board.provinces.keys().filter(|id| ours(id));
        let gaps = || provinces().filter(|id| !self.position.has_army(id) && frontier(id) > 0);
        // An exposed capital may be cut off. Move an interior army to
        // the best front it can actually reach, even in a split empire.
        let redeploy = provinces()
            .filter(|id| self.position.has_army(id) && frontier(id) == 0)
            .filter_map(|from| {
                gaps()
                    .filter(|to| self.connected(board, from, to))
                    .max_by_key(|to| priority(to))
                    .map(|to| (from, to))
            })
            .max_by_key(|(_, to)| priority(to));
        if let Some((from, to)) = redeploy {
            events.push(self.event(from, to, Action::March));
            self.position.armies.remove(from);
            self.position.armies.insert(to.clone());
            return;
        }
        // Keep tribute in reserve when a second army will do more than a fort.
        if self.army_count(who) < self.army_limit(who) {
            let vacancy = gaps().max_by_key(|id| priority(id));
            if let Some(to) = vacancy {
                if self.treasury(who) >= RECRUIT_COST {
                    *self.tribute.get_mut(&who.0).unwrap() -= RECRUIT_COST;
                    self.position.armies.insert(to.clone());
                }
                return;
            }
        }
        let fort = provinces()
            .filter(|id| !self.fortified(id) && frontier(id) > 0)
            .max_by_key(|id| priority(id));
        let purse = self.tribute.get_mut(&who.0).unwrap();
        if let Some(at) = fort.filter(|_| *purse >= FORTIFY_COST) {
            *purse -= FORTIFY_COST;
            self.forts.insert(at.clone());
        } else if fort.is_none() && *purse >= IMPROVE_COST + RECRUIT_COST {
            // Invest only surplus tribute, once every exposed province has a fort.
            let at = provinces()
                .filter(|id| frontier(id) > 0 && self.strength(board, id) < MAX_STRENGTH)
                .max_by_key(|id| priority(id));
            if let Some(id) = at {
                *self.tribute.get_mut(&who.0).unwrap() -= IMPROVE_COST;
                *self.improvements.entry(id.clone()).or_default() += 1;
            }
        }
    }

    fn choose(&self, board: &Board, who: &EmpireId, targeted: bool) -> Option<Battle> {
        let mut key = StateHasher::new();
        key.u64(self.seed);
        key.str(&who.0);
        let mut traits = SplitMix(key.finish());
        let bold = traits.below(2) == 0;
        key.u32(self.completed_turns);
        let mut rng = SplitMix(key.finish());
        let war = self.completed_turns >= 2 && rng.below(100) < if bold { 78 } else { 58 };
        let mut best = None;
        for from in self
            .position
            .armies
            .iter()
            .filter(|id| self.position.owner(id) == Some(who))
        {
            for to in board.provinces[from].routes.keys() {
                let Some(e) = self.position.preview(board, from, to) else {
                    continue;
                };
                let bonus = match &e.target {
                    Target::Neutral(_) => {
                        if bold {
                            5
                        } else {
                            20
                        }
                    }
                    Target::Rival {
                        owner,
                        capital_site,
                        annexes_empire,
                    } => {
                        // Allow the crowded European starts to expand before
                        // one victory can wipe another empire off the map.
                        if !war
                            || (*capital_site && self.completed_turns < 2 * TURNS_PER_AGE)
                            || (targeted && *owner == self.human)
                        {
                            continue;
                        }
                        if *annexes_empire {
                            40
                        } else {
                            0
                        }
                    }
                };
                let battle = self.forecast(board, e);
                let score = battle.attacker_odds + bonus + rng.below(25) as u32;
                if best.as_ref().is_none_or(|(value, _)| score > *value) {
                    best = Some((score, battle));
                }
            }
        }
        best.map(|(_, battle)| battle)
    }
}
