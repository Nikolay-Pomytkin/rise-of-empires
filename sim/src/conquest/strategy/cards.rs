//! Only marked provinces yield a card. Track its source even after
//! spending it, so losing and recapturing a province cannot refill the hand.
use super::*;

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

    // One stable draw per turn. Neither reloading nor playing a battle
    // changes the offer or advances a rival's random stream.
    fn draw(seed: u64, turn: u32) -> Self {
        let mut rng = SplitMix(seed ^ 0xb731_4189_fad8_c631 ^ u64::from(turn));
        Self::ALL[rng.below(Self::ALL.len())]
    }

    /// Fixed sites across historical and shuffled starts.
    pub fn site(id: &str) -> Option<Self> {
        match id {
            "gaul" | "danube" | "mongolia" | "nile" | "canada" | "amazon" => {
                Some(Self::Reinforcements)
            }
            "italy" | "siberia" | "india" | "arabia" | "east" | "cape" => Some(Self::Provisions),
            "rhine" | "anatolia" | "persia" | "horn" | "mexico" | "andes" => Some(Self::Engineers),
            "britain" | "korea" | "north" | "maghreb" | "indies" | "caribbean" => Some(Self::Fleet),
            _ => None,
        }
    }

    // Older campaigns paid a prize everywhere. Keep those cards usable
    // even at sites that no longer grant a new one.
    fn earned(id: &str) -> Self {
        Self::site(id).unwrap_or_else(|| Self::legacy(id))
    }

    fn legacy(id: &str) -> Self {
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
            Self::Fleet => "Convoy",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Reinforcements => "Start with two extra soldiers.",
            Self::Provisions => "Start with 150 extra food and 150 extra wood.",
            Self::Engineers => "Start with 150 stone or build a free fort at home.",
            Self::Fleet => "Start with a warship by sea or 100 gold by land.",
        }
    }

    pub fn effect(self, sea: bool) -> &'static str {
        match self {
            Self::Engineers => "Start with 150 extra stone.",
            Self::Fleet if sea => "Start with a warship off your coast.",
            Self::Fleet => "Start with 100 extra gold.",
            _ => self.description(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) enum Prize {
    Ready,
    Spent,
}

impl Campaign {
    pub fn prize(&self, id: &str) -> Option<Card> {
        if self.prizes.contains_key(id) || self.position.capital_of(id) == Some(&self.human) {
            return None;
        }
        Card::site(id)
    }

    pub fn cards(&self, card: Card) -> usize {
        self.sources(card).count()
            + self
                .purchases
                .iter()
                .filter(|(turn, state)| {
                    **state == Prize::Ready && Card::draw(self.seed, **turn) == card
                })
                .count()
    }

    pub fn bought_this_turn(&self) -> Option<Card> {
        self.purchases
            .contains_key(&self.completed_turns)
            .then(|| Card::draw(self.seed, self.completed_turns))
    }

    pub fn can_buy_card(&self) -> Result<(), String> {
        self.ready()?;
        if self.bought_this_turn().is_some() {
            return Err("You can buy one card per turn.".into());
        }
        if self.treasury(&self.human) < CARD_COST {
            return Err(format!("A card costs {CARD_COST} tribute."));
        }
        Ok(())
    }

    pub fn buy_card(&mut self) -> Result<(), String> {
        self.can_buy_card()?;
        let card = Card::draw(self.seed, self.completed_turns);
        self.purchases.insert(self.completed_turns, Prize::Ready);
        *self.tribute.get_mut(&self.human.0).unwrap() -= CARD_COST;
        self.record(format!("Bought {} for {CARD_COST} tribute.", card.label()));
        Ok(())
    }

    pub fn sources(&self, card: Card) -> impl Iterator<Item = &str> {
        self.prizes
            .iter()
            .filter(move |(id, state)| **state == Prize::Ready && Card::earned(id) == card)
            .map(|(id, _)| id.as_str())
    }

    pub(super) fn earn(&mut self, at: &str) -> Option<Card> {
        let card = self.prize(at)?;
        self.prizes.insert(at.to_owned(), Prize::Ready);
        Some(card)
    }

    fn spend(&mut self, card: Card) -> Result<(), String> {
        let state = self
            .prizes
            .iter_mut()
            .map(|(id, state)| (Card::earned(id), state))
            .chain(
                self.purchases
                    .iter_mut()
                    .map(|(turn, state)| (Card::draw(self.seed, *turn), state)),
            )
            .find_map(|(kind, state)| (kind == card && *state == Prize::Ready).then_some(state))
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
        if battle.instant.is_some() {
            return Err("This card does not apply to that expedition.".into());
        }
        self.spend(card)?;
        battle.attach(card);
        Ok(())
    }

    pub(super) fn matches_card(&self, mut expected: Battle, actual: &Battle) -> bool {
        if actual.deployment.is_none() && self.improvements.is_empty() {
            expected.deployment = None;
        }
        if actual.supplies.is_none() {
            expected.supplies = None;
        }
        if let Some(card) = actual.card {
            if expected.instant.is_some()
                || !(self
                    .prizes
                    .iter()
                    .any(|(id, state)| *state == Prize::Spent && Card::earned(id) == card)
                    || self.purchases.iter().any(|(turn, state)| {
                        *state == Prize::Spent && Card::draw(self.seed, *turn) == card
                    }))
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
