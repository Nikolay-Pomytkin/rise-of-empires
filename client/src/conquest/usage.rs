//! The setup screen, committed strategic decisions and human gains.
//! Previews, rejected orders and replaying the chronicle never pass here.
use super::{Board, Campaign, CampaignAction as Action, Conquest, Order, Starts, TurnEvent, World};

/// Local to this visit, never part of a save or the simulation.
#[derive(Default)]
pub(super) struct Discovery {
    pub(super) setup_drawn: bool,
    setup_reported: bool,
    first_order: Option<Action>,
}

impl Discovery {
    pub(super) fn committed(&mut self, out: &mut Vec<(Action, u32)>, turn: u32) {
        if let Some(first) = self.first_order.take() {
            out.push((first, turn));
        }
    }
}

impl Conquest {
    pub(crate) fn take_usage(&mut self, enabled: bool, seen: bool) -> Vec<(Action, u32)> {
        let Some(world) = &mut self.world else {
            return Vec::new();
        };
        let mut actions = std::mem::take(&mut world.usage);
        let discovery = &mut world.discovery;
        if !enabled {
            *discovery = Discovery::default();
            return Vec::new();
        }
        if std::mem::take(&mut discovery.setup_drawn)
            && seen
            && !discovery.setup_reported
            && page_visible()
        {
            discovery.setup_reported = true;
            actions.push((Action::Setup, 0));
        }
        // execute accepts at most one order per frame. Only an observed
        // start or restore can arm its next order, never a loaded position.
        for (action, _) in &actions {
            match action {
                Action::Historical | Action::Shuffled => {
                    discovery.first_order = Some(Action::FirstOrder)
                }
                Action::Resumed => discovery.first_order = Some(Action::FirstOrderAfterResume),
                _ => {}
            }
        }
        actions
    }
}

// Native occlusion is covered by Seen. A browser can still deliver a
// frame as the page goes into the background.
fn page_visible() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.document())
            .is_some_and(|document| !document.hidden())
    }
    #[cfg(not(target_arch = "wasm32"))]
    true
}

impl World {
    pub(super) fn record_order(&mut self, order: &Order, events: &[TurnEvent], completed: u32) {
        let Some(run) = &self.run else { return };
        let turn = completed.saturating_add(1);
        // play has already applied a human order successfully. Movement
        // and committing an expedition count even without a battle result.
        if *order != Order::Start {
            self.discovery.committed(&mut self.usage, turn);
        }
        let action = match order {
            Order::Start => Some(match run.campaign.starts {
                Starts::Historical => Action::Historical,
                Starts::Shuffled => Action::Shuffled,
            }),
            Order::Recruit => Some(Action::Recruit),
            Order::Fortify => Some(Action::Fortify),
            Order::Improve => Some(Action::Improve),
            Order::BuyCard => Some(Action::CardBought),
            Order::FreeFort => Some(Action::CardPlayed),
            Order::Attack if self.reserved.is_some() => Some(Action::CardPlayed),
            Order::End => Some(Action::EndTurn),
            Order::Auto => Some(Action::AutoDefense),
            _ => None,
        };
        if let Some(action) = action {
            self.usage.push((action, turn));
        }
        record_changes(&mut self.usage, &run.campaign, &self.board, events, turn);
    }
}

pub(super) fn record_changes(
    out: &mut Vec<(Action, u32)>,
    campaign: &Campaign,
    board: &Board,
    events: &[TurnEvent],
    turn: u32,
) {
    for e in events {
        if e.action != sim::conquest::Action::Captured
            || e.before.owner(&e.from) != Some(&campaign.human)
        {
            continue;
        }
        out.push((Action::Capture, turn));
        if e.earned.is_some() {
            out.push((Action::CardEarned, turn));
        }
        if board.provinces()[&e.to].wonder.is_some() {
            out.push((Action::WonderGained, turn));
        }
    }
    if campaign.defeated() {
        out.push((Action::Lost, turn));
    } else if campaign.winner() == Some(&campaign.human) {
        out.push((Action::Won, turn));
    }
}
