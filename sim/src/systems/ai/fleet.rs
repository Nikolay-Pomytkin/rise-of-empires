//! Its warships, for the levels that keep any ([`AiProfile::warships`]).
//!
//! Only ships fight on the water: a soldier who rows across strikes nothing,
//! not even back. But he is as fast as a warship, so a few of them sink one
//! or two of a wave, and no wave waits for an escort. What ships decide is
//! who fishes, whose dockyard stands and who can stand near the shore.
//!
//! An opponent keeps a few while its rivals live over the sea, and builds
//! more once it has seen a rival's ([`Turn::build_a_fleet`]). Ships that are
//! near each other act together ([`Turn::command_fleet`]). They meet a
//! rival's ships if they are worth more ([`Might`]), and else make for home.
//! With the sea to themselves they go for a rival's boats, dockyards and
//! whoever stands near the shore ([`Turn::prey`]). Where a rival's ships were
//! a moment ago, no boat fishes and no dockyard goes up ([`Turn::dangers`]).
//!
//! It knows of a rival's ships what it has seen (`intel.rs`). Where no rival
//! lives over the sea and nobody has a warship, it does nothing at all.
use super::*;
use serde::{Deserialize, Serialize};

type Point = (f32, f32);

const SECOND: u64 = 20;

/// Of the places its army has, in percent, those that go to warships while
/// every rival is over the sea; and for a ruler who makes them stronger.
const AT_SEA: u32 = 15;
const AT_SEA_FOR_ADMIRALS: u32 = 25;
/// And at most, against a rival's.
const MOST_AT_SEA: u32 = 40;
/// It keeps gold for this many of them in store while it lacks some.
const SHIPS_AHEAD: u32 = 2;
/// It saves up for ships if the gold comes in within this many minutes.
const GOLD_WITHIN: u32 = 3;

/// A rival's ship it saw within this time is reckoned with where that was.
const LATELY: u64 = 20 * SECOND;
/// Ships this near each other, in tiles, act together, and meet a rival's
/// this near, or get away from them. Boats and dockyards keep as far from
/// those.
const NEAR: f32 = 16.;
/// It takes on ships it is worth this many times as much as.
const TAKES_ON: f32 = 1.2;
/// Ships this near each other, in tiles, are at grips.
const AT_GRIPS: f32 = 8.;

/// A ship with less of its health than this, in percent, goes home to mend,
/// and whoever is in port stays there until it has this much.
const HURT: u32 = 30;
const MENDED: u32 = 85;
/// A ship this near where it is going, in tiles, is there. It isn't told
/// again when that has moved by less than this part of the way it has left.
const ON_STATION: f32 = 4.;
const ABOUT_THERE: f32 = 0.25;
/// A shot from this much less than its reach, in tiles, is sure to carry.
const SURE: f32 = 0.7;

/// The buildings that warships are after, a rival's as well as those that
/// they defend. A city is whose that brings its town center down.
const BY_THE_SEA: [BuildingType; 2] = [BuildingType::Dockyard, BuildingType::TownCenter];
/// What a boat or a soldier, who are quickly done for, is worth to it, where
/// one of those is worth 1.
const BOAT_WORTH: f32 = 2.5;
/// Tiles that ships could sail while they aim and shoot.
const TAKES_AIM: f32 = 18.;

/// The eight directions round a place.
const COMPASS: [(f32, f32); 8] = [
    (1., 0.),
    (0.7, 0.7),
    (0., 1.),
    (-0.7, 0.7),
    (-1., 0.),
    (-0.7, -0.7),
    (0., -1.),
    (0.7, -0.7),
];

pub(super) fn is_ship(unit: UnitType) -> bool {
    matches!(unit, UnitType::Warship | UnitType::HeavyWarship)
}

fn distance(a: Point, b: Point) -> f32 {
    shared::distance(a.0, a.1, b.0, b.1)
}

type Tile = (i16, i16);

fn tile((x, z): Point) -> Tile {
    (x.round() as i16, z.round() as i16)
}

fn middle((x, z): Tile) -> Point {
    (f32::from(x), f32::from(z))
}

/// What ships are worth in a fight at sea: how much they stand, and what they
/// do to a warship in a tick. Ships shoot side by side, so of two fleets the
/// one with the larger product of the two wins, and the further apart they
/// are, the more of its hulls it keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Might {
    stands: f32,
    strikes: f32,
}

impl Might {
    fn worth(self) -> f32 {
        self.stands * self.strikes
    }

    fn beats(self, other: Self, times: f32) -> bool {
        self.worth() >= other.worth() * times
    }
}

impl std::iter::Sum for Might {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
        all.fold(Self::default(), |a, b| Self {
            stands: a.stands + b.stands,
            strikes: a.strikes + b.strikes,
        })
    }
}

/// A rival's warship, where it was last seen.
#[derive(Clone, Copy, Debug)]
struct Foe {
    owner: PlayerId,
    /// While it is in sight.
    id: Option<EntityId>,
    at: Point,
    might: Might,
}

/// Whether `at` is too near one of the `dangers` for boats and dockyards.
pub(super) fn in_danger(dangers: &[Point], at: Point) -> bool {
    dangers.iter().any(|&danger| distance(danger, at) <= NEAR)
}

/// The one of `foes` nearest to `at`.
fn nearest<'f>(foes: impl Iterator<Item = &'f Foe>, at: Point) -> Option<Foe> {
    let far = |foe: &Foe| distance(foe.at, at);
    foes.min_by(|a, b| far(a).total_cmp(&far(b)).then(a.id.cmp(&b.id)))
        .copied()
}

/// Whether it should have more warships than it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lack {
    Nothing,
    /// Its usual number isn't up.
    Ships,
    /// A rival has more than it could beat.
    Outbuilt,
}

/// What it keeps about its ships from one decision to the next: where each of
/// them was told to sail, so that it isn't told again and again.
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Fleet {
    bound_for: BTreeMap<EntityId, Tile>,
}

impl Fleet {
    /// `None` while there is nothing to it, so that a match without ships
    /// hashes as it did before there were any.
    pub(super) fn fingerprint(&self) -> Option<u64> {
        if self.bound_for.is_empty() {
            return None;
        }
        let mut h = shared::StateHasher::new();
        h.len(self.bound_for.len());
        for (ship, (x, z)) in &self.bound_for {
            h.u64(ship.0);
            h.i32(i32::from(*x));
            h.i32(i32::from(*z));
        }
        Some(h.finish())
    }
}

/// Something of a rival's its ships may go for.
#[derive(Clone, Copy, Debug)]
struct Prey {
    id: EntityId,
    at: Point,
    /// From its middle to its edge, in tiles.
    half: f32,
    /// The water to strike it from. `None` if it is on the water itself.
    spot: Option<Point>,
}

impl<'a> Turn<'a> {
    /// What a warship at `tier` with this many `hit_points` is worth to a
    /// player with these `modifiers`.
    fn might(
        &self,
        owner: PlayerId,
        unit: UnitType,
        tier: u8,
        hit_points: u32,
        modifiers: &Modifiers,
    ) -> Might {
        let defs = &self.rules.data.unit_defs;
        let (Some(def), Some(usual)) = (
            defs.for_player(owner, unit, tier),
            defs.for_tier(UnitType::Warship, tier),
        ) else {
            return Might::default();
        };
        // Armour makes every hit point worth more against one like itself.
        let blow = |armor: u32| usual.attack.saturating_sub(armor).max(1) as f32;
        let armor = def.armor + modifiers.armor(unit);
        let bonus = modifiers.attack_bonus(unit, def.attack);
        let strikes = def.damage_to_unit(UnitType::Warship, usual.armor, bonus) as f32;
        Might {
            stands: hit_points as f32 * blow(usual.armor) / blow(armor),
            strikes: strikes / def.attack_cooldown_ticks.max(1) as f32,
        }
    }

    fn might_of(&self, ships: &[&UnitView]) -> Might {
        let modifiers = self.modifiers();
        let might =
            |u: &&UnitView| self.might(u.owner, u.unit_type, u.tier, u.hit_points, &modifiers);
        ships.iter().map(might).sum()
    }

    /// The same for a ship of either kind in good repair.
    fn might_of_a_new(
        &self,
        owner: PlayerId,
        unit: UnitType,
        tier: u8,
        modifiers: &Modifiers,
    ) -> Might {
        let def = self.rules.data.unit_defs.for_player(owner, unit, tier);
        self.might(owner, unit, tier, def.map_or(0, |def| def.hp), modifiers)
    }

    /// Its rivals' warships that it knows of: those in sight, and of those it
    /// has seen in the last few minutes the ones that `count`.
    fn rival_ships(&self, count: impl Fn(&Sighting) -> bool) -> Vec<Foe> {
        let plain = Modifiers::new();
        let theirs = |owner: PlayerId| owner != self.player && !owner.is_neutral();
        let in_sight = self
            .view
            .units
            .iter()
            .filter(|u| theirs(u.owner) && is_ship(u.unit_type))
            .map(|u| Foe {
                owner: u.owner,
                id: Some(u.id),
                at: u.point(),
                might: self.might(u.owner, u.unit_type, u.tier, u.hit_points, &plain),
            });
        let gone = self
            .view
            .remembered
            .iter()
            .filter(|s| is_ship(s.unit_type) && count(s))
            .map(|s| Foe {
                owner: s.owner,
                id: None,
                at: s.point(),
                might: self.might_of_a_new(s.owner, s.unit_type, s.tier, &plain),
            });
        in_sight.chain(gone).collect()
    }

    /// Those it knows the whereabouts of: seen there in the last `ticks`,
    /// and not gone from there since.
    fn rival_ships_about(&self, ticks: u64) -> Vec<Foe> {
        self.rival_ships(|s| s.there && s.seen_within(ticks, self.now))
    }

    /// The strongest fleet a rival has, of what it has seen in the last few
    /// minutes.
    fn strongest_rival_fleet(&self) -> Might {
        let mut fleets: BTreeMap<PlayerId, Vec<Might>> = BTreeMap::new();
        for foe in self.rival_ships(|_| true) {
            fleets.entry(foe.owner).or_default().push(foe.might);
        }
        fleets
            .into_values()
            .map(|fleet| fleet.into_iter().sum())
            .max_by(|a: &Might, b| a.worth().total_cmp(&b.worth()))
            .unwrap_or_default()
    }

    /// Whether it has seen a rival's warship in the last few minutes.
    pub(super) fn knows_of_ships(&self) -> bool {
        !self.rival_ships(|_| true).is_empty()
    }

    /// Which sea, lake or river `at` is on.
    fn water_at(&self, at: Point) -> Option<u32> {
        self.rules.waters.and_then(|waters| waters.at(at.0, at.1))
    }

    /// Whether a ship can sail from `from` to `at`.
    fn sails_to(&self, from: Point, at: Point) -> bool {
        let water = self.water_at(from);
        water.is_some() && water == self.water_at(at)
    }

    /// Where the ships of a dockyard at (`x`, `z`) come out, if there is
    /// anywhere to sail to from there: not on a pond.
    pub(super) fn quay(&self, footprint: u32, (x, z): Point) -> Option<Point> {
        let map = self.rules.map;
        let (dx, dz) = shared::coast_side(map, footprint, x, z)?.step();
        let out = footprint as f32 / 2. + 2.5;
        let (x, z) = (x + dx as f32 * out, z + dz as f32 * out);
        let quay = map.nearest_for(shared::Domain::Sea, x, z, 4)?;
        self.water_at(quay).map(|_| quay)
    }

    /// Where its ships lie: off its oldest dockyard by the sea. They mend
    /// there, inside its borders.
    fn harbour(&self) -> Option<Point> {
        self.own_buildings()
            .filter(|b| b.building_type == BuildingType::Dockyard && !b.under_construction)
            .find_map(|b| self.quay(b.footprint, b.point()))
    }

    /// Whether it should have more warships, with `army` places of its army
    /// up: a share of that while its rivals live over the sea, and enough to
    /// beat the strongest fleet it has seen.
    fn lacks_ships(&self, army: u32) -> Lack {
        if self.harbour().is_none() {
            return Lack::Nothing;
        }
        let modifiers = self.modifiers();
        let admiral = modifiers.strengthens(UnitType::Warship);
        let share = match (self.rivals_overseas(), admiral) {
            (false, _) => 0,
            (true, false) => AT_SEA,
            (true, true) => AT_SEA_FOR_ADMIRALS,
        };
        // On paper: in good repair, with those on order.
        let have = self.count_units(UnitType::Warship);
        let tier = modifiers.tier(UnitType::Warship);
        let each = self.might_of_a_new(self.player, UnitType::Warship, tier, &modifiers);
        let ours: Might = (0..have).map(|_| each).sum();
        let outbuilt = !ours.beats(self.strongest_rival_fleet(), TAKES_ON);
        let share = if outbuilt { MOST_AT_SEA } else { share };
        let def = self.rules.data.unit_defs.for_type(UnitType::Warship);
        let places = have * def.map_or(1, |def| def.population);
        match have < self.profile.warships && places < army * share / (100 - share) {
            false => Lack::Nothing,
            true if outbuilt => Lack::Outbuilt,
            true => Lack::Ships,
        }
    }

    /// Gold it likes to have in store for its next warships while it lacks
    /// some. In the first ages nothing else it buys costs any.
    pub(super) fn gold_for_ships(&self) -> u32 {
        if self.lacks_ships(self.army_size()) == Lack::Nothing {
            return 0;
        }
        let price = self.price_of(UnitType::Warship);
        price.map_or(0, |cost| cost.gold * SHIPS_AHEAD)
    }

    /// The price of a ship against a fleet it couldn't beat, while it lacks
    /// the gold for it.
    pub(super) fn unpaid_ship(&self) -> Option<ResourceBundle> {
        self.price_of(UnitType::Warship)
            .filter(|cost| cost.gold > self.budget.gold)
            .filter(|_| self.lacks_ships(self.army_size()) == Lack::Outbuilt)
    }

    /// Order a warship if it lacks some ([`Self::lacks_ships`]), or what
    /// brings in the gold for them. Returns whether it did.
    pub(super) fn build_a_fleet(&mut self, army: u32) -> bool {
        let lacks = self.lacks_ships(army);
        if lacks == Lack::Nothing {
            return false;
        }
        if self.train(UnitType::Warship, u32::MAX) {
            return true;
        }
        if let Some(mut cost) = self
            .price_of(UnitType::Warship)
            .filter(|_| lacks == Lack::Outbuilt)
        {
            // It can't wait: nothing else gets what it costs. But with no
            // gold for it in sight, whatever brings that in comes first, and
            // wood set aside for ships would only keep it from that.
            let missing = cost.gold.saturating_sub(self.budget.gold);
            let comes = self.market().is_some() || missing <= self.state.income.gold * GOLD_WITHIN;
            if !comes {
                let progress = self.earn_gold();
                if self.settle(progress) {
                    return true;
                }
                cost.wood = 0;
            }
            self.set_aside(cost);
        }
        false
    }

    /// Where a rival's warships were just now: no place for a boat or a
    /// dockyard.
    pub(super) fn dangers(&self) -> Vec<Point> {
        if self.profile.warships == 0 {
            return vec![];
        }
        let foes = self.rival_ships_about(LATELY);
        foes.iter().map(|foe| foe.at).collect()
    }

    /// Whether one of the `dangers` lies off its port: no boat gets out.
    pub(super) fn shut_in(&self, dangers: &[Point]) -> bool {
        let port = self.harbour().filter(|_| !dangers.is_empty());
        port.is_some_and(|port| in_danger(dangers, port))
    }

    /// Its warships, in id order.
    fn ships(&self) -> Vec<&'a UnitView> {
        let own = self.view.units.iter().filter(|u| u.owner == self.player);
        own.filter(|u| is_ship(u.unit_type)).collect()
    }

    /// Give its ships something to do.
    pub(super) fn command_fleet(&mut self) {
        if self.profile.warships == 0 {
            return;
        }
        let ships = self.ships();
        let known = |id: &EntityId, _: &mut Tile| ships.iter().any(|u| u.id == *id);
        self.fleet.bound_for.retain(known);
        let foes = self.rival_ships_about(LATELY);
        // No way home while a rival's ships are off its port.
        let free = |&port: &Point| foes.iter().all(|foe| distance(foe.at, port) > NEAR);
        let home = self.harbour().filter(free);
        // Whoever is shot to pieces goes there and stays until it is whole.
        let mut rest = ships;
        if let Some(home) = home {
            let there = |u: &UnitView| distance(u.point(), home) <= NEAR;
            let mends = |u: &&UnitView| u.health < if there(u) { MENDED } else { HURT };
            let (mut hurt, fit): (Vec<&UnitView>, Vec<&UnitView>) =
                rest.into_iter().partition(mends);
            hurt.retain(|u| !there(u));
            self.sail(&hurt, home, true);
            rest = fit;
        }
        // Those who are near each other act together, the largest group first.
        let mut first: Option<Point> = None;
        while !rest.is_empty() {
            let at = heart(&rest);
            let near = |u: &&UnitView| distance(u.point(), at) <= NEAR;
            let (group, others): (Vec<_>, Vec<_>) = rest.into_iter().partition(near);
            rest = others;
            match (self.meets_or_flees(&group, at, home, &foes), first) {
                (Some(there), _) => first = first.or(Some(there)),
                (None, Some(first)) => {
                    // The others join them. But whoever is on the way home
                    // gets there first, or it would run into the ships that
                    // it runs from again and again.
                    let homeward = |u: &&UnitView| home.is_some_and(|home| self.makes_for(u, home));
                    let others: Vec<_> = group.into_iter().filter(|u| !homeward(u)).collect();
                    self.sail(&others, first, false);
                }
                (None, None) => first = Some(self.lead(&group, at, home)),
            }
        }
    }

    /// Whether `ship` is on its way to `to`.
    fn makes_for(&self, ship: &UnitView, to: Point) -> bool {
        ship.moving && self.fleet.bound_for.get(&ship.id) == Some(&tile(to))
    }

    /// Have `ships`, which are at `at`, fight a rival's that are near them or
    /// raid its shores, if they are worth more or at grips with them. From
    /// stronger ones near them they go `home`, or stay where they are if there
    /// is no way there. Where others are to join them then. `None` if there is
    /// nobody to fight or to flee from.
    fn meets_or_flees(
        &mut self,
        ships: &[&UnitView],
        at: Point,
        home: Option<Point>,
        foes: &[Foe],
    ) -> Option<Point> {
        let close = |foe: &Foe| distance(foe.at, at) <= NEAR;
        let near = nearest(foes.iter().filter(|foe| close(foe)), at);
        let foe = near.or_else(|| self.raid(at, foes))?;
        let with_it = |other: &&Foe| close(other) || distance(other.at, foe.at) <= NEAR;
        let them: Vec<&Foe> = foes.iter().filter(with_it).collect();
        let at_grips = |u: &&UnitView| {
            let near = |foe: &&Foe| distance(foe.at, u.point()) <= AT_GRIPS;
            them.iter().any(near)
        };
        // All sail equally fast: whoever turns away then is shot at all the
        // way home.
        let might = them.iter().map(|foe| foe.might).sum();
        if ships.iter().any(at_grips) || self.might_of(ships).beats(might, TAKES_ON) {
            match foe.id {
                Some(id) => self.set_on(ships, id),
                // Where it was last seen.
                None => self.sail(ships, foe.at, false),
            }
            return Some(at);
        }
        // A raid that is too strong for them is no reason to run.
        if !close(&foe) {
            return None;
        }
        if let Some(home) = home {
            self.sail(ships, home, true);
        }
        home.or(Some(at))
    }

    /// The nearest of a rival's ships that are at its boats, its dockyards,
    /// its people on the water or its towns, and that ships at `from` can get
    /// to.
    fn raid(&self, from: Point, foes: &[Foe]) -> Option<Foe> {
        if foes.is_empty() {
            return None;
        }
        let map = self.rules.map;
        let own = self.view.units.iter().filter(|u| u.owner == self.player);
        let afloat = own
            .filter(|u| !is_ship(u.unit_type) && !map.is_land(u.x, u.z))
            .map(UnitView::point);
        let towns = self
            .own_buildings()
            .filter(|b| BY_THE_SEA.contains(&b.building_type))
            .map(BuildingView::point);
        let own: Vec<Point> = afloat.chain(towns).collect();
        let raids = |foe: &&Foe| own.iter().any(|&at| distance(foe.at, at) <= NEAR);
        nearest(
            foes.iter()
                .filter(raids)
                .filter(|foe| self.sails_to(from, foe.at)),
            from,
        )
    }

    /// Have the largest group of its ships, which is at `at` with nobody
    /// about, go for what is most worth its time, or `home`. Where others are
    /// to join them.
    fn lead(&mut self, ships: &[&UnitView], at: Point, home: Option<Point>) -> Point {
        // It goes to its rivals' shores if it could beat what the strongest
        // of them has at sea. If not, it takes what comes near.
        let strongest = self.strongest_rival_fleet();
        let rules = self.might_of(ships).beats(strongest, TAKES_ON);
        let within = if rules { f32::MAX } else { NEAR };
        match (self.prey(ships, at, within), home) {
            (Some(prey), _) => self.strike_at(ships, &prey),
            (None, Some(home)) => {
                self.sail(ships, home, false);
                return home;
            }
            (None, None) => {}
        }
        at
    }

    /// How far a ship of its own shoots, in tiles.
    fn reach_of(&self, ship: &UnitView) -> f32 {
        let defs = &self.rules.data.unit_defs;
        let def = defs.for_player(ship.owner, ship.unit_type, ship.tier);
        def.map_or(0., |def| def.attack_range)
    }

    /// What of its rivals' is most worth the time of `ships` at `at`, `within`
    /// so many tiles: boats and soldiers it sees, dockyards and cities.
    fn prey(&self, ships: &[&UnitView], at: Point, within: f32) -> Option<Prey> {
        let reach = ships.iter().map(|u| self.reach_of(u) - SURE);
        let reach = reach.fold(f32::MAX, f32::min);
        let theirs = |owner: PlayerId| owner != self.player && !owner.is_neutral();
        let soft = |unit: UnitType| unit == UnitType::FishingBoat || unit.is_land_military();
        let units = self.view.units.iter();
        let units = units
            .filter(|u| theirs(u.owner) && soft(u.unit_type))
            .map(|u| (u.id, u.point(), 0.3, BOAT_WORTH));
        let buildings = self.view.buildings.iter();
        let buildings = buildings
            .filter(|b| theirs(b.owner) && BY_THE_SEA.contains(&b.building_type))
            .map(|b| (b.id, b.point(), b.footprint as f32 / 2., 1.));
        units
            .chain(buildings)
            .filter(|&(_, p, ..)| distance(p, at) <= within)
            .filter_map(|(id, p, half, worth)| {
                let spot = match self.sails_to(at, p) {
                    true => None,
                    false => Some(self.firing_spot(at, p, reach + half)?),
                };
                let prey = Prey {
                    id,
                    at: p,
                    half,
                    spot,
                };
                Some((worth / (distance(at, spot.unwrap_or(p)) + TAKES_AIM), prey))
            })
            .max_by(|(a, p), (b, q)| a.total_cmp(b).then(q.id.cmp(&p.id)))
            .map(|(_, prey)| prey)
    }

    /// Water that ships at `from` can sail to and strike something at `at`
    /// from, if they shoot as far as `reach`: the nearest they find round it.
    fn firing_spot(&self, from: Point, at: Point, reach: f32) -> Option<Point> {
        let round = |out: f32| COMPASS.map(|(dx, dz)| (at.0 + dx * out, at.1 + dz * out));
        [round(reach), round(reach * 0.6)]
            .into_iter()
            .flatten()
            .filter(|&spot| self.sails_to(from, spot))
            .min_by(|&a, &b| distance(from, a).total_cmp(&distance(from, b)))
    }

    /// Those of `ships` who have `prey` within reach strike it, the others
    /// make for the water they can do that from.
    fn strike_at(&mut self, ships: &[&UnitView], prey: &Prey) {
        let Some(spot) = prey.spot else {
            self.set_on(ships, prey.id);
            return;
        };
        let reach = |u: &&UnitView| {
            let far = distance(u.point(), prey.at);
            far <= self.reach_of(u) + prey.half
        };
        let (there, others): (Vec<_>, Vec<_>) = ships.iter().copied().partition(reach);
        self.set_on(&there, prey.id);
        self.sail(&others, spot, false);
    }

    /// Set `ships` on one of a rival's units or buildings.
    fn set_on(&mut self, ships: &[&UnitView], foe: EntityId) {
        let others = ships.iter().filter(|u| u.attacking != Some(foe));
        let others: Vec<EntityId> = others.map(|u| u.id).collect();
        for id in &others {
            self.fleet.bound_for.remove(id);
        }
        self.strike(others, foe);
    }

    /// `ships` make for `to`: whoever has stopped on the way, and whoever was
    /// told to go somewhere else. Those who are shooting at somebody finish
    /// that first, unless they are to `flee`.
    fn sail(&mut self, ships: &[&UnitView], to: Point, flee: bool) {
        let mut told = vec![];
        for ship in ships {
            let far = distance(ship.point(), to);
            // Far off, about there will do: a fleet they join sails on.
            let about_there = |&at: &Tile| distance(middle(at), to) <= far * ABOUT_THERE;
            let heads_for = self.fleet.bound_for.get(&ship.id);
            let on_its_way = ship.moving && heads_for.is_some_and(about_there);
            if !on_its_way && far > ON_STATION && (flee || !ship.in_range) {
                self.fleet.bound_for.insert(ship.id, tile(to));
                told.push(ship.id);
            }
        }
        self.march(told, to);
    }
}

/// The place of the ship with the most others near it, of `ships`.
fn heart(ships: &[&UnitView]) -> Point {
    let company = |u: &UnitView| {
        let near = |v: &&&UnitView| distance(u.point(), v.point()) <= NEAR;
        ships.iter().filter(near).count()
    };
    ships
        .iter()
        .max_by_key(|u| (company(u), std::cmp::Reverse(u.id)))
        .map_or((0., 0.), |u| u.point())
}
