//! Orders on the campaign board. Only an unresolved encounter interrupts a
//! round. The order of the rivals comes from the seed and round, so even a
//! defense resumed from disk continues with exactly the next empire.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use shared::{EmpireId, StateHasher};

use super::{Board, Deployment, Expedition, Neutral, Position, Starts, Target, MAX_STRENGTH};
use crate::rng::SplitMix;

mod cards;
pub use cards::Card;
use cards::Prize;
mod rivals;
#[cfg(test)]
mod tests;

pub const RECRUIT_COST: u32 = 12;
pub const CARD_COST: u32 = 12;
pub const FORTIFY_COST: u32 = 8;
pub const IMPROVE_COST: u32 = 12;
const LOG_LINES: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reward {
    Trade,
    Supply,
    Bastion,
}

/// Bonuses follow the land, including provinces inherited on annexation.
pub fn reward(at: &str) -> Reward {
    match at {
        "rhine" | "balkans" | "anatolia" | "persia" | "korea" | "horn" | "maghreb" | "west"
        | "mexico" | "orinoco" | "andes" => Reward::Bastion,
        "gaul" | "danube" | "russia" | "steppe" | "mongolia" | "china" | "nile" | "sahel"
        | "congo" | "canada" | "amazon" | "pampas" | "australasia" => Reward::Supply,
        _ => Reward::Trade,
    }
}

impl Reward {
    pub fn label(self) -> &'static str {
        match self {
            Self::Trade => "Trade",
            Self::Supply => "Supply",
            Self::Bastion => "Bastion",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Trade => "+2 tribute each turn",
            Self::Supply => "+1 to the army limit",
            Self::Bastion => "+1 defense here",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Instant {
    Claim,
    Overrun,
}

/// The result from the perspective of the human in seat one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Victory,
    Defeat,
    Draw,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Battle {
    pub token: u64,
    /// Stable for this route and turn. Previewing, saving and reloading
    /// never reroll the battlefield or the automatic result.
    pub seed: u64,
    pub expedition: Expedition,
    pub attack_strength: u32,
    pub defense_strength: u32,
    pub attacker_odds: u32,
    pub defending: bool,
    pub instant: Option<Instant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
    /// Per-minute rates at commitment, in seat order. Battles saved before
    /// provincial supplies finish under their original rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supplies: Option<[shared::ResourceBundle; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deployment: Option<Deployment>,
}

/// Ephemeral, ordered facts for the atlas. The campaign has already
/// applied them. Neither playback nor saved campaigns need to run orders.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    March,
    Captured,
    Repelled,
    Draw,
    Invasion,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TurnEvent {
    pub before: Position,
    pub forts: BTreeSet<String>,
    pub from: String,
    pub to: String,
    pub action: Action,
    pub earned: Option<Card>,
}

impl Battle {
    fn attacker_wins(&self) -> bool {
        SplitMix(self.seed ^ 0xa01e_e45a_59d6_f12b).below(100) < self.attacker_odds as usize
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Campaign {
    pub human: EmpireId,
    pub seed: u64,
    pub starts: Starts,
    pub position: Position,
    pub completed_turns: u32,
    tribute: BTreeMap<String, u32>,
    forts: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    improvements: BTreeMap<String, u8>,
    moved: bool,
    attacked: bool,
    targeted_last_turn: bool,
    pending: Option<Battle>,
    history: Vec<String>,
    #[serde(default)]
    prizes: BTreeMap<String, Prize>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    purchases: BTreeMap<u32, Prize>,
}

impl Campaign {
    pub fn new(board: &Board, human: EmpireId, starts: Starts, seed: u64) -> Result<Self, String> {
        let position = Position::new(board, starts, seed);
        if !position.owners.values().any(|e| e == &human) {
            return Err("Choose a playable empire.".into());
        }
        Ok(Self {
            human,
            seed,
            starts,
            completed_turns: 0,
            tribute: position.owners.values().map(|e| (e.0.clone(), 8)).collect(),
            position,
            forts: BTreeSet::new(),
            improvements: BTreeMap::new(),
            moved: false,
            attacked: false,
            targeted_last_turn: false,
            pending: None,
            history: Vec::new(),
            prizes: BTreeMap::new(),
            purchases: BTreeMap::new(),
        })
    }

    pub fn winner(&self) -> Option<&EmpireId> {
        self.position.winner()
    }

    pub fn defeated(&self) -> bool {
        !self.position.owners.values().any(|e| e == &self.human)
    }

    pub fn pending(&self) -> Option<&Battle> {
        self.pending.as_ref()
    }

    pub fn move_used(&self) -> bool {
        self.moved
    }

    pub fn attack_used(&self) -> bool {
        self.attacked
    }

    pub fn history(&self) -> &[String] {
        &self.history
    }

    fn record(&mut self, event: String) {
        if self.history.len() == LOG_LINES {
            self.history.remove(0);
        }
        self.history.push(format!(
            "Turn {} · {event}",
            self.completed_turns.saturating_add(1)
        ));
    }

    pub fn treasury(&self, who: &EmpireId) -> u32 {
        self.tribute.get(&who.0).copied().unwrap_or_default()
    }

    pub fn income(&self, who: &EmpireId) -> u32 {
        if !self.tribute.contains_key(&who.0) {
            return 0;
        }
        4 + self
            .position
            .owners
            .iter()
            .filter(|(_, owner)| *owner == who)
            .map(|(id, _)| if reward(id) == Reward::Trade { 3 } else { 1 })
            .sum::<u32>()
    }

    /// Losing a supply province may leave an army over the limit. It can
    /// keep serving, but the next recruitment must fit the new limit.
    pub fn army_limit(&self, who: &EmpireId) -> u32 {
        if !self.tribute.contains_key(&who.0) {
            return 0;
        }
        2 + self
            .position
            .owners
            .iter()
            .filter(|(id, owner)| *owner == who && reward(id) == Reward::Supply)
            .count() as u32
    }

    pub fn army_count(&self, who: &EmpireId) -> u32 {
        self.position
            .armies
            .iter()
            .filter(|id| self.position.owner(id) == Some(who))
            .count() as u32
    }

    pub fn fortified(&self, at: &str) -> bool {
        self.forts.contains(at)
    }

    fn ready(&self) -> Result<(), String> {
        if self.pending.is_some() {
            return Err("Finish the pending battle first.".into());
        }
        if self.defeated() || self.winner().is_some() {
            return Err("This campaign has ended.".into());
        }
        Ok(())
    }

    fn owned(&self, board: &Board, at: &str) -> Result<(), String> {
        self.ready()?;
        if !board.provinces.contains_key(at) || self.position.owner(at) != Some(&self.human) {
            return Err("Choose a province you control.".into());
        }
        Ok(())
    }

    pub fn can_move(&self, board: &Board, from: &str, to: &str) -> Result<(), String> {
        self.owned(board, from)?;
        self.owned(board, to)?;
        if self.moved {
            return Err("You already moved an army this turn.".into());
        }
        if !self.position.has_army(from) || self.position.has_army(to) {
            return Err("Move an army to a province without one.".into());
        }
        if !self.connected(board, from, to) {
            return Err("There is no route through your territory.".into());
        }
        Ok(())
    }

    fn connected(&self, board: &Board, from: &str, to: &str) -> bool {
        let owner = self.position.owner(from);
        board
            .distances(from, |id| self.position.owner(id) != owner)
            .contains_key(to)
    }

    fn event(&self, from: &str, to: &str, action: Action) -> TurnEvent {
        TurnEvent {
            before: self.position.clone(),
            forts: self.forts.clone(),
            from: from.into(),
            to: to.into(),
            action,
            earned: None,
        }
    }

    pub fn move_army(&mut self, board: &Board, from: &str, to: &str) -> Result<TurnEvent, String> {
        self.can_move(board, from, to)?;
        let event = self.event(from, to, Action::March);
        self.position.armies.remove(from);
        self.position.armies.insert(to.into());
        self.moved = true;
        self.record(format!(
            "Moved from {} to {}.",
            board.provinces[from].name, board.provinces[to].name
        ));
        Ok(event)
    }

    pub fn can_recruit(&self, board: &Board, at: &str) -> Result<(), String> {
        self.owned(board, at)?;
        if self.position.has_army(at) {
            return Err("An army is stationed here already.".into());
        }
        if self.army_count(&self.human) >= self.army_limit(&self.human) {
            return Err("Take a supply province to raise your army limit.".into());
        }
        if self.treasury(&self.human) < RECRUIT_COST {
            return Err(format!("An army costs {RECRUIT_COST} tribute."));
        }
        Ok(())
    }

    pub fn recruit(&mut self, board: &Board, at: &str) -> Result<(), String> {
        self.can_recruit(board, at)?;
        self.position.armies.insert(at.into());
        *self.tribute.get_mut(&self.human.0).unwrap() -= RECRUIT_COST;
        self.record(format!(
            "Recruited an army in {}.",
            board.provinces[at].name
        ));
        Ok(())
    }

    fn fort_site(&self, board: &Board, at: &str) -> Result<(), String> {
        self.owned(board, at)?;
        if self.fortified(at) {
            return Err("A fort already stands here.".into());
        }
        Ok(())
    }

    pub fn can_fortify(&self, board: &Board, at: &str) -> Result<(), String> {
        self.fort_site(board, at)?;
        if self.treasury(&self.human) < FORTIFY_COST {
            return Err(format!("A fort costs {FORTIFY_COST} tribute."));
        }
        Ok(())
    }

    pub fn fortify(&mut self, board: &Board, at: &str) -> Result<(), String> {
        self.can_fortify(board, at)?;
        *self.tribute.get_mut(&self.human.0).unwrap() -= FORTIFY_COST;
        self.build_fort(board, at);
        Ok(())
    }

    fn build_fort(&mut self, board: &Board, at: &str) {
        self.forts.insert(at.into());
        self.record(format!("Fortified {}.", board.provinces[at].name));
    }

    pub(super) fn improvements(&self, id: &str) -> u8 {
        self.improvements.get(id).copied().unwrap_or_default()
    }

    pub fn can_improve(&self, board: &Board, id: &str) -> Result<(), String> {
        self.owned(board, id)?;
        if !self.fortified(id) {
            return Err("Build a fort first.".into());
        }
        if self.strength(board, id) >= MAX_STRENGTH {
            return Err("This province is at full strength.".into());
        }
        if self.treasury(&self.human) < IMPROVE_COST {
            return Err(format!("An upgrade costs {IMPROVE_COST} tribute."));
        }
        Ok(())
    }

    pub fn improve(&mut self, board: &Board, id: &str) -> Result<(), String> {
        self.can_improve(board, id)?;
        *self.tribute.get_mut(&self.human.0).unwrap() -= IMPROVE_COST;
        *self.improvements.entry(id.into()).or_default() += 1;
        self.record(format!(
            "Raised {} to strength {}.",
            board.provinces[id].name,
            self.strength(board, id)
        ));
        Ok(())
    }

    pub fn preview(&self, board: &Board, from: &str, to: &str) -> Result<Battle, String> {
        self.owned(board, from)?;
        if self.attacked {
            return Err("You already attacked this turn.".into());
        }
        if !self.position.has_army(from) {
            return Err("Choose a province with an army.".into());
        }
        let expedition = self
            .position
            .preview(board, from, to)
            .ok_or("Choose a neighboring province outside your empire.")?;
        Ok(self.forecast(board, expedition))
    }

    /// Every adjacent ally sends two points of support. The original seat
    /// remains a capital site even after the first empire has fallen.
    fn forecast(&self, board: &Board, expedition: Expedition) -> Battle {
        let target = &expedition.to;
        let attack = 2 + 2 * expedition.attacking_support.len() as u32;
        let bastion = u32::from(reward(target) == Reward::Bastion);
        let defense = match &expedition.target {
            Target::Neutral(Neutral::Claim) => 0,
            Target::Neutral(Neutral::Settle) => 1 + bastion,
            Target::Neutral(Neutral::Hold) => 2 + bastion,
            Target::Neutral(Neutral::Stronghold) | Target::Rival { .. } => {
                u32::from(self.strength(board, target))
                    + 2 * u32::from(expedition.defended_by_army)
                    + 2 * expedition.defending_support.len() as u32
            }
        };
        let instant = if defense == 0 {
            Some(Instant::Claim)
        } else if attack >= 3 * defense && self.position.capital_of(target).is_none() {
            Some(Instant::Overrun)
        } else {
            None
        };

        // Keep a given route's battlefield the same even if a different
        // force marches on it. Bind the receipt for a win to that force
        // and to the position in which it fought.
        let mut key = StateHasher::new();
        key.u64(self.seed);
        key.str(&self.human.0);
        key.bool(self.starts == Starts::Shuffled);
        key.u32(self.completed_turns);
        key.str(&expedition.attacker.0);
        key.str(&expedition.from);
        key.str(target);
        let seed = SplitMix(key.finish()).next();
        for (id, founder) in &self.position.capitals {
            key.str(id);
            key.str(&founder.0);
        }
        for (empire, balance) in &self.tribute {
            key.str(empire);
            key.u32(*balance);
        }
        key.bool(self.moved);
        key.bool(self.targeted_last_turn);
        for (id, owner) in &self.position.owners {
            key.str(id);
            key.str(&owner.0);
            key.bool(self.position.has_army(id));
            key.bool(self.fortified(id));
        }
        for (id, extra) in &self.improvements {
            key.str(id);
            key.u8(*extra);
        }
        let defending = self.position.owner(target) == Some(&self.human);
        let rival = if defending {
            Some(&expedition.attacker)
        } else {
            self.position.owner(target)
        };
        let supplies = (defending || expedition.attacker == self.human).then(|| {
            [
                self.supplies(board, &self.human),
                rival.map(|e| self.supplies(board, e)).unwrap_or_default(),
            ]
        });
        let deployment = supplies.map(|_| Deployment {
            strength: self.strength(board, target),
            wonders: [
                self.wonders(board, &self.human),
                rival.map(|e| self.wonders(board, e)).unwrap_or_default(),
            ],
        });
        Battle {
            deployment,
            supplies,
            seed,
            token: key.finish(),
            expedition,
            defending,
            attack_strength: attack,
            defense_strength: defense,
            attacker_odds: if instant.is_some() {
                100
            } else {
                (100 * attack + (attack + defense) / 2) / (attack + defense)
            },
            instant,
            card: None,
        }
    }

    pub fn attack(
        &mut self,
        board: &Board,
        from: &str,
        to: &str,
    ) -> Result<Vec<TurnEvent>, String> {
        self.attack_with(board, from, to, None)
    }

    pub fn attack_with(
        &mut self,
        board: &Board,
        from: &str,
        to: &str,
        card: Option<Card>,
    ) -> Result<Vec<TurnEvent>, String> {
        let mut battle = self.preview(board, from, to)?;
        if let Some(card) = card {
            self.commit_card(&mut battle, card)?;
        }
        self.attacked = true;
        if battle.instant.is_some() {
            return Ok(vec![self.finish(board, &battle, true)]);
        }
        self.pending = Some(battle);
        Ok(Vec::new())
    }

    /// Fail closed even if the caller has replaced the position, e.g. by
    /// restoring the wrong side of a save. Exact support and owner matter.
    fn current(&self, board: &Board, battle: &Battle) -> bool {
        let e = &battle.expedition;
        battle.instant.is_none()
            && if battle.defending {
                !self.targeted_last_turn
                    && e.attacker != self.human
                    && self.position.owner(&e.to) == Some(&self.human)
            } else {
                self.attacked && e.attacker == self.human
            }
            && self
                .position
                .preview(board, &e.from, &e.to)
                .is_some_and(|now| self.matches_card(self.forecast(board, now), battle))
    }

    pub fn resolve(
        &mut self,
        board: &Board,
        token: u64,
        outcome: Outcome,
    ) -> Result<Vec<TurnEvent>, String> {
        if !self
            .pending()
            .is_some_and(|b| b.token == token && self.current(board, b))
        {
            return Err("This result does not match the pending battle.".into());
        }
        let battle = self.pending.take().unwrap();
        let event = match outcome {
            Outcome::Victory => self.finish(board, &battle, !battle.defending),
            Outcome::Defeat => self.finish(board, &battle, battle.defending),
            Outcome::Draw => {
                // The attack is spent. Neither army moves or disbands.
                let name = &board.provinces[&battle.expedition.to].name;
                self.record(format!("The battle for {name} ended in a draw."));
                self.event(&battle.expedition.from, &battle.expedition.to, Action::Draw)
            }
        };
        let mut events = vec![event];
        if battle.defending {
            self.rivals(board, Some(&battle.expedition.attacker), &mut events);
        }
        Ok(events)
    }

    pub fn auto_defend(&mut self, board: &Board) -> Result<Vec<TurnEvent>, String> {
        let battle = self
            .pending()
            .filter(|b| b.defending && b.card.is_none())
            .ok_or("Automatic resolution is only available on defense.")?;
        let outcome = if battle.attacker_wins() {
            Outcome::Defeat
        } else {
            Outcome::Victory
        };
        self.resolve(board, battle.token, outcome)
    }

    fn finish(&mut self, board: &Board, battle: &Battle, captured: bool) -> TurnEvent {
        let attack = &battle.expedition;
        let name = &board.provinces[&attack.to].name;
        let attacker = &attack.attacker;
        let who = capitalized(attacker);
        let mut change = self.event(
            &attack.from,
            &attack.to,
            if captured {
                Action::Captured
            } else {
                Action::Repelled
            },
        );
        if captured {
            assert!(self.position.capture(board, attack));
            self.forts.remove(&attack.to);
            self.improvements.remove(&attack.to);
            let mut event = match battle.instant {
                Some(Instant::Claim) => format!("{who} claimed {name}."),
                Some(Instant::Overrun) => format!("{who} overran {name}."),
                None => format!("{who} took {name}."),
            };
            if let Target::Rival {
                owner,
                annexes_empire,
                ..
            } = &attack.target
            {
                if *annexes_empire {
                    self.tribute.remove(&owner.0);
                    event.push_str(&format!(" {} fell.", capitalized(owner)));
                } else {
                    self.regroup(owner);
                }
            }
            if let Some(wonder) = board.provinces[&attack.to].wonder {
                event.push_str(&format!(" Gained {}.", wonder.name()));
            }
            if attacker == &self.human {
                change.earned = self.earn(&attack.to);
                if let Some(card) = change.earned {
                    event.push_str(&format!(" Earned {}.", card.label()));
                }
            }
            self.record(event);
        } else {
            self.position.armies.remove(&attack.from);
            self.regroup(attacker);
            self.record(format!("{who} failed to take {name}."));
        }
        change
    }

    /// A defeated expedition disbands, but a living empire is never
    /// stranded without an army (even if its treasury is empty).
    fn regroup(&mut self, who: &EmpireId) {
        if self.army_count(who) == 0 {
            let home = self
                .position
                .capitals
                .iter()
                .find(|(_, founder)| *founder == who)
                .expect("every empire has an original seat")
                .0;
            self.position.armies.insert(home.clone());
        }
    }

    pub fn end_turn(&mut self, board: &Board) -> Result<Vec<TurnEvent>, String> {
        self.ready()?;
        let mut events = Vec::new();
        self.rivals(board, None, &mut events);
        Ok(events)
    }

    /// Validate after deserialization, before restoring any battle. Save
    /// the actual shuffled seats rather than re-rolling them on load.
    pub fn validate(&self, board: &Board) -> Result<(), String> {
        let map = &self.position;
        let empires = |caps: &BTreeMap<String, EmpireId>| {
            caps.values().map(|e| e.0.clone()).collect::<BTreeSet<_>>()
        };
        let roster = empires(&board.homelands);
        if !roster.contains(&self.human.0)
            || map.capitals.len() != roster.len()
            || empires(&map.capitals) != roster
            || !map.capitals.keys().all(|id| map.owner(id).is_some())
            || (self.starts == Starts::Historical && map.capitals != board.homelands)
            || !board.open_routes(&map.capitals)
        {
            return Err("The capital sites do not match this world.".into());
        }
        let living: BTreeSet<_> = map
            .capitals
            .iter()
            .filter(|(id, founder)| map.owner(id) == Some(founder))
            .map(|(_, founder)| &founder.0)
            .collect();
        if !self.tribute.keys().eq(living)
            || !map
                .owners
                .iter()
                .all(|(id, e)| board.provinces.contains_key(id) && self.tribute.contains_key(&e.0))
            || !map
                .armies
                .iter()
                .chain(&self.forts)
                .all(|at| map.owner(at).is_some())
            || self.improvements.iter().any(|(id, n)| {
                !self.fortified(id)
                    || !(1..=3).contains(n)
                    || self.strength(board, id) > MAX_STRENGTH
            })
            || map.owners.values().any(|e| self.army_count(e) == 0)
        {
            return Err("The armies and provinces do not match their empires.".into());
        }
        if self
            .prizes
            .keys()
            .any(|id| !board.provinces.contains_key(id) || map.capital_of(id) == Some(&self.human))
            || self
                .purchases
                .keys()
                .any(|turn| *turn > self.completed_turns)
            || self.history.len() > LOG_LINES
            || self.completed_turns == u32::MAX
            || self
                .pending()
                .is_some_and(|battle| self.defeated() || !self.current(board, battle))
        {
            return Err("The saved turn or battle is inconsistent.".into());
        }
        Ok(())
    }
}

fn capitalized(who: &EmpireId) -> String {
    let mut name = who.0.clone();
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    name
}
