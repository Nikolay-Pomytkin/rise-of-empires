//! End-of-campaign history. The authoritative board stays put. Walk the
//! ownership changes backwards to recover the map before each decision.
use super::*;
use serde::{Deserialize, Serialize};
use sim::conquest::{Action, Neutral};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Chronicle {
    /// Older campaigns only have the recent text log. Never infer old battles from it.
    pub since: Option<u32>,
    pub steps: Vec<Step>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) enum Method {
    Fought(u64),
    Automatic,
    Claim,
    Overrun,
    Rival,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Step {
    pub turn: u32,
    pub from: String,
    pub to: String,
    pub attacker: EmpireId,
    pub defender: Option<EmpireId>,
    pub method: Method,
    pub result: Decision,
    // Other provinces transferred by this capture, in the same frame.
    pub inherited: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) enum Decision {
    Captured,
    Held,
    Draw,
}

impl Step {
    pub fn involves(&self, empire: &EmpireId) -> bool {
        self.attacker == *empire || self.defender.as_ref() == Some(empire)
    }

    pub fn won(&self, empire: &EmpireId) -> bool {
        match self.result {
            Decision::Captured => self.attacker == *empire,
            Decision::Held => self.defender.as_ref() == Some(empire),
            Decision::Draw => false,
        }
    }

    fn apply(&self, owners: &mut BTreeMap<String, EmpireId>, forward: bool) {
        if self.result != Decision::Captured {
            return;
        }
        let to = if forward {
            Some(&self.attacker)
        } else {
            self.defender.as_ref()
        };
        for id in std::iter::once(&self.to).chain(&self.inherited) {
            if let Some(empire) = to {
                owners.insert(id.clone(), empire.clone());
            } else {
                owners.remove(id);
            }
        }
    }
}

impl Run {
    /// A defensive result can also finish the remaining AI turns. Only
    /// the first decision belongs to the battle the player just resolved.
    pub(super) fn record(
        &mut self,
        board: &Board,
        events: &[TurnEvent],
        turn: u32,
        first: Option<Method>,
    ) {
        let human = &self.campaign.human;
        for (i, e) in events.iter().enumerate() {
            let result = match e.action {
                Action::March | Action::Invasion => continue,
                Action::Captured => Decision::Captured,
                Action::Repelled => Decision::Held,
                Action::Draw => Decision::Draw,
            };
            let attacker = e.before.owner(&e.from).expect("an expedition has an owner");
            let defender = e.before.owner(&e.to);
            let ours = attacker == human || defender == Some(human);
            if !ours && result != Decision::Captured {
                continue;
            }
            let method = match (i, first) {
                (0, Some(method)) => method,
                _ if !ours => Method::Rival,
                _ if defender.is_none() && board.provinces()[&e.to].neutral == Neutral::Claim => {
                    Method::Claim
                }
                _ => Method::Overrun,
            };
            let after = events
                .get(i + 1)
                .map_or(&self.campaign.position, |next| &next.before);
            let inherited = if result == Decision::Captured && defender.is_some() {
                board
                    .provinces()
                    .keys()
                    .filter(|&id| {
                        id != &e.to
                            && e.before.owner(id) == defender
                            && after.owner(id) == Some(attacker)
                    })
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            };
            self.chronicle
                .get_or_insert_with(|| Chronicle {
                    since: Some(turn + 1),
                    steps: Vec::new(),
                })
                .steps
                .push(Step {
                    turn: turn + 1,
                    from: e.from.clone(),
                    to: e.to.clone(),
                    attacker: attacker.clone(),
                    defender: defender.cloned(),
                    method,
                    result,
                    inherited,
                });
        }
    }
}

impl Chronicle {
    // Never trust a saved location as an index into the atlas.
    pub fn valid(&self, board: &Board, campaign: &Campaign) -> bool {
        let last = campaign.completed_turns.saturating_add(1);
        let mut turn = self.since.unwrap_or(1);
        let known = |empire: &EmpireId| {
            board
                .provinces()
                .keys()
                .any(|id| campaign.position.capital_of(id) == Some(empire))
        };
        turn > 0
            && turn <= last
            && self.steps.iter().all(|step| {
                let ordered = (turn..=last).contains(&step.turn);
                turn = step.turn;
                ordered
                    && known(&step.attacker)
                    && step.defender.as_ref().is_none_or(known)
                    && board
                        .provinces()
                        .get(&step.from)
                        .is_some_and(|p| p.routes.contains_key(&step.to))
                    && step
                        .inherited
                        .iter()
                        .all(|id| board.provinces().contains_key(id))
            })
    }
}

/// Only a cursor and one political map are needed, even for a long game.
/// The replay clock is presentation time and never advances the campaign.
pub(super) struct Reel {
    pub owners: BTreeMap<String, EmpireId>,
    pub cursor: usize,
    pub playing: bool,
    pub map_open: bool,
    pub highlights: Vec<usize>,
    pub peak: usize,
    pub battles: usize,
    pub wins: usize,
    pub seconds: u64,
    pub elapsed: f32,
    last: Option<f64>,
}

impl Reel {
    pub fn new(board: &Board, run: &Run, skip: bool) -> Self {
        let campaign = &run.campaign;
        let us = &campaign.human;
        let owners: BTreeMap<_, _> = board
            .provinces()
            .keys()
            .filter_map(|id| Some((id.clone(), campaign.position.owner(id)?.clone())))
            .collect();
        let mut held = owners.values().filter(|e| *e == us).count();
        let steps = run.steps();
        let mut reel = Self {
            owners,
            cursor: steps.len(),
            playing: false,
            map_open: false,
            highlights: vec![],
            peak: held,
            battles: 0,
            wins: 0,
            seconds: 0,
            elapsed: 0.,
            last: None,
        };
        for (i, s) in steps
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, s)| s.involves(us))
        {
            if s.result == Decision::Captured {
                let count = s.inherited.len() + 1;
                held = if s.attacker == *us {
                    held.saturating_sub(count)
                } else {
                    held + count
                };
                reel.peak = reel.peak.max(held);
            }
            if let Method::Fought(seconds) = s.method {
                reel.seconds = reel.seconds.saturating_add(seconds);
            }
            if matches!(s.method, Method::Fought(_) | Method::Automatic) {
                reel.battles += 1;
                reel.wins += usize::from(s.won(us));
            }
            reel.highlights.push(i + 1);
        }
        if !skip && !steps.is_empty() {
            reel.seek(steps, 0);
            reel.playing = true;
        }
        reel
    }

    pub fn seek(&mut self, steps: &[Step], target: usize) {
        let target = target.min(steps.len());
        while self.cursor > target {
            self.cursor -= 1;
            steps[self.cursor].apply(&mut self.owners, false);
        }
        while self.cursor < target {
            steps[self.cursor].apply(&mut self.owners, true);
            self.cursor += 1;
        }
        self.elapsed = 0.;
        self.last = None;
        self.playing = false;
    }

    pub fn advance(&mut self, steps: &[Step], now: f64) {
        if !self.playing {
            self.last = None;
            return;
        }
        if let Some(prev) = self.last.replace(now) {
            self.elapsed += (now - prev).clamp(0., 0.15) as f32;
        }
        let delay = match self.cursor.checked_sub(1).and_then(|i| steps.get(i)) {
            None => 1.2,
            Some(s) if s.method == Method::Rival => 0.35,
            _ => 1.65,
        };
        if self.elapsed >= delay {
            self.seek(steps, self.cursor + 1);
            self.playing = self.cursor < steps.len();
        }
    }
}

impl Run {
    pub(super) fn steps(&self) -> &[Step] {
        self.chronicle.as_ref().map_or(&[], |h| h.steps.as_slice())
    }
}
