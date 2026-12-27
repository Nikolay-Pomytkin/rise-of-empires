//! The human earns one card per direct conquest. Track its source even after
//! spending it, so losing and recapturing a province cannot refill the hand.
use super::*;
use crate::conquest::Route;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Card {
    Reinforcements,
    Provisions,
    Engineers,
    Fleet,
}

impl Card {
    pub const EXTRA_TROOPS: u32 = 2;
    pub const ALL: [Self; 4] = [
        Self::Reinforcements,
        Self::Provisions,
        Self::Engineers,
        Self::Fleet,
    ];

    pub fn prize(id: &str) -> Self {
        match id {
            "britain" | "caribbean" | "japan" | "indies" | "north" | "balkans" | "iberia"
            | "korea" | "maghreb" | "australasia" => Self::Fleet,
            _ => match reward(id) {
                Reward::Bastion => Self::Engineers,
                Reward::Trade => Self::Provisions,
                Reward::Supply => Self::Reinforcements,
            },
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Reinforcements => "Reinforcements",
            Self::Provisions => "Provisions",
            Self::Engineers => "Engineers",
            Self::Fleet => "Naval escort",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Reinforcements => "Start with two extra soldiers.",
            Self::Provisions => "Start with 150 extra food and 150 extra wood.",
            Self::Engineers => "Build a free fort in a province you own.",
            Self::Fleet => "Start a sea battle with a warship off your coast.",
        }
    }

    fn fits(self, battle: &Battle) -> bool {
        battle.instant.is_none()
            && self != Self::Engineers
            && (self != Self::Fleet || battle.expedition.route == Route::Sea)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) enum Prize {
    Ready,
    Spent,
}

impl Campaign {
    pub fn prize(&self, id: &str) -> Option<Card> {
        (!self.prizes.contains_key(id) && self.position.capital_of(id) != Some(&self.human))
            .then(|| Card::prize(id))
    }

    pub fn cards(&self, card: Card) -> usize {
        self.prizes
            .iter()
            .filter(|(id, state)| **state == Prize::Ready && Card::prize(id) == card)
            .count()
    }

    pub(super) fn earn(&mut self, at: &str) -> Option<Card> {
        let card = self.prize(at)?;
        self.prizes.insert(at.to_owned(), Prize::Ready);
        Some(card)
    }

    fn spend(&mut self, card: Card) -> Result<(), String> {
        let (_, state) = self
            .prizes
            .iter_mut()
            .find(|(id, state)| **state == Prize::Ready && Card::prize(id) == card)
            .ok_or("You have no such card.")?;
        *state = Prize::Spent;
        self.record(format!("Played {}.", card.label()));
        Ok(())
    }

    pub fn free_fort(&mut self, board: &Board, at: &str) -> Result<(), String> {
        self.fort_site(board, at)?;
        self.spend(Card::Engineers)?;
        self.build_fort(board, at);
        Ok(())
    }

    /// Defense is offered at a turn interruption. Commit only when the
    /// player chooses to fight it personally, never just for inspecting it.
    pub fn defend_with(&mut self, board: &Board, card: Card) -> Result<(), String> {
        let mut battle = self
            .pending()
            .filter(|b| b.defending && b.card.is_none() && self.current(board, b))
            .ok_or("No uncommitted defense.")?
            .clone();
        self.commit_card(&mut battle, card)?;
        self.pending = Some(battle);
        Ok(())
    }

    pub(super) fn commit_card(&mut self, battle: &mut Battle, card: Card) -> Result<(), String> {
        if !card.fits(battle) {
            return Err("This card does not apply to that expedition.".into());
        }
        self.spend(card)?;
        battle.attach(card);
        Ok(())
    }

    pub(super) fn matches_card(&self, mut expected: Battle, actual: &Battle) -> bool {
        if let Some(card) = actual.card {
            if !card.fits(&expected)
                || !self
                    .prizes
                    .iter()
                    .any(|(id, state)| *state == Prize::Spent && Card::prize(id) == card)
            {
                return false;
            }
            expected.attach(card);
        }
        expected == *actual
    }
}

impl Battle {
    fn attach(&mut self, card: Card) {
        // Keep the seed, terrain and rival fixed. A result from an
        // unassisted attempt must not resolve a battle with a bonus.
        let mut key = StateHasher::new();
        key.u64(self.token);
        key.u8(card as u8);
        self.token = key.finish();
        self.card = Some(card);
    }
}
