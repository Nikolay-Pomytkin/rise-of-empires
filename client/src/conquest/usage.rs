//! Only committed strategic decisions and human gains make reports.
//! Previews, rejected orders and replaying the chronicle never pass here.
use super::{Board, Campaign, CampaignAction as Action, Conquest, Order, Starts, TurnEvent, World};

impl Conquest {
    pub(crate) fn take_usage(&mut self) -> Vec<(Action, u32)> {
        self.world
            .as_mut()
            .map(|w| std::mem::take(&mut w.usage))
            .unwrap_or_default()
    }
}

impl World {
    pub(super) fn record_order(&mut self, order: &Order, events: &[TurnEvent], completed: u32) {
        let Some(run) = &self.run else { return };
        let turn = completed.saturating_add(1);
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
