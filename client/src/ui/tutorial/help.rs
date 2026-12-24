//! What keeps a player from getting stuck on a step: the tile it needs next
//! ([`focus`]), what the card says when something is in the way ([`snag`]),
//! what the step still costs, which the tutorial hands them when they can't
//! pay ([`price`]), and whether it can be done at all ([`out_of_reach`]).

use shared::{BuildingType, PlayerId, PlayerSnapshot, ResourceBundle, ResourceType, UnitType};

use super::facts::Facts;
use super::steps::{Goal, MARCHED};
use crate::session::MatchInfo;

/// The command card tile a step needs, outlined there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Focus {
    /// A building in the grid or catalog, or its tab when another is open.
    Building(BuildingType),
    /// Units on a training card.
    Train(Vec<UnitType>),
    /// Every soldier on a training card.
    TrainSoldiers,
    /// Ages or technologies in a table of research, by id.
    Research(Vec<String>),
    /// The market's cell that sells wood.
    SellWood,
    /// The scouts' order to explore.
    Explore,
    /// The army's order to attack along the way.
    AttackMove,
}

impl Focus {
    /// The building tile it outlines, if any.
    pub fn building(&self) -> Option<BuildingType> {
        match self {
            Focus::Building(building) => Some(*building),
            _ => None,
        }
    }

    /// Whether it outlines the training tile of `unit`.
    pub fn trains(&self, unit: UnitType) -> bool {
        match self {
            Focus::Train(wanted) => wanted.contains(&unit),
            Focus::TrainSoldiers => unit.is_military(),
            _ => false,
        }
    }

    /// Whether it outlines the cell of research `id`.
    pub fn researches(&self, id: &str) -> bool {
        matches!(self, Focus::Research(wanted) if wanted.iter().any(|want| want == id))
    }
}

/// The tile the player needs next for `goal`, if a tile is what they need.
pub fn focus(goal: Goal, facts: &Facts) -> Option<Focus> {
    if let Some(snag) = snag(goal, facts) {
        return snag.focus(facts);
    }
    let open_tracks = || {
        Focus::Research(
            facts
                .tracks_to_order()
                .iter()
                .map(|t| t.id.clone())
                .collect(),
        )
    };
    match goal {
        Goal::Placed(building) => Some(Focus::Building(building)),
        Goal::Cities(_) => Some(Focus::Building(BuildingType::TownCenter)),
        Goal::Citizens(_) => Some(Focus::Train(vec![UnitType::Citizen])),
        Goal::Soldiers(_) => Some(Focus::TrainSoldiers),
        Goal::Research => Some(open_tracks()),
        Goal::Scholars(_) => Some(Focus::Train(vec![UnitType::Scholar])),
        Goal::Exploring if facts.units_due(UnitType::Scout) == 0 => {
            Some(Focus::Train(vec![UnitType::Scout]))
        }
        Goal::Exploring => Some(Focus::Explore),
        // Once the research is in, and until the advance is ordered.
        Goal::Age(_) => (facts.tracks_done() >= facts.tracks_needed && facts.advancing.is_none())
            .then(|| Focus::Research(vec![facts.second_age.clone()])),
        Goal::Gold => Some(Focus::SellWood),
        Goal::Rare => (facts.units_due(UnitType::Merchant) == 0)
            .then(|| Focus::Train(vec![UnitType::Merchant])),
        Goal::TradeRoad => {
            (facts.units_due(UnitType::Caravan) == 0).then(|| Focus::Train(vec![UnitType::Caravan]))
        }
        Goal::Army(army) => Some(Focus::Train(
            army.iter()
                .filter(|(unit, count)| facts.units_due(*unit) < *count)
                .map(|(unit, _)| *unit)
                .collect(),
        )),
        Goal::March(_) => Some(Focus::AttackMove),
        Goal::SelectCitizens
        | Goal::RivalFalls
        | Goal::Rally
        | Goal::CapitalTaken
        | Goal::Victory => None,
    }
}

/// Fewer soldiers than this don't take a capital.
const LEAST_ARMY: u32 = 5;

/// Something besides its price that keeps the player from doing a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snag {
    /// Nobody left to build with.
    NoCitizens,
    /// The population is at its cap, and the step needs one more.
    FullHouse,
    /// A building the step needs is going up, and nobody is building it.
    Unattended(BuildingType),
    /// The level of a track the step's building waits for, not ordered.
    NeedsTrack(&'static str),
    /// The same, under way.
    AwaitsTrack(&'static str),
    /// Too few tracks ordered for the next age.
    FewTracks,
    /// A caravan that no longer trades.
    IdleCaravan,
    /// The first soldiers are gone.
    NoSoldiers,
    /// Too few soldiers left to go on with.
    LostArmy,
    /// The rival has their capital back.
    LostCity,
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The track whose first level unlocks a building the steps ask for.
fn waits_for(building: BuildingType) -> Option<&'static str> {
    match building {
        BuildingType::Stable => Some("military"),
        BuildingType::University => Some("science"),
        _ => None,
    }
}

/// What a track is needed for, as a sentence says it.
fn track_for(line: &str) -> &'static str {
    match line {
        "civic" => "which allows a second city",
        "science" => "which unlocks the university",
        _ => "which unlocks the stable",
    }
}

impl Snag {
    /// What the card says instead of the step's own second paragraph.
    pub fn text(self) -> String {
        match self {
            Snag::NoCitizens => {
                "You have no citizens left. Select your Small City and train one first.".to_owned()
            }
            Snag::FullHouse => "Your population is at its cap. Select units you can spare and \
                                press {delete} to make room."
                .to_owned(),
            Snag::Unattended(building) => format!(
                "Nobody is building your {}. Select a few citizens and right-click it.",
                building.noun()
            ),
            Snag::NeedsTrack(line) => format!(
                "First select your library and click the I in the {} row, {}.",
                capitalised(line),
                track_for(line)
            ),
            Snag::AwaitsTrack(line) => format!(
                "Your library is still working on {}, {}.",
                capitalised(line),
                track_for(line)
            ),
            Snag::FewTracks => "The next age asks for three tracks. Select your library and click \
                                the I in another row."
                .to_owned(),
            Snag::IdleCaravan => "Your caravan has stopped trading. Select it and right-click \
                                  your other city."
                .to_owned(),
            Snag::NoSoldiers => {
                "Your soldiers are gone. Train more at the barracks and set out again.".to_owned()
            }
            Snag::LostArmy => "Too few of your soldiers are left. Train more at the barracks and \
                               the stable, then set out again."
                .to_owned(),
            Snag::LostCity => "Your rival took their capital back. Select your army and \
                               right-click the city again."
                .to_owned(),
        }
    }

    fn focus(self, facts: &Facts) -> Option<Focus> {
        match self {
            Snag::NoCitizens => Some(Focus::Train(vec![UnitType::Citizen])),
            Snag::NeedsTrack(line) => facts
                .track(line)
                .map(|track| Focus::Research(vec![track.id.clone()])),
            Snag::FewTracks => Some(Focus::Research(
                facts
                    .tracks_to_order()
                    .iter()
                    .map(|t| t.id.clone())
                    .collect(),
            )),
            Snag::NoSoldiers | Snag::LostArmy => Some(Focus::TrainSoldiers),
            _ => None,
        }
    }
}

/// What is in the way of `goal`, if anything the player must see to first.
pub fn snag(goal: Goal, facts: &Facts) -> Option<Snag> {
    // A full population, for a step that is still short of someone.
    let full = |short: bool| (short && facts.room == 0).then_some(Snag::FullHouse);
    let unattended = |building| {
        (!facts.finished.contains(&building) && facts.unattended.contains(&building))
            .then_some(Snag::Unattended(building))
    };
    let crew = || {
        let none_due = facts.units_due(UnitType::Citizen) == 0;
        (facts.citizens == 0).then(|| full(none_due).unwrap_or(Snag::NoCitizens))
    };
    let track = |line: &'static str| {
        let track = facts.track(line).filter(|track| !track.done)?;
        Some(if track.ordered {
            Snag::AwaitsTrack(line)
        } else {
            Snag::NeedsTrack(line)
        })
    };
    let recruit = |unit: UnitType, count: u32| full(facts.units_due(unit) < count);
    let army = |least: u32, lost: Snag| {
        let short = facts.soldiers_due() < least;
        (facts.soldiers < least).then(|| full(short).unwrap_or(lost))
    };
    match goal {
        Goal::SelectCitizens => crew(),
        Goal::Placed(building) => crew().or_else(|| track(waits_for(building)?)),
        Goal::Cities(_) if facts.cities() < facts.city_limit => crew(),
        Goal::Cities(_) => crew().or_else(|| track("civic")),
        Goal::Citizens(count) => recruit(UnitType::Citizen, count),
        Goal::Soldiers(count) => {
            unattended(BuildingType::Barracks).or_else(|| full(facts.soldiers_due() < count))
        }
        Goal::RivalFalls => army(1, Snag::NoSoldiers),
        Goal::Research => unattended(BuildingType::Library),
        Goal::Exploring => {
            unattended(BuildingType::Barracks).or_else(|| recruit(UnitType::Scout, 1))
        }
        Goal::Age(_) => unattended(BuildingType::Library)
            .or_else(|| (facts.tracks_ordered() < facts.tracks_needed).then_some(Snag::FewTracks)),
        Goal::Scholars(count) => {
            unattended(BuildingType::University).or_else(|| recruit(UnitType::Scholar, count))
        }
        Goal::Gold => unattended(BuildingType::Market),
        Goal::Rare => unattended(BuildingType::Market).or_else(|| recruit(UnitType::Merchant, 1)),
        Goal::TradeRoad => {
            let cities = facts.finished_cities();
            let stopped = facts.finished.contains(&BuildingType::Market)
                && cities >= 2
                && facts.units_of(UnitType::Caravan) > 0
                && !facts.trading;
            unattended(BuildingType::Market)
                .or_else(|| {
                    let town = BuildingType::TownCenter;
                    (cities < 2 && facts.unattended.contains(&town))
                        .then_some(Snag::Unattended(town))
                })
                .or_else(|| recruit(UnitType::Caravan, 1))
                .or_else(|| stopped.then_some(Snag::IdleCaravan))
        }
        Goal::Rally => unattended(BuildingType::Barracks),
        Goal::Army(army) => unattended(BuildingType::Barracks)
            .or_else(|| unattended(BuildingType::Stable))
            .or_else(|| {
                let missing = |(unit, count): &(UnitType, u32)| facts.units_due(*unit) < *count;
                full(army.iter().any(missing))
            }),
        Goal::March(count) => army(count, Snag::LostArmy),
        Goal::CapitalTaken => army(LEAST_ARMY, Snag::LostArmy),
        Goal::Victory => facts.target().is_some().then_some(Snag::LostCity),
    }
}

/// What things cost the player now: units grow dearer with each one
/// ordered, and research cheaper with Science.
pub struct Prices<'a> {
    info: &'a MatchInfo,
    player: &'a PlayerSnapshot,
    discount: u32,
}

impl<'a> Prices<'a> {
    pub fn of(info: &'a MatchInfo, player: &'a PlayerSnapshot, discount: u32) -> Self {
        Self {
            info,
            player,
            discount,
        }
    }

    fn me(&self) -> PlayerId {
        self.player.id
    }

    fn building(&self, building: BuildingType) -> ResourceBundle {
        self.info
            .building_def(building)
            .map_or(ResourceBundle::ZERO, |def| def.cost)
    }

    /// The next `count` of a unit.
    fn units(&self, unit: UnitType, count: u32) -> ResourceBundle {
        let mut sum = ResourceBundle::ZERO;
        if let Some(def) = self.info.unit_def_of(Some(self.me()), unit) {
            for more in 0..count {
                sum += def.cost_for(self.player.ordered(unit) + more);
            }
        }
        sum
    }

    fn research(&self, id: &str) -> ResourceBundle {
        self.info
            .tech_tree()
            .research_price(id, self.discount)
            .map_or(ResourceBundle::ZERO, |(cost, _)| cost)
    }
}

/// The price of everything `goal` still asks the player to order.
pub fn price(goal: Goal, facts: &Facts, prices: &Prices) -> ResourceBundle {
    let none = ResourceBundle::ZERO;
    let up_to = |unit: UnitType, count: u32| {
        prices.units(unit, count.saturating_sub(facts.units_due(unit)))
    };
    let soldiers = |count: u32| {
        let missing = count.saturating_sub(facts.soldiers_due());
        prices.units(UnitType::Infantry, missing)
    };
    let track = |line: &str| {
        let open = facts.track(line).filter(|track| track.open());
        open.map_or(none, |track| prices.research(&track.id))
    };
    let tracks = || {
        let open = facts.tracks_to_order();
        let costs = open.iter().map(|track| prices.research(&track.id));
        costs.fold(none, |sum, cost| sum + cost)
    };
    // Someone to build with, for a player who has nobody.
    let crew = up_to(UnitType::Citizen, 1);
    match goal {
        Goal::SelectCitizens => crew,
        Goal::Placed(building) if facts.has(building) => none,
        Goal::Placed(building) => {
            crew + prices.building(building) + waits_for(building).map_or(none, track)
        }
        Goal::Cities(_) => crew + prices.building(BuildingType::TownCenter) + track("civic"),
        Goal::Citizens(count) => up_to(UnitType::Citizen, count),
        Goal::Soldiers(count) => soldiers(count),
        Goal::RivalFalls => soldiers(1),
        Goal::Research => tracks(),
        Goal::Scholars(count) => up_to(UnitType::Scholar, count),
        Goal::Exploring => up_to(UnitType::Scout, 1),
        Goal::Age(_) if facts.advancing.is_some() => none,
        Goal::Age(_) => tracks() + prices.research(&facts.second_age),
        Goal::Gold => ResourceBundle::new(0, shared::LOT, 0),
        Goal::Rare => up_to(UnitType::Merchant, 1),
        Goal::TradeRoad => up_to(UnitType::Caravan, 1),
        Goal::Army(army) => army
            .iter()
            .fold(none, |sum, (unit, count)| sum + up_to(*unit, *count)),
        Goal::March(_) | Goal::CapitalTaken | Goal::Victory if facts.target().is_some() => {
            soldiers(MARCHED)
        }
        Goal::Rally | Goal::March(_) | Goal::CapitalTaken | Goal::Victory => none,
    }
}

/// What the player lacks of `price` that their stores have room for. The
/// rest follows once they have spent it, so a gift never fills the stores.
pub fn shortfall(price: &ResourceBundle, facts: &Facts) -> ResourceBundle {
    let mut short = ResourceBundle::ZERO;
    for resource in ResourceType::ALL {
        let have = facts.stock.get(resource);
        let room = facts.storage.get(resource).saturating_sub(have);
        short.set(resource, price.get(resource).saturating_sub(have).min(room));
    }
    short
}

/// The buildings `goal` can't be met without.
fn relies_on(goal: Goal) -> &'static [BuildingType] {
    match goal {
        Goal::Placed(BuildingType::Farm) => &[BuildingType::Farm],
        Goal::Placed(BuildingType::LumberCamp) => &[BuildingType::LumberCamp],
        Goal::Placed(BuildingType::Mine) => &[BuildingType::Mine],
        Goal::Placed(BuildingType::Library) | Goal::Research | Goal::Age(_) => {
            &[BuildingType::Library]
        }
        Goal::Placed(BuildingType::Barracks)
        | Goal::Soldiers(_)
        | Goal::Exploring
        | Goal::Rally => &[BuildingType::Barracks],
        Goal::Placed(BuildingType::Market) | Goal::Gold | Goal::Rare => &[BuildingType::Market],
        Goal::Placed(BuildingType::Temple) => &[BuildingType::Temple],
        Goal::TradeRoad => &[BuildingType::Market, BuildingType::TownCenter],
        Goal::Placed(BuildingType::Stable) => &[BuildingType::Stable],
        Goal::Placed(BuildingType::University) | Goal::Scholars(_) => &[BuildingType::University],
        Goal::Army(_) => &[BuildingType::Barracks, BuildingType::Stable],
        Goal::Cities(_) => &[BuildingType::TownCenter],
        _ => &[],
    }
}

/// Whether `goal` can't be met any more because a building it relies on is
/// missing and there is nowhere left to put one (`room` says where there
/// is). Such a step is passed over, and so are those that rely on it.
pub fn out_of_reach(goal: Goal, facts: &Facts, mut room: impl FnMut(BuildingType) -> bool) -> bool {
    let missing = |building: BuildingType| match building {
        // The city the match began with doesn't count: it is one more.
        BuildingType::TownCenter => facts.cities() < 2,
        _ => !facts.has(building),
    };
    relies_on(goal)
        .iter()
        .any(|&building| missing(building) && !room(building))
        // These wait for an age that takes a library.
        || (matches!(
            goal,
            Goal::Placed(BuildingType::Market | BuildingType::Temple)
        ) && facts.age < 2
            && !facts.has(BuildingType::Library))
}
