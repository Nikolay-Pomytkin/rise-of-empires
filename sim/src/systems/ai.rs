//! Computer opponents.
//!
//! A computer player acts only through stamped commands, the same ones a
//! human sends, so it obeys every rule the command processor enforces and
//! cannot do anything a player could not. It goes by what a player in its
//! place would know (`ai/intel.rs`), and its scouts find out more. It decides
//! on a fixed cadence, and stamps its commands for the next tick.
//!
//! Opponents at one difficulty do not all play alike. Each has a temperament
//! ([`AiProfile::for_opponent`]): its own pace, targets, favoured resource
//! and build order, within bounds set by the difficulty. It is drawn from the
//! match seed and the player's id, and the small generator that also varies
//! the wait between decisions is seeded the same way and kept in
//! [`AiPlayers`], which the state hash covers. So the same world still
//! produces the same commands, and a match replays from its seed, setup, and
//! the human's input. A decision ([`decide`]) depends only on what it is
//! given, that generator's state included.

mod air;
mod assault;
mod breach;
mod castle;
mod economy;
mod fleet;
mod growth;
mod intel;
mod land;
mod muster;
mod scouts;
mod strategy;
mod styles;
mod tactics;
use air::Sky;
use breach::Shore;
use fleet::Fleet;
use intel::{Intel, Sight, Sighting};
use land::Standing;
#[cfg(test)]
pub(crate) use muster::{answer_to, expected};
use scouts::Scouting;
pub use strategy::Strategy;
use tactics::{ids, Campaign};

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::prelude::*;
use shared::{
    check_site, gold_per_trip, route_tiles, tile_grid_step, AiDifficulty, BuildingDef,
    BuildingType, EntityId, GameCommand, GameMap, LandRegions, Occupant, OccupantKind, Placement,
    PlayerId, QueueKind, Requirement, ResourceBundle, ResourceType, StampedCommand, TechId,
    Territory, UnitType, VictoryCondition, WorkDef, BORDER_RADIUS, TERRITORY_CITIES,
    WONDERS_TO_WIN,
};

use crate::{
    components::*,
    data::{AgeDef, GameData, Modifiers, PlayerModifiers, TechEffect},
    systems::{Exploration, Seen, TerritoryMap},
    world::{CommandBuffer, MapRares, PlayerState, Requirements, SimWorld, Victory, WorldMap},
    TickScheduler,
};

/// How one difficulty level plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiProfile {
    /// Its economic and military priorities: what suits the ruler it plays
    /// ([`Strategy::of_opponents`]).
    pub strategy: Strategy,
    /// Ticks between decisions.
    pub think_interval: u64,
    /// Citizens it trains up to in its opening, before its barracks.
    pub citizens: u32,
    /// Soldiers it trains up to in the first age.
    pub soldiers: u32,
    /// The army it aims for once it has grown, in percent of its population
    /// cap: from the first age's [`Self::soldiers`] its army grows to that
    /// by the Industrial Age (`Turn::army_wanted`). 0 keeps to `soldiers`.
    pub army_share: u32,
    /// The citizens it aims for past its opening, in percent of its
    /// population cap, where that is more than [`Self::citizens`] and the
    /// few each age adds (`Turn::citizens_wanted`).
    pub work_share: u32,
    /// Whether it founds more cities (up to [`MAX_TOWNS`] town centers; in
    /// a match won by wonders, a city for each wonder that wins it, if it
    /// builds wonders) once two thirds of its army is up, first researching
    /// what raises its city limit at a library when it is at the limit.
    pub expands: bool,
    /// Whether it builds what raises a city's output: a granary for its
    /// farms, a lumber mill for its lumber camps.
    pub improves: bool,
    /// Up to this many more ticks, drawn afresh each time, are added to the
    /// wait between decisions.
    pub think_jitter: u64,
    /// Citizens put on each resource, as shares of the workforce.
    pub work: [(ResourceType, u32); 3],
    /// It lays its barracks when this many citizens short of its target,
    /// rather than waiting for all of them.
    pub barracks_lead: u32,
    /// It founds its next city when this many soldiers short of the two
    /// thirds of its army it otherwise waits for.
    pub expand_lead: u32,
    /// Whether every city improvement comes before the soldiers, rather than
    /// only the one for the resource it is short of.
    pub improves_first: bool,
    /// How often, in percent, a citizen is given the second most needed job
    /// instead of the most needed one.
    pub whim: u64,
    /// After ordering a unit or a building it orders no other for a while:
    /// a different length each time, up to this many ticks.
    pub breather: u64,
    /// The tick from which it sends its army against its neighbours, once
    /// it has a wave to send. Before then it only defends.
    pub first_attack: u64,
    /// Whether it builds a stable and trains horsemen.
    pub rides: bool,
    /// The last age it goes up to (its order; 1 stays in the first). With a
    /// guard up in the first age and half its army in the others, it goes on
    /// up: more citizens, a library, each age's Library research and then
    /// the advance, fishing boats, a market or caravans for gold, a
    /// university with scholars for knowledge, and Commerce research when a
    /// price won't fit in its storehouses.
    pub last_age: u32,
    /// Wonders it builds, one at a time, once most of its army is up and
    /// what it earns pays for one before long. In a match won by wonders
    /// ([`VictoryCondition::Wonders`]) a level that builds any goes for all
    /// it takes to win, one in every city of its that has room: each as soon
    /// as it can pay for one, ahead of its next age. Only for its first does
    /// it save up.
    pub wonders: u32,
    /// Cities it founds in a match won by land
    /// ([`VictoryCondition::Territory`]), and never fewer than win one: each
    /// as soon as half its army is up and its city limit allows. It pushes
    /// its borders as early, stays at home while a countdown of its own runs,
    /// and stops a rival's by settling or by taking a city of theirs
    /// (`ai/land.rs`). At 0 it plays such a match like any other.
    pub land_cities: u32,
    /// Whether it turns on a rival who is close to a countdown there before
    /// it starts.
    pub foresees: bool,
    /// Squadrons of aircraft it keeps at each of its airfields once oil comes
    /// in, besides its army. A level that keeps any raids its rivals with them
    /// and guards its own against theirs (`ai/air.rs`); at 0 it does neither,
    /// and takes no notice of aircraft.
    pub squadrons: u32,
    /// Airfields it keeps, the second only in its last age.
    pub airfields: u32,
    /// Whether it raises a castle in its capital once its age allows one
    /// and most of its army is up.
    pub fortifies: bool,
    /// Whether it brings siege engines against cities: a siege factory once
    /// research unlocks one, and engines that follow its army.
    pub besieges: bool,
    /// Whether it mends its damaged buildings once the enemy has gone.
    pub mends: bool,
    /// Scouts it keeps while there is a rival it hasn't found. After that it
    /// keeps one, to look in on them.
    pub scouts: u32,
    /// The most warships it keeps, while its rivals live over the sea or once
    /// it has seen a rival's (`ai/fleet.rs`).
    /// At 0 it builds one at most, to go along with a landing, and takes no
    /// notice of anybody else's.
    pub warships: u32,
    /// Whether it trains the soldiers that beat those it has seen, and more
    /// of those its ruler makes stronger, rather than the usual mix; and
    /// more of them while raiders outnumber them at home.
    pub answers: bool,
    /// The soldiers it keeps, in percent of the largest army it knows a rival
    /// to have (`Turn::army_to_match`). They come before more citizens and
    /// before whatever it saves up for. 0 minds nobody's.
    pub keeps_pace: u32,
}

/// The even-handed workforce: food pays for every unit, wood for every
/// building, stone for the larger buildings.
const WORK_WEIGHTS: [(ResourceType, u32); 3] = [
    (ResourceType::Food, 3),
    (ResourceType::Wood, 3),
    (ResourceType::Stone, 2),
];

impl AiProfile {
    /// The plain form of a difficulty level, with no temperament: what
    /// every opponent at that level is a variation on.
    pub fn for_difficulty(difficulty: AiDifficulty) -> Self {
        let plain = Self {
            strategy: Strategy::Balanced,
            think_interval: 0,
            citizens: 0,
            soldiers: 0,
            army_share: 0,
            work_share: 0,
            expands: false,
            improves: false,
            think_jitter: 0,
            work: WORK_WEIGHTS,
            barracks_lead: 0,
            expand_lead: 0,
            improves_first: false,
            whim: 0,
            breather: 0,
            first_attack: 0,
            rides: false,
            last_age: 1,
            wonders: 0,
            land_cities: 0,
            foresees: false,
            squadrons: 0,
            airfields: 0,
            fortifies: false,
            besieges: false,
            mends: false,
            scouts: 0,
            warships: 0,
            answers: false,
            keeps_pace: 0,
        };
        match difficulty {
            // Minutes, at 20 ticks a second.
            AiDifficulty::Easy => Self {
                think_interval: 100,
                citizens: 4,
                soldiers: 2,
                // A few more soldiers with each age, no more.
                army_share: 9,
                first_attack: 15 * 60 * 20,
                // Up to the Medieval Age.
                last_age: 3,
                mends: true,
                scouts: 1,
                ..plain
            },
            AiDifficulty::Medium => Self {
                think_interval: 40,
                citizens: 6,
                soldiers: 4,
                army_share: 24,
                work_share: 22,
                improves: true,
                first_attack: 10 * 60 * 20,
                rides: true,
                last_age: 8,
                wonders: 1,
                land_cities: 4,
                squadrons: 2,
                airfields: 1,
                fortifies: true,
                besieges: true,
                mends: true,
                scouts: 2,
                warships: 6,
                answers: true,
                keeps_pace: 80,
                ..plain
            },
            AiDifficulty::Hard => Self {
                think_interval: 10,
                citizens: 8,
                soldiers: 12,
                army_share: 40,
                work_share: 42,
                expands: true,
                improves: true,
                first_attack: 6 * 60 * 20,
                rides: true,
                last_age: 8,
                wonders: 2,
                land_cities: 6,
                foresees: true,
                squadrons: 3,
                airfields: 2,
                fortifies: true,
                besieges: true,
                mends: true,
                scouts: 2,
                warships: 12,
                answers: true,
                keeps_pace: 95,
                ..plain
            },
            // The tutorial's rival: a small town and a guard of two, which
            // defend it, in the first age for good. Never sets out.
            AiDifficulty::Peaceful => Self {
                think_interval: 100,
                citizens: 4,
                soldiers: 2,
                first_attack: u64::MAX,
                ..plain
            },
        }
    }

    /// How `player` plays at `difficulty` in the match seeded with `seed`:
    /// the difficulty's plain profile with this opponent's temperament.
    ///
    /// The temperament stays within what the difficulty means. An opponent
    /// may be quicker or slower to decide and steadier or more dithering,
    /// want one more citizen and a somewhat larger or smaller army, lean
    /// its workforce towards one resource, raise its barracks early, found
    /// its next city a few soldiers sooner, or put its city before its army.
    /// It never gains what its level does not have: an easy opponent still
    /// neither improves its city nor expands, and how far it goes up the
    /// ages and how many wonders it builds are its level's alone. It also
    /// assigns some of its citizens on a whim and pauses for a different
    /// while after each purchase, so two opponents with the same leanings
    /// still drift apart. Its style comes on top
    /// ([`AiPlayers::take_styles`]).
    pub fn for_opponent(difficulty: AiDifficulty, seed: u64, player: PlayerId) -> Self {
        Self::opening(difficulty, seed, player).0
    }

    fn opening(difficulty: AiDifficulty, seed: u64, player: PlayerId) -> (Self, Dice) {
        let mut dice = Dice::for_opponent(seed, player);
        let profile = Self::for_difficulty(difficulty).tempered(&mut dice);
        (profile, dice)
    }

    fn tempered(mut self, dice: &mut Dice) -> Self {
        // 85% to 125% of the usual wait. On top of that each wait is longer
        // by a different amount every time: for a steady opponent up to a
        // quarter of the wait again, for a dithering one up to one and a
        // half times it.
        self.think_interval = (self.think_interval * (85 + dice.below(41)) / 100).max(1);
        self.think_jitter = self.think_interval * (25 + dice.below(126)) / 100;
        // The usual number of citizens, or one more.
        self.citizens += dice.below(2) as u32;
        // 80% to 120% of the usual army in its opening, and half as far
        // from the usual share of its population later on.
        let bold = dice.below(41) as u32;
        self.soldiers = ((self.soldiers * (80 + bold) + 50) / 100).max(1);
        self.army_share = (self.army_share * (90 + bold / 2) + 50) / 100;
        // Its own split of the workforce: the even-handed shares, doubled so
        // they can shift by less than a whole one, each raised by up to two
        // thirds for food and wood and by up to half for stone.
        for (index, most) in [(0, 4), (1, 4), (2, 2)] {
            self.work[index].1 = self.work[index].1 * 2 + dice.below(most + 1) as u32;
        }
        self.barracks_lead = dice.below(3) as u32;
        // Drawn even where they do not apply, so every level uses the dice
        // the same way.
        let (lead, city_first) = (dice.below(3) as u32, dice.below(2) == 1);
        if self.expands {
            self.expand_lead = lead;
        }
        self.improves_first = self.improves && city_first;
        // Up to one citizen in four goes where the whim takes it.
        self.whim = dice.below(26);
        // Between purchases, a pause of up to 2 to 12 seconds at 20 ticks a
        // second.
        self.breather = 40 + dice.below(201);
        // Its first attack up to two minutes later than its level's.
        self.first_attack = self
            .first_attack
            .saturating_add(dice.below(2 * 60 * 20 + 1));
        self
    }
}

/// A small seeded generator (SplitMix64): identical on every platform, and
/// its whole state is one number, which the state hash includes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Dice(u64);

impl Dice {
    /// The generator for one opponent of one match.
    fn for_opponent(seed: u64, player: PlayerId) -> Self {
        let mut dice = Self(seed ^ 0x6f70_706f_6e65_6e74 ^ (u64::from(player.0) << 56));
        // Start from a mixed state, so neighbouring seeds and ids begin far
        // apart.
        dice.0 = dice.next();
        dice
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number from 0 up to but not including `bound`. A bound that leaves
    /// no choice (0 or 1) gives 0 without rolling, so a profile with nothing
    /// left to chance never advances its dice.
    fn below(&mut self, bound: u64) -> u64 {
        if bound <= 1 {
            return 0;
        }
        // The high bits are the better ones.
        (self.next() >> 32) % bound
    }
}

#[derive(Clone, Debug)]
struct AiController {
    difficulty: AiDifficulty,
    /// How this opponent plays: its difficulty, with its own temperament
    /// and style.
    profile: AiProfile,
    /// Sequence number of this player's next command.
    next_sequence: u64,
    /// The tick of its next decision.
    next_think: u64,
    mind: Mind,
}

/// What an opponent carries from one decision to the next, besides what it
/// can see in the world.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Mind {
    /// Its source of chance: the wait between decisions, its whims, the
    /// length of its pauses.
    dice: Dice,
    /// It orders no unit or building before this tick (see
    /// [`AiProfile::breather`]).
    rest_until: u64,
    campaign: Campaign,
    /// The buildings it ordered at its last decision, each with how many of
    /// the kind it had then: one that didn't come was refused.
    ordered: Vec<(BuildingType, u32)>,
    /// Buildings it has given up on for a while.
    given_up: Vec<GivenUp>,
    /// What it was saving up when it last looked at what to buy: its
    /// workers go where that is short.
    saving: ResourceBundle,
    /// What it has seen of the others.
    intel: Intel,
    scouting: Scouting,
    fleet: Fleet,
}

/// A building it found no room for, or that the sim refused: it isn't tried
/// again before `until`, so whatever else it wants goes ahead meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct GivenUp {
    building: BuildingType,
    /// The town center in whose city there was no room, or `None` for
    /// anywhere.
    town: Option<EntityId>,
    until: u64,
}

impl Mind {
    /// Everything it carries besides its dice and its pause, in one number.
    fn fingerprint(&self) -> u64 {
        let mut h = shared::StateHasher::new();
        h.u64(self.campaign.fingerprint());
        h.len(self.ordered.len());
        for (building, had) in &self.ordered {
            h.u8(*building as u8);
            h.u32(*had);
        }
        h.len(self.given_up.len());
        for given_up in &self.given_up {
            h.u8(given_up.building as u8);
            h.u64(given_up.town.map_or(0, |town| town.0));
            h.u64(given_up.until);
        }
        for resource in ResourceType::ALL {
            h.u32(self.saving.get(resource));
        }
        h.u64(self.intel.fingerprint());
        h.u64(self.scouting.fingerprint());
        if let Some(fleet) = self.fleet.fingerprint() {
            h.u64(fleet);
        }
        h.finish()
    }
}

/// Where one computer opponent's mind is, as a saved match keeps it: the
/// sequence number of its next command, the tick of its next decision, its
/// generator's state, spending pause, any expedition in the field, the
/// buildings it has just ordered or given up on, what it is saving up, and
/// what it knows of the others and has its scouts and its ships do.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SavedOpponent {
    pub player: u8,
    pub next_sequence: u64,
    pub next_think: u64,
    pub dice: u64,
    pub rest_until: u64,
    #[serde(default)]
    campaign: Campaign,
    #[serde(default)]
    ordered: Vec<(BuildingType, u32)>,
    #[serde(default)]
    given_up: Vec<GivenUp>,
    #[serde(default)]
    saving: ResourceBundle,
    #[serde(default)]
    intel: Intel,
    #[serde(default)]
    scouting: Scouting,
    #[serde(default)]
    fleet: Fleet,
}

/// The computer-controlled players in this match.
#[derive(Resource, Default)]
pub struct AiPlayers {
    /// Ordered by player id so iteration is deterministic.
    controllers: BTreeMap<u8, AiController>,
}

impl AiPlayers {
    /// Let prearranged orders run without the regular planner calling the
    /// troops back to defend its base. The save already keeps next_think.
    pub(crate) fn scripted_until(&mut self, player: PlayerId, tick: u64) {
        if let Some(controller) = self.controllers.get_mut(&player.0) {
            controller.next_think = tick;
        }
    }

    /// `player`'s profile, for a test to change how it plays.
    #[cfg(test)]
    pub(crate) fn profile_mut(&mut self, player: PlayerId) -> Option<&mut AiProfile> {
        self.controllers
            .get_mut(&player.0)
            .map(|controller| &mut controller.profile)
    }

    /// Hand `player` to the computer, in the match seeded with `seed`. It
    /// is even-handed until [`Self::take_styles`].
    pub fn add(&mut self, player: PlayerId, difficulty: AiDifficulty, seed: u64) {
        let (profile, mut dice) = AiProfile::opening(difficulty, seed, player);
        // Opponents get going at different moments: some at once, some
        // after as long as their longest pause, or ten of their usual waits
        // if that is sooner (a hard opponent is never slow off the mark).
        let latest = profile.breather.min(profile.think_interval * 10);
        let next_think = 1 + dice.below(latest + 1);
        self.controllers.insert(
            player.0,
            AiController {
                difficulty,
                profile,
                next_sequence: 0,
                next_think,
                mind: Mind {
                    dice,
                    rest_until: 0,
                    campaign: Campaign::default(),
                    ordered: Vec::new(),
                    given_up: Vec::new(),
                    saving: ResourceBundle::ZERO,
                    intel: Intel::default(),
                    scouting: Scouting::default(),
                    fleet: Fleet::default(),
                },
            },
        );
    }

    pub(crate) fn limit_ages(&mut self, last: u8) {
        for controller in self.controllers.values_mut() {
            controller.profile.last_age = controller.profile.last_age.min(u32::from(last));
        }
    }

    /// How `player` plays, if the computer controls it.
    pub fn profile(&self, player: PlayerId) -> Option<AiProfile> {
        self.controllers.get(&player.0).map(|c| c.profile)
    }

    pub fn is_empty(&self) -> bool {
        self.controllers.is_empty()
    }

    /// The difficulty `player` plays at, if the computer controls it.
    pub fn difficulty(&self, player: PlayerId) -> Option<AiDifficulty> {
        self.controllers.get(&player.0).map(|c| c.difficulty)
    }

    /// Every computer player, in player-id order.
    pub fn players(&self) -> impl Iterator<Item = (PlayerId, AiDifficulty)> + '_ {
        self.controllers
            .iter()
            .map(|(id, controller)| (PlayerId(*id), controller.difficulty))
    }

    /// Where each opponent's mind is, for a saved match: all a controller
    /// keeps that the seed, the player, the difficulty and the opponents'
    /// rulers don't give again.
    pub(crate) fn saved(&self) -> Vec<SavedOpponent> {
        self.controllers
            .iter()
            .map(|(&player, c)| SavedOpponent {
                player,
                next_sequence: c.next_sequence,
                next_think: c.next_think,
                dice: c.mind.dice.0,
                rest_until: c.mind.rest_until,
                campaign: c.mind.campaign.clone(),
                ordered: c.mind.ordered.clone(),
                given_up: c.mind.given_up.clone(),
                saving: c.mind.saving,
                intel: c.mind.intel.clone(),
                scouting: c.mind.scouting.clone(),
                fleet: c.mind.fleet.clone(),
            })
            .collect()
    }

    /// Put each opponent's mind back where [`Self::saved`] found it. False
    /// if the opponents saved are not the ones playing here.
    pub(crate) fn restore(&mut self, saved: &[SavedOpponent]) -> bool {
        if saved.len() != self.controllers.len() {
            return false;
        }
        for opponent in saved {
            let Some(controller) = self.controllers.get_mut(&opponent.player) else {
                return false;
            };
            controller.next_sequence = opponent.next_sequence;
            controller.next_think = opponent.next_think;
            controller.mind.dice = Dice(opponent.dice);
            controller.mind.rest_until = opponent.rest_until;
            controller.mind.campaign.clone_from(&opponent.campaign);
            controller.mind.ordered.clone_from(&opponent.ordered);
            controller.mind.given_up.clone_from(&opponent.given_up);
            controller.mind.saving = opponent.saving;
            controller.mind.intel.clone_from(&opponent.intel);
            controller.mind.intel.seal();
            controller.mind.scouting.clone_from(&opponent.scouting);
            controller.mind.fleet.clone_from(&opponent.fleet);
        }
        true
    }

    /// Everything about each opponent that decides its future, for the
    /// state hash: (player, difficulty, next command sequence, tick of its
    /// next decision, generator state, end of its current pause, and the rest
    /// of its mind: its campaign, what it has ordered or given up on, what it
    /// is saving up, what it knows of the others and its scouts' and ships'
    /// errands). Its profile is not listed: it follows from the match seed,
    /// the player, the difficulty and who the opponents lead, which every
    /// snapshot says.
    pub(crate) fn fingerprint(&self) -> impl Iterator<Item = [u64; 7]> + '_ {
        self.controllers.iter().map(|(id, c)| {
            [
                u64::from(*id),
                c.difficulty as u64,
                c.next_sequence,
                c.next_think,
                c.mind.dice.0,
                c.mind.rest_until,
                c.mind.fingerprint(),
            ]
        })
    }
}

/// The soldiers a computer player trains, and its army's mix of them, in
/// shares: twice as many infantry as horsemen of either kind.
const LAND_ARMY: [UnitType; 4] = [
    UnitType::Infantry,
    UnitType::Archer,
    UnitType::Cavalry,
    UnitType::MountedArcher,
];
const ARMY_MIX: [u32; 4] = [3, 2, 2, 1];
/// Trained at a stable.
const RIDDEN: [UnitType; 2] = [UnitType::Cavalry, UnitType::MountedArcher];
/// Built at a siege factory: two of the quicker ones to each of the heavy
/// ones ([`Turn::train_engines`]).
const ENGINES: [UnitType; 2] = [UnitType::Catapult, UnitType::Trebuchet];
const ENGINE_MIX: [u32; 2] = [2, 1];

/// Most town centers an expanding computer player builds.
pub const MAX_TOWNS: usize = 3;

/// A profile's share of the workforce for oil, once its age allows oil wells
/// and a seep is in reach (the even-handed shares are 3, 3 and 2).
const OIL_WORKERS: u32 = 2;

/// A store at least this full, in percent of what it holds, is sold off at
/// the market a lot at a time, so no work is wasted.
const SELL_WHEN_FULL: u32 = 90;

/// Gold at least this share of what it can store, in percent, buys what is
/// shortest, while that is no dearer than [`DEAREST_BUY`] percent of its
/// starting price.
const BUY_WITH_GOLD: u32 = 75;
const DEAREST_BUY: u32 = 150;

/// The share of its army ([`AiProfile::soldiers`]), one in this many, it
/// trains before putting the next age first in the first era
/// ([`Turn::climbs_early`]).
const EARLY_GUARD: u32 = 3;

/// Citizens a profile that advances trains beyond its own target, once it
/// has everything else it wants (see [`Turn::train_spare_hands`]).
const ADVANCING_CITIZENS: u32 = 6;
/// And this many more for every age past the first: each age's prices
/// are bigger.
const CITIZENS_PER_AGE: u32 = 3;
/// Fishing boats it keeps, for gold.
const FISHING_BOATS: u32 = 3;
/// Scholars it keeps in its university, for knowledge.
const SCHOLARS: u32 = 3;
/// The most scholars it keeps: one university's places.
const MOST_SCHOLARS: u32 = 6;
/// Caravans it keeps trading, for gold where there are no fish to net it.
const CARAVANS: u32 = 4;
/// Merchants it keeps, at most, camped at rare resources.
const MERCHANTS: u32 = 3;
/// How far from one of its town centers a rare site it sends merchants to
/// lies, at most, in tiles.
const RARE_REACH: f32 = 36.0;
/// It looks for a way to come by gold over land while it has less than
/// this in store and nothing bringing any in: the most an age costs.
const GOLD_RESERVE: u32 = 500;
/// It works toward the port its army needs to reach anyone (a dockyard, and
/// a city by the sea to lay it in if it has none) from this long before it
/// may first attack, in ticks: its scouts have to cross and find someone
/// before that.
const PORT_LEAD: u64 = 5 * 60 * 20;
/// It saves up for a wonder only if what it earns pays for it within this
/// many minutes.
const WONDER_MINUTES: u32 = 6;
/// A wonder's crew: a third of its citizens, within these bounds (the most
/// is the data's `max_builders`, past which more add nothing).
const WONDER_CREW: (u32, u32) = (2, 10);
/// How working toward something it wants stands: a building, a unit, a
/// piece of research ([`Turn::settle`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Progress {
    /// It has just been ordered, or a step toward it has.
    Ordered,
    /// It can't be paid for yet: its price (`Turn::price`) is set aside.
    Saving,
    /// A step toward it is under way, so there is nothing to do for now.
    Underway,
    /// Nothing its age allows, nothing it can come by the price of, or
    /// nowhere to build.
    OutOfReach,
}

/// Buildings are searched for this far from a town center, in tiles: its
/// borders, rounded up.
const SITE_REACH: i32 = BORDER_RADIUS as i32 + 1;
/// Buildings with no placement rule go on every third tile, which keeps
/// them in tidy rows.
const SITE_GRID: i32 = 3;
/// They also keep this far from trees and deposits, so lumber camps and
/// mines still fit beside them.
const NODE_MARGIN: f32 = 4.0;
/// The ways out from its capital whose meetings with its border it lays
/// wall between, in order round it: a stretch is the border from one to
/// the next. Whole steps (no angles, so every machine agrees).
const WALL_HEADINGS: [(i32, i32); 12] = [
    (2, 0),
    (2, 1),
    (1, 2),
    (0, 2),
    (-1, 2),
    (-2, 1),
    (-2, 0),
    (-2, -1),
    (-1, -2),
    (0, -2),
    (1, -2),
    (2, -1),
];
/// Pieces of wall a stretch is saved up for, at the least.
const WALL_STRETCH: u32 = 10;
/// A stretch is done once a piece of wall stands this near its far end, in
/// tiles along either axis.
const WALL_DONE_NEAR: f32 = 2.0;
/// Builders sent to lay a stretch of wall.
const WALL_CREW: u32 = 3;
/// And this far, in tiles, from any other building, so there is always a way
/// between two of them and nothing gets walled in.
const BUILDING_GAP: f32 = 1.0;
/// A soldier this close to its muster post is left alone.
const MUSTER_SLACK: f32 = 1.0;
/// A site nobody is building is given to a different citizen every this
/// many ticks, in case the last one could not get there.
const BUILDER_TURN: u64 = 100;

/// Route endpoints are in id order, independent of travel direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trading {
    Idle,
    Waiting,
    Route(EntityId, EntityId),
}

/// A unit as the AI sees it.
#[derive(Clone, Copy, Debug)]
struct UnitView {
    id: EntityId,
    owner: PlayerId,
    x: f32,
    z: f32,
    unit_type: UnitType,
    /// `Some` for citizens.
    task: Option<Task>,
    moving: bool,
    /// Fighting, or under orders to.
    engaged: bool,
    /// Close enough to strike, as opposed to still marching.
    in_range: bool,
    /// What it is under orders to attack, as opposed to whatever it meets.
    attacking: Option<EntityId>,
    /// The enemy it is fighting now, or on its way to, whoever chose it.
    target: Option<EntityId>,
    /// Health, as a percentage of the current tier's maximum.
    health: u32,
    hit_points: u32,
    tier: u8,
    /// A fishing boat sent to a fish site.
    fishing: bool,
    /// A caravan with a trade route, or waiting at its market for one.
    trading: Trading,
    /// The building it is inside.
    inside: Option<EntityId>,
    /// The rare resource site a merchant is sent to or camped at.
    camp: Option<EntityId>,
}

#[derive(Clone, Debug)]
struct BuildingView {
    id: EntityId,
    owner: PlayerId,
    x: f32,
    z: f32,
    building_type: BuildingType,
    footprint: u32,
    under_construction: bool,
    /// Taken with its city a moment ago and not yet settled.
    assimilating: bool,
    /// What the building's queue holds, with each entry's population.
    /// Empty for buildings without a queue.
    queue: Vec<(QueueKind, u32)>,
    queue_full: bool,
    /// Work slots, for workplaces: fewer than the data's for a lumber camp
    /// by a small forest.
    slots: Option<u32>,
    /// Health, as a percentage of its maximum.
    health: u32,
    hit_points: u32,
}

#[derive(Clone, Copy, Debug)]
struct NodeView {
    id: EntityId,
    x: f32,
    z: f32,
    resource_type: ResourceType,
    /// Already worked by a workplace that claims its nodes.
    claimed: bool,
}

/// A rare resource site.
#[derive(Clone, Copy, Debug)]
struct RareView {
    id: EntityId,
    rare: shared::Rare,
    x: f32,
    z: f32,
}

/// A rare resource site its merchants may camp at (`open_rare_sites`).
#[derive(Clone, Copy, Debug)]
struct OpenSite {
    id: EntityId,
    rare: shared::Rare,
    at: (f32, f32),
    /// One of its merchants is camped at a site of this rare already, or
    /// on its way to one.
    worked: bool,
}

/// The world for one decision, with every list in sim-id order: as the
/// opponent knows it ([`Intel::view`]), made from the whole of it.
#[derive(Default)]
struct WorldView {
    units: Vec<UnitView>,
    buildings: Vec<BuildingView>,
    nodes: Vec<NodeView>,
    rares: Vec<RareView>,
    ruins: Vec<Occupant>,
    /// The town center each player began with, whoever holds it now, of
    /// those still playing: in a match won by capitals, what puts them out.
    capitals: BTreeMap<PlayerId, EntityId>,
    /// In a match won by land, how everyone still playing stands in the race
    /// for it: what every player is shown. Empty in any other.
    race: BTreeMap<PlayerId, Standing>,
    /// Aircraft, and what shoots at them.
    sky: Sky,
    /// Its rivals' soldiers that it has seen lately and are out of its sight
    /// now, in id order too.
    remembered: Vec<Sighting>,
    /// How long ago it last had each rival city in sight, in ticks
    /// ([`Turn::news_of`]).
    news: BTreeMap<EntityId, u64>,
}

/// What a decision reads besides the world: the rules and the land.
struct Rules<'a> {
    data: &'a GameData,
    map: &'a GameMap,
    territory: &'a Territory,
    /// Which stretch of land each tile is on, to tell a city its army can
    /// walk to from one across the water. `None` treats all land as one.
    regions: Option<&'a LandRegions>,
    /// The same for water: which sea, lake or river, for its ships.
    waters: Option<&'a LandRegions>,
    /// How the match is won.
    victory: VictoryCondition,
    /// Whether buildings' requirements apply (`BuildingDef::requires`).
    requirements: bool,
    /// The market's prices, which every player shares.
    market: shared::MarketPrices,
    /// What the player has explored. `None` for all of the map.
    explored: Option<&'a Seen>,
}

type AiUnits<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        &'static Unit,
        Option<&'static CitizenTask>,
        Option<&'static MoveTarget>,
        Option<&'static Combatant>,
        &'static Health,
        Option<&'static Fisher>,
        Option<&'static Trader>,
        (Option<&'static Inside>, Option<&'static Merchant>),
    ),
    // Aircraft in flight are in the [`Sky`]: nobody on the ground is ordered
    // after them.
    Without<Airborne>,
>;

type AiBuildings<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        &'static Building,
        Option<&'static ProductionQueue>,
        Option<&'static UnderConstruction>,
        Option<&'static Workplace>,
        Has<Assimilating>,
        &'static Health,
    ),
>;

type AiNodes<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static SimPosition,
        &'static ResourceNode,
    ),
>;

/// Let every computer player whose turn it is decide, and queue its commands
/// for the next tick.
#[allow(clippy::too_many_arguments)]
pub fn ai_system(
    mut ai: ResMut<AiPlayers>,
    mut buffer: ResMut<CommandBuffer>,
    tick: Res<TickScheduler>,
    sim_world: Res<SimWorld>,
    game_data: Res<GameData>,
    map: Res<WorldMap>,
    territory: Res<TerritoryMap>,
    victory: Res<Victory>,
    requirements: Res<Requirements>,
    units: AiUnits,
    squadrons: air::AiSquadrons,
    buildings: AiBuildings,
    nodes: AiNodes,
    (rares, ruins): (Res<MapRares>, Res<crate::Ruins>),
    // (Together only because a system takes sixteen at most.)
    (exploration, modifiers): (Res<Exploration>, Res<PlayerModifiers>),
    // Derived from the map alone, so not part of the state.
    mut regions: Local<Option<(u64, LandRegions, LandRegions)>>,
) {
    let now = tick.tick();
    // Whoever decides now or takes a look around, of those still playing.
    let is_up = |id: u8, c: &AiController| {
        let state = sim_world.get_player(PlayerId(id));
        (now >= c.next_think || now >= c.mind.intel.looks_next())
            && state.is_some_and(|state| state.playing())
    };
    if !ai.controllers.iter().any(|(&id, c)| is_up(id, c)) {
        return;
    }
    let digest = map.0.digest();
    if regions.as_ref().is_none_or(|(d, ..)| *d != digest) {
        *regions = Some((digest, map.0.land_regions(), map.0.water_regions()));
    }

    let mut world = collect_view(&units, &buildings, &nodes, &rares);
    world.capitals = sim_world
        .players
        .values()
        .filter(|state| state.playing())
        .filter_map(|state| Some((state.id, state.capital?)))
        .collect();
    if matches!(
        victory.0,
        VictoryCondition::Territory | VictoryCondition::Classic
    ) {
        world.race = land::race(sim_world.players.values(), &world.buildings);
    }
    world.sky = air::look_up(&squadrons, &world, &sim_world.players, &game_data);
    let mut rules = Rules {
        data: &game_data,
        map: &map.0,
        territory: &territory.0,
        regions: regions.as_ref().map(|(_, land, _)| land),
        waters: regions.as_ref().map(|(.., water)| water),
        victory: victory.0,
        requirements: requirements.0,
        market: sim_world.market,
        explored: None,
    };

    for (&id, controller) in ai.controllers.iter_mut() {
        if !is_up(id, controller) {
            continue;
        }
        let player = PlayerId(id);
        let Some(state) = sim_world.get_player(player) else {
            continue;
        };
        rules.explored = exploration.of(player);
        let sight = Sight::of(player, &world, &rules, &modifiers.get(player));
        let intel = &mut controller.mind.intel;
        intel.look_around(player, &world, &sight, &rules, now);
        if now < controller.next_think {
            continue;
        }
        let mut view = controller.mind.intel.view(player, &world, &sight);
        view.ruins.extend(
            ruins
                .0
                .iter()
                .filter(|r| rules.explored.is_some_and(|seen| seen.has(r.tile)))
                .filter_map(|r| r.ground(player)),
        );
        // Thousands, and the same for everyone: lent, not copied.
        std::mem::swap(&mut view.nodes, &mut world.nodes);
        std::mem::swap(&mut view.rares, &mut world.rares);
        let profile = controller.profile;
        // The usual wait, plus a little that differs every time.
        controller.next_think = now
            + profile.think_interval.max(1)
            + controller.mind.dice.below(profile.think_jitter + 1);
        let orders = decide(
            player,
            &profile,
            state,
            &view,
            &rules,
            now,
            &mut controller.mind,
        );
        std::mem::swap(&mut view.nodes, &mut world.nodes);
        std::mem::swap(&mut view.rares, &mut world.rares);
        for command in orders {
            buffer.push(StampedCommand::new(
                now + 1,
                player,
                controller.next_sequence,
                command,
            ));
            controller.next_sequence += 1;
        }
    }
}

fn collect_view(
    units: &AiUnits,
    buildings: &AiBuildings,
    nodes: &AiNodes,
    rares: &MapRares,
) -> WorldView {
    let mut view = WorldView::default();
    for (
        sim,
        owner,
        pos,
        unit,
        task,
        target,
        fighter,
        health,
        fisher,
        trader,
        (inside, merchant),
    ) in units.iter()
    {
        view.units.push(UnitView {
            id: sim.id,
            owner: owner.player_id,
            x: pos.x,
            z: pos.z,
            unit_type: unit.unit_type,
            task: task.map(|task| task.task),
            moving: target.is_some(),
            engaged: fighter.is_some_and(|f| f.engaged()),
            in_range: fighter.is_some_and(|f| f.in_range),
            attacking: fighter.and_then(|f| match f.order {
                CombatOrder::Attack(target) => Some(target),
                _ => None,
            }),
            target: fighter.and_then(|f| f.target),
            health: health.current.saturating_mul(100) / health.max.max(1),
            hit_points: health.current,
            tier: unit.tier,
            fishing: fisher.is_some_and(|f| f.node.is_some()),
            trading: match trader.map(|t| (t.home, t.away)) {
                Some((Some(a), Some(b))) => Trading::Route(a.min(b), a.max(b)),
                Some((Some(_), None)) => Trading::Waiting,
                _ => Trading::Idle,
            },
            inside: inside.map(|inside| inside.0),
            camp: merchant.and_then(|merchant| merchant.site),
        });
    }
    let claimed: std::collections::BTreeSet<EntityId> = buildings
        .iter()
        .filter_map(|(.., workplace, _, _)| workplace)
        .flat_map(|workplace| workplace.nodes.iter().map(|claim| claim.node))
        .collect();
    for (sim, owner, pos, building, queue, site, workplace, assimilating, health) in
        buildings.iter()
    {
        view.buildings.push(BuildingView {
            id: sim.id,
            owner: owner.player_id,
            x: pos.x,
            z: pos.z,
            building_type: building.building_type,
            footprint: building.footprint,
            under_construction: site.is_some(),
            assimilating,
            queue: queue.map_or_else(Vec::new, |queue| {
                queue
                    .items
                    .iter()
                    .map(|item| (item.kind.clone(), item.population))
                    .collect()
            }),
            queue_full: queue.is_some_and(|queue| !queue.can_queue()),
            slots: workplace.map(|workplace| workplace.slots),
            health: health.current.saturating_mul(100) / health.max.max(1),
            hit_points: health.current,
        });
    }
    for (sim, pos, node) in nodes.iter() {
        view.nodes.push(NodeView {
            id: sim.id,
            x: pos.x,
            z: pos.z,
            resource_type: node.resource_type,
            claimed: claimed.contains(&sim.id),
        });
    }
    // Already in id order.
    view.rares = rares
        .all()
        .iter()
        .map(|site| RareView {
            id: site.id,
            rare: site.rare,
            x: site.position[0],
            z: site.position[2],
        })
        .collect();
    // Query order follows ECS storage; decisions must not.
    view.units.sort_by_key(|unit| unit.id);
    view.buildings.sort_by_key(|building| building.id);
    view.nodes.sort_by_key(|node| node.id);
    view
}

/// One player's decision in progress: what it has seen, what it has already
/// ordered this turn, and what it can still pay for.
struct Turn<'a> {
    player: PlayerId,
    profile: &'a AiProfile,
    state: &'a PlayerState,
    view: &'a WorldView,
    rules: &'a Rules<'a>,
    commands: Vec<GameCommand>,
    /// Resources left after this turn's orders, less what is set aside for
    /// what it is saving up for ([`Turn::settle`]).
    budget: ResourceBundle,
    /// What the last [`Progress::Saving`] was for.
    price: ResourceBundle,
    /// How many things it has set resources aside for this turn, and the
    /// price of the last of them.
    savings: u32,
    last_aside: ResourceBundle,
    /// What it set aside when it last looked at what to buy: at an earlier
    /// decision, until it does so at this one.
    saving: ResourceBundle,
    /// Citizens with nothing to do, in id order.
    idle: Vec<EntityId>,
    /// Citizens building each site, and working in (or mending) each
    /// workplace.
    crew: BTreeMap<EntityId, u32>,
    /// Citizens mending each damaged building.
    mending: BTreeMap<EntityId, u32>,
    /// Foundations ordered this turn. They are not in the view yet.
    laid: Vec<Foundation>,
    /// Units ordered this turn: where, which, and their population.
    trained: Vec<(EntityId, UnitType, u32)>,
    /// Workers taken off their job this turn to build something. The view
    /// still shows them at work.
    reassigned: Vec<EntityId>,
    /// Buildings it isn't trying for a while (see [`GivenUp`]).
    given_up: Vec<GivenUp>,
    scouting: Scouting,
    fleet: Fleet,
    /// The opponent's generator, for its whims.
    dice: Dice,
    /// The current tick.
    now: u64,
}

/// Things it may set resources aside for at once: a city and the next age,
/// an upgrade, and a building or two. What comes after them waits for what
/// is left over, so nothing it can't have yet holds up all the rest.
const MOST_SAVINGS: u32 = 4;
/// How long it leaves a building it found no room for, in ticks.
const LOOK_AGAIN: u64 = 20 * 20;
/// And one the sim refused.
const REFUSED_FOR: u64 = 45 * 20;

/// Which city improvements to consider.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Improve {
    /// Only the one for the resource there is least of in store.
    WhatIsShort,
    Everything,
}

/// A foundation ordered this turn.
struct Foundation {
    /// Index of its `Build` order in the turn's commands.
    command: usize,
    /// The resource its workers will produce, if it is a workplace.
    resource: Option<ResourceType>,
    /// Work slots its builders will not fill.
    open_slots: u32,
    /// The ground it takes up, for placing the next one.
    ground: Occupant,
}

/// One decision for `player`: put idle citizens to work, muster soldiers,
/// and, unless it is pausing after its last purchase, spend on units and
/// buildings. `now` is the current tick. `mind` is updated with whatever the
/// profile leaves to chance; a plain profile ([`AiProfile::for_difficulty`])
/// never rolls its dice.
fn decide(
    player: PlayerId,
    profile: &AiProfile,
    state: &PlayerState,
    view: &WorldView,
    rules: &Rules,
    now: u64,
    mind: &mut Mind,
) -> Vec<GameCommand> {
    let mut turn = Turn {
        player,
        profile,
        state,
        view,
        rules,
        commands: Vec::new(),
        budget: state.resources,
        price: ResourceBundle::ZERO,
        savings: 0,
        last_aside: ResourceBundle::ZERO,
        saving: mind.saving,
        idle: Vec::new(),
        crew: BTreeMap::new(),
        mending: BTreeMap::new(),
        laid: Vec::new(),
        trained: Vec::new(),
        reassigned: Vec::new(),
        given_up: std::mem::take(&mut mind.given_up),
        scouting: std::mem::take(&mut mind.scouting),
        fleet: std::mem::take(&mut mind.fleet),
        dice: mind.dice,
        now,
    };
    turn.given_up.retain(|given_up| now < given_up.until);
    turn.notice_refusals(std::mem::take(&mut mind.ordered));
    // A player with no finished town center has no borders to build in and
    // nowhere to train from: all it can do is take its capital back.
    if turn.towns().next().is_none() {
        turn.retake_the_capital();
        mind.given_up = turn.given_up;
        mind.scouting = turn.scouting;
        mind.fleet = turn.fleet;
        return turn.commands;
    }
    for unit in view.units.iter().filter(|unit| unit.owner == player) {
        match unit.task {
            Some(Task::Idle) => turn.idle.push(unit.id),
            Some(Task::Build(building) | Task::Work { building, .. }) => {
                *turn.crew.entry(building).or_default() += 1;
            }
            // Whoever mends a workplace works there afterwards.
            Some(Task::Repair(building)) => {
                *turn.crew.entry(building).or_default() += 1;
                *turn.mending.entry(building).or_default() += 1;
            }
            Some(Task::Shelter { .. }) | None => {}
        }
    }

    turn.feed_itself();
    turn.resume_abandoned_sites();
    turn.employ_idle_citizens();
    turn.move_workers();
    turn.mend();
    turn.command_army(&mut mind.campaign);
    turn.command_fleet();
    turn.send_raids();
    turn.send_scouts(&mind.campaign);
    turn.trade_at_the_market();
    // Units with work to go back to (boats, caravans, merchants, a wonder's
    // crew) are sent every turn, whatever it is saving for: the gold they
    // bring is often what it saves for.
    if profile.last_age > 1 {
        turn.send_back_to_work();
    }
    // No pause while a rival's countdown runs.
    let rests = now < mind.rest_until && turn.rival_winning().is_none();
    if !rests && turn.spend_some() {
        mind.rest_until = now + turn.dice.below(profile.breather + 1);
    }
    mind.dice = turn.dice;
    mind.ordered = turn.buildings_ordered();
    mind.given_up = turn.given_up;
    mind.scouting = turn.scouting;
    mind.fleet = turn.fleet;
    mind.saving = turn.saving;
    turn.commands
}

impl<'a> Turn<'a> {
    /// Give up for a while on each building it `ordered` at its last
    /// decision that didn't come: the sim refused it (what it saw as clear
    /// ground isn't, or someone was there first), and would again.
    fn notice_refusals(&mut self, ordered: Vec<(BuildingType, u32)>) {
        for (building, had) in ordered {
            if self.count_buildings(building) <= had {
                self.give_up_on(building, None, REFUSED_FOR);
            }
        }
    }

    /// The buildings ordered this turn, each with how many of the kind it
    /// has now.
    fn buildings_ordered(&self) -> Vec<(BuildingType, u32)> {
        let mut ordered: Vec<(BuildingType, u32)> = Vec::new();
        for command in &self.commands {
            let kind = match command {
                GameCommand::Build { building_type, .. } => *building_type,
                GameCommand::BuildWall { .. } => BuildingType::Wall,
                _ => continue,
            };
            if !ordered.iter().any(|(other, _)| *other == kind) {
                ordered.push((kind, self.count_buildings(kind)));
            }
        }
        ordered
    }

    /// Don't try to lay `building` for `ticks` (only in the city of `town`,
    /// if one is given). A level that takes its time does one thing at a
    /// time as it is, and looks again every time.
    fn give_up_on(&mut self, building: BuildingType, town: Option<EntityId>, ticks: u64) {
        if self.takes_its_time() {
            return;
        }
        self.given_up.push(GivenUp {
            building,
            town,
            until: self.now + ticks,
        });
    }

    /// Whether it has given up on `building` for now, in the city of `town`
    /// if one is given.
    fn gave_up_on(&self, building: BuildingType, town: Option<EntityId>) -> bool {
        self.given_up.iter().any(|given_up| {
            given_up.building == building && (given_up.town.is_none() || given_up.town == town)
        })
    }

    /// Its buildings of a kind, finished or going up.
    fn count_buildings(&self, kind: BuildingType) -> u32 {
        self.own_buildings()
            .filter(|b| b.building_type == kind)
            .count() as u32
    }

    fn has_any(&self, kind: BuildingType) -> bool {
        self.own_buildings().any(|b| b.building_type == kind)
    }

    /// Whether every resource of `cost` fits in its storehouses.
    fn fits(&self, cost: &ResourceBundle) -> bool {
        let storage = self.state.storage;
        ResourceType::ALL
            .iter()
            .all(|&r| cost.get(r) <= storage.get(r))
    }

    /// It can't pay `cost` yet: what it has of it is spoken for.
    fn save_for(&mut self, cost: ResourceBundle) -> Progress {
        self.price = cost;
        Progress::Saving
    }

    /// Whether `progress` ordered something. What it is saving up for is
    /// set aside first (for [`MOST_SAVINGS`] things at most), so what comes
    /// after may only spend the rest.
    fn settle(&mut self, progress: Progress) -> bool {
        // Playing for land, another city and the next age both wait for
        // Civic research: its price is set aside once.
        let again = self.savings > 0 && self.price == self.last_aside && self.after_land();
        match progress {
            Progress::Ordered => return true,
            Progress::Saving if again => {}
            Progress::Saving if self.savings < MOST_SAVINGS => {
                self.savings += 1;
                self.last_aside = self.price;
                self.set_aside(self.price);
            }
            Progress::Saving | Progress::Underway | Progress::OutOfReach => {}
        }
        false
    }

    fn set_aside(&mut self, cost: ResourceBundle) {
        self.saving.add(&cost);
        for resource in ResourceType::ALL {
            let left = self.budget.get(resource).saturating_sub(cost.get(resource));
            self.budget.set(resource, left);
        }
    }

    /// This player's modifiers: research, the wonders they hold finished
    /// and settled, and their empire's and leader's bonuses (as
    /// `modifiers_system` works them out).
    fn modifiers(&self) -> Modifiers {
        let wonders: Vec<BuildingType> = self
            .own_buildings()
            .filter(|b| !b.under_construction && !b.assimilating)
            .filter(|b| self.def(b.building_type).is_some_and(|def| def.is_wonder()))
            .map(|b| b.building_type)
            .collect();
        Modifiers::compute(
            &self.state.researched_techs,
            &self.state.current_age.0,
            &wonders,
            &self.state.rares,
            self.state.ruler.as_ref(),
            self.rules.data,
        )
    }

    fn own_buildings(&self) -> impl Iterator<Item = &'a BuildingView> + '_ {
        let player = self.player;
        self.view
            .buildings
            .iter()
            .filter(move |b| b.owner == player)
    }

    /// Finished town centers, oldest first.
    fn towns(&self) -> impl Iterator<Item = &'a BuildingView> + '_ {
        self.own_buildings()
            .filter(|b| b.building_type == BuildingType::TownCenter && !b.under_construction)
    }

    fn def(&self, building_type: BuildingType) -> Option<&'a BuildingDef> {
        self.rules.data.building_defs.for_type(building_type)
    }

    /// The building citizens work in to produce `resource`.
    fn workplace_for(&self, resource: ResourceType) -> Option<&'a BuildingDef> {
        self.rules
            .data
            .building_defs
            .buildings
            .iter()
            .find(|def| def.work.is_some_and(|work| work.resource == resource))
    }

    /// This profile's share of the workforce for `resource` (oil's, once it
    /// pumps it, is [`OIL_WORKERS`] to the even-handed eight).
    fn weight_of(&self, resource: ResourceType) -> u32 {
        if resource == ResourceType::Oil {
            let whole = |work: &[(ResourceType, u32)]| work.iter().map(|(_, w)| w).sum::<u32>();
            return (OIL_WORKERS * whole(&self.profile.work)).div_ceil(whole(&WORK_WEIGHTS));
        }
        self.profile
            .work
            .iter()
            .find(|(r, _)| *r == resource)
            .map_or(1, |(_, weight)| *weight)
    }

    /// Whether it pumps oil: its age allows oil wells, and a seep lies
    /// within reach of one of its towns.
    fn pumps_oil(&self) -> bool {
        let Some(well) = self.workplace_for(ResourceType::Oil) else {
            return false;
        };
        let tree = &self.rules.data.tech_tree;
        let age_allows = well
            .required_age
            .as_deref()
            .is_none_or(|age| tree.age_reached(&self.state.current_age.0, age));
        age_allows
            && self.view.nodes.iter().any(|node| {
                node.resource_type == ResourceType::Oil
                    && self.towns().any(|town| {
                        shared::distance(node.x, node.z, town.x, town.z) <= SITE_REACH as f32
                    })
            })
    }

    fn crew_of(&self, building: EntityId) -> u32 {
        self.crew.get(&building).copied().unwrap_or(0)
    }

    /// Citizens producing `resource`, counting those still building their
    /// workplace and those joining a foundation ordered this turn.
    fn workforce(&self, resource: ResourceType) -> u32 {
        let standing: u32 = self
            .own_buildings()
            .filter(|b| {
                self.def(b.building_type)
                    .and_then(|def| def.work)
                    .is_some_and(|work| work.resource == resource)
            })
            .map(|b| self.crew_of(b.id))
            .sum();
        let slots = self
            .workplace_for(resource)
            .and_then(|def| def.work)
            .map_or(0, |work| work.slots);
        let joining: u32 = self
            .laid
            .iter()
            .filter(|laid| laid.resource == Some(resource))
            .map(|laid| slots.saturating_sub(laid.open_slots))
            .sum();
        standing + joining
    }

    /// One trade at a market of its own, at most: sell a lot of whatever
    /// fills its store, or of what it has plenty of while it is short of
    /// gold; or else, with gold piling up, buy a lot of whatever it has
    /// least of, unless that is dear. What everyone buys and sells moves the
    /// prices for every player.
    fn trade_at_the_market(&mut self) {
        let prices = self.rules.market;
        let storage = self.state.storage;
        let gold = ResourceType::Gold;
        let traded: Vec<ResourceType> = shared::TRADED
            .into_iter()
            .filter(|&r| self.rules.data.market_trades(&self.state.current_age, r))
            .collect();
        // How full a store is, in percent (none for a store that holds
        // nothing).
        let fullness = |budget: &ResourceBundle, r: ResourceType| match storage.get(r) {
            0 => 0,
            room => budget.get(r) * 100 / room,
        };
        let Some(market) = self.market() else {
            return;
        };
        // Sell the fullest store, if the gold has room.
        let fullest = traded
            .iter()
            .copied()
            .filter(|&r| self.budget.get(r) >= shared::LOT)
            .filter(|&r| fullness(&self.budget, r) >= SELL_WHEN_FULL)
            .max_by_key(|&r| (fullness(&self.budget, r), std::cmp::Reverse(r as u8)));
        if let Some(resource) = fullest.or_else(|| self.to_sell_for_gold(&traded)) {
            let pay = prices.gold_for(resource, shared::Deal::Sell).unwrap_or(0);
            if self.budget.get(gold) + pay <= storage.get(gold) {
                self.exchange(market, resource, shared::Deal::Sell, pay);
                return;
            }
        }
        // Buy what is shortest with gold piling up, or what it has run out
        // of with gold beyond what it likes to keep.
        let piling_up = fullness(&self.budget, gold) >= BUY_WITH_GOLD;
        let spare = self.budget.get(gold) > self.gold_wanted() + shared::LOT;
        if !piling_up && !spare {
            return;
        }
        let good: Vec<ResourceType> = traded
            .into_iter()
            .filter(|&r| {
                prices.price(r).unwrap_or(u32::MAX) * 100 <= shared::base_price(r) * DEAREST_BUY
            })
            .filter(|&r| self.budget.get(r) + shared::LOT <= storage.get(r))
            .collect();
        let shortest = if piling_up {
            good.into_iter()
                .min_by_key(|&r| (fullness(&self.budget, r), r as u8))
        } else {
            self.to_buy_with_gold(&good)
        };
        if let Some(resource) = shortest {
            let cost = prices
                .gold_for(resource, shared::Deal::Buy)
                .unwrap_or(u32::MAX);
            if cost <= self.budget.get(gold) {
                self.exchange(market, resource, shared::Deal::Buy, cost);
            }
        }
    }

    /// Order a trade at `market` for `gold`, and count it in the budget.
    fn exchange(
        &mut self,
        market: EntityId,
        resource: ResourceType,
        deal: shared::Deal,
        gold: u32,
    ) {
        let lot = shared::LOT;
        let (r, g) = (
            self.budget.get(resource),
            self.budget.get(ResourceType::Gold),
        );
        match deal {
            shared::Deal::Buy => {
                self.budget.set(resource, r + lot);
                self.budget.set(ResourceType::Gold, g - gold);
            }
            shared::Deal::Sell => {
                self.budget.set(resource, r - lot);
                self.budget.set(ResourceType::Gold, g + gold);
            }
        }
        self.commands.push(GameCommand::Exchange {
            market,
            resource,
            deal,
        });
    }

    /// A site nobody is building never finishes. Send it a citizen.
    ///
    /// Every site is laid with builders, so one without any means whoever
    /// was sent could not get there: a citizen can be hemmed in where it
    /// last worked. So the choice moves on to the next citizen every
    /// [`BUILDER_TURN`] ticks, idle or at work, until one arrives. An
    /// opponent that starts over has more pressing things to do.
    fn resume_abandoned_sites(&mut self) {
        if self.starts_over() {
            return;
        }
        let abandoned: Vec<EntityId> = self
            .own_buildings()
            .filter(|b| b.under_construction && self.crew_of(b.id) == 0)
            .map(|b| b.id)
            .collect();
        for site in abandoned {
            let Some(citizen) = self.take_citizen_in_turn() else {
                break;
            };
            *self.crew.entry(site).or_default() += 1;
            self.commands.push(GameCommand::Work {
                entities: vec![citizen],
                building: site,
            });
        }
    }

    /// The citizen whose turn it is to be sent to an abandoned site: every
    /// citizen not already building, in id order, takes a turn.
    fn take_citizen_in_turn(&mut self) -> Option<EntityId> {
        let available: Vec<(EntityId, Option<EntityId>)> = self
            .view
            .units
            .iter()
            .filter(|unit| unit.owner == self.player && !self.reassigned.contains(&unit.id))
            .filter_map(|unit| match unit.task {
                Some(Task::Idle) if self.idle.contains(&unit.id) => Some((unit.id, None)),
                Some(Task::Work { building, .. }) => Some((unit.id, Some(building))),
                _ => None,
            })
            .collect();
        if available.is_empty() {
            return None;
        }
        let turn = (self.now / BUILDER_TURN) as usize % available.len();
        let (citizen, workplace) = available[turn];
        match workplace {
            Some(workplace) => {
                if let Some(crew) = self.crew.get_mut(&workplace) {
                    *crew = crew.saturating_sub(1);
                }
                self.reassigned.push(citizen);
            }
            None => self.idle.retain(|idle| *idle != citizen),
        }
        Some(citizen)
    }

    /// A citizen to construct something: an idle one, or else the newest
    /// worker on the resource that can best spare one.
    fn take_builder(&mut self) -> Option<EntityId> {
        if !self.idle.is_empty() {
            return Some(self.idle.remove(0));
        }
        let mut spare: Option<(EntityId, EntityId, u32, u32)> = None;
        for unit in self.view.units.iter().filter(|u| u.owner == self.player) {
            let Some(Task::Work { building, .. }) = unit.task else {
                continue;
            };
            // Already given something to build earlier in the turn.
            if self.reassigned.contains(&unit.id) {
                continue;
            }
            let Some(resource) = self
                .view
                .buildings
                .iter()
                .find(|b| b.id == building)
                .and_then(|b| self.def(b.building_type))
                .and_then(|def| def.work)
                .map(|work| work.resource)
            else {
                continue;
            };
            let (count, weight) = (self.workforce(resource), self.share_of(resource));
            // Most workers for its share; on a tie the later citizen.
            if spare.is_none_or(|(.., best_count, best_weight)| {
                count * best_weight >= best_count * weight
            }) {
                spare = Some((unit.id, building, count, weight));
            }
        }
        let (citizen, building, ..) = spare?;
        if let Some(crew) = self.crew.get_mut(&building) {
            *crew = crew.saturating_sub(1);
        }
        self.reassigned.push(citizen);
        Some(citizen)
    }

    /// Give each idle citizen a job on the resource the workforce is
    /// shortest of: a free slot in a workplace, a place on a workplace being
    /// built, or a new workplace to build.
    fn employ_idle_citizens(&mut self) {
        for citizen in std::mem::take(&mut self.idle) {
            if !self.employ(citizen) {
                self.idle.push(citizen);
            }
        }
    }

    fn employ(&mut self, citizen: EntityId) -> bool {
        // Resources in the order they should get the next worker: each
        // resource's claim is its share over one more than twice its
        // workers, which hands workers out in proportion to the shares from
        // the first one on (a resource with a large share can get its second
        // worker before another gets its first). Compared by
        // cross-multiplying, so no division; the sort is stable, so ties
        // keep the order of the profile's list.
        let mut needs: Vec<(ResourceType, u64, u64)> = self
            .shares()
            .into_iter()
            .map(|(resource, share)| (resource, self.workforce(resource).into(), share.into()))
            .collect();
        needs.sort_by(|a, b| ((2 * a.1 + 1) * b.2).cmp(&((2 * b.1 + 1) * a.2)));
        // On a whim, the second most needed job comes first.
        if self.profile.whim > 0 && self.dice.below(100) < self.profile.whim {
            needs.swap(0, 1);
        }
        needs
            .into_iter()
            .any(|(resource, ..)| self.employ_at(citizen, resource))
    }

    /// Give `citizen` a job on `resource`: the nearest free slot in a
    /// workplace it can walk to (or one whose builders will not fill it), a
    /// place on one laid this turn, or a new one to build.
    fn employ_at(&mut self, citizen: EntityId, resource: ResourceType) -> bool {
        let Some(def) = self.workplace_for(resource) else {
            return false;
        };
        let slots = def.work.map_or(0, |work| work.slots);
        let at = self
            .view
            .units
            .iter()
            .find(|unit| unit.id == citizen)
            .map(|unit| (unit.x, unit.z));
        let at_hand = self.takes_its_time();
        let far = |b: &BuildingView| match at {
            Some((x, z)) if !at_hand => shared::distance(x, z, b.x, b.z),
            _ => 0.0,
        };
        let open = self
            .own_buildings()
            .filter(|b| {
                b.building_type == def.building_type
                    && self.crew_of(b.id) < b.slots.unwrap_or(slots)
            })
            .filter(|b| at.is_none_or(|at| self.rows_to(at, (b.x, b.z))))
            .min_by(|a, b| far(a).total_cmp(&far(b)).then(a.id.cmp(&b.id)))
            .map(|b| b.id);
        if let Some(building) = open {
            *self.crew.entry(building).or_default() += 1;
            self.commands.push(GameCommand::Work {
                entities: vec![citizen],
                building,
            });
            return true;
        }

        // A foundation laid earlier this turn for the same resource.
        let joinable = self
            .laid
            .iter_mut()
            .find(|laid| laid.resource == Some(resource) && laid.open_slots > 0);
        if let Some(laid) = joinable {
            laid.open_slots -= 1;
            if let GameCommand::Build { builders, .. } = &mut self.commands[laid.command] {
                builders.push(citizen);
            }
            return true;
        }

        // A new workplace.
        self.lay(def, vec![citizen])
    }

    /// Order a foundation for `def` with `builders`, if it can be paid for
    /// and there is a site for it.
    fn lay(&mut self, def: &'a BuildingDef, builders: Vec<EntityId>) -> bool {
        if !self.budget.can_afford(&def.cost) || self.gave_up_on(def.building_type, None) {
            return false;
        }
        if self.def_requires(def) && !self.lacking(def, &self.holdings()).is_empty() {
            return false;
        }
        let Some(site) = self.find_site(def) else {
            self.give_up_on(def.building_type, None, LOOK_AGAIN);
            return false;
        };
        self.lay_at(def, builders, site);
        true
    }

    /// Order a foundation for `def` on a site [`Self::find_site`] returned,
    /// and pay for it.
    fn lay_at(&mut self, def: &'a BuildingDef, builders: Vec<EntityId>, site: (i32, i32)) {
        let (tile_x, tile_z) = site;
        self.budget.subtract(&def.cost);
        let slots = self.claimable(def, site);
        self.laid.push(Foundation {
            command: self.commands.len(),
            resource: def.work.map(|work| work.resource),
            open_slots: slots.saturating_sub(builders.len() as u32),
            ground: Occupant {
                x: tile_x as f32,
                z: tile_z as f32,
                size: def.footprint,
                kind: OccupantKind::Building(def.building_type),
                owner: Some(self.player),
                claimed: false,
            },
        });
        // The AI lays buildings on whole tiles.
        self.commands.push(GameCommand::Build {
            builders,
            building_type: def.building_type,
            grid_x: tile_grid_step(tile_x),
            grid_z: tile_grid_step(tile_z),
        });
    }

    /// Walk soldiers that are standing around to their muster posts: rows of
    /// five below the first town center.
    fn muster_soldiers(&mut self) {
        let Some(home) = self.towns().next() else {
            return;
        };
        let soldiers = self.army();
        for (index, soldier) in soldiers.into_iter().enumerate() {
            if soldier.moving || soldier.engaged {
                continue;
            }
            let (post_x, post_z) = muster_post(home, index);
            let Some((x, z)) = self.rules.map.nearest_land(post_x, post_z, 4) else {
                continue;
            };
            if shared::distance(soldier.x, soldier.z, x, z) > MUSTER_SLACK {
                self.commands.push(GameCommand::Move {
                    entities: vec![soldier.id],
                    target_x: x,
                    target_z: z,
                    facing: None,
                });
            }
        }
    }

    /// Its soldiers that can take orders, in id order: not inside a building.
    fn army(&self) -> Vec<&'a UnitView> {
        self.soldiers()
            .filter(|unit| unit.inside.is_none())
            .collect()
    }

    /// Its soldiers that fight on land, wherever they are.
    fn soldiers(&self) -> impl Iterator<Item = &'a UnitView> + '_ {
        let player = self.player;
        self.view
            .units
            .iter()
            .filter(move |unit| unit.owner == player && unit.unit_type.is_land_military())
    }

    /// Its army on land, alive or in a queue, in places under its
    /// population cap: one for each soldier, more for a siege engine.
    fn army_size(&self) -> u32 {
        let places = |unit: UnitType| {
            let def = self.rules.data.unit_defs.for_type(unit);
            self.count_units(unit) * def.map_or(1, |def| def.population)
        };
        LAND_ARMY.into_iter().chain(ENGINES).map(places).sum()
    }

    /// Once its time has come and its army is at strength, send every
    /// soldier not already fighting against the nearest enemy city.
    /// Returns whether it attacked.
    fn attack(&mut self) -> bool {
        if self.now < self.profile.first_attack {
            return false;
        }
        let wave = self.profile.soldiers.max(self.army_wanted() * 2 / 3).max(2);
        if (self.soldiers().count() as u32) < wave {
            return false;
        }
        let Some(home) = self.towns().next() else {
            return false;
        };
        // The nearest enemy city it can get to: by land, or by sea once it
        // has a dockyard to sail from.
        let sails = self.has_a_finished(BuildingType::Dockyard);
        let target = self
            .enemy_cities()
            .filter(|city| sails || !self.across_water(home, city))
            .filter(|city| self.shore(home.point(), city) != Shore::Closed)
            .min_by(|a, b| {
                let da = shared::distance(home.x, home.z, a.x, a.z);
                let db = shared::distance(home.x, home.z, b.x, b.z);
                da.total_cmp(&db).then(a.id.cmp(&b.id))
            });
        let Some(target) = target else {
            return false;
        };
        let mut free = self.break_through(self.army(), target);
        // Past a rival's ships one after another would drown. They row
        // together, without a fight they can't win, and attack from where
        // they land.
        if self.across_water(home, target) && self.knows_of_ships() {
            if let Some((land, _)) = self.beach(home, target) {
                let there = |u: &&UnitView| self.same_ground(u.point(), target.point());
                let (landed, others): (Vec<&UnitView>, Vec<&UnitView>) =
                    free.into_iter().partition(there);
                if others.len() as u32 >= wave {
                    let land = self.shore(home.point(), target).or(land);
                    self.march(others.iter().map(|u| u.id).collect(), land);
                }
                free = landed;
            }
        }
        let on = self.go_round(free, target);
        self.advance_on(ids(&on), target.point());
        true
    }

    /// Whether its army can only go to war by sea: every rival city it knows
    /// of is across the water from its home, and whoever it knows no city of
    /// must be, too.
    fn rivals_overseas(&self) -> bool {
        let Some(home) = self.towns().next() else {
            return false;
        };
        let mut cities = self.enemy_cities().peekable();
        if cities.peek().is_none() && !self.has_someone_to_find() {
            return false;
        }
        cities.all(|city| self.across_water(home, city)) && !self.may_share_its_land(home)
    }

    /// Whether somebody it hasn't found may live on the land `home` is on.
    /// Everyone knows how many share a land from the kind of map; on one it
    /// shares, it has to have looked where they began.
    fn may_share_its_land(&self, home: &BuildingView) -> bool {
        let regions = self.rules.regions;
        self.rules.map.starts().iter().any(|&(x, z)| {
            regions.is_none_or(|regions| regions.at(home.x, home.z) == regions.at(x, z))
                && !self.has_explored((x, z))
        })
    }

    /// Finished town centers of its rivals that it knows of.
    fn enemy_cities(&self) -> impl Iterator<Item = &'a BuildingView> + '_ {
        let me = self.player;
        self.view.buildings.iter().filter(move |b| {
            b.owner != me
                && !b.owner.is_neutral()
                && b.building_type == BuildingType::TownCenter
                && !b.under_construction
        })
    }

    /// Whether there is water between `from` and `to`, so an army can only
    /// get there by sea.
    fn across_water(&self, from: &BuildingView, to: &BuildingView) -> bool {
        self.rules
            .regions
            .is_some_and(|regions| regions.at(from.x, from.z) != regions.at(to.x, to.z))
    }

    fn has_a_finished(&self, building_type: BuildingType) -> bool {
        self.own_buildings()
            .any(|b| b.building_type == building_type && !b.under_construction)
    }

    /// Whether its army has nowhere to march without a dockyard: every
    /// rival city is across the water and it has none, finished or going
    /// up.
    fn needs_a_dockyard(&self) -> bool {
        let has_one = self
            .own_buildings()
            .any(|b| b.building_type == BuildingType::Dockyard);
        !has_one && self.rivals_overseas()
    }

    /// Train one more soldier of whichever kind its army is shortest of,
    /// among those it can train now. One it can pay for before long it waits
    /// for: or else the cheapest kind would always be bought first, and its
    /// army would have no other.
    fn train_army(&mut self, target: u32) -> bool {
        if self.army_size() >= target {
            return false;
        }
        for unit in self.soldiers_shortest_first() {
            if self.train(unit, u32::MAX) {
                return true;
            }
            let waits = self.trains_somewhere(unit)
                && self
                    .price_of(unit)
                    .is_some_and(|cost| !self.budget.can_afford(&cost) && self.within(&cost, 1));
            if waits {
                return false;
            }
        }
        false
    }

    /// The kinds of soldier it fields, the one it has fewest of for its
    /// share of the mix first.
    fn soldiers_shortest_first(&self) -> Vec<UnitType> {
        if self.profile.answers {
            return self.answer_shortest_first();
        }
        let mut kinds: Vec<(u32, usize, UnitType)> = LAND_ARMY
            .iter()
            .enumerate()
            .filter(|(_, unit)| self.profile.rides || !RIDDEN.contains(unit))
            .map(|(order, unit)| {
                let weight = ARMY_MIX[order];
                (self.count_units(*unit) * 100 / weight, order, *unit)
            })
            .collect();
        kinds.sort();
        kinds.into_iter().map(|(.., unit)| unit).collect()
    }

    /// Train a soldier while its army is short of `target`; what one costs
    /// is set aside if it can't pay for it now, so that nothing that comes
    /// after spends it. Returns whether one was ordered.
    fn muster_toward(&mut self, target: u32) -> bool {
        if self.army_size() >= target {
            return false;
        }
        if self.train_army(target) {
            return true;
        }
        let next = self
            .soldiers_shortest_first()
            .into_iter()
            .find(|unit| self.trains_somewhere(*unit))
            .and_then(|unit| self.price_of(unit));
        if let Some(cost) = next {
            self.set_aside(cost);
        }
        false
    }

    /// Whether it has a finished building that trains `unit`.
    fn trains_somewhere(&self, unit: UnitType) -> bool {
        self.own_buildings().any(|b| {
            !b.under_construction
                && !b.assimilating
                && self
                    .def(b.building_type)
                    .is_some_and(|def| def.trains.contains(&unit))
        })
    }

    /// What one more `unit` costs it now, at its tier.
    fn price_of(&self, unit: UnitType) -> Option<ResourceBundle> {
        let tier = self.modifiers().tier(unit);
        let def = self
            .rules
            .data
            .unit_defs
            .for_player(self.player, unit, tier)?;
        Some(def.cost_for(self.state.ordered(unit)))
    }

    /// Build one more siege engine if its army should have more.
    fn train_engines(&mut self) -> bool {
        let count = |turn: &Self| ENGINES.map(|unit| turn.count_units(unit));
        if count(self).iter().sum::<u32>() >= self.engines_wanted() {
            return false;
        }
        let have = count(self);
        let mut kinds: Vec<(u32, usize)> = (0..ENGINES.len())
            .map(|i| (have[i] * 100 / ENGINE_MIX[i], i))
            .collect();
        kinds.sort_unstable();
        kinds
            .into_iter()
            .any(|(_, i)| self.train(ENGINES[i], u32::MAX))
    }

    /// Units of a type, alive or in a queue.
    fn count_units(&self, unit_type: UnitType) -> u32 {
        let alive = self
            .view
            .units
            .iter()
            .filter(|unit| unit.owner == self.player && unit.unit_type == unit_type)
            .count();
        let queued = self
            .own_buildings()
            .flat_map(|building| building.queue.iter())
            .filter(|(kind, _)| *kind == QueueKind::Unit(unit_type))
            .count();
        let ordered = self
            .trained
            .iter()
            .filter(|(_, unit, _)| *unit == unit_type)
            .count();
        (alive + queued + ordered) as u32
    }

    /// Population in use, counting units still in a queue, as the command
    /// processor does.
    fn committed_population(&self) -> u32 {
        self.state.population
            + self
                .own_buildings()
                .flat_map(|building| building.queue.iter())
                .map(|(_, population)| population)
                .sum::<u32>()
            + self
                .trained
                .iter()
                .map(|(.., population)| population)
                .sum::<u32>()
    }

    /// Queue one `unit_type` if the profile wants more, a building that
    /// trains it is free, and there is food and room for it. One at a time
    /// per building, so resources are not tied up in a queue.
    fn train(&mut self, unit_type: UnitType, target: u32) -> bool {
        let committed = self.count_units(unit_type);
        if committed >= target
            || (unit_type == UnitType::Caravan
                && committed as usize >= self.towns().filter(|town| !town.assimilating).count())
        {
            return false;
        }
        let tier = self.modifiers().tier(unit_type);
        let Some(def) = self
            .rules
            .data
            .unit_defs
            .for_player(self.player, unit_type, tier)
        else {
            return false;
        };
        let cost = def.cost_for(self.state.ordered(unit_type));
        let kept = match unit_type {
            UnitType::Scholar | UnitType::Scout => 0,
            _ => self.places_kept(),
        };
        if !self.budget.can_afford(&cost)
            || self.committed_population() + def.population + kept > self.state.population_cap
        {
            return false;
        }
        let trainer = self.own_buildings().find(|building| {
            !building.under_construction
                && !building.assimilating
                && building.queue.is_empty()
                && !building.queue_full
                && !self.trained.iter().any(|(at, ..)| *at == building.id)
                && self
                    .def(building.building_type)
                    .is_some_and(|def| def.trains.contains(&unit_type))
                && self.has_room_inside(building, unit_type)
        });
        let Some(trainer) = trainer else {
            return false;
        };
        self.budget.subtract(&cost);
        self.trained.push((trainer.id, unit_type, def.population));
        self.commands.push(GameCommand::QueueUnit {
            building: trainer.id,
            unit_type,
        });
        true
    }

    /// Whether one more `unit` fits in `building`, for a unit that works
    /// inside the building that trains it (a scholar in a university) or
    /// lives there (a squadron at its airfield).
    fn has_room_inside(&self, building: &BuildingView, unit: UnitType) -> bool {
        let def = self.def(building.building_type);
        if unit == UnitType::Squadron {
            return def.is_some_and(|def| self.has_a_berth(building, def.squadrons));
        }
        def.and_then(|def| def.work_inside())
            .filter(|work| work.workers == unit)
            .is_none_or(|work| {
                let inside = self
                    .view
                    .units
                    .iter()
                    .filter(|u| u.inside == Some(building.id))
                    .count();
                (inside as u32) < work.slots
            })
    }

    /// Whether its age is one `def` may be laid in.
    fn age_allows(&self, def: &BuildingDef) -> bool {
        let tree = &self.rules.data.tech_tree;
        def.required_age
            .as_deref()
            .is_none_or(|age| tree.age_reached(&self.state.current_age.0, age))
    }

    /// Work toward laying `kind`, in the city of `town` if one is given:
    /// what it requires first, then saving up for it. Out of reach where its
    /// age or research doesn't allow one, its price doesn't fit in its
    /// storehouses or has something it can't come by, or there is no room.
    fn raise(&mut self, kind: BuildingType, town: Option<&BuildingView>) -> Progress {
        let Some(def) = self.def(kind) else {
            return Progress::OutOfReach;
        };
        if def.locked_for(&self.state.researched_techs).is_some()
            || !self.age_allows(def)
            || !(self.budget.can_afford(&def.cost) || self.fits(&def.cost))
            || !self.can_come_by(&def.cost)
            || self.gave_up_on(kind, town.map(|town| town.id))
        {
            return Progress::OutOfReach;
        }
        if self.def_requires(def) {
            let lacking = self.lacking(def, &self.holdings());
            if !lacking.is_empty() {
                return self.meet_requirements(&lacking);
            }
        }
        if !self.budget.can_afford(&def.cost) {
            return self.save_for(def.cost);
        }
        if self.construct_in(kind, town) {
            Progress::Ordered
        } else {
            Progress::OutOfReach
        }
    }

    /// [`Self::raise`], in its capital, or with no room there in the next of
    /// its cities that has some.
    fn raise_in_a_city(&mut self, kind: BuildingType) -> Progress {
        let towns: Vec<&BuildingView> = self.towns().collect();
        for town in towns {
            let progress = self.raise(kind, Some(town));
            if progress != Progress::OutOfReach {
                return progress;
            }
        }
        Progress::OutOfReach
    }

    /// [`Self::raise`], after the research that unlocks it.
    fn unlock_and_raise(&mut self, kind: BuildingType, town: Option<&BuildingView>) -> Progress {
        match self.unlock(kind) {
            Progress::OutOfReach => self.raise(kind, town),
            progress => progress,
        }
    }

    /// A castle in its capital, if its profile fortifies and it has none,
    /// once its age allows one. It costs as much as seven soldiers, and who
    /// goes without those for it does worse: only with plenty in store.
    fn fortify(&mut self) -> Progress {
        let wants = self.profile.fortifies && !self.has_any(BuildingType::Castle);
        if !wants || !self.can_replace_an_army() {
            return Progress::OutOfReach;
        }
        let capital = self.towns().next();
        self.raise(BuildingType::Castle, capital)
    }

    /// Buy the empire's next gate upgrade through the nearest finished,
    /// settled gate. Never hold back other spending to save up for it.
    fn fortify_gates(&mut self) -> Progress {
        if !self.profile.fortifies {
            return Progress::OutOfReach;
        }
        let Some(def) = self.def(BuildingType::Gate) else {
            return Progress::OutOfReach;
        };
        if !self.age_allows(def) {
            return Progress::OutOfReach;
        }
        let Some(capital) = self.towns().next() else {
            return Progress::OutOfReach;
        };
        let tree = &self.rules.data.tech_tree;
        let fitted = &self.state.gate_upgrades;
        let Some(fitting) = def.gate_upgrades.iter().find(|upgrade| {
            !fitted.contains(&upgrade.kind)
                && upgrade
                    .required_age
                    .as_ref()
                    .is_none_or(|age| tree.age_reached(&self.state.current_age.0, age))
                && upgrade.requires.is_none_or(|req| fitted.contains(&req))
        }) else {
            return Progress::OutOfReach;
        };
        let gate = self
            .own_buildings()
            .filter(|b| {
                b.building_type == BuildingType::Gate && !b.under_construction && !b.assimilating
            })
            .min_by(|a, b| {
                let da = shared::distance(a.x, a.z, capital.x, capital.z);
                let db = shared::distance(b.x, b.z, capital.x, capital.z);
                da.total_cmp(&db).then(a.id.cmp(&b.id))
            });
        let Some(gate) = gate else {
            return Progress::OutOfReach;
        };
        if !self.budget.can_afford(&fitting.cost) || !self.can_come_by(&fitting.cost) {
            return Progress::OutOfReach;
        }
        self.budget.subtract(&fitting.cost);
        self.commands.push(GameCommand::UpgradeGate {
            gate: gate.id,
            upgrade: fitting.kind,
        });
        Progress::Ordered
    }

    /// A temple in its capital, if it has none, once its age allows one. Its
    /// city's town center then shoots, and its research
    /// (`upgrade_its_soldiers`) brings religion and taxes.
    fn build_a_temple(&mut self) -> Progress {
        if self.has_any(BuildingType::Temple) {
            return Progress::OutOfReach;
        }
        self.raise_in_a_city(BuildingType::Temple)
    }

    /// A second barracks (and a third, for an opponent that founds cities)
    /// in the later ages: one goes on training while another researches an
    /// upgrade.
    fn another_barracks(&mut self) -> Progress {
        if self.count_buildings(BuildingType::Barracks) >= self.barracks_wanted() {
            return Progress::OutOfReach;
        }
        self.raise(BuildingType::Barracks, None)
    }

    /// A siege factory once its age and research allow one, then the engines
    /// that go with its army.
    fn prepare_a_siege(&mut self) -> Progress {
        if !self.profile.besieges {
            return Progress::OutOfReach;
        }
        let kind = BuildingType::SiegeFactory;
        if !self.has_any(kind) {
            return match self.unlock(kind) {
                Progress::OutOfReach => self.raise_in_a_city(kind),
                progress => progress,
            };
        }
        if self.train_engines() {
            Progress::Ordered
        } else {
            Progress::Underway
        }
    }

    /// Lay a building that is not a workplace, taking a citizen to build it.
    fn construct(&mut self, building_type: BuildingType) -> bool {
        self.construct_in(building_type, None)
    }

    /// [`Self::construct`], in the city of `town` if one is given.
    fn construct_in(&mut self, building_type: BuildingType, town: Option<&BuildingView>) -> bool {
        let Some(def) = self.def(building_type) else {
            return false;
        };
        // Check everything else first: a citizen is only taken off work for
        // a building that will really be laid. Not one research has yet to
        // unlock.
        let within = town.map(|town| town.id);
        if def.locked_for(&self.state.researched_techs).is_some()
            || !self.age_allows(def)
            || self.gave_up_on(building_type, within)
        {
            return false;
        }
        // Nor one it lacks what it requires for (the sim would refuse it):
        // it works toward that instead.
        if self.def_requires(def) {
            let lacking = self.lacking(def, &self.holdings());
            if !lacking.is_empty() {
                return self.meet_requirements(&lacking) == Progress::Ordered;
            }
        }
        if !self.budget.can_afford(&def.cost) {
            return false;
        }
        // No dockyard goes up under the guns of a rival's ships, or on a pond
        // if it could be by the sea.
        let coast = def.placement == Placement::Coast;
        let dangers = if coast { self.dangers() } else { Vec::new() };
        let safe = |(x, z): (i32, i32)| !fleet::in_danger(&dangers, (x as f32, z as f32));
        let by_the_sea = |(x, z): (i32, i32)| {
            safe((x, z)) && self.quay(def.footprint, (x as f32, z as f32)).is_some()
        };
        let sails = coast && self.profile.warships > 0 && self.rivals_overseas();
        let offsets = site_offsets();
        let site = sails
            .then(|| self.find_site_among(def, town, &offsets, by_the_sea))
            .flatten()
            .or_else(|| self.find_site_among(def, town, &offsets, safe))
            .or_else(|| self.find_any_site(def, town, &offsets, safe));
        let Some(site) = site else {
            self.give_up_on(building_type, within, LOOK_AGAIN);
            return false;
        };
        let Some(builder) = self.take_builder() else {
            return false;
        };
        self.lay_at(def, vec![builder], site);
        true
    }

    /// Spend, on one thing or, once its realm has grown, on a few units at a
    /// time ([`Turn::orders_at_once`]). A building or research is always the
    /// last: the view doesn't show it yet. Returns whether it ordered
    /// anything.
    fn spend_some(&mut self) -> bool {
        let purse = self.budget;
        let mut spent = ResourceBundle::ZERO;
        for ordered in 0..self.orders_at_once() {
            // What was set aside is weighed again for each.
            self.budget = purse;
            self.budget.subtract(&spent);
            self.savings = 0;
            self.saving = ResourceBundle::ZERO;
            let before = self.trained.len();
            if !self.spend() {
                return ordered > 0;
            }
            let Some(&(_, unit, _)) = self.trained.get(before) else {
                return true;
            };
            spent.add(&self.price_of(unit).unwrap_or_default());
        }
        true
    }

    /// Spend on at most one more thing, the first of these it can pay for:
    /// what comes earlier has first call on its stores, and what it is
    /// saving up for is set aside ([`Self::settle`]), so that whatever comes
    /// after spends only what that leaves. Nothing it can't have now, or
    /// can't have at all, keeps the rest waiting.
    ///
    /// Its opening: citizens, then a barracks. From then on, with a guard
    /// up, what its strategy favours and the citizens its age has room for;
    /// with half its army up ([`Turn::army_floor`]), another city and the
    /// next age ([`Self::climb`]). Then its army up to that half, what
    /// raises its cities' output, ways to earn gold, its soldiers' upgrades,
    /// most of its army, and what makes a realm: stable, siege factory and
    /// engines, temple, castle, a wonder. Last the rest of its army.
    ///
    /// Returns whether anything was ordered.
    fn spend(&mut self) -> bool {
        let citizens = self.profile.citizens;
        let (starts_over, overrun) = (self.starts_over(), self.is_overrun());
        // Raiders would have the next one as well: it waits until they have
        // gone.
        if !(starts_over && overrun) && self.train(UnitType::Citizen, citizens) {
            return true;
        }
        // They kill a dozen in half a minute, and with nobody left and too
        // little food for another there is no way back. So what one costs
        // stays in store as soon as they are there.
        if let Some(price) = self.price_of(UnitType::Citizen) {
            if starts_over || overrun {
                self.set_aside(price);
            }
        }
        let first_age = self.state.current_age.0 == self.rules.data.tech_tree.first_age().id;
        if !self.has_any(BuildingType::Barracks) {
            let trained = self.count_units(UnitType::Citizen);
            if first_age && trained + self.profile.barracks_lead < citizens {
                // Still growing the economy: keep wood for its workplaces,
                // unless this profile raises its barracks early.
                return false;
            }
            let progress = self.raise(BuildingType::Barracks, None);
            if first_age && progress != Progress::OutOfReach {
                // Its opening waits for this one.
                return progress == Progress::Ordered;
            }
            if self.settle(progress) {
                return true;
            }
        }
        let army = self.army_size();
        if self.takes_its_time() {
            // Its few citizens come before anything else.
            return self.count_units(UnitType::Citizen) >= citizens && self.spend_simply(army);
        }
        if self.call_up_soldiers() {
            return true;
        }
        let (guard, floor) = (self.guard(), self.army_floor());
        // With a guard up, but short of the soldiers that come first, and
        // with more in store than they can use: then nothing waits for them.
        let plenty = army >= guard && self.has_plenty();
        // In a match won by land: a rival about to win it, or itself. What
        // stops them, or keeps what it has, comes before everything else.
        if self.settle_against_the_clock() {
            return true;
        }
        let decided_soon = self.rival_winning().is_some() || self.winning();
        if decided_soon && self.muster_toward(self.army_wanted()) {
            return true;
        }
        if self.hire_a_scout() {
            return true;
        }
        if army >= guard && self.build_a_fleet(army) {
            return true;
        }
        if army >= guard && self.strategic_purchase(army) {
            return true;
        }
        // The workforce its age has room for, behind half a guard: the
        // sooner it has those hands, the more it can pay for. With an enemy
        // on its land, or a larger army known to it, soldiers first.
        if army * 2 >= guard
            && !(army < floor && self.invaded())
            && (plenty || army >= self.army_to_match())
            && (self.train(UnitType::Citizen, self.citizens_wanted()) || self.train_scholars())
        {
            return true;
        }
        // Guns, once a rival's aircraft reach it: a few, and soon.
        if army >= guard {
            let progress = self.guard_the_sky();
            if self.settle(progress) {
                return true;
            }
        }
        // A way off its island in time for its first attack, even before its
        // first wave is up: with every rival over the sea it can't go
        // anywhere without one.
        if army >= guard && self.goes_to_war_within(PORT_LEAD) && self.needs_a_dockyard() {
            let progress = if self.coast_in_reach() {
                self.raise(BuildingType::Dockyard, None)
            } else {
                self.another_city(army)
            };
            if self.settle(progress) {
                return true;
            }
        }
        let mut scrambled = Progress::OutOfReach;
        if plenty || army >= floor {
            // In a match won by wonders, those come before its next age
            // (though it saves up only for its first).
            if self.races_for_wonders()
                && self.age_order() > 1
                && self.wonders_held_or_building() < self.wonders_wanted()
            {
                let progress = self.build_a_wonder();
                if self.settle(progress) {
                    return true;
                }
            }
            let progress = self.another_city(army);
            if self.settle(progress) {
                return true;
            }
            let progress = self.climb();
            if self.settle(progress) {
                return true;
            }
            scrambled = self.scramble();
            if self.settle(scrambled) {
                return true;
            }
        }
        let before_the_army = if self.profile.improves_first {
            Improve::Everything
        } else {
            Improve::WhatIsShort
        };
        if self.profile.improves && self.improve_a_city(before_the_army) {
            return true;
        }
        // Horsemen, when they are what it needs most, before more of the rest.
        if army >= guard && self.wants_to_ride() {
            let progress = self.unlock_and_raise(BuildingType::Stable, None);
            if self.settle(progress) {
                return true;
            }
        }
        if self.muster_toward(floor) {
            return true;
        }
        if self.profile.improves
            && (self.improve_a_city(Improve::Everything) || self.research_an_upgrade())
        {
            return true;
        }
        let progress = self.earn_gold();
        if self.settle(progress) {
            return true;
        }
        // A better soldier before one more: an upgrade makes a whole line of
        // them stronger for the price of a few.
        if plenty || army >= floor {
            let progress = self.upgrade_its_soldiers();
            if self.settle(progress) {
                return true;
            }
        }
        if self.muster_toward(self.most_of_the_army()) {
            return true;
        }
        // The rest of its aircraft only behind the army that keeps them alive:
        // a squadron takes the gold of half a dozen soldiers.
        if scrambled != Progress::Saving {
            let progress = self.raise_an_air_arm();
            if self.settle(progress) {
                return true;
            }
        }
        let progress = self.push_borders();
        if self.settle(progress) {
            return true;
        }
        if self.round_out_the_realm() || self.a_wonder_in_reach() {
            return true;
        }
        if self.muster_toward(self.army_wanted()) {
            return true;
        }
        if self.profile.last_age > 1 && self.idle.is_empty() && self.train_spare_hands() {
            return true;
        }
        self.raise_a_market()
    }

    /// The first age of a level whose workforce doesn't grow with its room
    /// ([`Self::takes_its_time`]), once it has a barracks: one thing at a
    /// time, and nothing else while it saves up for one. With a guard up,
    /// its library, the research there and the next age; its few soldiers; a
    /// way off its island if every rival is over the sea; then a few more
    /// citizens. This is who a first-time player meets, so it is kept apart
    /// from how the others grow. Returns whether anything was ordered.
    fn spend_simply(&mut self, army: u32) -> bool {
        if army >= self.guard() && self.hire_a_scout() {
            return true;
        }
        let climbs = self.next_age().is_some();
        let affords_a_library = self
            .def(BuildingType::Library)
            .is_some_and(|def| self.budget.can_afford(&def.cost));
        if climbs && army >= self.guard() {
            let ready = self.has_a_finished(BuildingType::Library)
                || !self.has_any(BuildingType::Library) && affords_a_library;
            match ready.then(|| self.climb()) {
                Some(Progress::Ordered) => return true,
                Some(Progress::Saving) => return false,
                _ => {}
            }
        }
        if army < self.profile.soldiers
            && self
                .soldiers_shortest_first()
                .into_iter()
                .any(|unit| self.train(unit, u32::MAX))
        {
            return true;
        }
        if self.needs_a_dockyard() {
            if !self.coast_in_reach() {
                match self.another_city(army) {
                    Progress::Ordered => return true,
                    Progress::Saving => return false,
                    Progress::Underway | Progress::OutOfReach => {}
                }
            }
            if self.construct(BuildingType::Dockyard) {
                return true;
            }
        }
        if !climbs {
            return false;
        }
        if self.train_spare_hands() {
            return true;
        }
        let capital = self.towns().next();
        !self.has_any(BuildingType::Library) && self.construct_in(BuildingType::Library, capital)
    }

    /// Whether it is still in the first age of a level whose workforce
    /// doesn't grow with its room (Easy, and the tutorial's rival, who never
    /// leaves it).
    fn takes_its_time(&self) -> bool {
        self.profile.work_share == 0
            && self.state.current_age.0 == self.rules.data.tech_tree.first_age().id
    }

    /// With everything else it wants in hand, a few citizens more.
    fn train_spare_hands(&mut self) -> bool {
        let more = self.profile.citizens + ADVANCING_CITIZENS + self.citizens_for_the_age();
        self.train(UnitType::Citizen, more)
    }

    /// What its army and its cities lack once most of its army is up: a
    /// stable, so its army has horsemen in it, a siege factory and engines,
    /// a temple, more barracks, merchants, gold by trade, a castle, its
    /// gates' upgrades. Each only once it can pay for it from what isn't
    /// set aside; the first few it can't pay for yet are saved up for.
    /// Returns whether anything was ordered.
    fn round_out_the_realm(&mut self) -> bool {
        if self.profile.rides && !self.has_any(BuildingType::Stable) {
            let progress = self.unlock_and_raise(BuildingType::Stable, None);
            if self.settle(progress) {
                return true;
            }
        }
        if self.profile.last_age <= 1 {
            return false;
        }
        let progress = self.prepare_a_siege();
        if self.settle(progress) {
            return true;
        }
        let progress = self.build_a_temple();
        if self.settle(progress) {
            return true;
        }
        let progress = self.another_barracks();
        if self.settle(progress) {
            return true;
        }
        if self.hire_merchants() {
            return true;
        }
        if self.wants_trade() {
            let progress = self.trade_for_gold();
            if self.settle(progress) {
                return true;
            }
        }
        let progress = self.fortify();
        if self.settle(progress) {
            return true;
        }
        // An upgrade for all gates, when it can pay now.
        self.fortify_gates() == Progress::Ordered
    }

    /// Another city, for land and room to build, once two thirds of its army
    /// is up (a few soldiers sooner for a profile that looks ahead) and it
    /// is out of the first age: at its city limit, the research that raises
    /// that first. In a match won by land it waits for neither, and only a
    /// level that otherwise stays in one city for the first age to pass.
    fn another_city(&mut self, army: u32) -> Progress {
        let towns = self.count_buildings(BuildingType::TownCenter);
        // Even an opponent that normally stays in one city needs a way off
        // its island. Buy the same charter as a human and settle toward a
        // real port before spending that charter on an inland trading city.
        let early = self.climbs_early();
        let to_the_sea = (!early || self.takes_its_time() || self.goes_to_war_within(PORT_LEAD))
            && self.needs_a_dockyard()
            && !self.coast_in_reach();
        let ready = !early && army + self.profile.expand_lead >= self.army_wanted() * 2 / 3;
        let for_land = self.after_land() && (!early || self.profile.expands);
        if !(to_the_sea || self.profile.expands && ready || for_land)
            || towns as usize >= self.towns_wanted()
        {
            return Progress::OutOfReach;
        }
        let growing = self
            .own_buildings()
            .any(|b| b.building_type == BuildingType::TownCenter && b.under_construction);
        if growing {
            return Progress::Underway;
        }
        if towns < self.modifiers().city_limit() {
            self.found_city()
        } else {
            self.raise_the_city_limit()
        }
    }

    /// Whether enemy soldiers are on its land.
    fn invaded(&self) -> bool {
        self.view.units.iter().any(|u| {
            u.owner != self.player
                && !u.owner.is_neutral()
                && u.inside.is_none()
                && u.unit_type.is_land_military()
                && self.rules.territory.owner_at(u.x, u.z) == Some(self.player)
        })
    }

    /// Whether more of them are there than soldiers of its own.
    fn is_overrun(&self) -> bool {
        let (own, raiders) = self.soldiers_on_its_land();
        raiders > own
    }

    /// How many soldiers are on its land: its own, and enemies.
    fn soldiers_on_its_land(&self) -> (u32, u32) {
        let there = self.view.units.iter().filter(|u| {
            u.inside.is_none()
                && u.unit_type.is_land_military()
                && !u.owner.is_neutral()
                && self.rules.territory.owner_at(u.x, u.z) == Some(self.player)
        });
        let (own, enemies): (Vec<&UnitView>, Vec<_>) = there.partition(|u| u.owner == self.player);
        (own.len() as u32, enemies.len() as u32)
    }

    /// While it is overrun, a level that answers its rivals trains soldiers
    /// before anything else until there are half as many again as raiders,
    /// those in training included. Returns whether one was ordered.
    fn call_up_soldiers(&mut self) -> bool {
        let (own, raiders) = self.soldiers_on_its_land();
        if raiders <= own || !self.profile.answers {
            return false;
        }
        let queues = self.own_buildings().flat_map(|b| &b.queue);
        let soldier = |kind: &QueueKind| matches!(kind, QueueKind::Unit(u) if u.is_land_military());
        let coming = queues.filter(|(kind, _)| soldier(kind)).count() as u32;
        let short = (raiders * 3 / 2).saturating_sub(own + coming);
        short > 0 && self.muster_toward(self.army_size() + short)
    }

    /// A wonder, with its realm seen to, while it has fewer than it is
    /// after: once it can pay for one. It saves up for one only while what
    /// it earns pays for it before long: one that is far off waits for a
    /// richer age instead of holding this one up. Returns whether anything
    /// was ordered.
    fn a_wonder_in_reach(&mut self) -> bool {
        if self.wonders_held_or_building() >= self.wonders_wanted() {
            return false;
        }
        match self.build_a_wonder() {
            Progress::Ordered => true,
            Progress::Saving if self.within(&self.price, WONDER_MINUTES) => {
                self.settle(Progress::Saving)
            }
            Progress::Saving | Progress::Underway | Progress::OutOfReach => false,
        }
    }

    /// Whether it puts the next age first ([`Self::spend`]): it goes on up
    /// the ages and is still in the first one.
    fn climbs_early(&self) -> bool {
        self.profile.last_age > 1
            && self.state.current_age.0 == self.rules.data.tech_tree.first_age().id
    }

    /// With nothing else to spend on and a store filling up, a market in
    /// the capital to sell it at, once the age allows one (see
    /// [`Turn::trade_at_the_market`]), if it can pay without touching what
    /// it is saving up: what the market costs leaves at least half of each
    /// store.
    fn raise_a_market(&mut self) -> bool {
        let storage = self.state.storage;
        let overflowing = shared::TRADED.into_iter().any(|r| {
            self.rules.data.market_trades(&self.state.current_age, r)
                && storage.get(r) > 0
                && self.budget.get(r) * 100 >= storage.get(r) * SELL_WHEN_FULL
        });
        let Some(kind) = self
            .rules
            .data
            .building_defs
            .buildings
            .iter()
            .find(|def| def.exchange)
            .map(|def| def.building_type)
        else {
            return false;
        };
        if !overflowing || self.own_buildings().any(|b| b.building_type == kind) {
            return false;
        }
        // Paid for from plenty: not with what it is saving up.
        let plenty = self.def(kind).is_some_and(|def| {
            ResourceType::ALL.into_iter().all(|r| {
                def.cost.get(r) == 0 || self.budget.get(r) >= def.cost.get(r) + storage.get(r) / 2
            })
        });
        if !plenty {
            return false;
        }
        let capital = self.towns().next();
        self.construct_in(kind, capital)
    }

    /// Put back to work what it trained to bring in gold and build its
    /// wonders: its wonders' crews, idle fishing boats, caravans and
    /// merchants. Orders to units it has, so nothing is spent.
    fn send_back_to_work(&mut self) {
        self.staff_wonders();
        self.go_fishing();
        self.send_caravans();
        self.send_merchants();
    }

    /// Work toward the next upgrade it may research at one of its buildings
    /// that isn't researching: of the lines it fields the one that does most
    /// for its price, by how many soldiers it makes stronger, and after
    /// those its temple's religion and taxation.
    fn upgrade_its_soldiers(&mut self) -> Progress {
        let tree = &self.rules.data.tech_tree;
        let current = self.state.current_age.0.as_str();
        let researched = &self.state.researched_techs;
        let discount = self.modifiers().research_discount();
        // Its price for each soldier it makes stronger, and what it is.
        let mut choices: Vec<(u32, BuildingType, &str, ResourceBundle)> = Vec::new();
        for place in self
            .own_buildings()
            .filter(|b| !b.under_construction && !b.assimilating && !b.queue_full)
            // What a library offers it takes on its way up the ages.
            .filter(|b| b.building_type != BuildingType::Library)
            .filter(|b| {
                !b.queue
                    .iter()
                    .any(|(kind, _)| matches!(kind, QueueKind::Research(_)))
            })
        {
            for tech in tree.offered_at(place.building_type, researched) {
                let stronger = tech.effects.iter().find_map(|effect| match effect {
                    // Scouts don't fight, and see hardly further for it. Its
                    // aircraft wait until most of its army is up.
                    TechEffect::UnitUpgrade { unit, .. } if *unit != UnitType::Squadron => {
                        unit.is_military().then(|| self.count_units(*unit))
                    }
                    TechEffect::CityDefenceBonus { .. } | TechEffect::Taxation { .. } => Some(1),
                    _ => None,
                });
                let Some(stronger) = stronger.filter(|&count| count > 0) else {
                    continue;
                };
                if !tree.can_research(&tech.id, current, researched) {
                    continue;
                }
                if let Some((cost, _)) = tree.research_price(&tech.id, discount) {
                    if self.can_come_by(&cost) && self.fits(&cost) {
                        let each = cost.total() / stronger;
                        choices.push((each, place.building_type, tech.id.as_str(), cost));
                    }
                }
            }
        }
        // The sort is stable, so ties keep the data's order.
        choices.sort_by_key(|(each, ..)| *each);
        let Some(&(_, place, id, cost)) = choices.first() else {
            return Progress::OutOfReach;
        };
        if !self.budget.can_afford(&cost) {
            return self.save_for(cost);
        }
        if self.research_at(place, id) {
            Progress::Ordered
        } else {
            Progress::Underway
        }
    }

    /// The order of its age (1 for the first).
    fn age_order(&self) -> u32 {
        self.rules
            .data
            .tech_tree
            .get_age(&self.state.current_age.0)
            .map_or(1, |age| age.order)
    }

    /// Citizens it trains beyond its profile's for the ages it has
    /// advanced (none for a profile that stays in the first).
    fn citizens_for_the_age(&self) -> u32 {
        if self.profile.last_age <= 1 {
            return 0;
        }
        CITIZENS_PER_AGE * self.age_order().saturating_sub(1)
    }

    /// Knowledge for the ages to come, once past the first: the research
    /// that unlocks a university, then a university and scholars, more of
    /// them each age, and later a university in another city.
    fn keep_scholars(&mut self) -> Progress {
        if self.age_order() <= 1 {
            return Progress::OutOfReach;
        }
        if self.train_scholars() {
            return Progress::Ordered;
        }
        let kind = BuildingType::University;
        let universities = self.count_buildings(kind);
        // The places in those it has are filled before another is raised.
        if universities > 0
            && (universities >= self.universities_wanted()
                || self.count_units(UnitType::Scholar) < self.scholars_wanted())
        {
            return Progress::Underway;
        }
        let holdings = self.holdings();
        let town = self.towns().find(|town| {
            !holdings.city_has(town.id.0, kind) && !self.gave_up_on(kind, Some(town.id))
        });
        match town {
            Some(town) => self.unlock_and_raise(kind, Some(town)),
            None => Progress::OutOfReach,
        }
    }

    /// Scholars it keeps in the universities it has: more each age, up to
    /// all their places for an opponent that founds cities, and all but one
    /// for the others, who go up the ages a little more slowly for it.
    fn scholars_wanted(&self) -> u32 {
        let most = MOST_SCHOLARS - u32::from(!self.profile.expands);
        let each = (SCHOLARS + self.age_order()).min(most);
        each * self.count_buildings(BuildingType::University)
    }

    /// Train a scholar while its universities have places for more.
    fn train_scholars(&mut self) -> bool {
        self.age_order() > 1 && self.train(UnitType::Scholar, self.scholars_wanted())
    }

    /// The age after its own, if its profile goes that far.
    fn next_age(&self) -> Option<&'a AgeDef> {
        let tree = &self.rules.data.tech_tree;
        tree.next_age(&self.state.current_age.0)
            .filter(|age| age.order <= self.profile.last_age)
    }

    /// Whether it has done the Library research advancing into `next`
    /// needs.
    fn research_done_for(&self, next: &AgeDef) -> bool {
        let tree = &self.rules.data.tech_tree;
        tree.advance_needs(
            &self.state.current_age.0,
            next,
            &self.state.researched_techs,
        )
        .is_none()
    }

    /// Research toward advancing into `next`: the cheapest of this age's
    /// Library techs it can research and gather for. Underway while its
    /// library is busy; out of reach once there is no more it needs, or none
    /// it can gather for.
    fn research_for_the_advance(&mut self, next: &AgeDef) -> Progress {
        if self.research_done_for(next) {
            return Progress::OutOfReach;
        }
        let tree = &self.rules.data.tech_tree;
        let current = self.state.current_age.0.as_str();
        let researched = &self.state.researched_techs;
        let library_busy = self.own_buildings().any(|b| {
            b.building_type == BuildingType::Library
                && b.queue
                    .iter()
                    .any(|(kind, _)| matches!(kind, QueueKind::Research(_)))
        });
        if library_busy {
            return Progress::Underway;
        }
        let discount = self.modifiers().research_discount();
        // What it unlocks first: a university (knowledge, which later ages
        // cost), then any building. Then what makes research cheaper: it goes
        // on up the ages, and nothing else in a library saves it as much. Then
        // the rest.
        let (data, after_land) = (self.rules.data, self.after_land());
        let rank = |tech: &crate::data::TechDef| {
            if after_land {
                return Self::rank_for_land(tech);
            }
            let unlocks = data.unlocked_by(&tech.id);
            if unlocks
                .iter()
                .any(|def| def.building_type == BuildingType::University)
            {
                0
            } else if !unlocks.is_empty() {
                1
            } else if tech
                .effects
                .iter()
                .any(|effect| matches!(effect, TechEffect::ResearchDiscount { .. }))
            {
                2
            } else {
                3
            }
        };
        // This age's research counts; a line's earlier level it skipped is
        // a step toward this age's (each level needs the one before), so it
        // comes after.
        let mut choices: Vec<((u32, u32, u32), &str, ResourceBundle)> = tree
            .offered_at(BuildingType::Library, researched)
            .into_iter()
            .filter(|tech| tree.can_research(&tech.id, current, researched))
            .filter(|tech| tech.line.is_some())
            .filter_map(|tech| {
                let (cost, _) = tree.research_price(&tech.id, discount)?;
                let step = u32::from(tree.age_of_tech(tech).id != current);
                Some(((step, rank(tech), cost.total()), tech.id.as_str(), cost))
            })
            .filter(|(_, _, cost)| self.can_come_by(cost))
            .collect();
        // Cheapest first; the sort is stable, so ties keep the data's order.
        choices.sort_by_key(|(key, ..)| *key);
        let Some(&(_, id, cost)) = choices.first() else {
            return Progress::OutOfReach;
        };
        if !self.budget.can_afford(&cost) {
            return self.save_for(cost);
        }
        if self.research_at(BuildingType::Library, id) {
            Progress::Ordered
        } else {
            Progress::Underway
        }
    }

    /// Advance into `next` at the library once it can pay for it, or first
    /// research Commerce if its price won't fit in its storehouses.
    fn age_up(&mut self, next: &AgeDef) -> Progress {
        let discount = self.modifiers().research_discount();
        let tree = &self.rules.data.tech_tree;
        let Some((cost, _)) = tree.research_price(&next.id, discount) else {
            return Progress::OutOfReach;
        };
        if !self.fits(&cost) {
            return if self.research_commerce() {
                Progress::Ordered
            } else {
                Progress::OutOfReach
            };
        }
        if !self.can_come_by(&cost) {
            return Progress::OutOfReach;
        }
        if !self.budget.can_afford(&cost) {
            return self.save_for(cost);
        }
        if self.research_at(BuildingType::Library, &next.id) {
            Progress::Ordered
        } else {
            Progress::Underway
        }
    }

    /// In the last age, spend spare resources on skipped levels and then
    /// projects. Never wait for one at the expense of other plans.
    fn finish_library(&mut self) -> bool {
        use shared::LibraryProject::*;
        let tree = &self.rules.data.tech_tree;
        let (current, done) = (&self.state.current_age.0, &self.state.researched_techs);
        if self.age_order() as usize != tree.ages.len() {
            return false;
        }
        let discount = self.modifiers().research_discount();
        let air_threat = self
            .view
            .sky
            .squadrons
            .iter()
            .any(|s| s.owner != self.player);
        let choice = tree
            .offered_at(BuildingType::Library, done)
            .into_iter()
            .filter(|tech| tree.can_research(&tech.id, current, done))
            .filter_map(|tech| {
                let (cost, _) = tree.research_price(&tech.id, discount)?;
                let priority = match tech.project() {
                    Some(StrategicShield) if air_threat => 0,
                    Some(GlobalProsperity) => 1,
                    Some(Automation) => 2,
                    Some(StrategicShield) => 3,
                    Some(WorldFederation) => 4,
                    None if tech.line.as_deref() == Some("science") => 0,
                    None if tech.library_level() => 1,
                    None => return None,
                };
                self.budget
                    .can_afford(&cost)
                    .then_some((priority, cost.total(), tech.id.as_str()))
            })
            .min();
        choice.is_some_and(|(.., id)| self.research_at(BuildingType::Library, id))
    }

    /// Go on up the ages: a library in its capital, the Library research its
    /// next age needs, scholars for the knowledge the later ones cost, and
    /// the advance itself, each saved up for in its turn. In its last age,
    /// scholars and the Library's projects. Underway while its
    /// library is busy with any of it.
    fn climb(&mut self) -> Progress {
        if self.profile.last_age <= 1 {
            return Progress::OutOfReach;
        }
        if !self.has_any(BuildingType::Library) {
            return self.raise_in_a_city(BuildingType::Library);
        }
        if !self.has_a_finished(BuildingType::Library) {
            return Progress::Underway;
        }
        let Some(next) = self.next_age() else {
            if self.finish_library() {
                return Progress::Ordered;
            }
            return self.keep_scholars();
        };
        // The advance itself under way (paid for): nothing more to save up
        // for, so the rest of its plans go on meanwhile.
        if self.advancing_into(next) {
            return Progress::Underway;
        }
        let research = self.research_for_the_advance(next);
        if research == Progress::Ordered {
            return Progress::Ordered;
        }
        let saving_for = self.price;
        // Knowledge, which every age after the second costs: before saving
        // up for research, since what it brings takes time.
        let scholars = self.keep_scholars();
        if matches!(scholars, Progress::Ordered | Progress::Saving) {
            return scholars;
        }
        if research == Progress::Saving {
            return self.save_for(saving_for);
        }
        if self.research_done_for(next) {
            return self.age_up(next);
        }
        research
    }

    /// Whether one of its libraries is researching the advance into `next`.
    fn advancing_into(&self, next: &AgeDef) -> bool {
        self.own_buildings().any(|b| {
            b.building_type == BuildingType::Library
                && b.queue
                    .iter()
                    .any(|(kind, _)| matches!(kind, QueueKind::Research(id) if *id == next.id))
        })
    }

    /// Research `id` (a technology or an age) at its finished `place`, if it
    /// can be paid for and isn't already under way. One thing at a time
    /// there.
    fn research_at(&mut self, place: BuildingType, id: &str) -> bool {
        let tree = &self.rules.data.tech_tree;
        let Some((cost, _)) = tree.research_price(id, self.modifiers().research_discount()) else {
            return false;
        };
        // Research goes to whichever of them has the shortest queue (the
        // sim's `research`), so all of them count: one piece of research at
        // a time among them, and room in any will do.
        let places: Vec<&BuildingView> = self
            .own_buildings()
            .filter(|b| b.building_type == place && !b.under_construction && !b.assimilating)
            .collect();
        let Some(building) = places.first() else {
            return false;
        };
        let busy = places.iter().any(|b| {
            b.queue
                .iter()
                .any(|(kind, _)| matches!(kind, QueueKind::Research(_)))
        });
        let full = places.iter().all(|b| b.queue_full);
        if busy || full || !self.budget.subtract(&cost) {
            return false;
        }
        self.commands.push(GameCommand::ResearchTech {
            building: building.id,
            tech_id: TechId::new(id),
        });
        true
    }

    /// Fish sites (food in the water) near one of its town centers, but for
    /// those a rival's warships are at, and none with those off its port.
    fn fish_sites(&self) -> Vec<&'a NodeView> {
        let towns: Vec<&BuildingView> = self.towns().collect();
        let dangers = self.dangers();
        if self.shut_in(&dangers) {
            return Vec::new();
        }
        self.view
            .nodes
            .iter()
            .filter(|node| node.resource_type == ResourceType::Food)
            .filter(|node| self.has_explored((node.x, node.z)))
            .filter(|node| {
                towns.iter().any(|town| {
                    shared::distance(node.x, node.z, town.x, town.z) <= (SITE_REACH + 8) as f32
                })
            })
            .filter(|node| !fleet::in_danger(&dangers, (node.x, node.z)))
            .collect()
    }

    fn fish_in_reach(&self) -> bool {
        !self.fish_sites().is_empty()
    }

    /// Whether it has a dockyard, or somewhere on its shore to lay one.
    fn coast_in_reach(&self) -> bool {
        self.own_buildings()
            .any(|b| b.building_type == BuildingType::Dockyard)
            || self
                .def(BuildingType::Dockyard)
                .is_some_and(|def| self.find_site(def).is_some())
    }

    /// Send fishing boats with nothing to do to the fish site nearest its
    /// first dockyard (the others spread out to sites of their own).
    fn go_fishing(&mut self) {
        let idle: Vec<EntityId> = self
            .view
            .units
            .iter()
            .filter(|u| u.owner == self.player && u.unit_type == UnitType::FishingBoat)
            .filter(|u| !u.fishing && !u.moving && !u.engaged)
            .map(|u| u.id)
            .collect();
        if idle.is_empty() {
            return;
        }
        let Some(dock) = self
            .own_buildings()
            .find(|b| b.building_type == BuildingType::Dockyard && !b.under_construction)
        else {
            return;
        };
        let nearest = self.fish_sites().into_iter().min_by(|a, b| {
            let da = shared::distance(a.x, a.z, dock.x, dock.z);
            let db = shared::distance(b.x, b.z, dock.x, dock.z);
            da.total_cmp(&db).then(a.id.cmp(&b.id))
        });
        if let Some(site) = nearest {
            self.commands.push(GameCommand::Fish {
                boats: idle,
                node: site.id,
            });
        }
    }

    /// Whether it should come by gold by trade: it already trades, or it has
    /// nothing bringing gold in and little in store.
    fn wants_trade(&self) -> bool {
        self.count_units(UnitType::Caravan) > 0
            || (self.count_units(UnitType::FishingBoat) == 0
                && self.state.resources.gold < GOLD_RESERVE)
    }

    /// Its finished trade posts (markets and town centers) in one of its
    /// cities, with the city's town center, in id order.
    fn trade_posts(&self) -> Vec<(&'a BuildingView, EntityId)> {
        self.own_buildings()
            .filter(|b| !b.under_construction && !b.assimilating)
            .filter(|b| self.def(b.building_type).is_some_and(|def| def.trade_post))
            .filter_map(|b| Some((b, self.city_of(b.x, b.z)?)))
            .collect()
    }

    /// Whether its caravans and merchants can row across water: with a
    /// finished dockyard (`sailing_system`).
    fn caravans_cross_water(&self) -> bool {
        self.has_a_finished(BuildingType::Dockyard)
    }

    /// Whether one of its units that row (a caravan, a merchant) can get
    /// from `from` to `to`: across water only once it can row there.
    fn rows_to(&self, from: (f32, f32), to: (f32, f32)) -> bool {
        self.caravans_cross_water()
            || self
                .rules
                .regions
                .is_none_or(|regions| regions.at(from.0, from.1) == regions.at(to.0, to.1))
    }

    /// Whether a caravan at `at` can get to `post`.
    fn caravan_reaches(&self, at: (f32, f32), post: &BuildingView) -> bool {
        self.rows_to(at, (post.x, post.z))
    }

    /// Its other cities its caravans can get to from the capital (on its
    /// land, or anywhere with a dockyard), far enough from it for a trip
    /// between them to pay.
    fn trading_cities(&self) -> Vec<&'a BuildingView> {
        let mut towns = self.towns();
        let Some(capital) = towns.next() else {
            return Vec::new();
        };
        towns
            .filter(|town| self.caravan_reaches((capital.x, capital.z), town))
            .filter(|town| gold_per_trip(route_tiles((capital.x, capital.z), (town.x, town.z))) > 0)
            .collect()
    }

    /// Send each caravan with no route trading, to its trade post farthest
    /// from it in a city other than the nearest post's (the sim makes the
    /// nearest the other end), of those it can get to.
    fn send_caravans(&mut self) {
        let idle: Vec<(EntityId, (f32, f32))> = self
            .view
            .units
            .iter()
            .filter(|u| u.owner == self.player && u.unit_type == UnitType::Caravan)
            .filter(|u| u.trading == Trading::Idle && !u.moving && !u.engaged)
            .map(|u| (u.id, (u.x, u.z)))
            .collect();
        if idle.is_empty() {
            return;
        }
        let all = self.trade_posts();
        let tiles = |from: (f32, f32), post: &BuildingView| route_tiles(from, (post.x, post.z));
        for (caravan, at) in idle {
            let posts: Vec<_> = all
                .iter()
                .filter(|(post, _)| self.caravan_reaches(at, post))
                .collect();
            let Some(&&(start, home)) = posts
                .iter()
                .min_by_key(|(post, _)| (tiles(at, post), post.id))
            else {
                continue;
            };
            // A pair of posts with no road between them yet first (a new
            // road), then the farthest.
            let opened = |to: &BuildingView| {
                let pair = (start.id.min(to.id), start.id.max(to.id));
                self.state.trade_roads.contains(&pair)
            };
            let to = posts
                .iter()
                .filter(|(_, city)| *city != home)
                .max_by(|(a, _), (b, _)| {
                    (!opened(a), tiles(at, a))
                        .cmp(&(!opened(b), tiles(at, b)))
                        .then(b.id.cmp(&a.id))
                });
            if let Some((to, _)) = to {
                self.commands.push(GameCommand::Trade {
                    caravans: vec![caravan],
                    to: to.id,
                });
            }
        }
    }

    /// The rare resource sites its merchants may camp at: found and revealed
    /// to it, with a spot free and no merchant of its own there or on the way,
    /// on its own land or no one's (attrition wears merchants down on
    /// others'), and within [`RARE_REACH`] of one of its town centers that
    /// a merchant could get to it from (`rows_to`: not over water without
    /// a dockyard); the nearest to one first. A rare it already works
    /// counts less: its bonus counts once.
    fn open_rare_sites(&self) -> Vec<OpenSite> {
        let towns: Vec<(f32, f32)> = self.towns().map(|t| (t.x, t.z)).collect();
        let held: BTreeSet<shared::Rare> = self
            .view
            .units
            .iter()
            .filter(|u| u.owner == self.player)
            .filter_map(|u| u.camp)
            .filter_map(|site| self.view.rares.iter().find(|r| r.id == site))
            .map(|r| r.rare)
            .collect();
        let mut sites: Vec<(u32, OpenSite)> = self
            .view
            .rares
            .iter()
            .filter(|site| {
                crate::systems::revealed(self.rules.data, &self.state.current_age.0, site.rare)
            })
            .filter(|site| self.has_explored((site.x, site.z)))
            .filter(|site| {
                self.rules
                    .territory
                    .owner_at(site.x, site.z)
                    .is_none_or(|owner| owner == self.player)
            })
            .filter(|site| {
                let mut campers = 0;
                for unit in self.view.units.iter().filter(|u| u.camp == Some(site.id)) {
                    if unit.owner == self.player {
                        return false;
                    }
                    campers += 1;
                }
                campers < shared::MERCHANT_SPOTS
            })
            .filter_map(|site| {
                let at = (site.x, site.z);
                let near = towns
                    .iter()
                    .filter(|&&town| self.rows_to(town, at))
                    .map(|&(x, z)| shared::distance(x, z, site.x, site.z))
                    .fold(f32::INFINITY, f32::min);
                (near <= RARE_REACH).then_some((
                    (near * 100.0) as u32,
                    OpenSite {
                        id: site.id,
                        rare: site.rare,
                        at,
                        worked: held.contains(&site.rare),
                    },
                ))
            })
            .collect();
        sites.sort_by_key(|(near, site)| (site.worked, *near, site.id));
        sites.into_iter().map(|(_, site)| site).collect()
    }

    /// Train merchants at its market, up to [`MERCHANTS`] and no more than
    /// there are open rare sites one could get to from a market of its.
    fn hire_merchants(&mut self) -> bool {
        let markets: Vec<(f32, f32)> = self
            .own_buildings()
            .filter(|b| b.building_type == BuildingType::Market && !b.under_construction)
            .map(|b| (b.x, b.z))
            .collect();
        if markets.is_empty() {
            return false;
        }
        let open = self
            .open_rare_sites()
            .iter()
            .filter(|site| markets.iter().any(|&market| self.rows_to(market, site.at)))
            .count() as u32;
        // Idle and queued merchants can fill open sites, including one
        // given an order this turn. Only those already assigned need adding.
        let assigned = self
            .view
            .units
            .iter()
            .filter(|u| u.owner == self.player && u.camp.is_some())
            .count() as u32;
        let target = MERCHANTS.min(assigned + open);
        self.train(UnitType::Merchant, target)
    }

    /// Send each idle merchant to an open rare site it can get to: one of
    /// a rare it doesn't work yet before one it does, and of those the
    /// nearest. Each goes to a site of its own.
    fn send_merchants(&mut self) {
        let idle: Vec<(EntityId, (f32, f32))> = self
            .view
            .units
            .iter()
            .filter(|u| u.owner == self.player && u.unit_type == UnitType::Merchant)
            .filter(|u| u.camp.is_none() && !u.moving && u.inside.is_none())
            .map(|u| (u.id, (u.x, u.z)))
            .collect();
        if idle.is_empty() {
            return;
        }
        let mut sites = self.open_rare_sites();
        for (merchant, at) in idle {
            let Some(index) = sites
                .iter()
                .enumerate()
                .filter(|(_, site)| self.rows_to(at, site.at))
                .min_by_key(|(_, site)| {
                    let far = shared::distance(at.0, at.1, site.at.0, site.at.1);
                    (site.worked, (far * 100.0) as u32, site.id)
                })
                .map(|(index, _)| index)
            else {
                // Nowhere this one can go.
                continue;
            };
            let site = sites.remove(index);
            // The rare is worked from now on, wherever else it lies.
            for other in &mut sites {
                other.worked |= other.rare == site.rare;
            }
            self.commands.push(GameCommand::Exploit {
                merchants: vec![merchant],
                site: site.id,
            });
        }
    }

    /// Work toward gold by trade, once its age allows a market: a city far
    /// enough from the capital for trips to pay, if it has none (first the
    /// research that allows another, at its city limit); a market, in the
    /// capital if it can; then caravans, which set out by themselves.
    fn trade_for_gold(&mut self) -> Progress {
        let Some(market) = self.def(BuildingType::Market) else {
            return Progress::OutOfReach;
        };
        if !self.age_allows(market) {
            return Progress::OutOfReach;
        }
        if self.trading_cities().is_empty() {
            return self.found_a_trading_city();
        }
        let markets: Vec<&BuildingView> = self
            .own_buildings()
            .filter(|b| b.building_type == BuildingType::Market)
            .collect();
        if markets.is_empty() {
            return self.raise_in_a_city(BuildingType::Market);
        }
        if markets.iter().all(|m| m.under_construction) {
            return Progress::Underway;
        }
        if self.train(UnitType::Caravan, CARAVANS) {
            Progress::Ordered
        } else {
            Progress::OutOfReach
        }
    }

    /// Lay a town center for a new city, or save up for one: as far from the
    /// capital as its borders allow, on its land and clear of its other
    /// cities, where trips between them would pay (so it can trade), or else
    /// on the nearest clear site. In a match won by land it goes first where
    /// it brings the most of that. Out of reach where there is none.
    fn found_city(&mut self) -> Progress {
        let kind = BuildingType::TownCenter;
        let Some(def) = self.def(kind) else {
            return Progress::OutOfReach;
        };
        if def.locked_for(&self.state.researched_techs).is_some()
            || !self.age_allows(def)
            || self.gave_up_on(kind, None)
        {
            return Progress::OutOfReach;
        }
        if !self.budget.can_afford(&def.cost) {
            return self.save_for(def.cost);
        }
        let coastal = self.needs_a_dockyard() && !self.coast_in_reach();
        if self.after_land() && !coastal {
            if let Some(progress) = self.settle_for_land(def) {
                return progress;
            }
        }
        let Some(site) = coastal
            .then(|| self.port_city_site(def))
            .flatten()
            .or_else(|| self.find_far_site(def))
            .or_else(|| self.find_site(def))
        else {
            self.give_up_on(kind, None, LOOK_AGAIN);
            return Progress::OutOfReach;
        };
        self.settle_at(def, site)
    }

    /// Found a city as far from the capital as its borders allow, on the
    /// same land, if trips there would pay; at its city limit, work toward
    /// another city allowed first.
    fn found_a_trading_city(&mut self) -> Progress {
        let towns: Vec<&BuildingView> = self
            .own_buildings()
            .filter(|b| b.building_type == BuildingType::TownCenter)
            .collect();
        if towns.iter().any(|town| town.under_construction) {
            return Progress::Underway;
        }
        if towns.len() as u32 >= self.modifiers().city_limit() {
            return self.raise_the_city_limit();
        }
        let kind = BuildingType::TownCenter;
        let Some(def) = self.def(kind).filter(|_| !self.gave_up_on(kind, None)) else {
            return Progress::OutOfReach;
        };
        if !self.budget.can_afford(&def.cost) {
            return self.save_for(def.cost);
        }
        // With nowhere far enough to trade with, one that brings land will do
        // in a match won by it.
        let site = self.find_far_site(def).or_else(|| {
            let for_land = self.after_land();
            for_land.then(|| self.find_land_site(def)).flatten()
        });
        let Some(site) = site else {
            self.give_up_on(kind, None, LOOK_AGAIN);
            return Progress::OutOfReach;
        };
        self.settle_at(def, site)
    }

    fn is_wonder(&self, kind: BuildingType) -> bool {
        self.def(kind).is_some_and(|def| def.is_wonder())
    }

    /// Its wonders, finished or going up.
    fn wonders_held_or_building(&self) -> u32 {
        self.own_buildings()
            .filter(|b| self.is_wonder(b.building_type))
            .count() as u32
    }

    /// Whether wonders win this match and its level builds any: then it is
    /// after the win.
    fn races_for_wonders(&self) -> bool {
        self.rules.victory == VictoryCondition::Wonders && self.profile.wonders > 0
    }

    /// How many wonders it is after: its level's, or as many as win the
    /// match (see [`AiProfile::wonders`]).
    fn wonders_wanted(&self) -> u32 {
        if self.races_for_wonders() {
            WONDERS_TO_WIN
        } else if self.rules.victory == VictoryCondition::Classic && self.profile.wonders > 0 {
            self.profile.wonders.max(shared::CLASSIC_WONDER_LEAD)
        } else {
            self.profile.wonders
        }
    }

    /// Most town centers it builds, if it expands: [`MAX_TOWNS`], or, a city
    /// holding one wonder, a city for each wonder it is after if that is
    /// more; in a match won by land, [`AiProfile::land_cities`].
    fn towns_wanted(&self) -> usize {
        if self.races_for_wonders() {
            MAX_TOWNS.max(WONDERS_TO_WIN as usize)
        } else if self.after_land() {
            self.profile.land_cities.max(TERRITORY_CITIES) as usize
        } else {
            MAX_TOWNS
        }
    }

    /// How many builders a wonder of its gets.
    fn wonder_crew(&self, def: &BuildingDef) -> u32 {
        let citizens = self.count_units(UnitType::Citizen);
        let most = def.max_builders.unwrap_or(WONDER_CREW.1).min(WONDER_CREW.1);
        (citizens / 3).clamp(WONDER_CREW.0, most)
    }

    /// Bring each of its wonder foundations up to its crew, one builder a
    /// turn.
    fn staff_wonders(&mut self) {
        let sites: Vec<(EntityId, BuildingType)> = self
            .own_buildings()
            .filter(|b| b.under_construction && self.is_wonder(b.building_type))
            .map(|b| (b.id, b.building_type))
            .collect();
        for (site, kind) in sites {
            let Some(def) = self.def(kind) else { continue };
            if self.crew_of(site) >= self.wonder_crew(def) {
                continue;
            }
            let Some(builder) = self.take_builder() else {
                return;
            };
            *self.crew.entry(site).or_default() += 1;
            self.commands.push(GameCommand::Work {
                entities: vec![builder],
                building: site,
            });
        }
    }

    /// Lay the cheapest wonder it may build that fits in its storehouses,
    /// one it already has what it requires for before any other, first
    /// building what it requires and lacks ([`Self::meet_requirements`]),
    /// once it can pay for it (saving until then); if none fits, research
    /// the next Commerce level to store more. Underway while a wonder of its
    /// is going up; out of reach when its age opens none it can gather for.
    /// Racing for wonders, after its first: the cheapest it can pay for
    /// now, and out of reach until there is one (it doesn't save).
    fn build_a_wonder(&mut self) -> Progress {
        let building = self
            .own_buildings()
            .any(|b| b.under_construction && self.is_wonder(b.building_type));
        if building {
            return Progress::Underway;
        }
        // One to a city: nothing to save up for while every city has one.
        let with_wonders: Vec<EntityId> = self
            .own_buildings()
            .filter(|b| self.is_wonder(b.building_type))
            .filter_map(|b| self.city_of(b.x, b.z))
            .collect();
        let room = self.towns().any(|town| {
            self.city_of(town.x, town.z)
                .is_some_and(|city| !with_wonders.contains(&city))
        });
        if !room {
            return Progress::OutOfReach;
        }
        let tree = &self.rules.data.tech_tree;
        let standing: Vec<(BuildingType, Option<PlayerId>, bool)> = self
            .view
            .buildings
            .iter()
            .map(|b| (b.building_type, Some(b.owner), !b.under_construction))
            .collect();
        let holdings = self.holdings();
        let mut open: Vec<&'a BuildingDef> = self
            .rules
            .data
            .building_defs
            .buildings
            .iter()
            .filter(|def| def.is_wonder())
            .filter(|def| {
                def.required_age
                    .as_ref()
                    .is_none_or(|age| tree.age_reached(&self.state.current_age.0, age))
            })
            .filter(|def| {
                shared::wonder_problem(def.building_type, self.player, standing.iter().copied())
                    .is_none()
            })
            .filter(|def| !self.gave_up_on(def.building_type, None))
            .filter(|def| self.can_come_by(&def.cost))
            // And only one it has what it requires for, or can build its
            // way to.
            .filter(|def| {
                self.lacking(def, &holdings)
                    .iter()
                    .all(|requirement| self.can_build_toward(requirement))
            })
            .collect();
        // Those it needs nothing more for first, then the cheapest; the sort
        // is stable, so ties keep the data's order.
        open.sort_by_key(|def| (!self.lacking(def, &holdings).is_empty(), def.cost.total()));
        let storage = self.state.storage;
        let fits = |def: &&BuildingDef| {
            ResourceType::ALL
                .iter()
                .all(|&r| def.cost.get(r) <= storage.get(r))
        };
        if !open.iter().any(fits) {
            // Somewhere to keep more, if there is one it wants.
            return if !open.is_empty() && self.research_commerce() {
                Progress::Ordered
            } else {
                Progress::OutOfReach
            };
        }
        // Racing for wonders, with its first up: the cheapest it can pay for
        // now. It never stands idle saving for the next one (what it is
        // short of may be a long way off, or not coming at all: caravans
        // that can't get through bring no gold), but gets on with its ages
        // and its cities until it has the price.
        let racing = self.races_for_wonders() && self.wonders_held_or_building() > 0;
        let pays = |def: &&BuildingDef| self.budget.can_afford(&def.cost);
        let mut fitting = open.iter().copied().filter(fits);
        let pick = if racing {
            fitting.find(pays)
        } else {
            fitting.next()
        };
        let Some(def) = pick else {
            return Progress::OutOfReach;
        };
        // What it requires comes before its price. Racing, it doesn't wait
        // on that either.
        let lacking = self.lacking(def, &holdings);
        if !lacking.is_empty() {
            return match self.meet_requirements(&lacking) {
                Progress::Saving if racing => Progress::OutOfReach,
                progress => progress,
            };
        }
        if !self.budget.can_afford(&def.cost) {
            return self.save_for(def.cost);
        }
        // Its cities full, a new one for it, while its city limit allows one.
        let site = self
            .find_site(def)
            .or_else(|| self.find_any_site(def, None, &site_offsets(), |_| true));
        let Some(site) = site else {
            return self.found_a_city_for_a_wonder();
        };
        let mut builders = Vec::new();
        for _ in 0..self.wonder_crew(def) {
            match self.take_builder() {
                Some(builder) => builders.push(builder),
                None => break,
            }
        }
        if builders.is_empty() {
            return Progress::Underway;
        }
        self.lay_at(def, builders, site);
        Progress::Ordered
    }

    /// A new city, for a wonder none of its cities has room for: underway
    /// while a town center is going up, out of reach at its city limit.
    fn found_a_city_for_a_wonder(&mut self) -> Progress {
        let towns: Vec<&BuildingView> = self
            .own_buildings()
            .filter(|b| b.building_type == BuildingType::TownCenter)
            .collect();
        if towns.iter().any(|town| town.under_construction) {
            return Progress::Underway;
        }
        if towns.len() as u32 >= self.modifiers().city_limit() {
            return Progress::OutOfReach;
        }
        self.found_city()
    }

    /// A new city, for a building it must have in more cities than it has:
    /// at its city limit, the research that allows another first.
    fn found_a_city_for_a_requirement(&mut self) -> Progress {
        match self.found_a_city_for_a_wonder() {
            Progress::OutOfReach => self.raise_the_city_limit(),
            progress => progress,
        }
    }

    /// What it holds, as requirements count it (`shared::Holdings`, the
    /// sim's own reckoning when a foundation is laid).
    fn holdings(&self) -> shared::Holdings {
        let standing = self
            .view
            .buildings
            .iter()
            .filter(|b| !b.under_construction && !b.assimilating)
            .map(|b| (b.building_type, b.owner, b.x, b.z));
        let units = self.view.units.iter().map(|u| (u.unit_type, u.owner));
        shared::Holdings::of(self.player, self.rules.territory, standing, units)
            .standing(self.state.standing())
    }

    /// Whether `def` asks anything of whoever lays it, in this match.
    fn def_requires(&self, def: &BuildingDef) -> bool {
        self.rules.requirements && !def.requires.is_empty()
    }

    /// What `def` requires that it lacks: nothing, in a match played
    /// without requirements.
    fn lacking(&self, def: &BuildingDef, holdings: &shared::Holdings) -> Vec<Requirement> {
        if !self.rules.requirements {
            return Vec::new();
        }
        def.unmet(holdings).copied().collect()
    }

    /// Whether it can work its way to `requirement`: a building its age
    /// allows, of which its cities can hold as many as are asked (more
    /// cities, where it founds them); soldiers; units a building it can
    /// raise trains; walls its age allows; trade roads and rare resources
    /// once its age allows a market. Population, cities and wonders come
    /// in the course of things or not at all.
    fn can_build_toward(&self, requirement: &Requirement) -> bool {
        let towns = self.towns().count() as u32;
        let allowed = |kind: BuildingType| self.def(kind).is_some_and(|def| self.age_allows(def));
        match *requirement {
            Requirement::Buildings { building, count } => {
                let Some(def) = self.def(building) else {
                    return false;
                };
                self.age_allows(def)
                    && (building.is_wall()
                        || self.profile.expands
                        || def.per_city.is_none_or(|limit| limit * towns >= count))
            }
            Requirement::CitiesWith { building, cities } => {
                allowed(building) && (towns >= cities || self.profile.expands)
            }
            Requirement::Soldiers { .. } => true,
            Requirement::Units { unit, .. } => self
                .rules
                .data
                .building_defs
                .buildings
                .iter()
                .any(|def| def.trains.contains(&unit) && self.age_allows(def)),
            Requirement::TradeRoads { .. } | Requirement::Rares { .. } => {
                allowed(BuildingType::Market)
            }
            Requirement::Population { .. }
            | Requirement::Cities { .. }
            | Requirement::Wonders { .. } => false,
        }
    }

    /// Work toward the first of the requirements it is `lacking`, one step
    /// at a time: for a building, the research that unlocks it, then one
    /// more, in a city without one where it is asked city by city (a new
    /// city, where it has too few and founds cities; likewise for more of
    /// a building than its cities may hold), or a stretch of wall along its
    /// capital's border; soldiers or the units asked for (and the building
    /// to hold them: a university for scholars); trade roads and rare
    /// resources through its markets, caravans and merchants. Underway
    /// while a step is under way.
    fn meet_requirements(&mut self, lacking: &[Requirement]) -> Progress {
        let Some(&requirement) = lacking.first() else {
            return Progress::OutOfReach;
        };
        match requirement {
            Requirement::Soldiers { count } => {
                return if self.train_army(count) {
                    Progress::Ordered
                } else {
                    Progress::Underway
                };
            }
            Requirement::Units { unit, count } => return self.gather_units(unit, count),
            Requirement::TradeRoads { count } => return self.open_trade_roads(count),
            Requirement::Rares { .. } => {
                return if self.hire_merchants() {
                    Progress::Ordered
                } else {
                    Progress::Underway
                };
            }
            Requirement::Buildings {
                building: BuildingType::Wall,
                count,
            } => return self.wall_the_capital(count),
            _ => {}
        }
        let Some(def) = requirement.building().and_then(|kind| self.def(kind)) else {
            return Progress::OutOfReach;
        };
        let kind = def.building_type;
        if self
            .own_buildings()
            .any(|b| b.building_type == kind && b.under_construction)
        {
            return Progress::Underway;
        }
        if def.locked_for(&self.state.researched_techs).is_some() {
            return self.unlock(kind);
        }
        let by_city = matches!(requirement, Requirement::CitiesWith { .. });
        let holdings = self.holdings();
        // City by city, a new city when every one has it.
        if let Requirement::CitiesWith { cities, .. } = requirement {
            let towns = self.towns().count() as u32;
            let without = self.towns().any(|town| !holdings.city_has(town.id.0, kind));
            if towns < cities && !without {
                return self.found_a_city_for_a_requirement();
            }
        }
        // A building that may stand outside its cities (an oil well, on a
        // seep beyond them) is looked for round every town.
        let in_city = by_city || def.city_only || def.per_city.is_some();
        let town = self.towns().find(|town| {
            (!by_city || !holdings.city_has(town.id.0, kind))
                && self
                    .find_site_in(def, Some(*town).filter(|_| in_city))
                    .is_some()
        });
        let Some(town) = town else {
            // A per-city limit can force the AI to found another city
            // even when the requirement only asks for a total count.
            let towns = self.towns().count() as u32;
            let short = matches!(
                requirement,
                Requirement::Buildings { count, .. }
                    if def.per_city.is_some_and(|limit| limit * towns < count)
            );
            return if short && self.profile.expands {
                self.found_a_city_for_a_requirement()
            } else {
                Progress::OutOfReach
            };
        };
        if !self.budget.can_afford(&def.cost) {
            return self.save_for(def.cost);
        }
        if self.construct_in(kind, Some(town).filter(|_| in_city)) {
            Progress::Ordered
        } else {
            Progress::OutOfReach
        }
    }

    /// Toward `count` units of `unit`: the building that trains them first
    /// (for scholars, enough universities to hold them, one a city), then
    /// one more at a time.
    fn gather_units(&mut self, unit: UnitType, count: u32) -> Progress {
        let trainers: Vec<&'a BuildingDef> = self
            .rules
            .data
            .building_defs
            .buildings
            .iter()
            .filter(|def| def.trains.contains(&unit) && self.age_allows(def))
            .collect();
        let Some(&trainer) = trainers.first() else {
            return Progress::OutOfReach;
        };
        // Room for them: a building whose own workers they are holds as
        // many as it has slots.
        let room_each = trainer
            .work_inside()
            .filter(|work| work.workers == unit)
            .map(|work| work.slots);
        let held: Vec<&BuildingView> = self
            .own_buildings()
            .filter(|b| b.building_type == trainer.building_type)
            .collect();
        let short_of_room =
            room_each.is_some_and(|each| (held.len() as u32) * each < count) || held.is_empty();
        if short_of_room {
            if held.iter().any(|b| b.under_construction) {
                return Progress::Underway;
            }
            let wanted = Requirement::CitiesWith {
                building: trainer.building_type,
                cities: held.len() as u32 + 1,
            };
            return self.meet_requirements(&[wanted]);
        }
        if self.train(unit, count) {
            Progress::Ordered
        } else {
            Progress::Underway
        }
    }

    /// At the city limit the Bazaar may need a second road while both
    /// caravans are on the first. Leave one there. From the nearest post,
    /// send a duplicate to a different city by land, once per decision.
    fn split_trade_route(&mut self) -> bool {
        let posts = self.trade_posts();
        let mut seen = BTreeSet::new();
        for unit in self.view.units.iter().filter(|u| u.owner == self.player) {
            let Trading::Route(a, b) = unit.trading else {
                continue;
            };
            if seen.insert((a, b)) || !self.state.trade_roads.contains(&(a, b)) {
                continue;
            }
            let at = (unit.x, unit.z);
            let Some(&(start, city)) = posts
                .iter()
                .filter(|(p, _)| self.caravan_reaches(at, p))
                .min_by_key(|(p, _)| (route_tiles(at, (p.x, p.z)), p.id))
            else {
                continue;
            };
            let Some((to, _)) = posts
                .iter()
                .filter(|(_, c)| *c != city)
                .filter(|(p, _)| {
                    self.rules
                        .regions
                        .is_none_or(|r| r.at(start.x, start.z) == r.at(p.x, p.z))
                })
                .filter(|(p, _)| {
                    !self
                        .state
                        .trade_roads
                        .contains(&(start.id.min(p.id), start.id.max(p.id)))
                })
                .max_by_key(|(p, _)| {
                    (
                        route_tiles((start.x, start.z), (p.x, p.z)),
                        std::cmp::Reverse(p.id),
                    )
                })
            else {
                continue;
            };
            self.commands.push(GameCommand::Trade {
                caravans: vec![unit.id],
                to: to.id,
            });
            return true;
        }
        false
    }

    /// Toward `count` trade roads: what it trades for gold with (a city to
    /// trade with, a market, caravans), a market too in each of its trading
    /// cities with room for one, so there are pairs of posts to open, and a
    /// caravan more while those it has all keep to roads already open. It
    /// saves only for a market it could lay: a city too full for one is
    /// passed over (its town center is a post all the same), or everything
    /// that waits on a wonder would wait on a market that never comes.
    fn open_trade_roads(&mut self, count: u32) -> Progress {
        let opened = self.state.trade_roads.len() as u32;
        if opened >= count {
            return Progress::Underway;
        }
        match self.trade_for_gold() {
            Progress::Ordered => return Progress::Ordered,
            Progress::Saving => return Progress::Saving,
            Progress::Underway | Progress::OutOfReach => {}
        }
        let holdings = self.holdings();
        let without: Vec<&'a BuildingView> = self
            .trading_cities()
            .into_iter()
            .filter(|town| !holdings.city_has(town.id.0, BuildingType::Market))
            .collect();
        if !without.is_empty() {
            if self
                .own_buildings()
                .any(|b| b.building_type == BuildingType::Market && b.under_construction)
            {
                return Progress::Underway;
            }
            let room = self.def(BuildingType::Market).and_then(|def| {
                let town = without
                    .iter()
                    .copied()
                    .find(|town| self.find_site_in(def, Some(town)).is_some())?;
                Some((def, town))
            });
            if let Some((def, town)) = room {
                if !self.budget.can_afford(&def.cost) {
                    return self.save_for(def.cost);
                }
                if self.construct_in(BuildingType::Market, Some(town)) {
                    return Progress::Ordered;
                }
            }
        }
        let caravans = self.count_units(UnitType::Caravan);
        if self.train(UnitType::Caravan, caravans.max(CARAVANS) + 1)
            || (caravans as usize >= self.towns().filter(|t| !t.assimilating).count()
                && self.split_trade_route())
        {
            Progress::Ordered
        } else {
            Progress::Underway
        }
    }

    /// Toward `count` pieces of wall: a stretch at a time along its
    /// capital's border, from one of the points where a line out from the
    /// capital meets it to the next, the first stretch with no wall at its
    /// far end. Underway while a piece of it is going up.
    fn wall_the_capital(&mut self, count: u32) -> Progress {
        let Some(def) = self.def(BuildingType::Wall) else {
            return Progress::OutOfReach;
        };
        if !self.age_allows(def) || self.gave_up_on(BuildingType::Wall, None) {
            return Progress::OutOfReach;
        }
        let pieces: Vec<&BuildingView> = self
            .own_buildings()
            .filter(|b| b.building_type.is_wall())
            .collect();
        if pieces.len() as u32 >= count || pieces.iter().any(|b| b.under_construction) {
            return Progress::Underway;
        }
        let Some(capital) = self.towns().next() else {
            return Progress::OutOfReach;
        };
        // A stretch's worth of stone, at the least.
        let enough = ResourceBundle {
            stone: def.cost.stone * WALL_STRETCH,
            ..def.cost
        };
        if !self.budget.can_afford(&enough) {
            return self.save_for(enough);
        }
        let ends = self.border_points((capital.x, capital.z));
        let walled = |(x, z): (i32, i32)| {
            pieces.iter().any(|b| {
                (b.x - x as f32).abs() <= WALL_DONE_NEAR && (b.z - z as f32).abs() <= WALL_DONE_NEAR
            })
        };
        // As the sim will lay it: a stretch the border doesn't join (a
        // coast between its ends), or with nowhere left open, is passed over.
        let ground = shared::walls::TileGround::new(&self.occupants(|_, _| true));
        let lays = |from: (i32, i32), to: (i32, i32)| {
            shared::walls::wall_plan(
                self.rules.map,
                self.rules.territory,
                self.player,
                from,
                to,
                &ground,
                |_, _| false,
            )
            .is_some_and(|plan| !plan.is_empty())
        };
        let stretch = (0..ends.len()).find_map(|i| {
            let (from, to) = (ends[i]?, ends[(i + 1) % ends.len()]?);
            (from != to && !walled(to) && lays(from, to)).then_some((from, to))
        });
        let Some((from, to)) = stretch else {
            return Progress::OutOfReach;
        };
        let mut builders = Vec::new();
        for _ in 0..WALL_CREW {
            match self.take_builder() {
                Some(builder) => builders.push(builder),
                None => break,
            }
        }
        if builders.is_empty() {
            return Progress::Underway;
        }
        self.budget.subtract(&enough);
        self.commands.push(GameCommand::BuildWall {
            builders,
            from: [from.0, from.1],
            to: [to.0, to.1],
        });
        Progress::Ordered
    }

    /// Where a line out from `home` in each of [`WALL_HEADINGS`] first
    /// meets its border, in order round it: `None` where it reaches water
    /// or another's land first.
    fn border_points(&self, home: (f32, f32)) -> Vec<Option<(i32, i32)>> {
        let (hx, hz) = ((home.0 + 0.5).floor() as i32, (home.1 + 0.5).floor() as i32);
        let reach = self.modifiers().border_radius() as i32 + 2;
        WALL_HEADINGS
            .iter()
            .map(|&(dx, dz)| {
                // Half a heading at a time, so no tile on the way is
                // stepped over.
                (1..=2 * reach)
                    .find_map(|step| {
                        let (x, z) = (hx + dx * step / 2, hz + dz * step / 2);
                        if !self.rules.map.is_land(x as f32, z as f32)
                            || self.rules.territory.owner(x, z) != Some(self.player)
                        {
                            return Some(None);
                        }
                        shared::walls::on_border(
                            self.rules.map,
                            self.rules.territory,
                            self.player,
                            x,
                            z,
                        )
                        .then_some(Some((x, z)))
                    })
                    .flatten()
            })
            .collect()
    }

    /// Whether it has, or has a way to gather, every resource in `cost`:
    /// workers bring in food, wood and stone, fishing boats, caravans and
    /// what it sells at a market gold, scholars knowledge, and oil wells
    /// (with someone working them) oil. Whatever comes in some other way
    /// (taxes, tribute, a merchant's camp) counts if it brings enough before
    /// long.
    fn can_come_by(&self, cost: &ResourceBundle) -> bool {
        let gatherers = |unit| self.count_units(unit) > 0;
        ResourceType::ALL.iter().all(|&resource| {
            let need = cost.get(resource);
            need == 0
                || need <= self.state.resources.get(resource)
                || self.comes_in(resource, need)
                || match resource {
                    ResourceType::Gold => {
                        gatherers(UnitType::FishingBoat)
                            || gatherers(UnitType::Caravan)
                            || self.market().is_some()
                    }
                    ResourceType::Knowledge => gatherers(UnitType::Scholar),
                    ResourceType::Oil => self.workforce(ResourceType::Oil) > 0,
                    _ => true,
                }
        })
    }

    /// Research the next level of the Commerce line it may, for storage.
    fn research_commerce(&mut self) -> bool {
        let tree = &self.rules.data.tech_tree;
        let researched = &self.state.researched_techs;
        let next = tree
            .offered_at(BuildingType::Library, researched)
            .into_iter()
            .find(|tech| tech.line.as_deref() == Some("commerce"))
            .filter(|tech| tree.can_research(&tech.id, &self.state.current_age.0, researched))
            .map(|tech| tech.id.clone());
        next.is_some_and(|id| self.research_at(BuildingType::Library, &id))
    }

    /// Work toward one more city allowed: a library if it has none, then
    /// the next research there that raises the city limit (the Civic line),
    /// once its age allows it. One piece of research at a time.
    fn raise_the_city_limit(&mut self) -> Progress {
        let tree = &self.rules.data.tech_tree;
        let researched = &self.state.researched_techs;
        let Some(tech) = tree
            .offered_at(BuildingType::Library, researched)
            .into_iter()
            .filter(|tech| {
                tech.effects
                    .iter()
                    .any(|effect| matches!(effect, TechEffect::CityLimitBonus { .. }))
            })
            .find(|tech| tree.can_research(&tech.id, &self.state.current_age.0, researched))
        else {
            return Progress::OutOfReach;
        };
        self.research_toward(&tech.id)
    }

    /// Work toward being allowed to build `building_type`: the research that
    /// unlocks it ([`Self::research_toward`]). Out of reach if nothing needs
    /// unlocking.
    fn unlock(&mut self, building_type: BuildingType) -> Progress {
        let Some(tech) = self
            .def(building_type)
            .and_then(|def| def.locked_for(&self.state.researched_techs))
        else {
            return Progress::OutOfReach;
        };
        self.research_toward(tech)
    }

    /// Work toward researching `id`: the building it is researched at (a
    /// library) if it has none, then the research there, once its age allows
    /// it and it can be paid for. One piece of research at a time. Out of
    /// reach while its price has something it has no way to gather.
    fn research_toward(&mut self, id: &str) -> Progress {
        let tree = &self.rules.data.tech_tree;
        let researched = &self.state.researched_techs;
        let Some(tech) = tree.get_tech(id) else {
            return Progress::OutOfReach;
        };
        if researched.contains(&tech.id)
            || !tree.can_research(&tech.id, &self.state.current_age.0, researched)
        {
            return Progress::OutOfReach;
        }
        let at = tech.researched_at;
        // One that can research now if it has one; else any, which is busy.
        let place = self
            .own_buildings()
            .filter(|b| b.building_type == at)
            .find(|b| !b.under_construction && !b.assimilating)
            .or_else(|| self.own_buildings().find(|b| b.building_type == at));
        let Some(place) = place else {
            let Some(def) = self.def(at) else {
                return Progress::OutOfReach;
            };
            if !self.budget.can_afford(&def.cost) {
                return self.save_for(def.cost);
            }
            return if self.construct(at) {
                Progress::Ordered
            } else {
                Progress::OutOfReach
            };
        };
        let researching = self.own_buildings().any(|b| {
            b.queue
                .iter()
                .any(|(kind, _)| matches!(kind, QueueKind::Research(_)))
        });
        // A captured one researches nothing until it has assimilated.
        if place.under_construction || place.assimilating || place.queue_full || researching {
            return Progress::Underway;
        }
        let discount = self.modifiers().research_discount();
        let Some((cost, _)) = tree.research_price(&tech.id, discount) else {
            return Progress::OutOfReach;
        };
        // Saving up for what it has no way to gather (knowledge with no
        // scholars) would hold everything else back for ever.
        if !self.can_come_by(&cost) {
            return Progress::OutOfReach;
        }
        if !self.budget.subtract(&cost) {
            return self.save_for(cost);
        }
        self.commands.push(GameCommand::ResearchTech {
            building: place.id,
            tech_id: TechId::new(tech.id.clone()),
        });
        Progress::Ordered
    }

    /// Research an affordable city improvement or production boost at a
    /// finished building (oldest first). Leave busy cities to train citizens.
    fn research_an_upgrade(&mut self) -> bool {
        let researching = self.own_buildings().any(|b| {
            b.queue
                .iter()
                .any(|(kind, _)| matches!(kind, QueueKind::Research(_)))
        });
        if researching {
            return false;
        }
        let tree = &self.rules.data.tech_tree;
        let researched = &self.state.researched_techs;
        let discount = self.modifiers().research_discount();
        let places: Vec<&'a BuildingView> = self
            .own_buildings()
            .filter(|b| !b.under_construction && !b.assimilating && !b.queue_full)
            .filter(|b| {
                self.def(b.building_type).is_some_and(|def| {
                    def.researches
                        && (def.boost.is_some()
                            || (b.building_type == BuildingType::TownCenter && b.queue.is_empty()))
                })
            })
            .collect();
        for place in places {
            for tech in tree.offered_at(place.building_type, researched) {
                if !tree.can_research(&tech.id, &self.state.current_age.0, researched) {
                    continue;
                }
                let Some((cost, _)) = tree.research_price(&tech.id, discount) else {
                    continue;
                };
                if self.budget.subtract(&cost) {
                    self.commands.push(GameCommand::ResearchTech {
                        building: place.id,
                        tech_id: TechId::new(tech.id.clone()),
                    });
                    return true;
                }
            }
        }
        false
    }

    /// The town center whose lands (all it holds, beyond its city too)
    /// contain grid position (x, z), if they are this player's.
    fn holding_of(&self, x: f32, z: f32) -> Option<EntityId> {
        self.rules
            .territory
            .claim_holding(self.player, x, z)
            .map(|claim| EntityId(claim.id))
    }

    /// The town center whose city contains grid position (x, z), if it is in
    /// one of this player's cities.
    fn city_of(&self, x: f32, z: f32) -> Option<EntityId> {
        self.rules
            .territory
            .city_at(self.player, x, z)
            .map(|city| EntityId(city.id))
    }

    /// Lay one building that raises a city's output, in the oldest city that
    /// lacks it and has citizens it would help. The resource with the most
    /// workers in the city comes first. One at a time.
    fn improve_a_city(&mut self, which: Improve) -> bool {
        let boosts = |b: &BuildingView| self.def(b.building_type).and_then(|def| def.boost);
        if self
            .own_buildings()
            .any(|b| b.under_construction && boosts(b).is_some())
        {
            return false;
        }
        let improvements: Vec<&'a BuildingDef> = self
            .rules
            .data
            .building_defs
            .buildings
            .iter()
            // Only what its age allows (a refinery waits for the Industrial
            // Age), for a resource someone works at (no oil wells, no
            // refinery).
            .filter(|def| {
                def.boost
                    .is_some_and(|boost| self.workforce(boost.resource) > 0)
                    && self.age_allows(def)
            })
            .collect();
        // The boosted resource there is least of in store; on a tie, the
        // first in the data file.
        let mut short: Option<ResourceType> = None;
        for resource in improvements
            .iter()
            .filter_map(|def| Some(def.boost?.resource))
        {
            if short.is_none_or(|least| self.budget.get(resource) < self.budget.get(least)) {
                short = Some(resource);
            }
        }

        let towns: Vec<&'a BuildingView> = self.towns().collect();
        for town in towns {
            let here = |b: &BuildingView| self.city_of(b.x, b.z) == Some(town.id);
            // (workers it would help, building), most workers first. The
            // sort is stable, so ties keep the order of the data file.
            let mut wanted: Vec<(u32, BuildingType)> = improvements
                .iter()
                .filter(|def| {
                    !self
                        .own_buildings()
                        .any(|b| b.building_type == def.building_type && here(b))
                })
                .filter_map(|def| {
                    let boost = def.boost?;
                    let resource = boost.resource;
                    if which == Improve::WhatIsShort && short != Some(resource) {
                        return None;
                    }
                    // What it would reach: the city, or all its lands.
                    let reaches = |b: &BuildingView| {
                        if boost.lands {
                            self.holding_of(b.x, b.z) == Some(town.id)
                        } else {
                            here(b)
                        }
                    };
                    let workers: u32 = self
                        .own_buildings()
                        .filter(|b| {
                            reaches(b)
                                && self
                                    .def(b.building_type)
                                    .and_then(|def| def.work)
                                    .is_some_and(|work| work.resource == resource)
                        })
                        .map(|b| self.crew_of(b.id))
                        .sum();
                    (workers > 0).then_some((workers, def.building_type))
                })
                .collect();
            wanted.sort_by(|a, b| b.0.cmp(&a.0));
            for (_, building_type) in wanted {
                let locked = self
                    .def(building_type)
                    .is_some_and(|def| def.locked_for(&self.state.researched_techs).is_some());
                if locked {
                    // The research that unlocks it first.
                    if self.unlock(building_type) == Progress::Ordered {
                        return true;
                    }
                    continue;
                }
                if self.construct_in(building_type, Some(town)) {
                    return true;
                }
            }
        }
        false
    }

    /// The clear site for `def` nearest a town center, oldest town first.
    fn find_site(&self, def: &BuildingDef) -> Option<(i32, i32)> {
        self.find_site_in(def, None)
    }

    /// [`Self::find_site`], limited to the city of `town` if one is given.
    fn find_site_in(&self, def: &BuildingDef, city: Option<&BuildingView>) -> Option<(i32, i32)> {
        self.find_site_among(def, city, &site_offsets(), |_| true)
    }

    /// Search outward from the capital for a usable harbour, then check
    /// that an actual 5×5 foundation inside today's border can claim it.
    /// Only run when we have the charter and the price of the city in hand.
    fn port_city_site(&self, city: &BuildingDef) -> Option<(i32, i32)> {
        let home = self.towns().next()?;
        let dock = self.def(BuildingType::Dockyard)?;
        let map = self.rules.map;
        let reach = 2 * BORDER_RADIUS as i32;
        let nearby =
            self.occupants(|x, z| shared::distance(home.x, home.z, x, z) < (reach + 8) as f32);
        let mut ports = Vec::new();
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let (x, z) = (home.x as i32 + dx, home.z as i32 + dz);
                if dx * dx + dz * dz > reach * reach
                    || map.terrain(x, z) == shared::Terrain::Water
                    || ![(2, 0), (-2, 0), (0, 2), (0, -2)]
                        .iter()
                        .any(|(i, j)| map.terrain(x + i, z + j) == shared::Terrain::Water)
                {
                    continue;
                }
                let (x, z) = (x as f32, z as f32);
                if !shared::footprint_tiles(dock.footprint, x, z).all(|(i, j)| {
                    map.terrain(i, j) == shared::Terrain::Land
                        && self
                            .rules
                            .territory
                            .owner(i, j)
                            .is_none_or(|p| p == self.player)
                }) || shared::coast_side(map, dock.footprint, x, z).is_none()
                    || nearby
                        .iter()
                        .any(|o| shared::squares_overlap(x, z, dock.footprint, o.x, o.z, o.size))
                {
                    continue;
                }
                ports.push((x, z));
            }
        }
        let mut offsets = site_offsets();
        offsets.reverse();
        let regions = self.rules.regions?;
        let land = regions.at(home.x, home.z);
        for (dx, dz) in offsets {
            let (x, z) = (home.x as i32 + dx, home.z as i32 + dz);
            if dx * dx + dz * dz > SITE_REACH * SITE_REACH || regions.at(x as f32, z as f32) != land
            {
                continue;
            }
            if ports.iter().any(|&(px, pz)| {
                let dx = (x as f32 - px).abs() + dock.footprint as f32 / 2.;
                let dz = (z as f32 - pz).abs() + dock.footprint as f32 / 2.;
                dx * dx + dz * dz <= BORDER_RADIUS * BORDER_RADIUS
                    && !shared::squares_overlap(
                        x as f32,
                        z as f32,
                        city.footprint,
                        px,
                        pz,
                        dock.footprint,
                    )
            }) && check_site(
                map,
                self.rules.territory,
                self.player,
                city,
                tile_grid_step(x),
                tile_grid_step(z),
                &nearby,
            )
            .is_ok()
            {
                return Some((x, z));
            }
        }
        None
    }

    /// The clear site for `def` farthest from the capital, on its land, from
    /// which a trip back to the capital would pay (a city to trade with).
    fn find_far_site(&self, def: &BuildingDef) -> Option<(i32, i32)> {
        let capital = self.towns().next()?;
        let mut farthest_first = site_offsets();
        farthest_first.reverse();
        let region = |x: f32, z: f32| self.rules.regions.map(|regions| regions.at(x, z));
        let home = region(capital.x, capital.z);
        self.find_site_among(def, Some(capital), &farthest_first, |(x, z)| {
            let (x, z) = (x as f32, z as f32);
            region(x, z) == home && gold_per_trip(route_tiles((capital.x, capital.z), (x, z))) > 0
        })
    }

    /// [`Self::find_site_in`], trying the tile offsets around each town in
    /// the order given, and only sites `wanted` likes. With a town given,
    /// only sites inside its city, unless the building may stand outside
    /// cities (a town center).
    fn find_site_among(
        &self,
        def: &BuildingDef,
        city: Option<&BuildingView>,
        offsets: &[(i32, i32)],
        wanted: impl Fn((i32, i32)) -> bool,
    ) -> Option<(i32, i32)> {
        self.search_sites(def, city, offsets, wanted, true, true)
    }

    /// [`Self::find_site_among`] where a city is full by its own tidy rules
    /// (every third tile, clear of trees and deposits): anywhere `def` fits
    /// with a gap around it. What is as big as a castle or a wonder rarely
    /// finds room by those rules.
    fn find_any_site(
        &self,
        def: &BuildingDef,
        city: Option<&BuildingView>,
        offsets: &[(i32, i32)],
        wanted: impl Fn((i32, i32)) -> bool,
    ) -> Option<(i32, i32)> {
        let free_standing = def.placement == Placement::Anywhere;
        free_standing
            .then(|| self.search_sites(def, city, offsets, wanted, true, false))
            .flatten()
    }

    /// Every building (its own laid this turn too), node and rare site
    /// whose centre `near` likes, as placement rules see them.
    fn occupants(&self, near: impl Fn(f32, f32) -> bool) -> Vec<Occupant> {
        let near_a_town = near;
        self.view
            .buildings
            .iter()
            .filter(|b| near_a_town(b.x, b.z))
            .map(|b| Occupant {
                x: b.x,
                z: b.z,
                size: b.footprint,
                kind: OccupantKind::Building(b.building_type),
                owner: Some(b.owner),
                claimed: false,
            })
            .chain(
                self.view
                    .nodes
                    .iter()
                    .filter(|node| near_a_town(node.x, node.z))
                    .map(|node| Occupant {
                        x: node.x,
                        z: node.z,
                        size: node.resource_type.footprint(),
                        kind: OccupantKind::Resource(node.resource_type),
                        owner: None,
                        claimed: node.claimed,
                    }),
            )
            .chain(
                self.view
                    .rares
                    .iter()
                    .filter(|site| near_a_town(site.x, site.z))
                    .map(|site| Occupant {
                        x: site.x,
                        z: site.z,
                        size: shared::SITE_SIZE,
                        kind: OccupantKind::Rare,
                        owner: None,
                        claimed: false,
                    }),
            )
            .chain(
                self.view
                    .ruins
                    .iter()
                    .copied()
                    .filter(|r| near_a_town(r.x, r.z)),
            )
            .chain(self.laid.iter().map(|laid| laid.ground))
            .collect()
    }

    /// [`Self::find_site_among`]. A workplace that claims its nodes is
    /// tried on a couple of thousand sites, and telling what one would claim
    /// floods the ground around it (`shared::claim_nodes`, in `check_site`
    /// and in [`Self::claimable`]). `quick` leaves out the work that can't
    /// change the answer: a site with no more free nodes in reach than the
    /// best site so far claims is passed over unchecked, and the nodes are
    /// narrowed once a town to those near it ([`ClaimNodes`]). Without
    /// `quick` every site is checked, against every node; the answer is the
    /// same (a test compares them).
    fn search_sites(
        &self,
        def: &BuildingDef,
        city: Option<&BuildingView>,
        offsets: &[(i32, i32)],
        wanted: impl Fn((i32, i32)) -> bool,
        quick: bool,
        tidy: bool,
    ) -> Option<(i32, i32)> {
        let towns: Vec<&BuildingView> = match city {
            Some(town) => vec![town],
            None => self.towns().collect(),
        };
        // A town center founds a city of its own, outside the others.
        let in_city = city.filter(|_| def.building_type != BuildingType::TownCenter);
        // Everything that could be in the way or count for a placement rule:
        // within a square, as the sites are. (A circle would leave out what
        // stands by the sites in its corners, and the sim refuse those.)
        let near_a_town = |x: f32, z: f32| {
            let reach = (SITE_REACH + 8) as f32;
            towns
                .iter()
                .any(|town| (x - town.x).abs() <= reach && (z - town.z).abs() <= reach)
        };
        let occupants = self.occupants(near_a_town);
        let free_standing = def.placement == Placement::Anywhere;

        // Free-standing buildings keep a gap from the others if they can;
        // when the city is too full for that, they go wherever they fit. A
        // wonder always keeps it, and so does what goes between the trees:
        // it could wall something in.
        let gaps: &[f32] = if def.is_wonder() || !tidy {
            &[BUILDING_GAP]
        } else if free_standing {
            &[BUILDING_GAP, 0.0]
        } else {
            &[0.0]
        };
        // The furthest a site is from its town, in tiles along either axis.
        let reach = offsets
            .iter()
            .map(|&(dx, dz)| dx.abs().max(dz.abs()))
            .max()
            .unwrap_or(0);
        for &gap in gaps {
            // (nodes it would claim, site), for workplaces that claim nodes.
            let mut best: Option<(u32, (i32, i32))> = None;
            'towns: for town in &towns {
                let (home_x, home_z) =
                    ((town.x + 0.5).floor() as i32, (town.z + 0.5).floor() as i32);
                // The nodes a site around this town could claim.
                let nodes = quick
                    .then(|| {
                        let home = (home_x as f32, home_z as f32);
                        ClaimNodes::new(def, &self.view.nodes, Some((home, reach as f32)))
                    })
                    .flatten();
                for &(dx, dz) in offsets {
                    if free_standing {
                        // Off the lane below the town center where soldiers
                        // muster, and (tidy) on the grid, clear of the
                        // resources.
                        let in_lane = dz >= SITE_GRID && dx.abs() <= 2 * SITE_GRID;
                        let off_grid = dx % SITE_GRID != 0 || dz % SITE_GRID != 0;
                        if in_lane || (tidy && off_grid) {
                            continue;
                        }
                    }
                    let (x, z) = (home_x + dx, home_z + dz);
                    if in_city.is_some_and(|city| self.city_of(x as f32, z as f32) != Some(city.id))
                        || !wanted((x, z))
                    {
                        continue;
                    }
                    if free_standing
                        && occupants.iter().any(|o| match o.kind {
                            OccupantKind::Resource(_) | OccupantKind::Rare | OccupantKind::Ruin => {
                                tidy && shared::distance(o.x, o.z, x as f32, z as f32) < NODE_MARGIN
                            }
                            // Two squares are closer than the gap when their
                            // centres are within half the sum of their sides,
                            // plus the gap, on both axes.
                            OccupantKind::Building(_) => {
                                let reach = (def.footprint + o.size) as f32 / 2.0 + gap;
                                (o.x - x as f32).abs() < reach && (o.z - z as f32).abs() < reach
                            }
                        })
                    {
                        continue;
                    }
                    // A site claims no more nodes than it has free ones in
                    // reach. With no more of those than the best site claims
                    // it can't become the best, clear or not (nor end the
                    // search: a best that claimed every slot already has).
                    if let (Some(nodes), Some((most, _))) = (&nodes, best) {
                        if nodes.in_reach((x, z)) <= most {
                            continue;
                        }
                    }
                    let clear = check_site(
                        self.rules.map,
                        self.rules.territory,
                        self.player,
                        def,
                        tile_grid_step(x),
                        tile_grid_step(z),
                        &occupants,
                    );
                    if clear.is_err() {
                        continue;
                    }
                    // A workplace that claims its nodes goes where it gets the
                    // most; the nearest such site wins a tie.
                    let Some(max) = def.work.filter(|w| w.per_node).map(|w| w.slots) else {
                        return Some((x, z));
                    };
                    let claims = match &nodes {
                        Some(nodes) => nodes.claims(self.rules.map, (x, z)),
                        None => self.claimable(def, (x, z)),
                    };
                    if best.is_none_or(|(most, _)| claims > most) {
                        best = Some((claims, (x, z)));
                    }
                    if claims >= max {
                        break 'towns;
                    }
                }
            }
            if let Some((_, site)) = best {
                return Some(site);
            }
        }
        None
    }

    /// How many nodes a workplace laid at `site` would claim (see
    /// `claim_nodes_system`), or its data's slots if it doesn't claim nodes.
    fn claimable(&self, def: &BuildingDef, site: (i32, i32)) -> u32 {
        match ClaimNodes::new(def, &self.view.nodes, None) {
            Some(nodes) => nodes.claims(self.rules.map, site),
            None => def.work.map_or(0, |work| work.slots),
        }
    }
}

/// How far past a workplace's claim radius the trees and peaks that might
/// stand in its workers' way can be, in tiles: more than `claim_nodes` looks
/// for a way round.
const CLAIM_LOOKS_AROUND: f32 = 8.0;

/// What decides how many nodes a workplace that claims its own would get on
/// a site: the free nodes of its resource, and every tree and peak, which
/// may stand in its workers' way.
struct ClaimNodes {
    work: WorkDef,
    /// How far from the workplace a node it claims may be, in tiles.
    radius: f32,
    /// Nodes of its resource no workplace has claimed: (id, x, z).
    free: Vec<(EntityId, f32, f32)>,
    /// Every tree and peak: (x, z, half the side of its solid square).
    solids: Vec<(f32, f32, f32)>,
}

impl ClaimNodes {
    /// For `def`, from `nodes`; `None` unless it is a workplace that claims
    /// its nodes. `around`, a point and a distance in tiles, leaves out the
    /// nodes that can't matter to any site within that distance of the point
    /// along both axes: free ones further from every such site than the
    /// claim radius, and solid ones further than [`Self::claims`] looks. A
    /// tile is added to both, so rounding can't lose one.
    fn new(
        def: &BuildingDef,
        nodes: &[NodeView],
        around: Option<((f32, f32), f32)>,
    ) -> Option<Self> {
        let work = def.work.filter(|work| work.per_node)?;
        let radius = match def.placement {
            Placement::NearResource { radius, .. } => radius,
            Placement::Anywhere | Placement::Coast | Placement::OnDeposit { .. } => 0.0,
        };
        let within = |node: &NodeView, reach: f32| {
            around.is_none_or(|((x, z), sites)| {
                let most = sites + reach + 1.0;
                (node.x - x).abs() <= most && (node.z - z).abs() <= most
            })
        };
        Some(Self {
            work,
            radius,
            free: nodes
                .iter()
                .filter(|n| n.resource_type == work.resource && !n.claimed && within(n, radius))
                .map(|n| (n.id, n.x, n.z))
                .collect(),
            solids: nodes
                .iter()
                .filter(|n| {
                    n.resource_type.solid_half() > 0.0 && within(n, radius + CLAIM_LOOKS_AROUND)
                })
                .map(|n| (n.x, n.z, n.resource_type.solid_half()))
                .collect(),
        })
    }

    /// How many free nodes are within the claim radius of `site`: the most
    /// a workplace there could claim (`shared::claim_nodes` picks among
    /// these, by the same distance).
    fn in_reach(&self, site: (i32, i32)) -> u32 {
        let (x, z) = (site.0 as f32, site.1 as f32);
        self.free
            .iter()
            .filter(|&&(_, nx, nz)| shared::distance(x, z, nx, nz) <= self.radius)
            .count() as u32
    }

    /// How many nodes a workplace laid at `site` would claim.
    fn claims(&self, map: &GameMap, site: (i32, i32)) -> u32 {
        let (x, z) = (site.0 as f32, site.1 as f32);
        // Every tree and peak near enough to stand in a worker's way.
        let near = self.radius + CLAIM_LOOKS_AROUND;
        let solids: Vec<(f32, f32, f32)> = self
            .solids
            .iter()
            .copied()
            .filter(|&(sx, sz, _)| (sx - x).abs() <= near && (sz - z).abs() <= near)
            .collect();
        shared::claim_nodes(
            map,
            (x, z),
            self.radius,
            self.work.slots,
            self.free.iter().copied(),
            self.work.resource.solid_half(),
            &solids,
            1,
        )
        .len() as u32
    }
}

/// Tile offsets around a town center, nearest first. Equal distances are
/// ordered by row then column, so the order is the same everywhere.
fn site_offsets() -> Vec<(i32, i32)> {
    let mut offsets: Vec<(i32, i32)> = (-SITE_REACH..=SITE_REACH)
        .flat_map(|dz| (-SITE_REACH..=SITE_REACH).map(move |dx| (dx, dz)))
        .collect();
    offsets.sort_by_key(|&(dx, dz)| (dx * dx + dz * dz, dz, dx));
    offsets
}

/// Where the `index`-th soldier waits: rows of five below the town center.
fn muster_post(home: &BuildingView, index: usize) -> (f32, f32) {
    let (column, row) = ((index % 5) as f32, (index / 5) as f32);
    (home.x - 4.0 + column * 2.0, home.z + 8.0 + row * 2.0)
}

#[cfg(test)]
mod tests {
    mod air;
    mod assault;
    mod breach;
    mod castle;
    mod fleet;
    mod growth;
    mod intel;
    mod land;
    mod maneuvers;
    mod muster;
    mod scouts;
    mod strategy;
    mod styles;
    mod workers;
    use super::*;
    use shared::{grid_position, Claim, GateUpgrade, MapKind};

    const ME: PlayerId = PlayerId(2);

    /// A town at the origin of an open map, with its borders, and whatever
    /// the test adds to it.
    struct Table {
        data: GameData,
        map: GameMap,
        territory: Territory,
        view: WorldView,
        state: PlayerState,
        next_id: u64,
        /// How the table's match is won.
        victory: VictoryCondition,
        /// Whether it is played with buildings' requirements, as a match
        /// is unless set up without.
        requirements: bool,
        /// What everyone has explored. None: the whole map.
        explored: Option<Exploration>,
    }

    impl Table {
        fn new() -> Self {
            let map = GameMap::generate(MapKind::Open, 1, 64);
            let territory = Territory::compute(map.half(), &[Claim::new(1, ME, 0.0, 0.0)]);
            let data = GameData::default();
            let start = shared::AgeId::new(&data.tech_tree.first_age().id);
            let mut state = PlayerState::new(ME, start);
            state.resources = ResourceBundle::new(0, 0, 0);
            state.population_cap = 10;
            let mut table = Self {
                data,
                map,
                territory,
                view: WorldView::default(),
                state,
                next_id: 0,
                victory: VictoryCondition::default(),
                requirements: true,
                explored: None,
            };
            table.building(BuildingType::TownCenter, (0.0, 0.0), false);
            // A forest inside the borders, and a stone deposit inside the city.
            for (x, z) in [(-9.0, -8.0), (-8.0, -9.0), (-10.0, -7.0), (-8.0, -7.0)] {
                table.node(ResourceType::Wood, x, z);
            }
            table.node(ResourceType::Stone, 7.0, 5.0);
            table
        }

        fn id(&mut self) -> EntityId {
            self.next_id += 1;
            EntityId(self.next_id)
        }

        fn node(&mut self, resource_type: ResourceType, x: f32, z: f32) {
            let id = self.id();
            self.view.nodes.push(NodeView {
                id,
                x,
                z,
                resource_type,
                claimed: false,
            });
        }

        fn building(&mut self, kind: BuildingType, at: (f32, f32), site: bool) -> EntityId {
            let id = self.id();
            let footprint = self.data.building_defs.for_type(kind).unwrap().footprint;
            self.view.buildings.push(BuildingView {
                id,
                owner: ME,
                x: at.0,
                z: at.1,
                building_type: kind,
                footprint,
                under_construction: site,
                assimilating: false,
                queue: Vec::new(),
                queue_full: false,
                slots: None,
                health: 100,
                hit_points: 100,
            });
            id
        }

        fn unit(&mut self, unit_type: UnitType, task: Option<Task>) -> EntityId {
            let id = self.id();
            self.view.units.push(UnitView {
                id,
                owner: ME,
                x: 0.0,
                z: 4.0,
                unit_type,
                task,
                moving: false,
                engaged: false,
                in_range: false,
                attacking: None,
                target: None,
                health: 100,
                hit_points: 100,
                tier: 1,
                fishing: false,
                trading: Trading::Idle,
                inside: None,
                camp: None,
            });
            self.state.population += 1;
            id
        }

        fn citizen(&mut self, task: Task) -> EntityId {
            self.unit(UnitType::Citizen, Some(task))
        }

        fn worker(&mut self, building: EntityId, slot: u32) -> EntityId {
            self.citizen(Task::Work { building, slot })
        }

        fn resources(&mut self, food: u32, wood: u32, stone: u32) {
            self.state.resources = ResourceBundle::new(food, wood, stone);
        }

        /// A decision by the plain profile of `difficulty`.
        fn decide(&self, difficulty: AiDifficulty) -> Vec<GameCommand> {
            self.decide_as(&AiProfile::for_difficulty(difficulty), 0, &mut fresh())
        }

        /// A decision by `profile` at tick `now`.
        fn decide_as(&self, profile: &AiProfile, now: u64, mind: &mut Mind) -> Vec<GameCommand> {
            let regions = self.map.land_regions();
            let waters = self.map.water_regions();
            let rules = Rules {
                waters: Some(&waters),
                ..self.rules(Some(&regions))
            };
            decide(ME, profile, &self.state, &self.view, &rules, now, mind)
        }

        /// The rules and the land it is played by, on land split up as
        /// `regions` say.
        fn rules<'a>(&'a self, regions: Option<&'a LandRegions>) -> Rules<'a> {
            Rules {
                data: &self.data,
                map: &self.map,
                territory: &self.territory,
                regions,
                waters: None,
                victory: self.victory,
                requirements: self.requirements,
                market: shared::MarketPrices::default(),
                explored: self.explored.as_ref().and_then(|seen| seen.of(ME)),
            }
        }

        fn occupants(&self) -> Vec<Occupant> {
            let buildings = self.view.buildings.iter().map(|b| Occupant {
                x: b.x,
                z: b.z,
                size: b.footprint,
                kind: OccupantKind::Building(b.building_type),
                owner: Some(b.owner),
                claimed: false,
            });
            let nodes = self.view.nodes.iter().map(|n| Occupant {
                x: n.x,
                z: n.z,
                size: n.resource_type.footprint(),
                kind: OccupantKind::Resource(n.resource_type),
                owner: None,
                claimed: n.claimed,
            });
            buildings.chain(nodes).collect()
        }

        /// The foundations in `commands`, each checked against the sim's own
        /// placement rules.
        fn foundations(&self, commands: &[GameCommand]) -> Vec<(BuildingType, Vec<EntityId>)> {
            commands
                .iter()
                .filter_map(|command| match command {
                    GameCommand::Build {
                        builders,
                        building_type,
                        grid_x,
                        grid_z,
                    } => {
                        let def = self.data.building_defs.for_type(*building_type).unwrap();
                        assert_eq!(
                            check_site(
                                &self.map,
                                &self.territory,
                                ME,
                                def,
                                *grid_x,
                                *grid_z,
                                &self.occupants()
                            ),
                            Ok(()),
                            "{building_type:?} at grid ({grid_x}, {grid_z})"
                        );
                        Some((*building_type, builders.clone()))
                    }
                    _ => None,
                })
                .collect()
        }
    }

    /// An opponent's mind at the start of a match.
    fn fresh() -> Mind {
        Mind {
            dice: Dice(7),
            rest_until: 0,
            campaign: Campaign::default(),
            ordered: Vec::new(),
            given_up: Vec::new(),
            saving: ResourceBundle::ZERO,
            intel: Intel::default(),
            scouting: Scouting::default(),
            fleet: Fleet::default(),
        }
    }

    fn work_orders(commands: &[GameCommand]) -> Vec<(EntityId, EntityId)> {
        commands
            .iter()
            .filter_map(|command| match command {
                GameCommand::Work { entities, building } => Some((entities[0], *building)),
                _ => None,
            })
            .collect()
    }

    fn trains(commands: &[GameCommand], wanted: UnitType) -> bool {
        commands.iter().any(|command| {
            matches!(command, GameCommand::QueueUnit { unit_type, .. } if *unit_type == wanted)
        })
    }

    /// Whether `commands` train a soldier of any kind.
    fn trains_army(commands: &[GameCommand]) -> bool {
        LAND_ARMY.iter().any(|unit| trains(commands, *unit))
    }

    #[test]
    fn harder_profiles_ask_for_more_and_decide_sooner() {
        let [easy, medium, hard] = AiDifficulty::ALL.map(AiProfile::for_difficulty);
        assert!(easy.think_interval > medium.think_interval);
        assert!(medium.think_interval > hard.think_interval);
        assert!(easy.citizens < medium.citizens && medium.citizens < hard.citizens);
        assert!(easy.soldiers < medium.soldiers && medium.soldiers < hard.soldiers);
        assert!(hard.expands && !easy.expands);
        assert!(hard.improves && medium.improves && !easy.improves);
    }

    #[test]
    fn a_peaceful_opponent_never_sets_out_whatever_its_temperament() {
        assert!(!AiDifficulty::ALL.contains(&AiDifficulty::Peaceful));
        for seed in 0..50 {
            let profile = AiProfile::for_opponent(AiDifficulty::Peaceful, seed, PlayerId(2));
            assert_eq!(profile.first_attack, u64::MAX, "seed {seed}");
            assert_eq!(profile.last_age, 1);
            assert!(!profile.expands && profile.wonders == 0 && !profile.fortifies);
            assert!(profile.soldiers >= 1);
        }
    }

    #[test]
    fn the_first_citizens_start_a_workplace_for_each_resource() {
        let mut table = Table::new();
        // Farms and mines are paid in wood, lumber camps in food.
        table.resources(100, 300, 0);
        let crew: Vec<EntityId> = (0..3).map(|_| table.citizen(Task::Idle)).collect();

        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(
            table.foundations(&commands),
            vec![
                (BuildingType::Farm, vec![crew[0]]),
                (BuildingType::LumberCamp, vec![crew[1]]),
                (BuildingType::Mine, vec![crew[2]]),
            ]
        );
        assert!(work_orders(&commands).is_empty());

        // Foundations laid in one turn leave each other room.
        let sites: Vec<(f32, f32)> = commands
            .iter()
            .filter_map(|command| match command {
                GameCommand::Build { grid_x, grid_z, .. } => Some(grid_position(*grid_x, *grid_z)),
                _ => None,
            })
            .collect();
        for (i, a) in sites.iter().enumerate() {
            for b in &sites[..i] {
                // Every workplace is two tiles across.
                assert!((a.0 - b.0).abs() >= 2.0 || (a.1 - b.1).abs() >= 2.0);
            }
        }
    }

    #[test]
    fn foundations_stop_when_the_wood_runs_out() {
        let mut table = Table::new();
        // Enough for a farm and a lumber camp, not for the mine as well.
        table.resources(100, 150, 0);
        let crew: Vec<EntityId> = (0..3).map(|_| table.citizen(Task::Idle)).collect();
        let commands = table.decide(AiDifficulty::Medium);
        // The third citizen joins the farm, which has a second slot.
        assert_eq!(
            table.foundations(&commands),
            vec![
                (BuildingType::Farm, vec![crew[0], crew[2]]),
                (BuildingType::LumberCamp, vec![crew[1]]),
            ]
        );
    }

    #[test]
    fn each_resource_gets_its_workplace_in_turn() {
        let mut table = Table::new();
        table.resources(100, 300, 0);
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        table.worker(farm, 0);
        table.worker(farm, 1);
        let third = table.citizen(Task::Idle);

        // Wood is next, and a lumber camp must stand by the forest.
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(
            table.foundations(&commands),
            vec![(BuildingType::LumberCamp, vec![third])]
        );

        // With wood staffed too, the next citizen goes to stone: a mine by
        // the deposit.
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        table.view.units.last_mut().unwrap().task = Some(Task::Work {
            building: camp,
            slot: 0,
        });
        let fourth = table.citizen(Task::Idle);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(
            table.foundations(&commands),
            vec![(BuildingType::Mine, vec![fourth])]
        );
    }

    #[test]
    fn idle_citizens_take_free_slots_before_anything_new_is_built() {
        let mut table = Table::new();
        table.resources(0, 300, 0);
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        let mine = table.building(BuildingType::Mine, (5.0, 4.0), false);
        table.worker(farm, 0);
        table.worker(farm, 1);
        table.worker(camp, 0);
        table.worker(mine, 0);
        let idle = table.citizen(Task::Idle);

        // Food is shortest for its weight but the farm is full; wood is next
        // and the camp has room.
        let commands = table.decide(AiDifficulty::Easy);
        assert_eq!(work_orders(&commands), vec![(idle, camp)]);
        assert!(table.foundations(&commands).is_empty());
    }

    #[test]
    fn a_citizen_joins_a_workplace_under_construction() {
        let mut table = Table::new();
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), true);
        table.citizen(Task::Build(farm));
        let idle = table.citizen(Task::Idle);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(work_orders(&commands), vec![(idle, farm)]);
    }

    #[test]
    fn without_wood_idle_citizens_take_what_work_there_is() {
        let mut table = Table::new();
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        let idle = table.citizen(Task::Idle);
        // No wood for a farm, so the citizen cuts some.
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(work_orders(&commands), vec![(idle, camp)]);
    }

    #[test]
    fn an_abandoned_site_gets_a_builder_back() {
        let mut table = Table::new();
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        let barracks = table.building(BuildingType::Barracks, (6.0, -6.0), true);
        let worker = table.worker(camp, 0);
        // Nobody is idle, so the worker is taken off the camp.
        let commands = table.decide(AiDifficulty::Easy);
        assert_eq!(work_orders(&commands), vec![(worker, barracks)]);
    }

    #[test]
    fn two_abandoned_sites_get_two_different_builders() {
        let mut table = Table::new();
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        let first = table.worker(farm, 0);
        let second = table.worker(farm, 1);
        let barracks = table.building(BuildingType::Barracks, (6.0, -6.0), true);
        let library = table.building(BuildingType::Library, (-6.0, 0.0), true);

        // Both farmers are needed: one citizen can't build two sites.
        let commands = table.decide(AiDifficulty::Easy);
        assert_eq!(
            work_orders(&commands),
            vec![(first, barracks), (second, library)]
        );
    }

    #[test]
    fn an_abandoned_site_is_given_to_each_citizen_in_turn() {
        let mut table = Table::new();
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        let farmer = table.worker(farm, 0);
        let cutter = table.worker(camp, 0);
        // Idle, and the last one sent: say it is hemmed in and never got
        // there.
        let stuck = table.citizen(Task::Idle);
        let barracks = table.building(BuildingType::Barracks, (6.0, -6.0), true);

        let plain = AiProfile::for_difficulty(AiDifficulty::Easy);
        let sent = |now: u64| {
            let commands = table.decide_as(&plain, now, &mut fresh());
            work_orders(&commands)
                .into_iter()
                .find(|(_, building)| *building == barracks)
                .map(|(citizen, _)| citizen)
        };
        // The same citizen for a while, then the next, and round again.
        assert_eq!(sent(0), Some(farmer));
        assert_eq!(sent(BUILDER_TURN - 1), Some(farmer));
        assert_eq!(sent(BUILDER_TURN), Some(cutter));
        assert_eq!(sent(2 * BUILDER_TURN), Some(stuck));
        assert_eq!(sent(3 * BUILDER_TURN), Some(farmer));

        // Whoever is not sent carries on: the idle citizen is given work.
        let commands = table.decide_as(&plain, 0, &mut fresh());
        assert!(work_orders(&commands)
            .iter()
            .any(|(citizen, building)| *citizen == stuck && *building != barracks));
    }

    #[test]
    fn trains_citizens_until_the_profile_is_met() {
        let mut table = Table::new();
        table.resources(500, 0, 0);
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        table.worker(farm, 0);
        table.worker(farm, 1);
        assert!(trains(&table.decide(AiDifficulty::Easy), UnitType::Citizen));

        // Easy wants four. Two alive and two queued is enough, and the town
        // center is busy anyway.
        table.view.buildings[0].queue = vec![
            (QueueKind::Unit(UnitType::Citizen), 1),
            (QueueKind::Unit(UnitType::Citizen), 1),
        ];
        assert!(!trains(
            &table.decide(AiDifficulty::Easy),
            UnitType::Citizen
        ));
    }

    #[test]
    fn does_not_train_past_the_population_cap_or_its_purse() {
        let mut table = Table::new();
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        table.worker(farm, 0);
        table.resources(10, 0, 0);
        assert!(!trains(
            &table.decide(AiDifficulty::Hard),
            UnitType::Citizen
        ));

        table.resources(500, 0, 0);
        table.state.population = 10;
        assert!(!trains(
            &table.decide(AiDifficulty::Hard),
            UnitType::Citizen
        ));
    }

    /// A staffed economy with as many citizens as easy asks for.
    fn settled() -> (Table, EntityId, EntityId) {
        let mut table = Table::new();
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        table.worker(farm, 0);
        table.worker(farm, 1);
        table.worker(camp, 0);
        let last = table.worker(camp, 1);
        (table, camp, last)
    }

    #[test]
    fn builds_a_barracks_once_the_economy_is_staffed_then_trains_soldiers() {
        let (mut table, _, last) = settled();
        table.resources(500, 500, 500);
        // Everyone is at work, so the newest wood cutter builds it: wood has
        // the most workers for its weight.
        let commands = table.decide(AiDifficulty::Easy);
        assert_eq!(
            table.foundations(&commands),
            vec![(BuildingType::Barracks, vec![last])]
        );
        assert!(!trains(&commands, UnitType::Infantry));

        // Under construction it trains nothing, and no second one is laid.
        let barracks = table.building(BuildingType::Barracks, (6.0, -6.0), true);
        table.citizen(Task::Build(barracks));
        table.state.population -= 1; // the builder is one of the four
        table.view.units.remove(3);
        let commands = table.decide(AiDifficulty::Easy);
        assert!(table.foundations(&commands).is_empty());
        assert!(!trains(&commands, UnitType::Infantry));

        table.view.buildings.last_mut().unwrap().under_construction = false;
        let commands = table.decide(AiDifficulty::Easy);
        assert!(commands.iter().any(|command| matches!(
            command,
            GameCommand::QueueUnit { building, unit_type: UnitType::Infantry } if *building == barracks
        )));
    }

    #[test]
    fn no_barracks_while_citizens_are_still_wanted() {
        let (mut table, ..) = settled();
        // Medium wants six citizens and has four, with no food to train more.
        table.resources(0, 500, 500);
        let commands = table.decide(AiDifficulty::Medium);
        assert!(table.foundations(&commands).is_empty());
    }

    /// A staffed economy with as many citizens as `difficulty` asks for, and
    /// a finished barracks. Returns the table, the farm and the lumber camp.
    fn garrisoned(difficulty: AiDifficulty) -> (Table, EntityId, EntityId) {
        let mut table = Table::new();
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        table.worker(farm, 0);
        table.worker(farm, 1);
        let profile = AiProfile::for_difficulty(difficulty);
        let mine = table.building(BuildingType::Mine, (5.0, 4.0), false);
        for extra in 0..profile.citizens.saturating_sub(2) {
            // Three to the camp, anyone after that to the mine.
            match extra {
                0..3 => table.worker(camp, extra),
                _ => table.worker(mine, extra - 3),
            };
        }
        table.building(BuildingType::Barracks, (6.0, -6.0), false);
        if profile.rides {
            table.building(BuildingType::Stable, (-12.0, 12.0), false);
        }
        // Its granary, lumber mill and smelter are unlocked (see
        // `locked_improvements_and_stables_are_researched_first`).
        table.state.researched_techs = vec!["commerce_1".to_owned()];
        (table, farm, camp)
    }

    /// [`garrisoned`], with its army at strength, every city improvement
    /// up (one researching, so no upgrade is bought) and no room to train
    /// another citizen: what is left for it is to advance.
    fn advancing(difficulty: AiDifficulty) -> Table {
        let (mut table, ..) = garrisoned(difficulty);
        let profile = AiProfile::for_difficulty(difficulty);
        for _ in 0..profile.soldiers {
            table.unit(UnitType::Infantry, None);
        }
        let granary = table.building(BuildingType::Granary, (12.0, 0.0), false);
        table.building(BuildingType::LumberMill, (-12.0, 0.0), false);
        table.building(BuildingType::Smelter, (0.0, 12.0), false);
        table
            .view
            .buildings
            .iter_mut()
            .find(|b| b.id == granary)
            .unwrap()
            .queue
            .push((QueueKind::Research("granary_1".into()), 0));
        table.state.population_cap = table.state.population;
        table.state.resources = ResourceBundle::splat(3000);
        table.state.storage = ResourceBundle::splat(3000);
        table
    }

    fn in_age(table: &mut Table, age: &str) {
        table.state.current_age = shared::AgeId::new(age);
    }

    /// In the second age: past the first, where an opponent that goes up
    /// the ages puts the next one before everything but a guard
    /// ([`Turn::climbs_early`]), with the citizens the age adds, busy at
    /// its town center.
    fn past_the_first_age(table: &mut Table) {
        let tree = &table.data.tech_tree;
        let second = tree.next_age(&tree.first_age().id).expect("a second age");
        table.state.current_age = shared::AgeId::new(&second.id);
        let town = table
            .view
            .buildings
            .iter()
            .find(|b| b.building_type == BuildingType::TownCenter)
            .expect("a town center")
            .id;
        for _ in 0..CITIZENS_PER_AGE {
            table.citizen(Task::Repair(town));
        }
    }

    /// In `age`, with the Library research its advance needs already done
    /// (the age's first techs in the data, whatever they are).
    fn in_age_with_research_done(table: &mut Table, age: &str) {
        in_age(table, age);
        let tree = &table.data.tech_tree;
        let Some(next) = tree.next_age(age) else {
            return;
        };
        let done = &mut table.state.researched_techs;
        for tech in tree.library_tracks_in(age) {
            if tree.researched_in(age, done) >= next.needs_research {
                break;
            }
            if !done.contains(&tech.id) {
                done.push(tech.id.clone());
            }
        }
    }

    /// Room for `more` people, once it has every citizen it wants for that
    /// much room, busy at its town center.
    fn fully_staffed(table: &mut Table, difficulty: AiDifficulty, more: u32) {
        let profile = AiProfile::for_difficulty(difficulty);
        let town = table.view.buildings[0].id;
        loop {
            table.state.population_cap = table.state.population + more;
            let mut short = false;
            turn_orders_as(table, &profile, |turn| {
                short = turn.count_units(UnitType::Citizen) < turn.citizens_wanted();
            });
            if !short {
                return;
            }
            table.citizen(Task::Repair(town));
        }
    }

    /// No gold and no knowledge, and no way to gather either (the table's
    /// map has no sea).
    fn without_gold_or_knowledge(table: &mut Table) {
        table.state.resources.gold = 0;
        table.state.resources.knowledge = 0;
    }

    #[test]
    fn hard_finishes_skipped_levels_then_orders_independent_projects_with_spare_stores() {
        let mut table = Table::new();
        in_age(&mut table, "information_age");
        table.state.resources = ResourceBundle::splat(2000);
        let library = table.building(BuildingType::Library, (-6.0, 6.0), false);
        table.state.researched_techs = table
            .data
            .tech_tree
            .techs
            .iter()
            .filter(|tech| tech.library_level() && tech.id != "civic_7" && tech.id != "civic_8")
            .map(|tech| tech.id.clone())
            .collect();
        let orders = |table: &Table| {
            let hard = AiProfile::for_difficulty(AiDifficulty::Hard);
            researches(&turn_orders_as(table, &hard, |turn| {
                turn.climb();
            }))
        };
        for id in [
            "civic_7",
            "civic_8",
            "global_prosperity",
            "automation",
            "strategic_shield",
            "world_federation",
        ] {
            assert_eq!(orders(&table), [id]);
            let place = table
                .view
                .buildings
                .iter_mut()
                .find(|b| b.id == library)
                .unwrap();
            place.queue.push((QueueKind::Research(id.into()), 1));
            assert!(orders(&table).is_empty());
            table
                .view
                .buildings
                .iter_mut()
                .find(|b| b.id == library)
                .unwrap()
                .queue
                .clear();
            table.state.researched_techs.push(id.into());
        }
        assert!(orders(&table).is_empty());
    }

    #[test]
    fn city_improvements_wait_for_an_idle_city_and_do_not_advance_the_age() {
        let mut table = Table::new();
        table.state.resources = ResourceBundle::splat(500);
        let upgrades = |table: &Table| {
            turn_orders(table, |turn| {
                turn.research_an_upgrade();
            })
        };
        assert!(upgrades(&table).is_empty());
        in_age(&mut table, "classical_age");
        table.view.buildings[0]
            .queue
            .push((QueueKind::Unit(UnitType::Citizen), 1));
        assert!(upgrades(&table).is_empty());
        table.view.buildings[0].queue.clear();
        for id in ["masonry", "tools"] {
            assert_eq!(researches(&upgrades(&table)), [id]);
            table.state.researched_techs.push(id.to_owned());
        }
        assert!(upgrades(&table).is_empty());
        let commands = turn_orders(&table, |turn| {
            assert!(!turn.research_done_for(turn.next_age().unwrap()));
        });
        assert!(commands.is_empty());
    }

    #[test]
    fn an_advancing_profile_raises_a_library_researches_and_advances() {
        let mut table = advancing(AiDifficulty::Medium);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Library]);

        // Going up, it waits for it.
        let library = table.building(BuildingType::Library, (-6.0, 6.0), true);
        let commands = table.decide(AiDifficulty::Medium);
        assert!(laid(&table, &commands).is_empty());
        assert!(researches(&commands).is_empty());

        // Then the Library research the advance needs: it has Commerce I,
        // and of the rest it takes Scribes first, which unlocks a university
        // (knowledge, which the ages after next cost).
        table.view.buildings.last_mut().unwrap().under_construction = false;
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(researches(&commands), vec!["science_1".to_owned()]);

        // Two tracks are still short. Military I unlocks the stable.
        table.state.researched_techs.push("science_1".to_owned());
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(researches(&commands), vec!["military_1".to_owned()]);

        // With three tracks complete, the Classical Age.
        table.state.researched_techs.push("military_1".to_owned());
        let commands = table.decide(AiDifficulty::Medium);
        assert!(commands.iter().any(|command| matches!(
            command,
            GameCommand::ResearchTech { building, tech_id }
                if *building == library && tech_id.0 == "classical_age"
        )));

        // An easy opponent goes no further than the Medieval Age.
        let mut table = advancing(AiDifficulty::Easy);
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        table.building(BuildingType::Temple, (6.0, -6.0), true);
        in_age_with_research_done(&mut table, "medieval_age");
        table.state.researched_techs.push("infantry_2".to_owned());
        let commands = table.decide(AiDifficulty::Easy);
        assert!(!researches(&commands).contains(&"gunpowder_age".to_owned()));
        // With every store full and nothing more to climb to, it lays only
        // a market, to sell what it can't use.
        assert_eq!(laid(&table, &commands), vec![BuildingType::Market]);
    }

    #[test]
    fn at_half_strength_it_advances_before_it_trains_more() {
        let mut table = advancing(AiDifficulty::Hard);
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        in_age_with_research_done(&mut table, "ancient_age");
        // It lost half its army; it can pay for the Classical Age now.
        let profile = AiProfile::for_difficulty(AiDifficulty::Hard);
        let soldiers: Vec<EntityId> = table
            .view
            .units
            .iter()
            .filter(|u| u.unit_type == UnitType::Infantry)
            .map(|u| u.id)
            .take((profile.soldiers / 2) as usize)
            .collect();
        table.view.units.retain(|u| !soldiers.contains(&u.id));
        fully_staffed(&mut table, AiDifficulty::Hard, 10);
        let commands = table.decide(AiDifficulty::Hard);
        assert_eq!(researches(&commands), vec!["classical_age".to_owned()]);
    }

    #[test]
    fn while_its_advance_is_researched_it_trains_soldiers() {
        let mut table = advancing(AiDifficulty::Hard);
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        in_age_with_research_done(&mut table, "ancient_age");
        // At half strength, and the Classical Age already under way at its
        // library: not saving up for it again, but training.
        let profile = AiProfile::for_difficulty(AiDifficulty::Hard);
        let soldiers: Vec<EntityId> = table
            .view
            .units
            .iter()
            .filter(|u| u.unit_type == UnitType::Infantry)
            .map(|u| u.id)
            .take((profile.soldiers / 2) as usize)
            .collect();
        table.view.units.retain(|u| !soldiers.contains(&u.id));
        fully_staffed(&mut table, AiDifficulty::Hard, 10);
        table
            .view
            .buildings
            .iter_mut()
            .find(|b| b.building_type == BuildingType::Library)
            .unwrap()
            .queue
            .push((QueueKind::Research("classical_age".to_owned()), 0));
        let commands = table.decide(AiDifficulty::Hard);
        assert!(researches(&commands).is_empty());
        assert!(trains_army(&commands), "{commands:?}");
    }

    /// What a medium opponent orders toward its next wonder, when it comes
    /// to that ([`Turn::a_wonder_in_reach`]).
    fn toward_a_wonder(table: &Table) -> Vec<GameCommand> {
        turn_orders(table, |turn| {
            turn.build_a_wonder();
        })
    }

    #[test]
    fn it_lays_the_cheapest_wonder_it_can_gather_for_with_a_crew() {
        let mut table = advancing(AiDifficulty::Medium);
        // Price alone chooses: a match without requirements.
        table.requirements = false;
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        in_age_with_research_done(&mut table, "classical_age");
        without_gold_or_knowledge(&mut table);
        // The Great Library and the Colossus are cheaper, but cost knowledge
        // and gold it has no way to come by.
        let commands = toward_a_wonder(&table);
        let laid = table.foundations(&commands);
        assert_eq!(laid.len(), 1);
        let (kind, builders) = &laid[0];
        assert_eq!(*kind, BuildingType::HangingGardens);
        assert_eq!(builders.len() as u32, WONDER_CREW.0);

        // With gold in store it goes for the cheaper Colossus.
        table.state.resources.gold = 200;
        let commands = toward_a_wonder(&table);
        assert_eq!(laid_kinds(&table, &commands), vec![BuildingType::Colossus]);
    }

    #[test]
    fn saving_for_a_wonder_it_still_sends_its_boats_for_the_gold() {
        let mut table = advancing(AiDifficulty::Medium);
        table.requirements = false;
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        table.building(BuildingType::Dockyard, (14.0, 14.0), false);
        in_age_with_research_done(&mut table, "classical_age");
        without_gold_or_knowledge(&mut table);
        table.node(ResourceType::Food, 20.0, 20.0);
        // A boat that has stopped fishing (its site was out of reach, or
        // it fled a fight): the Colossus's gold waits on it.
        let boat = table.unit(UnitType::FishingBoat, None);
        turn_orders(&table, |turn| {
            assert_eq!(turn.build_a_wonder(), Progress::Saving);
            assert_eq!(turn.price.gold, 100);
        });
        let commands = table.decide(AiDifficulty::Medium);
        assert!(!laid(&table, &commands).iter().any(|kind| kind.is_wonder()));
        assert!(
            commands.iter().any(|command| matches!(
                command,
                GameCommand::Fish { boats, .. } if boats.contains(&boat)
            )),
            "{commands:?}"
        );
    }

    #[test]
    fn with_no_room_for_its_wonder_it_founds_a_city_for_it() {
        let mut table = advancing(AiDifficulty::Medium);
        table.requirements = false;
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        in_age_with_research_done(&mut table, "classical_age");
        table.state.resources.gold = 200;
        // Room for a second city.
        table.state.researched_techs.push("civic_1".into());
        // Its city built up wall to wall: no wonder fits, tidily or not.
        let side = table
            .data
            .building_defs
            .for_type(BuildingType::Barracks)
            .unwrap()
            .footprint as i32;
        for z in (-12..=12).step_by(side as usize) {
            for x in (-12..=12).step_by(side as usize) {
                if (x, z) != (0, 0) {
                    table.building(BuildingType::Barracks, (x as f32, z as f32), false);
                }
            }
        }
        let commands = toward_a_wonder(&table);
        assert_eq!(
            laid_kinds(&table, &commands),
            vec![BuildingType::TownCenter],
            "{commands:?}"
        );
    }

    fn laid_kinds(table: &Table, commands: &[GameCommand]) -> Vec<BuildingType> {
        laid(table, commands)
    }

    #[test]
    fn a_wonder_someone_finished_is_passed_over() {
        let mut table = advancing(AiDifficulty::Medium);
        table.requirements = false;
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        in_age_with_research_done(&mut table, "classical_age");
        without_gold_or_knowledge(&mut table);
        table.state.resources.gold = 200;
        // A rival's, far away.
        let theirs = table.building(BuildingType::Colossus, (200.0, 200.0), false);
        table
            .view
            .buildings
            .iter_mut()
            .find(|b| b.id == theirs)
            .unwrap()
            .owner = PlayerId(3);
        let commands = toward_a_wonder(&table);
        assert_eq!(laid(&table, &commands), vec![BuildingType::HangingGardens]);
    }

    /// [`advancing`] in the Classical Age with its research for the next
    /// done and neither gold nor knowledge: of its age's wonders only the
    /// Hanging Gardens are within its means. It has the granary they
    /// require, and one of their six farms.
    fn after_the_gardens() -> Table {
        let mut table = advancing(AiDifficulty::Medium);
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        in_age_with_research_done(&mut table, "classical_age");
        without_gold_or_knowledge(&mut table);
        table
    }

    /// Finished farms in the capital, `count` more.
    fn more_farms(table: &mut Table, count: usize) {
        let spots = [
            (-4.0, -11.0),
            (-1.0, -11.0),
            (2.0, -11.0),
            (5.0, -11.0),
            (2.0, -8.0),
        ];
        for &at in &spots[..count] {
            table.building(BuildingType::Farm, at, false);
        }
    }

    #[test]
    fn it_builds_what_a_wonder_requires_before_the_wonder() {
        // One farm of the six the Hanging Gardens ask for: another farm.
        let mut table = after_the_gardens();
        let commands = toward_a_wonder(&table);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Farm]);
        // One going up: it waits for that one, and lays no second.
        let rising = table.building(BuildingType::Farm, (-4.0, -11.0), true);
        let commands = toward_a_wonder(&table);
        let farms_or_wonders = |table: &Table, commands: &[GameCommand]| {
            laid(table, commands)
                .into_iter()
                .filter(|kind| *kind == BuildingType::Farm || kind.is_wonder())
                .count()
        };
        assert_eq!(farms_or_wonders(&table, &commands), 0, "{commands:?}");
        table.view.buildings.retain(|b| b.id != rising);
        // Five: still a farm short.
        more_farms(&mut table, 4);
        let commands = toward_a_wonder(&table);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Farm]);
        // All six: the wonder.
        more_farms(&mut table, 5);
        let commands = toward_a_wonder(&table);
        assert_eq!(laid(&table, &commands), vec![BuildingType::HangingGardens]);
    }

    #[test]
    fn what_a_wonder_requires_is_unlocked_and_saved_for() {
        // Six farms and no granary, with Commerce not yet researched: the
        // research that unlocks one.
        let mut table = after_the_gardens();
        more_farms(&mut table, 5);
        table
            .view
            .buildings
            .retain(|b| b.building_type != BuildingType::Granary);
        table.state.researched_techs.retain(|id| id != "commerce_1");
        let commands = toward_a_wonder(&table);
        assert_eq!(researches(&commands), vec!["commerce_1".to_owned()]);
        assert!(laid(&table, &commands).is_empty());
        // Researched: the granary, once there is the wood for it.
        table.state.researched_techs.push("commerce_1".to_owned());
        let wood = table.state.resources.wood;
        table.state.resources.wood = 50;
        let commands = toward_a_wonder(&table);
        assert!(laid(&table, &commands).is_empty(), "{commands:?}");
        table.state.resources.wood = wood;
        let commands = toward_a_wonder(&table);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Granary]);
    }

    #[test]
    fn a_wonder_it_has_everything_for_comes_before_a_cheaper_one_it_must_work_for() {
        // Gold and knowledge in store and a second city: the Great Library
        // is the cheapest, but asks for a library in both cities; the
        // Colossus asks for nothing.
        let mut table = after_the_gardens();
        table.state.resources.gold = 200;
        table.state.resources.knowledge = 200;
        second_city(&mut table, (32.0, 0.0));
        let commands = toward_a_wonder(&table);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Colossus]);
        // Played without requirements, the cheapest.
        table.requirements = false;
        let commands = toward_a_wonder(&table);
        assert_eq!(laid(&table, &commands), vec![BuildingType::GreatLibrary]);
    }

    #[test]
    fn a_library_for_the_great_library_goes_in_the_city_without_one() {
        // Knowledge in store, no gold: the Great Library, or the gardens.
        let mut table = after_the_gardens();
        table.state.resources.knowledge = 200;
        // With one city it can't have a library in two: the gardens' farm.
        let commands = toward_a_wonder(&table);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Farm]);
        // With two, a library in the one that has none.
        let town = second_city(&mut table, (32.0, 0.0));
        let commands = toward_a_wonder(&table);
        let sites: Vec<(BuildingType, i32, i32)> = commands
            .iter()
            .filter_map(|command| match command {
                GameCommand::Build {
                    building_type,
                    grid_x,
                    grid_z,
                    ..
                } => Some((*building_type, *grid_x, *grid_z)),
                _ => None,
            })
            .collect();
        let [(BuildingType::Library, x, z)] = sites[..] else {
            panic!("{sites:?}");
        };
        let (x, z) = shared::grid_position(x, z);
        let city = table.territory.city_at(ME, x, z).map(|city| city.id);
        assert_eq!(city, Some(town.0));
        // Both cities with one: the wonder itself.
        table.building(BuildingType::Library, (x, z), false);
        let commands = toward_a_wonder(&table);
        assert_eq!(laid(&table, &commands), vec![BuildingType::GreatLibrary]);
    }

    #[test]
    fn a_wonder_that_asks_for_walls_or_soldiers_is_worked_toward() {
        // In the Medieval Age, with gold, and a rival holding every
        // Classical wonder and the Great Pyramid. Of the three left the
        // Terracotta Army asks for twenty soldiers, the Great Wall for a
        // wall, and the Hagia Sophia for temples in two cities.
        let mut table = after_the_gardens();
        in_age_with_research_done(&mut table, "medieval_age");
        table.state.resources = ResourceBundle::splat(3000);
        for (i, kind) in [
            BuildingType::HangingGardens,
            BuildingType::GreatLibrary,
            BuildingType::Colossus,
            BuildingType::GreatPyramid,
        ]
        .into_iter()
        .enumerate()
        {
            let theirs = table.building(kind, (200.0 + 10.0 * i as f32, 200.0), false);
            let wonder = table.view.buildings.iter_mut().find(|b| b.id == theirs);
            wonder.unwrap().owner = PlayerId(3);
        }
        let soldiers = table
            .view
            .units
            .iter()
            .filter(|u| u.unit_type.is_military())
            .count();
        assert!(soldiers < 20, "{soldiers}");
        // The cheapest, the Great Wall, first: a stretch of wall along its
        // border, where the sim's plan lays some.
        let commands = toward_a_wonder(&table);
        assert!(laid(&table, &commands).iter().all(|kind| !kind.is_wonder()));
        let (from, to) = commands
            .iter()
            .find_map(|command| match command {
                GameCommand::BuildWall { from, to, .. } => Some((*from, *to)),
                _ => None,
            })
            .expect("a stretch of wall");
        let border =
            |[x, z]: [i32; 2]| shared::walls::on_border(&table.map, &table.territory, ME, x, z);
        assert!(border(from) && border(to), "{from:?} {to:?}");

        // With twenty soldiers the Terracotta Army asks for nothing more,
        // so it comes first.
        for _ in soldiers..20 {
            table.unit(UnitType::Infantry, None);
        }
        assert_eq!(
            laid(&table, &toward_a_wonder(&table)),
            vec![BuildingType::TerracottaArmy]
        );
    }

    #[test]
    fn going_for_the_terracotta_army_it_trains_up_to_twenty_soldiers() {
        let mut table = after_the_gardens();
        in_age_with_research_done(&mut table, "medieval_age");
        table.state.resources = ResourceBundle::splat(3000);
        table.state.population_cap = table.state.population + 20;
        let commands = turn_orders(&table, |turn| {
            let lacking = [Requirement::Soldiers { count: 20 }];
            assert_eq!(turn.meet_requirements(&lacking), Progress::Ordered);
        });
        assert!(
            commands
                .iter()
                .any(|command| matches!(command, GameCommand::QueueUnit { unit_type, .. } if unit_type.is_military())),
            "{commands:?}"
        );
    }

    #[test]
    fn for_more_scholars_than_a_university_holds_it_raises_another_in_a_new_city() {
        let mut table = after_the_gardens();
        table.state.resources = ResourceBundle::splat(3000);
        table.state.population_cap = table.state.population + 20;
        table.state.researched_techs.push("science_1".to_owned());
        table.building(BuildingType::University, (6.0, 6.0), false);
        for _ in 0..5 {
            table.unit(UnitType::Scholar, None);
        }
        let scholars = |table: &Table, count| {
            let commands = turn_orders(table, |turn| {
                turn.meet_requirements(&[Requirement::Units {
                    unit: UnitType::Scholar,
                    count,
                }]);
            });
            (laid(table, &commands), trains(&commands, UnitType::Scholar))
        };
        // Room for one more in the university it has.
        assert_eq!(scholars(&table, 6), (vec![], true));
        // Eight don't fit in one: a second city for a second university
        // (one to a city), its city limit allowing one.
        table.state.researched_techs.push("civic_1".to_owned());
        assert_eq!(scholars(&table, 8), (vec![BuildingType::TownCenter], false));
    }

    #[test]
    fn an_idle_caravan_opens_a_new_trade_road_before_an_old_one() {
        let (mut table, profile) = short_of_gold();
        let near = second_city(&mut table, (20.0, 0.0));
        let far = second_city(&mut table, (-21.0, 0.0));
        table.building(BuildingType::Market, (-6.0, -6.0), false);
        let capital = table
            .view
            .buildings
            .iter()
            .find(|b| b.building_type == BuildingType::TownCenter)
            .unwrap()
            .id;
        // From its capital to the far city is opened already.
        table
            .state
            .trade_roads
            .insert((capital.min(far), capital.max(far)));
        let idle = table.unit(UnitType::Caravan, None);
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert_eq!(trade_orders(&commands), vec![(vec![idle], near)]);
    }

    #[test]
    fn a_price_too_big_to_store_means_commerce_first() {
        let mut table = advancing(AiDifficulty::Medium);
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        // Leave Commerce II available for the storage upgrade below.
        in_age(&mut table, "classical_age");
        without_gold_or_knowledge(&mut table);
        // The Hanging Gardens need 600 wood.
        table.state.storage = ResourceBundle::splat(500);
        // Commerce I is done (its storehouses need it), so the next level,
        // Commerce II, which takes a little knowledge.
        table.state.resources.knowledge = 100;
        let commands = toward_a_wonder(&table);
        assert!(laid(&table, &commands).is_empty());
        assert_eq!(researches(&commands), vec!["commerce_2".to_owned()]);
    }

    #[test]
    fn it_researches_scribes_before_it_lays_a_university() {
        let mut table = advancing(AiDifficulty::Medium);
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        in_age_with_research_done(&mut table, "classical_age");
        // Gold to pay scholars, but no knowledge yet.
        without_gold_or_knowledge(&mut table);
        table.state.resources.gold = 3000;
        table.building(BuildingType::HangingGardens, (-14.0, -14.0), false);
        // Nothing else being researched, and no upgrades it wants to buy.
        for building in &mut table.view.buildings {
            building.queue.clear();
        }
        let profile = AiProfile {
            improves: false,
            ..AiProfile::for_difficulty(AiDifficulty::Medium)
        };
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert!(laid(&table, &commands).is_empty());
        assert_eq!(researches(&commands), vec!["science_1".to_owned()]);
    }

    #[test]
    fn with_its_wonder_up_and_scholars_at_work_it_goes_for_the_medieval_age() {
        let mut table = advancing(AiDifficulty::Medium);
        let library = table.building(BuildingType::Library, (-6.0, 6.0), false);
        in_age_with_research_done(&mut table, "classical_age");
        // Gold to pay scholars, but no knowledge yet.
        without_gold_or_knowledge(&mut table);
        table.state.resources.gold = 3000;
        table.building(BuildingType::HangingGardens, (-14.0, -14.0), false);
        // No university yet, though Scribes unlocked it: it lays one, since
        // it has gold to pay scholars.
        table.state.researched_techs.push("science_1".to_owned());
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(laid(&table, &commands), vec![BuildingType::University]);

        table.building(BuildingType::University, (6.0, 6.0), false);
        for _ in 0..SCHOLARS {
            table.unit(UnitType::Scholar, None);
        }
        table.state.population_cap = table.state.population;
        // What its scholars have brought in.
        table.state.resources.knowledge = 200;
        let commands = table.decide(AiDifficulty::Medium);
        assert!(commands.iter().any(|command| matches!(
            command,
            GameCommand::ResearchTech { building, tech_id }
                if *building == library && tech_id.0 == "medieval_age"
        )));
    }

    #[test]
    fn it_makes_research_cheaper_before_it_makes_room_for_more() {
        // Where nothing at the library opens a building any more, Commerce
        // costs the least, but Science saves a share of all that follows.
        let mut table = advancing(AiDifficulty::Hard);
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        in_age(&mut table, "medieval_age");
        table.state.researched_techs = ["military", "civic", "commerce", "science"]
            .iter()
            .flat_map(|line| [1, 2].map(|level| format!("{line}_{level}")))
            .collect();
        let library = |table: &Table| {
            let orders = turn_orders(table, |turn| {
                let next = turn.next_age().expect("an age after it");
                turn.research_for_the_advance(next);
            });
            researches(&orders)
        };
        assert_eq!(library(&table), ["science_3"]);
        // And then the cheapest.
        table.state.researched_techs.push("science_3".to_owned());
        assert_eq!(library(&table), ["commerce_3"]);
    }

    #[test]
    fn it_pays_for_no_better_scouts() {
        let mut table = advancing(AiDifficulty::Medium);
        // What its library offers, it takes on its way up the ages alone.
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        in_age(&mut table, "medieval_age");
        table.unit(UnitType::Scout, None);
        table.state.researched_techs.push("infantry_2".to_owned());
        let upgrades = |table: &Table| {
            let orders = turn_orders(table, |turn| {
                turn.upgrade_its_soldiers();
            });
            researches(&orders)
        };
        assert!(upgrades(&table).is_empty(), "{:?}", upgrades(&table));
        // An archer would be worth it.
        table.unit(UnitType::Archer, None);
        assert_eq!(upgrades(&table), ["archer_2"]);
    }

    #[test]
    fn in_a_new_era_it_upgrades_the_soldiers_it_fields() {
        let mut table = advancing(AiDifficulty::Medium);
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        // A profile that goes no further up the ages, with its wonder up.
        let profile = AiProfile {
            last_age: 3,
            ..AiProfile::for_difficulty(AiDifficulty::Medium)
        };
        in_age(&mut table, "medieval_age");
        table.building(BuildingType::HangingGardens, (-14.0, -14.0), false);
        table.building(BuildingType::University, (6.0, 6.0), false);
        // Its temple going up (so it lays none, and researches nothing there).
        table.building(BuildingType::Temple, (6.0, -6.0), true);
        for _ in 0..SCHOLARS {
            table.unit(UnitType::Scholar, None);
        }
        table.state.population_cap = table.state.population;
        let commands = table.decide_as(&profile, 0, &mut fresh());
        // Its army is infantry: their upgrade, not the archers'.
        assert_eq!(researches(&commands), vec!["infantry_2".to_owned()]);
    }

    #[test]
    fn in_the_medieval_age_it_raises_a_castle_in_its_capital() {
        let castle_age = |difficulty, age: &str| {
            let mut table = advancing(difficulty);
            table.building(BuildingType::Library, (-6.0, 6.0), false);
            table.building(BuildingType::University, (6.0, 6.0), false);
            // A second barracks up already, and its temple going up (so it
            // lays none, and researches nothing there).
            table.building(BuildingType::Barracks, (12.0, -9.0), false);
            table.building(BuildingType::Temple, (6.0, -6.0), true);
            for _ in 0..SCHOLARS {
                table.unit(UnitType::Scholar, None);
            }
            table.state.population_cap = table.state.population;
            in_age(&mut table, age);
            // Its soldiers already a tier up, and its wonder up.
            table.state.researched_techs.extend(
                [
                    "infantry_2",
                    "archer_2",
                    "scout_2",
                    "cavalry_2",
                    "mounted_archer_2",
                ]
                .map(String::from),
            );
            table.building(BuildingType::HangingGardens, (-14.0, -14.0), false);
            let profile = AiProfile {
                expands: false,
                last_age: 3,
                ..AiProfile::for_difficulty(difficulty)
            };
            let commands = table.decide_as(&profile, 0, &mut fresh());
            (table, commands)
        };
        let (table, commands) = castle_age(AiDifficulty::Medium, "medieval_age");
        assert_eq!(laid(&table, &commands), vec![BuildingType::Castle]);
        // In the capital's city.
        let (x, z) = commands
            .iter()
            .find_map(|command| match command {
                GameCommand::Build { grid_x, grid_z, .. } => Some(grid_position(*grid_x, *grid_z)),
                _ => None,
            })
            .unwrap();
        assert_eq!(
            table.territory.city_at(ME, x, z).map(|city| city.id),
            Some(1)
        );
        // Hard too; easy never does, and nobody before the Medieval Age.
        let (table, commands) = castle_age(AiDifficulty::Hard, "medieval_age");
        assert!(laid(&table, &commands).contains(&BuildingType::Castle));
        let (table, commands) = castle_age(AiDifficulty::Easy, "medieval_age");
        assert!(!laid(&table, &commands).contains(&BuildingType::Castle));
        let (table, commands) = castle_age(AiDifficulty::Medium, "classical_age");
        assert!(!laid(&table, &commands).contains(&BuildingType::Castle));

        // With one already, no second; short of stone, it saves up.
        let (mut table, _) = castle_age(AiDifficulty::Medium, "medieval_age");
        table.state.resources.stone = 100;
        let profile = AiProfile {
            expands: false,
            last_age: 3,
            ..AiProfile::for_difficulty(AiDifficulty::Medium)
        };
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert!(laid(&table, &commands).is_empty());
        table.state.resources.stone = 3000;
        // Nor while a lost army would cost it dear.
        let store = table.state.resources;
        table.state.resources.food = 700;
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert!(!laid(&table, &commands).contains(&BuildingType::Castle));
        table.state.resources = store;
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert!(laid(&table, &commands).contains(&BuildingType::Castle));
        table.building(BuildingType::Castle, (12.0, 12.0), false);
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert!(!laid(&table, &commands).contains(&BuildingType::Castle));
    }

    #[test]
    fn a_fortifying_opponent_fits_arrow_slits_to_its_finished_gate() {
        // As [`in_the_medieval_age_it_raises_a_castle_in_its_capital`], but
        // in the Classical Age (a castle is out of reach there) with a
        // finished gate: a fortifying opponent fits it, an easy one never
        // fortifies, and a fitted gate is left alone.
        let gate_age = |difficulty: AiDifficulty| {
            let mut table = advancing(difficulty);
            table.building(BuildingType::Library, (-6.0, 6.0), false);
            table.building(BuildingType::University, (6.0, 6.0), false);
            // Its temple going up (so it lays none, and researches nothing there).
            table.building(BuildingType::Temple, (6.0, -6.0), true);
            for _ in 0..SCHOLARS {
                table.unit(UnitType::Scholar, None);
            }
            table.state.population_cap = table.state.population;
            in_age(&mut table, "classical_age");
            table.state.researched_techs.extend(
                [
                    "infantry_2",
                    "archer_2",
                    "scout_2",
                    "cavalry_2",
                    "mounted_archer_2",
                    "masonry",
                    "tools",
                ]
                .map(String::from),
            );
            table.building(BuildingType::HangingGardens, (-14.0, -14.0), false);
            let gate = table.building(BuildingType::Gate, (18.0, 18.0), false);
            // Its last age is this one: the plain advance to the Medieval
            // Age would otherwise be ordered before its gates.
            let profile = AiProfile {
                expands: false,
                last_age: 2,
                ..AiProfile::for_difficulty(difficulty)
            };
            let commands = table.decide_as(&profile, 0, &mut fresh());
            (table, gate, profile, commands)
        };
        let has_fitting = |commands: &[GameCommand], gate: EntityId| {
            commands.iter().any(|command| {
                matches!(
                    command,
                    GameCommand::UpgradeGate {
                        gate: fitted,
                        upgrade: GateUpgrade::Arrows,
                    } if *fitted == gate
                )
            })
        };
        let (_, gate, _, commands) = gate_age(AiDifficulty::Medium);
        assert!(has_fitting(&commands, gate), "{commands:?}");
        let (_, gate, _, commands) = gate_age(AiDifficulty::Hard);
        assert!(has_fitting(&commands, gate), "{commands:?}");
        let (_, gate, _, commands) = gate_age(AiDifficulty::Easy);
        assert!(!has_fitting(&commands, gate), "{commands:?}");

        // Already bought: adding another gate must not trigger a second order.
        let (mut table, _, profile, _) = gate_age(AiDifficulty::Medium);
        table.state.gate_upgrades.push(GateUpgrade::Arrows);
        table.building(BuildingType::Gate, (12.0, 12.0), false);
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert!(
            !commands
                .iter()
                .any(|c| matches!(c, GameCommand::UpgradeGate { .. })),
            "{commands:?}"
        );
    }

    #[test]
    fn a_fortifying_opponent_fits_the_next_rung_when_its_age_allows() {
        let mut table = advancing(AiDifficulty::Medium);
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        table.building(BuildingType::University, (6.0, 6.0), false);
        table.building(BuildingType::Temple, (6.0, -6.0), true);
        table.building(BuildingType::Barracks, (12.0, -9.0), false);
        for _ in 0..SCHOLARS {
            table.unit(UnitType::Scholar, None);
        }
        table.state.population_cap = table.state.population;
        in_age(&mut table, "medieval_age");
        table.state.researched_techs.extend(
            [
                "infantry_2",
                "archer_2",
                "scout_2",
                "cavalry_2",
                "mounted_archer_2",
                "masonry",
                "tools",
            ]
            .map(String::from),
        );
        table.building(BuildingType::HangingGardens, (-14.0, -14.0), false);
        table.building(BuildingType::Castle, (6.0, -6.0), false);
        let gate = table.building(BuildingType::Gate, (18.0, 18.0), false);
        table.state.gate_upgrades.push(GateUpgrade::Arrows);
        let profile = AiProfile {
            expands: false,
            fortifies: true,
            last_age: 3,
            ..AiProfile::for_difficulty(AiDifficulty::Medium)
        };
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert!(
            commands.iter().any(|command| {
                matches!(
                    command,
                    GameCommand::UpgradeGate {
                        gate: fitted,
                        upgrade: GateUpgrade::Crossbows,
                    } if *fitted == gate
                )
            }),
            "{commands:?}"
        );
    }

    #[test]
    fn medium_builds_one_wonder_and_hard_two() {
        let next_wonder = |difficulty| {
            let mut table = advancing(difficulty);
            table.building(BuildingType::Library, (-6.0, 6.0), false);
            table.building(BuildingType::University, (6.0, 6.0), false);
            // A second barracks up already, and its temple going up (so it
            // lays none, and researches nothing there).
            table.building(BuildingType::Barracks, (12.0, -9.0), false);
            table.building(BuildingType::Temple, (6.0, -6.0), true);
            for _ in 0..SCHOLARS {
                table.unit(UnitType::Scholar, None);
            }
            table.state.population_cap = table.state.population;
            in_age(&mut table, "medieval_age");
            // Its soldiers already a tier up.
            table.state.researched_techs.extend(
                [
                    "infantry_2",
                    "archer_2",
                    "scout_2",
                    "cavalry_2",
                    "mounted_archer_2",
                ]
                .map(String::from),
            );
            table.building(BuildingType::HangingGardens, (-14.0, -14.0), false);
            // (One that founds no more cities, raises no castle and goes no
            // further up the ages, so it gets this far.)
            let profile = AiProfile {
                expands: false,
                last_age: 3,
                fortifies: false,
                ..AiProfile::for_difficulty(difficulty)
            };
            let commands = table.decide_as(&profile, 0, &mut fresh());
            laid(&table, &commands)
                .into_iter()
                .filter(|kind| {
                    table
                        .data
                        .building_defs
                        .for_type(*kind)
                        .unwrap()
                        .is_wonder()
                })
                .count()
        };
        assert_eq!(next_wonder(AiDifficulty::Medium), 0);
        assert_eq!(next_wonder(AiDifficulty::Hard), 1);
    }

    /// [`advancing`] in the Classical Age with its research for the next
    /// done, a wonder up in its capital (so that city is full), a university
    /// at work, and (with `spare_city`) a second city that has none; and a
    /// profile that founds no more cities and raises no castle.
    fn with_a_wonder_up(
        difficulty: AiDifficulty,
        victory: VictoryCondition,
        spare_city: bool,
    ) -> (Table, AiProfile) {
        let mut table = advancing(difficulty);
        table.victory = victory;
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        table.building(BuildingType::University, (6.0, 6.0), false);
        table.building(BuildingType::Temple, (6.0, -6.0), true);
        for _ in 0..SCHOLARS {
            table.unit(UnitType::Scholar, None);
        }
        table.state.population_cap = table.state.population;
        in_age_with_research_done(&mut table, "classical_age");
        table.building(BuildingType::HangingGardens, (9.0, -8.0), false);
        if spare_city {
            second_city(&mut table, (32.0, 0.0));
        }
        let profile = AiProfile {
            expands: false,
            fortifies: false,
            ..AiProfile::for_difficulty(difficulty)
        };
        (table, profile)
    }

    /// How many wonders a decision lays, and what it researches.
    fn wonders_and_research(table: &Table, profile: &AiProfile) -> (usize, Vec<String>) {
        let commands = table.decide_as(profile, 0, &mut fresh());
        let wonders = laid(table, &commands)
            .into_iter()
            .filter(|kind| kind.is_wonder())
            .count();
        (wonders, researches(&commands))
    }

    #[test]
    fn in_a_match_won_by_wonders_it_builds_one_in_every_city_with_room() {
        let lays = |difficulty, victory, spare_city: bool| {
            let (table, profile) = with_a_wonder_up(difficulty, victory, spare_city);
            wonders_and_research(&table, &profile)
        };
        let (capital, wonders) = (VictoryCondition::Capital, VictoryCondition::Wonders);
        // Any other match: its level's one wonder is up, so the next age.
        let (laid, researched) = lays(AiDifficulty::Medium, capital, true);
        assert_eq!(laid, 0);
        assert_eq!(researched, vec!["medieval_age".to_owned()]);
        // A match won by wonders: another, before the age, where a city has
        // room for it (a city holds one).
        let (laid, researched) = lays(AiDifficulty::Medium, wonders, true);
        assert_eq!(laid, 1);
        assert!(researched.is_empty(), "{researched:?}");
        let (laid, researched) = lays(AiDifficulty::Medium, wonders, false);
        assert_eq!(laid, 0);
        assert_eq!(researched, vec!["medieval_age".to_owned()]);
        // A level that builds no wonders builds none to win by, either.
        assert_eq!(lays(AiDifficulty::Easy, wonders, true).0, 0);
    }

    #[test]
    fn racing_for_wonders_it_saves_for_its_first_and_no_other() {
        let (mut table, profile) =
            with_a_wonder_up(AiDifficulty::Medium, VictoryCondition::Wonders, true);
        // Prices alone here: a match without requirements.
        table.requirements = false;
        // A rival has the Colossus, so the Great Library is the one left to
        // it in its age. It has plenty of everything but knowledge: enough
        // for the Medieval Age, and less than the wonder's price.
        let theirs = table.building(BuildingType::Colossus, (50.0, 50.0), false);
        table
            .view
            .buildings
            .iter_mut()
            .find(|b| b.id == theirs)
            .unwrap()
            .owner = PlayerId(3);
        let price = table
            .data
            .building_defs
            .for_type(BuildingType::GreatLibrary)
            .unwrap()
            .cost;
        table.state.resources = ResourceBundle::splat(3000);
        table.state.resources.knowledge = price.knowledge - 1;
        // Whatever is said to be coming in (caravans that can't get through
        // still count), it goes on to the next age rather than stand idle.
        let age = vec!["medieval_age".to_owned()];
        assert_eq!(wonders_and_research(&table, &profile), (0, age.clone()));
        table.state.income = ResourceBundle::splat(10_000);
        assert_eq!(wonders_and_research(&table, &profile), (0, age));
        // With the price in hand it lays the wonder, before the age.
        table.state.resources.knowledge = price.knowledge;
        assert_eq!(wonders_and_research(&table, &profile), (1, Vec::new()));

        // Its first wonder it does save for, as in any match.
        let (mut table, profile) =
            with_a_wonder_up(AiDifficulty::Medium, VictoryCondition::Wonders, false);
        table.requirements = false;
        table
            .view
            .buildings
            .retain(|b| b.building_type != BuildingType::HangingGardens);
        table.state.resources = ResourceBundle::splat(3000);
        table.state.resources.wood = 100;
        assert_eq!(wonders_and_research(&table, &profile), (0, Vec::new()));
    }

    /// [`advancing`] in the Classical Age with its research for the next
    /// done and its wonder up, no gold and no fish (the table's map has no
    /// sea), nothing being researched, and a profile that doesn't improve
    /// its cities: what it lacks is gold.
    fn short_of_gold() -> (Table, AiProfile) {
        let mut table = advancing(AiDifficulty::Medium);
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        in_age_with_research_done(&mut table, "classical_age");
        without_gold_or_knowledge(&mut table);
        table.building(BuildingType::HangingGardens, (-14.0, -14.0), false);
        for building in &mut table.view.buildings {
            building.queue.clear();
        }
        // Its temple and its university going up, so it lays neither.
        table.building(BuildingType::Temple, (6.0, -6.0), true);
        table.building(BuildingType::University, (6.0, 6.0), true);
        // (A profile that goes no further up the ages and brings no engines:
        // the next age's research, saving up for it and a siege factory
        // would come first.)
        let profile = AiProfile {
            improves: false,
            besieges: false,
            last_age: 2,
            ..AiProfile::for_difficulty(AiDifficulty::Medium)
        };
        (table, profile)
    }

    /// Another finished town center of its own at `at`, with its borders.
    fn second_city(table: &mut Table, at: (f32, f32)) -> EntityId {
        let town = table.building(BuildingType::TownCenter, at, false);
        let claims: Vec<Claim> = table
            .view
            .buildings
            .iter()
            .filter(|b| b.building_type == BuildingType::TownCenter && b.owner == ME)
            .map(|b| Claim::new(b.id.0, ME, b.x, b.z))
            .collect();
        table.territory = Territory::compute(table.map.half(), &claims);
        town
    }

    fn trade_orders(commands: &[GameCommand]) -> Vec<(Vec<EntityId>, EntityId)> {
        commands
            .iter()
            .filter_map(|command| match command {
                GameCommand::Trade { caravans, to } => Some((caravans.clone(), *to)),
                _ => None,
            })
            .collect()
    }

    /// A rare resource site at `at`.
    fn rare_site(table: &mut Table, rare: shared::Rare, at: (f32, f32)) -> EntityId {
        let id = table.id();
        table.view.rares.push(RareView {
            id,
            rare,
            x: at.0,
            z: at.1,
        });
        id
    }

    /// A merchant of its own standing at `at` with nothing to do.
    fn merchant(table: &mut Table, at: (f32, f32)) -> EntityId {
        let id = table.unit(UnitType::Merchant, None);
        let unit = table.view.units.last_mut().unwrap();
        (unit.x, unit.z) = at;
        id
    }

    #[test]
    fn a_signature_is_budgeted_at_its_own_price() {
        let mut table = Table::new();
        let ruler = shared::Ruler {
            empire: "romans".into(),
            leader: "augustus".into(),
        };
        table
            .data
            .unit_defs
            .set_rulers(&table.data.empires, std::iter::once((ME, &ruler)));
        table.state.ruler = Some(ruler);
        table.building(BuildingType::Barracks, (5., 0.), false);
        table.state.resources = ResourceBundle::new(60, 20, 0);
        turn_orders(&table, |turn| {
            let infantry = UnitType::Infantry;
            assert_eq!(turn.price_of(infantry).unwrap().food, 65);
            assert!(!turn.train(infantry, 1));
            turn.budget.food += 5;
            assert!(turn.train(infantry, 1));
            assert_eq!(turn.budget, ResourceBundle::ZERO);
        });
    }

    #[test]
    fn a_modern_signature_is_budgeted_alongside_the_earlier_one() {
        let mut table = Table::new();
        let ruler = shared::Ruler {
            empire: "russians".into(),
            leader: "peter_the_great".into(),
        };
        table
            .data
            .unit_defs
            .set_rulers(&table.data.empires, std::iter::once((ME, &ruler)));
        table.state.ruler = Some(ruler);
        table.state.current_age = shared::AgeId::new("modern_age");
        table.state.researched_techs = [
            "archer_2",
            "archer_3",
            "cavalry_2",
            "cavalry_3",
            "cavalry_4",
        ]
        .map(String::from)
        .to_vec();
        table.building(BuildingType::Stable, (5., 0.), false);
        table.state.resources = table
            .data
            .unit_defs
            .for_tier(UnitType::Cavalry, 4)
            .unwrap()
            .cost;
        table.state.resources.food = 165;
        turn_orders(&table, |turn| {
            assert_eq!(turn.price_of(UnitType::Cavalry).unwrap().food, 165);
            assert!(turn.train(UnitType::Cavalry, 1));
            assert_eq!(turn.budget, ResourceBundle::ZERO);
            let tier = turn.modifiers().tier(UnitType::Archer);
            let archer = turn
                .rules
                .data
                .unit_defs
                .for_player(turn.player, UnitType::Archer, tier)
                .unwrap();
            assert_eq!(archer.name, "Streltsy");
        });
    }

    /// The commands `act` has a medium opponent's turn at `table` order.
    fn turn_orders(table: &Table, act: impl FnOnce(&mut Turn)) -> Vec<GameCommand> {
        let profile = AiProfile::for_difficulty(AiDifficulty::Medium);
        turn_orders_as(table, &profile, act)
    }

    /// [`turn_orders`], for an opponent of `profile`.
    fn turn_orders_as(
        table: &Table,
        profile: &AiProfile,
        act: impl FnOnce(&mut Turn),
    ) -> Vec<GameCommand> {
        let rules = table.rules(None);
        let mut turn = Turn {
            player: ME,
            profile,
            state: &table.state,
            view: &table.view,
            rules: &rules,
            commands: Vec::new(),
            budget: table.state.resources,
            price: ResourceBundle::ZERO,
            savings: 0,
            last_aside: ResourceBundle::ZERO,
            saving: ResourceBundle::ZERO,
            idle: Vec::new(),
            crew: BTreeMap::new(),
            mending: BTreeMap::new(),
            laid: Vec::new(),
            trained: Vec::new(),
            reassigned: Vec::new(),
            given_up: Vec::new(),
            scouting: Scouting::default(),
            fleet: Fleet::default(),
            dice: Dice(1),
            now: 0,
        };
        act(&mut turn);
        turn.commands
    }

    /// Working toward trade roads, a market is saved for only where one can
    /// be laid: a trading city too full for one holds nothing back (as
    /// `Saving` would: the age, the research and every other wonder wait on
    /// it). It cannot order a third caravan with just two cities.
    #[test]
    fn a_trading_city_with_no_room_for_a_market_holds_nothing_back() {
        let mut table = Table::new();
        in_age(&mut table, "classical_age");
        table.state.storage = ResourceBundle::splat(2000);
        table.building(BuildingType::Market, (-6.0, -6.0), false);
        let far = (20.0, 0.0);
        second_city(&mut table, far);
        // Its usual caravans, all trading: nothing more to train for gold.
        for _ in 0..2 {
            table.unit(UnitType::Caravan, None);
            table.view.units.last_mut().unwrap().trading = Trading::Waiting;
        }
        table.state.population_cap = table.state.population + 10;
        let citizen = table.citizen(Task::Idle);
        let roads = |table: &Table| {
            let mut progress = Progress::OutOfReach;
            let commands = turn_orders(table, |turn| {
                turn.idle.push(citizen);
                progress = turn.open_trade_roads(2);
            });
            (progress, commands)
        };

        // With room for a market in the far city: saved for, then laid.
        let (progress, commands) = roads(&table);
        assert_eq!(progress, Progress::Saving);
        assert!(commands.is_empty(), "{commands:?}");
        table.state.resources = ResourceBundle::splat(2000);
        let (progress, commands) = roads(&table);
        assert_eq!(progress, Progress::Ordered);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Market]);

        // The far city built up from end to end: no market, no room
        // for another caravan and nothing saved for either.
        for dx in (-15..=15).step_by(3) {
            for dz in (-15..=15).step_by(3) {
                let at = (far.0 + dx as f32, far.1 + dz as f32);
                table.building(BuildingType::Barracks, at, false);
            }
        }
        let (progress, commands) = roads(&table);
        assert_eq!(progress, Progress::Underway);
        assert!(commands.is_empty(), "{commands:?}");
        table.state.resources = ResourceBundle::default();
        let (progress, commands) = roads(&table);
        assert_eq!(progress, Progress::Underway);
        assert!(commands.is_empty(), "{commands:?}");
    }

    #[test]
    fn at_the_limit_a_duplicate_caravan_opens_the_second_road_for_the_bazaar() {
        let mut table = Table::new();
        in_age(&mut table, "gunpowder_age");
        let market = table.building(BuildingType::Market, (-6., -6.), false);
        let town = second_city(&mut table, (24., 0.));
        let other = table.building(BuildingType::Market, (26., 5.), false);
        table.state.trade_roads.insert((market, town));
        for _ in 0..2 {
            table.unit(UnitType::Caravan, None);
            let unit = table.view.units.last_mut().unwrap();
            unit.trading = Trading::Route(market, town);
            (unit.x, unit.z) = (-6., -4.);
        }
        let second = table.view.units.last().unwrap().id;
        let orders = |table: &Table| {
            turn_orders(table, |turn| {
                turn.open_trade_roads(2);
            })
        };
        assert_eq!(trade_orders(&orders(&table)), vec![(vec![second], other)]);
        table.view.units.last_mut().unwrap().trading = Trading::Route(market, other);
        assert!(orders(&table).is_empty(), "let the new route finish");
    }

    #[test]
    fn only_per_city_limits_force_expansion_for_a_building_count() {
        let mut table = Table::new();
        in_age(&mut table, "medieval_age");
        table.state.resources = ResourceBundle::splat(5000);
        table.state.storage = ResourceBundle::splat(5000);
        // A second city allowed.
        table.state.researched_techs.push("civic_1".into());
        table.building(BuildingType::Barracks, (6.0, -6.0), false);
        table.building(BuildingType::Castle, (-6.0, 6.0), false);
        let citizen = table.citizen(Task::Idle);
        let toward = |table: &Table, difficulty: AiDifficulty, requirement: Requirement| {
            let profile = AiProfile::for_difficulty(difficulty);
            let mut can = false;
            let mut progress = Progress::OutOfReach;
            let commands = turn_orders_as(table, &profile, |turn| {
                turn.idle.push(citizen);
                can = turn.can_build_toward(&requirement);
                progress = turn.meet_requirements(&[requirement]);
            });
            (can, progress, laid(table, &commands))
        };

        // The Kremlin's three castles can all stand in the first city.
        let castles = Requirement::Buildings {
            building: BuildingType::Castle,
            count: 3,
        };
        for difficulty in [AiDifficulty::Medium, AiDifficulty::Hard] {
            assert_eq!(
                toward(&table, difficulty, castles),
                (true, Progress::Ordered, vec![BuildingType::Castle])
            );
        }

        // Three markets still need three cities.
        let markets = Requirement::Buildings {
            building: BuildingType::Market,
            count: 3,
        };
        table.building(BuildingType::Market, (6.0, 6.0), false);
        assert_eq!(
            toward(&table, AiDifficulty::Medium, markets),
            (false, Progress::OutOfReach, vec![])
        );
        assert_eq!(
            toward(&table, AiDifficulty::Hard, markets),
            (true, Progress::Ordered, vec![BuildingType::TownCenter])
        );
        // A city without one gets its market before another city is founded.
        second_city(&mut table, (20.0, 0.0));
        assert_eq!(
            toward(&table, AiDifficulty::Hard, markets),
            (true, Progress::Ordered, vec![BuildingType::Market])
        );
        // At its city limit, the research that allows another city.
        table.building(BuildingType::Market, (26.0, 6.0), false);
        table.building(BuildingType::Library, (-6.0, -6.0), false);
        let profile = AiProfile::for_difficulty(AiDifficulty::Hard);
        let commands = turn_orders_as(&table, &profile, |turn| {
            turn.meet_requirements(&[markets]);
        });
        assert_eq!(researches(&commands), vec!["civic_2".to_owned()]);
    }

    #[test]
    fn it_lays_what_a_building_requires_before_the_building() {
        let mut table = Table::new();
        table.state.resources = ResourceBundle::splat(2000);
        table.state.storage = ResourceBundle::splat(2000);
        table.state.researched_techs.push("military_1".into());
        let citizen = table.citizen(Task::Idle);
        let lays = |table: &Table| {
            let commands = turn_orders(table, |turn| {
                turn.idle.push(citizen);
                turn.construct_in(BuildingType::Stable, None);
            });
            laid(table, &commands)
        };
        // A stable asks for a barracks: that first.
        assert_eq!(lays(&table), vec![BuildingType::Barracks]);
        // Not in a match without requirements.
        table.requirements = false;
        assert_eq!(lays(&table), vec![BuildingType::Stable]);
        table.requirements = true;
        // Nothing while the barracks goes up, and the stable once it stands.
        let barracks = table.building(BuildingType::Barracks, (6.0, -6.0), true);
        assert!(lays(&table).is_empty());
        table
            .view
            .buildings
            .iter_mut()
            .find(|b| b.id == barracks)
            .unwrap()
            .under_construction = false;
        assert_eq!(lays(&table), vec![BuildingType::Stable]);
    }

    /// The merchants' part of a turn at `table`, on land split up as
    /// `regions` say: whether one was hired, and whom it sent where.
    fn merchants_turn(
        table: &Table,
        regions: Option<&LandRegions>,
    ) -> (bool, Vec<(EntityId, EntityId)>) {
        let profile = AiProfile::for_difficulty(AiDifficulty::Medium);
        let rules = table.rules(regions);
        let mut turn = Turn {
            player: ME,
            profile: &profile,
            state: &table.state,
            view: &table.view,
            rules: &rules,
            commands: Vec::new(),
            budget: table.state.resources,
            price: ResourceBundle::ZERO,
            savings: 0,
            last_aside: ResourceBundle::ZERO,
            saving: ResourceBundle::ZERO,
            idle: Vec::new(),
            crew: BTreeMap::new(),
            mending: BTreeMap::new(),
            laid: Vec::new(),
            trained: Vec::new(),
            reassigned: Vec::new(),
            given_up: Vec::new(),
            scouting: Scouting::default(),
            fleet: Fleet::default(),
            dice: Dice(1),
            now: 0,
        };
        turn.send_merchants();
        let sent = turn
            .commands
            .iter()
            .filter_map(|command| match command {
                GameCommand::Exploit { merchants, site } => Some((merchants[0], *site)),
                _ => None,
            })
            .collect();
        (turn.hire_merchants(), sent)
    }

    /// Two rares the first age shows.
    fn two_rares(table: &Table) -> (shared::Rare, shared::Rare) {
        let mut shown = shared::Rare::ALL.into_iter().filter(|&rare| {
            crate::systems::revealed(&table.data, &table.state.current_age.0, rare)
        });
        (shown.next().unwrap(), shown.next().unwrap())
    }

    #[test]
    fn a_merchant_goes_to_a_rare_it_doesnt_work_before_a_nearer_one_it_does() {
        let mut table = Table::new();
        let (salt, furs) = two_rares(&table);
        // One merchant camped at a site of the first rare already.
        let worked = rare_site(&mut table, salt, (0.0, 14.0));
        let camped = merchant(&mut table, (0.0, 13.0));
        table.view.units.last_mut().unwrap().camp = Some(worked);
        // Another site of it close by, and one of the other rare further
        // off: the idle merchant goes to the one that adds a bonus.
        let near = rare_site(&mut table, salt, (4.0, 4.0));
        let far = rare_site(&mut table, furs, (20.0, 4.0));
        let idle = merchant(&mut table, (0.0, 4.0));
        let (_, sent) = merchants_turn(&table, None);
        assert_eq!(sent, vec![(idle, far)]);
        assert!(sent.iter().all(|&(who, _)| who != camped));

        // With nothing worked yet, two idle merchants take the nearest
        // site and then the other rare's, not the first rare's second site.
        table.view.units.retain(|unit| unit.id != camped);
        let second = merchant(&mut table, (0.0, 5.0));
        let (_, sent) = merchants_turn(&table, None);
        assert_eq!(sent, vec![(idle, near), (second, far)]);
    }

    #[test]
    fn a_merchant_on_its_way_rules_out_its_site_but_a_rivals_does_not() {
        let mut table = Table::new();
        table.building(BuildingType::Market, (6., 0.), false);
        table.state.resources = ResourceBundle::splat(3000);
        let (rare, _) = two_rares(&table);
        let site = rare_site(&mut table, rare, (10., 4.));
        merchant(&mut table, (0., 3.));
        let sent = table.view.units.last_mut().unwrap();
        sent.camp = Some(site);
        sent.moving = true;
        let idle = merchant(&mut table, (0., 4.));
        assert_eq!(merchants_turn(&table, None), (false, vec![]));

        let rival = table
            .view
            .units
            .iter_mut()
            .find(|u| u.camp == Some(site))
            .unwrap();
        rival.owner = PlayerId::PLAYER_1;
        assert_eq!(merchants_turn(&table, None), (false, vec![(idle, site)]));
        rare_site(&mut table, rare, (15., 4.));
        assert_eq!(merchants_turn(&table, None), (true, vec![(idle, site)]));
    }

    #[test]
    fn merchants_arent_hired_or_sent_for_a_site_over_the_water_without_a_dockyard() {
        // Two islands: its town on one, the only rare site on the other,
        // within reach as the crow flies.
        let mut table = Table::new();
        table.map = GameMap::generate_for_players(MapKind::Islands, 1, 64, 2);
        let regions = table.map.land_regions();
        let home = table.map.starts()[1];
        let half = table.map.half();
        let over_the_water = (-half..half)
            .flat_map(|z| (-half..half).map(move |x| (x as f32, z as f32)))
            .find(|&(x, z)| {
                regions.at(x, z).is_some()
                    && regions.at(x, z) != regions.at(home.0, home.1)
                    && shared::distance(x, z, home.0, home.1) <= RARE_REACH - 4.0
            })
            .expect("land on the other island near the town");
        table.view.nodes.clear();
        (table.view.buildings[0].x, table.view.buildings[0].z) = home;
        table.territory = Territory::compute(half, &[Claim::new(1, ME, home.0, home.1)]);
        let beside = table
            .map
            .nearest_land(home.0 + 5.0, home.1, 6)
            .expect("land by the town");
        assert_eq!(regions.at(beside.0, beside.1), regions.at(home.0, home.1));
        table.building(BuildingType::Market, beside, false);
        table.state.resources = ResourceBundle::splat(3000);
        let (rare, _) = two_rares(&table);
        let site = rare_site(&mut table, rare, over_the_water);

        // Nobody is hired for it, and one it has is not sent: it would
        // stop at the shore, and be sent again every turn.
        assert_eq!(merchants_turn(&table, Some(&regions)), (false, vec![]));
        let idle = merchant(&mut table, beside);
        assert_eq!(merchants_turn(&table, Some(&regions)), (false, vec![]));

        // With a dockyard its merchant rows. One site needs only one merchant.
        let dockyard = table.building(BuildingType::Dockyard, beside, true);
        assert_eq!(merchants_turn(&table, Some(&regions)), (false, vec![]));
        let built = table.view.buildings.iter_mut().find(|b| b.id == dockyard);
        built.unwrap().under_construction = false;
        assert_eq!(
            merchants_turn(&table, Some(&regions)),
            (false, vec![(idle, site)])
        );

        // A site on its own island needs no dockyard.
        let mut table = Table::new();
        table.building(BuildingType::Market, (6.0, 0.0), false);
        table.state.resources = ResourceBundle::splat(3000);
        let site = rare_site(&mut table, rare, (10.0, 4.0));
        let idle = merchant(&mut table, (0.0, 4.0));
        let regions = table.map.land_regions();
        assert_eq!(
            merchants_turn(&table, Some(&regions)),
            (false, vec![(idle, site)])
        );
    }

    #[test]
    fn without_fish_it_founds_a_city_far_enough_away_to_trade_with() {
        let (mut table, profile) = short_of_gold();
        // At its city limit (none of the research it has done raises it):
        // the research that allows another city first.
        let data = &table.data;
        table.state.researched_techs.retain(|id| {
            data.tech_tree.get_tech(id).is_none_or(|tech| {
                !tech
                    .effects
                    .iter()
                    .any(|effect| matches!(effect, TechEffect::CityLimitBonus { .. }))
            })
        });
        let tree = &table.data.tech_tree;
        let more: Vec<String> = tree
            .techs
            .iter()
            .filter(|tech| tech.researched_at == BuildingType::Library)
            .filter(|tech| tree.age_of_tech(tech).id == "classical_age")
            .filter(|tech| !table.state.researched_techs.contains(&tech.id))
            .filter(|tech| {
                !tech
                    .effects
                    .iter()
                    .any(|effect| matches!(effect, TechEffect::CityLimitBonus { .. }))
            })
            .take(2)
            .map(|tech| tech.id.clone())
            .collect();
        table.state.researched_techs.extend(more);
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert_eq!(
            researches(&commands),
            vec!["civic_1".to_owned()],
            "{commands:?}"
        );
        assert!(laid(&table, &commands).is_empty());

        // Then a town center as far off as its borders allow, where trips
        // to the capital pay.
        table.state.researched_techs.push("civic_1".to_owned());
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert_eq!(laid(&table, &commands), vec![BuildingType::TownCenter]);
        let site = commands
            .iter()
            .find_map(|command| match command {
                GameCommand::Build { grid_x, grid_z, .. } => Some(grid_position(*grid_x, *grid_z)),
                _ => None,
            })
            .unwrap();
        let tiles = route_tiles((0.0, 0.0), site);
        assert!(gold_per_trip(tiles) > 0, "a city {tiles} tiles away");
        assert!(tiles >= 15, "{site:?}");

        // A medium opponent with gold to spare doesn't bother.
        let (mut table, profile) = short_of_gold();
        table.state.resources.gold = GOLD_RESERVE;
        table.state.researched_techs.push("civic_1".to_owned());
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert!(!laid(&table, &commands).contains(&BuildingType::TownCenter));
    }

    #[test]
    fn with_a_city_to_trade_with_it_raises_a_market_and_trains_caravans() {
        let (mut table, profile) = short_of_gold();
        second_city(&mut table, (20.0, 0.0));
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert_eq!(laid(&table, &commands), vec![BuildingType::Market]);

        // Going up, it waits.
        let market = table.building(BuildingType::Market, (-6.0, -6.0), true);
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert!(!trains(&commands, UnitType::Caravan));
        assert!(laid(&table, &commands).is_empty());

        // Finished: caravans, one per city (with room for them, and no more
        // citizens wanted first: it has the ones the age adds working).
        table.view.buildings.last_mut().unwrap().under_construction = false;
        let mine = table
            .view
            .buildings
            .iter()
            .find(|b| b.building_type == BuildingType::Mine)
            .map(|b| b.id)
            .expect("a mine");
        for slot in 0..CITIZENS_PER_AGE {
            table.worker(mine, 5 + slot);
        }
        table.state.population_cap = table.state.population + 10;
        let profile = AiProfile {
            citizens: 0,
            ..profile
        };
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert!(
            commands.iter().any(|command| matches!(
                command,
                GameCommand::QueueUnit { building, unit_type: UnitType::Caravan } if *building == market
            )),
            "{commands:?}"
        );
        for _ in 0..2 {
            let caravan = table.unit(UnitType::Caravan, None);
            table
                .view
                .units
                .iter_mut()
                .find(|u| u.id == caravan)
                .unwrap()
                .trading = Trading::Waiting;
        }
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert!(!trains(&commands, UnitType::Caravan));
    }

    #[test]
    fn an_idle_caravan_is_sent_to_trade_with_the_farthest_city() {
        let (mut table, profile) = short_of_gold();
        second_city(&mut table, (20.0, 0.0));
        let far = second_city(&mut table, (-21.0, 0.0));
        table.building(BuildingType::Market, (-6.0, -6.0), false);
        let idle = table.unit(UnitType::Caravan, None);
        let busy = table.unit(UnitType::Caravan, None);
        table
            .view
            .units
            .iter_mut()
            .find(|u| u.id == busy)
            .unwrap()
            .trading = Trading::Waiting;
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert_eq!(trade_orders(&commands), vec![(vec![idle], far)]);
    }

    #[test]
    fn caravans_are_a_way_to_come_by_gold() {
        // Without them, the Colossus's gold is out of reach: the Hanging
        // Gardens. With one, it saves for the cheaper Colossus.
        let mut table = advancing(AiDifficulty::Medium);
        table.requirements = false;
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        in_age_with_research_done(&mut table, "classical_age");
        without_gold_or_knowledge(&mut table);
        let commands = toward_a_wonder(&table);
        assert_eq!(laid(&table, &commands), vec![BuildingType::HangingGardens]);
        let caravan = table.unit(UnitType::Caravan, None);
        table
            .view
            .units
            .iter_mut()
            .find(|u| u.id == caravan)
            .unwrap()
            .trading = Trading::Waiting;
        let commands = toward_a_wonder(&table);
        assert!(laid(&table, &commands).is_empty());
    }

    #[test]
    fn a_market_waits_for_its_age() {
        let (mut table, profile) = short_of_gold();
        in_age(&mut table, "ancient_age");
        second_city(&mut table, (20.0, 0.0));
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert!(!laid(&table, &commands).contains(&BuildingType::Market));
        let mut turn_table = table;
        in_age(&mut turn_table, "classical_age");
        let commands = turn_table.decide_as(&profile, 0, &mut fresh());
        assert!(laid(&turn_table, &commands).contains(&BuildingType::Market));
    }

    /// The trades `commands` order.
    fn trades(commands: &[GameCommand]) -> Vec<(ResourceType, shared::Deal)> {
        commands
            .iter()
            .filter_map(|command| match command {
                GameCommand::Exchange { resource, deal, .. } => Some((*resource, *deal)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn it_sells_a_full_store_and_buys_what_is_short_with_spare_gold() {
        let mut table = Table::new();
        in_age(&mut table, "classical_age");
        table.state.storage = ResourceBundle::splat(1000);
        let profile = AiProfile::for_difficulty(AiDifficulty::Medium);
        let set = |table: &mut Table, food: u32, wood: u32, stone: u32, gold: u32| {
            let resources = &mut table.state.resources;
            resources.set(ResourceType::Food, food);
            resources.set(ResourceType::Wood, wood);
            resources.set(ResourceType::Stone, stone);
            resources.set(ResourceType::Gold, gold);
        };

        // No market of its own: no trade.
        set(&mut table, 300, 950, 300, 100);
        assert!(trades(&table.decide_as(&profile, 0, &mut fresh())).is_empty());

        // A full wood store is sold off, a lot a turn.
        let market = table.building(BuildingType::Market, (8.0, -8.0), false);
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert_eq!(
            trades(&commands),
            vec![(ResourceType::Wood, shared::Deal::Sell)]
        );
        assert!(commands
            .iter()
            .any(|c| matches!(c, GameCommand::Exchange { market: m, .. } if *m == market)));

        // Gold piling up buys the scarcest of what is traded.
        set(&mut table, 300, 500, 100, 900);
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert_eq!(
            trades(&commands),
            vec![(ResourceType::Stone, shared::Deal::Buy)]
        );

        // Little gold, nothing full: no trade.
        set(&mut table, 300, 500, 100, 200);
        assert!(trades(&table.decide_as(&profile, 0, &mut fresh())).is_empty());
    }

    fn laid(table: &Table, commands: &[GameCommand]) -> Vec<BuildingType> {
        table
            .foundations(commands)
            .into_iter()
            .map(|(kind, _)| kind)
            .collect()
    }

    /// A city that already has its improvements, an army at full strength,
    /// `towns` town centers in all, `researched` done, and plenty to spend.
    fn ready_to_expand(difficulty: AiDifficulty, towns: usize, researched: &[&str]) -> Table {
        let (mut table, ..) = garrisoned(difficulty);
        past_the_first_age(&mut table);
        table.building(BuildingType::Granary, (3.0, -6.0), false);
        table.building(BuildingType::LumberMill, (-6.0, 0.0), false);
        table.building(BuildingType::Smelter, (-3.0, 6.0), false);
        for _ in 0..AiProfile::for_difficulty(difficulty).soldiers {
            table.unit(UnitType::Infantry, None);
        }
        for i in 1..towns {
            table.building(BuildingType::TownCenter, (40.0 * i as f32, 0.0), false);
        }
        table.state.researched_techs = researched.iter().map(|id| id.to_string()).collect();
        table.resources(1000, 1000, 1000);
        table
    }

    /// The research `commands` order, by tech id.
    fn researches(commands: &[GameCommand]) -> Vec<String> {
        commands
            .iter()
            .filter_map(|command| match command {
                GameCommand::ResearchTech { tech_id, .. } => Some(tech_id.0.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn only_hard_founds_more_cities_once_its_army_is_ready() {
        let expands = |difficulty: AiDifficulty, towns: usize, researched: &[&str]| {
            let table = ready_to_expand(difficulty, towns, researched);
            let commands = table.decide(difficulty);
            laid(&table, &commands).contains(&BuildingType::TownCenter)
        };
        // Town Charters allows a second city.
        assert!(expands(AiDifficulty::Hard, 1, &["civic_1"]));
        assert!(!expands(AiDifficulty::Medium, 1, &["civic_1"]));
        // Up to the city limit, and no further.
        assert!(!expands(AiDifficulty::Hard, 1, &[]));
        assert!(!expands(AiDifficulty::Hard, 2, &["civic_1"]));
        // Nor past its own most, whatever the limit.
        let everything = ["civic_1", "civic_2", "civic_3"];
        assert!(expands(AiDifficulty::Hard, MAX_TOWNS - 1, &everything));
        assert!(!expands(AiDifficulty::Hard, MAX_TOWNS, &everything));
    }

    #[test]
    fn in_a_match_won_by_wonders_hard_founds_a_city_for_each_wonder() {
        // `hagia_sophia`: it holds the wonder that allows two more cities.
        let expands = |difficulty: AiDifficulty, towns: usize, civic: usize, hagia_sophia: bool| {
            let levels = ["civic_1", "civic_2", "civic_3", "civic_4", "civic_5"];
            let mut table = ready_to_expand(difficulty, towns, &levels[..civic]);
            table.victory = VictoryCondition::Wonders;
            if hagia_sophia {
                table.building(BuildingType::HagiaSophia, (-14.0, -14.0), false);
            }
            let commands = table.decide(difficulty);
            laid(&table, &commands).contains(&BuildingType::TownCenter)
        };
        let enough = WONDERS_TO_WIN as usize;
        assert!(enough > MAX_TOWNS);
        // Past its usual most, as far as its city limit goes.
        assert!(expands(AiDifficulty::Hard, MAX_TOWNS, 3, false));
        assert!(!expands(AiDifficulty::Hard, MAX_TOWNS + 1, 3, false));
        // Up to a city for each wonder, and no further whatever the limit.
        assert!(expands(AiDifficulty::Hard, enough - 1, 5, false));
        assert!(expands(AiDifficulty::Hard, enough - 1, 5, true));
        assert!(!expands(AiDifficulty::Hard, enough, 5, true));
        // A level that doesn't expand still doesn't.
        assert!(!expands(AiDifficulty::Medium, 1, 1, false));
    }

    #[test]
    fn at_its_city_limit_hard_builds_a_library_and_researches_a_charter() {
        // No library: it lays one, and founds nothing yet.
        let table = ready_to_expand(AiDifficulty::Hard, 1, &[]);
        let commands = table.decide(AiDifficulty::Hard);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Library]);

        // While it goes up, nothing to research there yet (it may research
        // its other upgrades meanwhile).
        let charter =
            |commands: &[GameCommand]| researches(commands).contains(&"civic_1".to_owned());
        let mut table = ready_to_expand(AiDifficulty::Hard, 1, &[]);
        table.building(BuildingType::Library, (-6.0, 6.0), true);
        let commands = table.decide(AiDifficulty::Hard);
        assert!(!charter(&commands));
        assert!(!laid(&table, &commands).contains(&BuildingType::TownCenter));

        // Once it stands, Town Charters.
        let mut table = ready_to_expand(AiDifficulty::Hard, 1, &[]);
        let library = table.building(BuildingType::Library, (-6.0, 6.0), false);
        let commands = table.decide(AiDifficulty::Hard);
        assert_eq!(researches(&commands), vec!["civic_1".to_owned()]);
        assert!(commands.iter().any(|command| matches!(
            command,
            GameCommand::ResearchTech { building, .. } if *building == library
        )));

        // The next level wants the Feudal Age, which it hasn't reached yet.
        let mut table = ready_to_expand(AiDifficulty::Hard, 2, &["civic_1"]);
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        let commands = table.decide(AiDifficulty::Hard);
        assert!(!researches(&commands).contains(&"civic_2".to_owned()));

        // An opponent that doesn't expand doesn't research charters (it may
        // lay a library to go up the ages).
        let table = ready_to_expand(AiDifficulty::Medium, 1, &[]);
        let commands = table.decide(AiDifficulty::Medium);
        assert!(!charter(&commands));
    }

    #[test]
    fn locked_improvements_and_stables_are_researched_first() {
        // A medium opponent short of wood wants a lumber mill, which Commerce
        // I unlocks: with no library it lays one, not the mill.
        let (mut table, ..) = garrisoned(AiDifficulty::Medium);
        table.state.researched_techs.clear();
        table.resources(500, 150, 400);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Library]);
        // With a library standing, Commerce I there.
        let library = table.building(BuildingType::Library, (-6.0, 6.0), false);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(researches(&commands), vec!["commerce_1".to_owned()]);
        assert!(commands.iter().any(|command| matches!(
            command,
            GameCommand::ResearchTech { building, .. } if *building == library
        )));

        // Its city improved and its army trained, a medium opponent wants a
        // stable, which Military I unlocks.
        let (mut table, ..) = garrisoned(AiDifficulty::Medium);
        table
            .view
            .buildings
            .retain(|b| b.building_type != BuildingType::Stable);
        table.building(BuildingType::Granary, (3.0, -6.0), false);
        table.building(BuildingType::LumberMill, (-6.0, 0.0), false);
        table.building(BuildingType::Smelter, (-3.0, 6.0), false);
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        for _ in 0..AiProfile::for_difficulty(AiDifficulty::Medium).soldiers {
            table.unit(UnitType::Infantry, None);
        }
        table.resources(1000, 1000, 1000);
        // Its granary upgrades come first; with those done, Military I. (A
        // profile that stays in the first age, so going up the ages doesn't
        // come first.)
        table.state.researched_techs = ["commerce_1", "granary_1", "lumber_mill_1", "smelter_1"]
            .map(str::to_owned)
            .to_vec();
        let profile = AiProfile {
            last_age: 1,
            ..AiProfile::for_difficulty(AiDifficulty::Medium)
        };
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert!(!laid(&table, &commands).contains(&BuildingType::Stable));
        assert_eq!(researches(&commands), vec!["military_1".to_owned()]);
        // And once that is done, the stable.
        table.state.researched_techs.push("military_1".to_owned());
        let commands = table.decide_as(&profile, 0, &mut fresh());
        assert_eq!(laid(&table, &commands), vec![BuildingType::Stable]);
    }

    #[test]
    fn a_captured_building_still_assimilating_is_left_alone() {
        // Its only library was just taken and is assimilating: nothing is
        // researched there (the sim would refuse it), and no second library
        // is laid while it waits.
        let (mut table, ..) = garrisoned(AiDifficulty::Medium);
        table.state.researched_techs.clear();
        table.resources(500, 150, 400);
        let library = table.building(BuildingType::Library, (-6.0, 6.0), false);
        let assimilating = |table: &mut Table, on: bool| {
            for building in &mut table.view.buildings {
                if building.id == library {
                    building.assimilating = on;
                }
            }
        };
        assimilating(&mut table, true);
        let commands = table.decide(AiDifficulty::Medium);
        assert!(researches(&commands).is_empty(), "{commands:?}");
        assert!(!laid(&table, &commands).contains(&BuildingType::Library));
        // Once it has assimilated, Commerce I there.
        assimilating(&mut table, false);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(researches(&commands), vec!["commerce_1".to_owned()]);
    }

    #[test]
    fn the_improvement_for_the_short_resource_comes_before_soldiers() {
        let (mut table, ..) = garrisoned(AiDifficulty::Medium);
        // Plenty of food and stone, little wood: a lumber mill, inside the
        // city.
        table.resources(500, 150, 400);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(laid(&table, &commands), vec![BuildingType::LumberMill]);
        assert!(!trains(&commands, UnitType::Infantry));

        // Short of food instead: a granary.
        table.resources(100, 500, 400);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Granary]);

        // Short of stone: a smelter, which helps the mine in the city.
        table.resources(500, 500, 100);
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Smelter]);
    }

    #[test]
    fn the_other_improvement_waits_until_the_army_is_trained() {
        let (mut table, ..) = garrisoned(AiDifficulty::Medium);
        table.building(BuildingType::LumberMill, (-6.0, 0.0), false);
        table.resources(500, 150, 50);

        // Wood is still the short one and has its mill: soldiers come next.
        let commands = table.decide(AiDifficulty::Medium);
        assert!(laid(&table, &commands).is_empty());
        assert!(trains(&commands, UnitType::Infantry));

        // With the army at strength there is nothing else to buy.
        for _ in 0..AiProfile::for_difficulty(AiDifficulty::Medium).soldiers {
            table.unit(UnitType::Infantry, None);
        }
        let commands = table.decide(AiDifficulty::Medium);
        assert_eq!(laid(&table, &commands), vec![BuildingType::Granary]);

        // One of each per city, and none after that.
        table.building(BuildingType::Granary, (3.0, -6.0), false);
        let commands = table.decide(AiDifficulty::Medium);
        assert!(laid(&table, &commands).is_empty());
    }

    #[test]
    fn improvements_go_up_one_at_a_time_and_only_where_they_help() {
        let (mut table, farm, _) = garrisoned(AiDifficulty::Medium);
        past_the_first_age(&mut table);
        for _ in 0..AiProfile::for_difficulty(AiDifficulty::Medium).soldiers {
            table.unit(UnitType::Infantry, None);
        }
        table.resources(500, 500, 500);
        // (One that goes no further up the ages, which would come first.)
        let profile = AiProfile {
            last_age: 1,
            ..AiProfile::for_difficulty(AiDifficulty::Medium)
        };
        let decide = |table: &Table| table.decide_as(&profile, 0, &mut fresh());

        // A lumber mill is going up: the granary waits for it.
        let mill = table.building(BuildingType::LumberMill, (-6.0, 0.0), true);
        table.citizen(Task::Build(mill));
        assert!(!laid(&table, &decide(&table)).contains(&BuildingType::Granary));
        table.view.buildings.last_mut().unwrap().under_construction = false;
        assert_eq!(laid(&table, &decide(&table)), vec![BuildingType::Granary]);

        // A farm nobody works gains nothing from a granary.
        for unit in &mut table.view.units {
            if matches!(unit.task, Some(Task::Work { building, .. }) if building == farm) {
                unit.task = None;
                unit.unit_type = UnitType::Infantry;
            }
        }
        assert!(!laid(&table, &decide(&table)).contains(&BuildingType::Granary));
    }

    #[test]
    fn easy_leaves_its_city_unimproved() {
        let (mut table, ..) = garrisoned(AiDifficulty::Easy);
        for _ in 0..AiProfile::for_difficulty(AiDifficulty::Easy).soldiers {
            table.unit(UnitType::Infantry, None);
        }
        table.resources(1000, 1000, 1000);
        let commands = table.decide(AiDifficulty::Easy);
        // It may go up the ages (a library), but no granary, lumber mill or
        // smelter.
        let improvements = [
            BuildingType::Granary,
            BuildingType::LumberMill,
            BuildingType::Smelter,
        ];
        assert!(laid(&table, &commands)
            .iter()
            .all(|kind| !improvements.contains(kind)));
    }

    #[test]
    fn dice_repeat_and_stay_in_bounds() {
        let mut a = Dice::for_opponent(12345, PlayerId(2));
        let mut b = Dice::for_opponent(12345, PlayerId(2));
        let rolls: Vec<u64> = (0..200).map(|_| a.below(6)).collect();
        assert_eq!(rolls, (0..200).map(|_| b.below(6)).collect::<Vec<_>>());
        assert!(rolls.iter().all(|roll| *roll < 6));
        // Every face comes up, and another opponent rolls differently.
        assert!((0..6).all(|face| rolls.contains(&face)));
        let mut other = Dice::for_opponent(12345, PlayerId(3));
        assert_ne!(rolls, (0..200).map(|_| other.below(6)).collect::<Vec<_>>());
        // No choice, no roll.
        let before = a;
        assert_eq!((a.below(0), a.below(1)), (0, 0));
        assert_eq!(a, before);
    }

    #[test]
    fn temperaments_stay_within_their_level() {
        for seed in [0, 1, 777, 12345, u64::MAX] {
            for difficulty in AiDifficulty::ALL {
                let plain = AiProfile::for_difficulty(difficulty);
                // Whichever style it has, if its level has any.
                let styles = match difficulty {
                    AiDifficulty::Easy => &[Strategy::Balanced][..],
                    _ => &Strategy::STYLES,
                };
                for (id, &style) in (2..=8).flat_map(|id| styles.iter().map(move |s| (id, s))) {
                    let own = AiProfile::for_opponent(difficulty, seed, PlayerId(id));
                    // Repeatable.
                    assert_eq!(own, AiProfile::for_opponent(difficulty, seed, PlayerId(id)));
                    let who = format!("seed {seed}, {difficulty:?}, player {id}: {own:?}");
                    // What its style makes of them is in `tests/strategy.rs`.
                    assert!(
                        own.soldiers >= 1
                            && (plain.soldiers * 80 / 100..=plain.soldiers * 120 / 100 + 1)
                                .contains(&own.soldiers),
                        "{who}"
                    );
                    let own = own.specialize(style);
                    let who = format!("{style:?}, {who}");

                    let wait = plain.think_interval;
                    assert!(
                        (wait * 85 / 100..=wait * 125 / 100).contains(&own.think_interval),
                        "{who}"
                    );
                    assert!(own.think_jitter <= own.think_interval * 3 / 2, "{who}");
                    assert!(
                        (plain.citizens..=plain.citizens + 1).contains(&own.citizens),
                        "{who}"
                    );
                    for ((resource, share), (plain_resource, plain_share)) in
                        own.work.iter().zip(plain.work)
                    {
                        assert_eq!(*resource, plain_resource, "{who}");
                        assert!(
                            (plain_share * 2..=plain_share * 2 + 4).contains(share),
                            "{who}"
                        );
                    }
                    assert!(own.barracks_lead <= 2 && own.whim <= 25, "{who}");
                    assert!((40..=240).contains(&own.breather), "{who}");
                    // Nothing its level does not have.
                    assert_eq!(
                        (own.expands, own.improves),
                        (plain.expands, plain.improves),
                        "{who}"
                    );
                    assert!(own.expand_lead <= 2, "{who}");
                    assert!(own.expands || own.expand_lead == 0, "{who}");
                    assert!(own.improves || !own.improves_first, "{who}");
                }
            }
        }
    }

    #[test]
    fn no_two_opponents_in_a_match_are_alike() {
        for seed in [1, 777, 12345] {
            for difficulty in AiDifficulty::ALL {
                let profiles: Vec<AiProfile> = (2..=8)
                    .map(|id| AiProfile::for_opponent(difficulty, seed, PlayerId(id)))
                    .collect();
                for (i, a) in profiles.iter().enumerate() {
                    for b in &profiles[..i] {
                        assert_ne!(a, b, "seed {seed}, {difficulty:?}");
                    }
                }
            }
        }
        // And the same seat plays differently from one match to the next.
        let mut seat: Vec<AiProfile> = (0..20)
            .map(|seed| AiProfile::for_opponent(AiDifficulty::Hard, seed, PlayerId(2)))
            .collect();
        seat.dedup();
        assert!(seat.len() >= 19, "{} distinct of 20", seat.len());
    }

    #[test]
    fn a_plain_profile_never_rolls_its_dice() {
        let mut table = Table::new();
        table.resources(500, 500, 500);
        for _ in 0..3 {
            table.citizen(Task::Idle);
        }
        let mut mind = fresh();
        let commands = table.decide_as(
            &AiProfile::for_difficulty(AiDifficulty::Hard),
            50,
            &mut mind,
        );
        // It laid foundations and trained a citizen, all without chance.
        assert!(!commands.is_empty() && trains(&commands, UnitType::Citizen));
        assert_eq!(mind.dice, fresh().dice);
        // And it may spend again at once.
        assert!(mind.rest_until <= 50);
    }

    #[test]
    fn on_a_whim_a_citizen_takes_the_second_most_needed_job() {
        let mut table = Table::new();
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        let mine = table.building(BuildingType::Mine, (5.0, 4.0), false);
        table.worker(farm, 0);
        let idle = table.citizen(Task::Idle);
        let plain = AiProfile::for_difficulty(AiDifficulty::Medium);

        // Nobody cuts wood or quarries stone. Wood has the larger share of
        // the workforce, so the camp needs the citizen most and the mine
        // next.
        let commands = table.decide_as(&plain, 0, &mut fresh());
        assert_eq!(work_orders(&commands), vec![(idle, camp)]);

        // An opponent that always follows its whims sends it to the mine.
        let whimsical = AiProfile { whim: 100, ..plain };
        let mut mind = fresh();
        let commands = table.decide_as(&whimsical, 0, &mut mind);
        assert_eq!(work_orders(&commands), vec![(idle, mine)]);
        assert_ne!(mind.dice, fresh().dice);
    }

    #[test]
    fn after_a_purchase_it_pauses_but_keeps_its_citizens_busy() {
        let mut table = Table::new();
        let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        table.worker(farm, 0);
        table.worker(farm, 1);
        table.resources(500, 0, 0);
        let profile = AiProfile {
            breather: 100,
            ..AiProfile::for_difficulty(AiDifficulty::Hard)
        };

        let mut mind = fresh();
        let commands = table.decide_as(&profile, 10, &mut mind);
        assert!(trains(&commands, UnitType::Citizen));
        let rested = mind.rest_until;
        assert!((11..=110).contains(&rested), "rests until {rested}");

        // Until then it buys nothing, though it could; an idle citizen is
        // still put to work.
        let idle = table.citizen(Task::Idle);
        let commands = table.decide_as(&profile, rested - 1, &mut mind);
        assert!(!trains(&commands, UnitType::Citizen));
        assert_eq!(work_orders(&commands), vec![(idle, camp)]);
        assert_eq!(mind.rest_until, rested);

        let commands = table.decide_as(&profile, rested, &mut mind);
        assert!(trains(&commands, UnitType::Citizen));
    }

    #[test]
    fn an_eager_profile_raises_its_barracks_before_its_last_citizens() {
        // Four citizens, where medium wants six, and no food for more.
        let (mut table, ..) = settled();
        table.resources(0, 500, 500);
        let plain = AiProfile::for_difficulty(AiDifficulty::Medium);
        assert!(laid(&table, &table.decide_as(&plain, 0, &mut fresh())).is_empty());

        let one_short = AiProfile {
            barracks_lead: 1,
            ..plain
        };
        assert!(laid(&table, &table.decide_as(&one_short, 0, &mut fresh())).is_empty());
        let eager = AiProfile {
            barracks_lead: 2,
            ..plain
        };
        assert_eq!(
            laid(&table, &table.decide_as(&eager, 0, &mut fresh())),
            vec![BuildingType::Barracks]
        );
    }

    #[test]
    fn a_forward_looking_profile_founds_a_city_before_its_army_is_complete() {
        // Every improvement built, and the army two soldiers short of the two
        // thirds of it that come before another city.
        let (mut table, ..) = garrisoned(AiDifficulty::Hard);
        past_the_first_age(&mut table);
        table.building(BuildingType::Granary, (3.0, -6.0), false);
        table.building(BuildingType::LumberMill, (-6.0, 0.0), false);
        table.building(BuildingType::Smelter, (-3.0, 6.0), false);
        let plain = AiProfile::for_difficulty(AiDifficulty::Hard);
        // Town Charters is done, so a second city is allowed, and so are the
        // improvements it could research without any stone.
        table.state.researched_techs = ["civic_1", "tools", "smelter_1"]
            .map(str::to_owned)
            .to_vec();
        for _ in 0..plain.soldiers * 2 / 3 - 2 {
            table.unit(UnitType::Infantry, None);
        }
        fully_staffed(&mut table, AiDifficulty::Hard, 4);
        table.resources(1000, 1000, 1000);
        let founds = |table: &Table, profile: &AiProfile| {
            laid(table, &table.decide_as(profile, 0, &mut fresh()))
                .contains(&BuildingType::TownCenter)
        };
        assert!(!founds(&table, &plain));
        assert!(!founds(
            &table,
            &AiProfile {
                expand_lead: 1,
                ..plain
            }
        ));
        let ahead = AiProfile {
            expand_lead: 2,
            ..plain
        };
        assert!(founds(&table, &ahead));

        // Without the stone for a town center it does not stand idle saving
        // up: it carries on with its army.
        table.resources(1000, 1000, 0);
        let commands = table.decide_as(&ahead, 0, &mut fresh());
        assert!(!laid(&table, &commands).contains(&BuildingType::TownCenter));
        assert!(trains_army(&commands));
    }

    #[test]
    fn in_the_first_age_the_next_one_comes_first_once_a_guard_is_up() {
        let (mut table, ..) = garrisoned(AiDifficulty::Hard);
        table.building(BuildingType::Library, (-6.0, 6.0), false);
        table.resources(1000, 1000, 1000);
        let data = crate::data::GameData::embedded();
        let first_age_research = |commands: &[GameCommand]| {
            let tree = &data.tech_tree;
            let first = &tree.first_age().id;
            researches(commands)
                .iter()
                .filter_map(|id| tree.get_tech(id))
                .any(|tech| tree.age_of_tech(tech).id == *first)
        };
        // No guard yet: soldiers before the research.
        let commands = table.decide(AiDifficulty::Hard);
        assert!(!first_age_research(&commands));
        // A third of its army: the Library research the advance needs.
        let soldiers = AiProfile::for_difficulty(AiDifficulty::Hard).soldiers;
        for _ in 0..soldiers.div_ceil(EARLY_GUARD) {
            table.unit(UnitType::Infantry, None);
        }
        let commands = table.decide(AiDifficulty::Hard);
        assert!(first_age_research(&commands), "{commands:?}");
    }

    #[test]
    fn a_city_first_profile_improves_everything_before_its_army() {
        let (mut table, ..) = garrisoned(AiDifficulty::Medium);
        table.building(BuildingType::LumberMill, (-6.0, 0.0), false);
        // Wood is the short resource and already has its mill.
        table.resources(500, 150, 400);
        let plain = AiProfile::for_difficulty(AiDifficulty::Medium);
        let commands = table.decide_as(&plain, 0, &mut fresh());
        assert!(laid(&table, &commands).is_empty() && trains(&commands, UnitType::Infantry));

        let city_first = AiProfile {
            improves_first: true,
            ..plain
        };
        let commands = table.decide_as(&city_first, 0, &mut fresh());
        assert_eq!(laid(&table, &commands).len(), 1);
        assert!(!trains(&commands, UnitType::Infantry));
    }

    #[test]
    fn idle_soldiers_walk_to_their_own_posts() {
        let mut table = Table::new();
        let first = table.unit(UnitType::Infantry, None);
        let second = table.unit(UnitType::Infantry, None);
        // Neither ship should be sent to a post on land.
        table.unit(UnitType::Warship, None);
        table.unit(UnitType::HeavyWarship, None);
        let posts: Vec<(EntityId, f32, f32)> = table
            .decide(AiDifficulty::Medium)
            .iter()
            .filter_map(|command| match command {
                GameCommand::Move {
                    entities,
                    target_x,
                    target_z,
                    facing: None,
                } => Some((entities[0], *target_x, *target_z)),
                _ => None,
            })
            .collect();
        assert_eq!(posts, vec![(first, -4.0, 8.0), (second, -2.0, 8.0)]);

        // Once there, or on the way, they get no more orders.
        table.view.units[0].x = -4.0;
        table.view.units[0].z = 8.0;
        table.view.units[1].moving = true;
        assert!(table.decide(AiDifficulty::Medium).is_empty());
    }

    #[test]
    fn a_player_without_a_finished_town_center_does_nothing() {
        let mut table = Table::new();
        table.resources(500, 500, 500);
        table.citizen(Task::Idle);
        table.view.buildings[0].under_construction = true;
        assert!(table.decide(AiDifficulty::Hard).is_empty());
    }

    #[test]
    fn other_players_units_and_buildings_are_not_used() {
        let mut table = Table::new();
        let camp = table.building(BuildingType::LumberCamp, (-5.0, -5.0), false);
        table.view.buildings.last_mut().unwrap().owner = PlayerId(3);
        let theirs = table.citizen(Task::Idle);
        table.view.units.last_mut().unwrap().owner = PlayerId(3);
        let commands = table.decide(AiDifficulty::Medium);
        assert!(commands.is_empty(), "{commands:?} ({theirs:?}, {camp:?})");
    }

    /// A table with a second city, woods and ranges scattered by `dice`
    /// (some of their nodes claimed), and a few buildings among them.
    fn scattered(dice: &mut Dice) -> Table {
        let mut table = Table::new();
        let mut roll = |bound: u64| dice.below(bound) as f32;
        let second = (10.0 + roll(12), -(8.0 + roll(12)));
        let town = table.building(BuildingType::TownCenter, second, false);
        table.territory = Territory::compute(
            table.map.half(),
            &[
                Claim::new(1, ME, 0.0, 0.0),
                Claim::new(town.0, ME, second.0, second.1),
            ],
        );
        // Woods: blocks of trees with gaps, some too thick to stand in.
        for _ in 0..7 {
            let (x0, z0) = (roll(70) - 35.0, roll(70) - 35.0);
            let (wide, deep) = (2.0 + roll(7), 2.0 + roll(7));
            let thin = roll(4);
            let (mut dx, mut dz) = (0.0, 0.0);
            while dz < deep {
                if roll(4) >= thin {
                    table.node(ResourceType::Wood, x0 + dx, z0 + dz);
                    table.view.nodes.last_mut().unwrap().claimed = roll(5) == 0.0;
                }
                dx += 1.0;
                if dx >= wide {
                    (dx, dz) = (0.0, dz + 1.0);
                }
            }
        }
        // Ranges: peaks in a row, or alone.
        for _ in 0..5 {
            let (x0, z0) = (roll(60) - 30.0, roll(60) - 30.0);
            let peaks = roll(3) as i32;
            for i in 0..=peaks {
                table.node(ResourceType::Stone, x0 + 3.0 * i as f32, z0 + roll(2));
                table.view.nodes.last_mut().unwrap().claimed = roll(6) == 0.0;
            }
        }
        for kind in [
            BuildingType::Barracks,
            BuildingType::LumberCamp,
            BuildingType::Mine,
            BuildingType::Farm,
        ] {
            let at = (roll(40) - 20.0, roll(40) - 20.0);
            table.building(kind, at, roll(2) == 0.0);
        }
        table
    }

    #[test]
    fn the_quick_site_search_picks_the_same_sites_as_the_thorough_one() {
        let mut dice = Dice(11);
        let profile = AiProfile::for_difficulty(AiDifficulty::Hard);
        // Sites found for workplaces that claim nodes, so the test can't
        // pass by finding nothing.
        let mut claiming = 0;
        for _ in 0..10 {
            let table = scattered(&mut dice);
            let rules = table.rules(None);
            let mut turn = Turn {
                player: ME,
                profile: &profile,
                state: &table.state,
                view: &table.view,
                rules: &rules,
                commands: Vec::new(),
                budget: table.state.resources,
                price: ResourceBundle::ZERO,
                savings: 0,
                last_aside: ResourceBundle::ZERO,
                saving: ResourceBundle::ZERO,
                idle: Vec::new(),
                crew: BTreeMap::new(),
                mending: BTreeMap::new(),
                laid: Vec::new(),
                trained: Vec::new(),
                reassigned: Vec::new(),
                given_up: Vec::new(),
                scouting: Scouting::default(),
                fleet: Fleet::default(),
                dice: Dice(1),
                now: 0,
            };
            // A foundation laid earlier in the turn is in the way too.
            let granary = turn.def(BuildingType::Granary).unwrap();
            turn.laid.push(Foundation {
                command: 0,
                resource: None,
                open_slots: 0,
                ground: Occupant {
                    x: dice.below(20) as f32 - 10.0,
                    z: dice.below(20) as f32 - 10.0,
                    size: granary.footprint,
                    kind: OccupantKind::Building(BuildingType::Granary),
                    owner: Some(ME),
                    claimed: false,
                },
            });
            let nearest_first = site_offsets();
            let mut farthest_first = nearest_first.clone();
            farthest_first.reverse();
            let towns: Vec<&BuildingView> = turn.towns().collect();
            assert_eq!(towns.len(), 2);
            for def in &table.data.building_defs.buildings {
                let anywhere = |_: (i32, i32)| true;
                let some = |(x, z): (i32, i32)| (x + 2 * z).rem_euclid(3) != 0;
                for city in [None, Some(towns[0]), Some(towns[1])] {
                    let name = def.building_type;
                    let quick = turn.search_sites(def, city, &nearest_first, anywhere, true, true);
                    let thorough =
                        turn.search_sites(def, city, &nearest_first, anywhere, false, true);
                    assert_eq!(quick, thorough, "{name:?} in {:?}", city.map(|c| c.id));
                    if def.work.is_some_and(|work| work.per_node) && quick.is_some() {
                        claiming += 1;
                    }
                    let quick = turn.search_sites(def, city, &farthest_first, some, true, true);
                    let thorough = turn.search_sites(def, city, &farthest_first, some, false, true);
                    assert_eq!(quick, thorough, "{name:?} far in {:?}", city.map(|c| c.id));
                }
            }
        }
        assert!(claiming >= 20, "{claiming}");
    }

    #[test]
    fn nodes_narrowed_to_a_town_claim_as_all_of_them_do() {
        let mut dice = Dice(5);
        for _ in 0..4 {
            let table = scattered(&mut dice);
            for kind in [BuildingType::LumberCamp, BuildingType::Mine] {
                let def = table.data.building_defs.for_type(kind).unwrap();
                let all = ClaimNodes::new(def, &table.view.nodes, None).unwrap();
                // Around one of its free nodes, so there is something to claim.
                let (_, x, z) = all.free[dice.below(all.free.len() as u64) as usize];
                let home = (x as i32 + 4, z as i32 - 3);
                let reach = 9;
                let around = Some(((home.0 as f32, home.1 as f32), reach as f32));
                let near = ClaimNodes::new(def, &table.view.nodes, around).unwrap();
                assert!(near.solids.len() < all.solids.len());
                let mut claimed = 0;
                for dz in -reach..=reach {
                    for dx in -reach..=reach {
                        let site = (home.0 + dx, home.1 + dz);
                        let claims = all.claims(&table.map, site);
                        assert_eq!(near.claims(&table.map, site), claims, "{kind:?} {site:?}");
                        assert_eq!(near.in_reach(site), all.in_reach(site));
                        // Never more than there are in reach.
                        assert!(claims <= all.in_reach(site), "{kind:?} {site:?}");
                        claimed += claims;
                    }
                }
                assert!(claimed > 0, "{kind:?} around {home:?}");
            }
        }
    }
}
