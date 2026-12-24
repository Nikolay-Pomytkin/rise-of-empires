//! Its warships, for the levels that keep any ([`AiProfile::warships`]).
//!
//! Only ships fight on the water: a soldier who rows across strikes nothing,
//! not even back. But he is as fast as a warship, so a few of them sink one
//! or two of a wave, and no wave waits for an escort. What ships decide is
//! who fishes, whose dockyard stands and who can stand near the shore.
//!
//! An opponent keeps a few while its rivals live over the sea, and builds
//! more once it has seen a rival's ([`Turn::build_a_fleet`]). Ships that are
//! near each other act together, and one rule leads every such group
//! ([`Turn::lead`]): it meets a rival's ships if it is worth more than they
//! are ([`Might`]), and else makes for home; it goes along with a landing;
//! and with the sea to itself it goes for a rival's boats, dockyards and
//! whoever stands near the shore. Where a rival's ships are that it couldn't
//! beat, no boat fishes and no dockyard goes up ([`Turn::dangers`]).
//!
//! It knows of a rival's ships what it has seen (`intel.rs`). Where no rival
//! lives over the sea and nobody has a warship, it does nothing at all.
use super::*;
use serde::{Deserialize, Serialize};

type Point = (f32, f32);

const SECOND: u64 = 20;
/// Both kinds of warship.
const SHIPS: [UnitType; 2] = [UnitType::Warship, UnitType::HeavyWarship];

/// Of the places its army has, in percent, those that go to warships while
/// every rival is over the sea; and for a ruler who makes them stronger.
const AT_SEA: u32 = 15;
const AT_SEA_FOR_ADMIRALS: u32 = 25;
/// And at most, against a rival's.
const MOST_AT_SEA: u32 = 40;
/// It wants this many times what the strongest rival has at sea.
const OUTBUILDS: f32 = 1.3;
/// It keeps gold for this many of them in store while it lacks some.
const SHIPS_AHEAD: u32 = 2;
/// It saves up for ships if the gold comes in within this many minutes.
const GOLD_WITHIN: u32 = 3;
/// One heavy warship to this many places of all its ships, once it knows of
/// a rival's dockyard.
const HEAVY_PLACES: u32 = 10;

/// A rival's ship it saw within this time is reckoned with where that was.
const LATELY: u64 = 20 * SECOND;
/// And its boats keep away from there for this long.
const WARY: u64 = 60 * SECOND;
/// Ships this near each other, in tiles, act together, and meet a rival's
/// this near, or get away from them. Boats and dockyards keep as far from
/// those.
const NEAR: f32 = 16.;
/// It takes on ships it is worth this many times as much as, and breaks off
/// a fight once it is worth less than this many times as much.
const TAKES_ON: f32 = 1.2;
const BREAKS_OFF: f32 = 0.6;
/// Ships this near each other, in tiles, are at grips.
const AT_GRIPS: f32 = 8.;
/// It goes to a rival's shores with this many times what the strongest rival
/// it knows of has at sea. With less it takes what comes near.
const RULES_THE_WAVES: f32 = 1.5;
/// It goes along with a landing this far away, in tiles: from further off it
/// would come when everyone is ashore.
const FAR_FOR_A_LANDING: f32 = 100.;

/// A ship with this much of its health or less, in percent, goes home to
/// mend, and whoever is in port stays there until it has this much.
const HURT: u32 = 30;
const MENDED: u32 = 85;
/// A ship this near where it is going, in tiles, is there. It isn't told
/// again when that has moved by less than this part of the way it has left.
const ON_STATION: f32 = 4.;
const ABOUT_THERE: f32 = 0.25;
/// A shot from this much less than its reach, in tiles, is sure to carry.
const SURE: f32 = 0.7;

/// What it would rather have gone than any building of a rival's, that many
/// times: a fishing boat or a soldier, who are quickly sunk; a city, which is
/// whose that brings its town center down; and a dockyard.
const BOAT_WORTH: f32 = 15.;
const SOLDIER_WORTH: f32 = 15.;
const CITY_WORTH: f32 = 10.;
const DOCKYARD_WORTH: f32 = 6.;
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
    SHIPS.contains(&unit)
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
    fn might(&self, unit: UnitType, tier: u8, hit_points: u32, modifiers: &Modifiers) -> Might {
        let defs = &self.rules.data.unit_defs;
        let (Some(def), Some(usual)) = (
            defs.for_tier(unit, tier),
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
        let might = |u: &&UnitView| self.might(u.unit_type, u.tier, u.hit_points, &modifiers);
        ships.iter().map(might).sum()
    }

    /// The same for a ship of either kind in good repair.
    fn might_of_a_new(&self, unit: UnitType, tier: u8, modifiers: &Modifiers) -> Might {
        let def = self.rules.data.unit_defs.for_tier(unit, tier);
        self.might(unit, tier, def.map_or(0, |def| def.hp), modifiers)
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
                might: self.might(u.unit_type, u.tier, u.hit_points, &plain),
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
                might: self.might_of_a_new(s.unit_type, s.tier, &plain),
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

    /// Whether a ship can sail from `from` to `at`: both are on the same sea,
    /// lake or river.
    fn sails_to(&self, from: Point, at: Point) -> bool {
        let water = |p: Point| self.rules.waters.and_then(|waters| waters.at(p.0, p.1));
        water(from).is_some() && water(from) == water(at)
    }

    /// Where its ships lie: off the waterside of its oldest dockyard. They
    /// mend there, inside its borders.
    fn harbour(&self) -> Option<Point> {
        let yard = self
            .own_buildings()
            .find(|b| b.building_type == BuildingType::Dockyard && !b.under_construction)?;
        let map = self.rules.map;
        let (dx, dz) = shared::coast_side(map, yard.footprint, yard.x, yard.z)?.step();
        let out = yard.footprint as f32 / 2. + 2.5;
        let (x, z) = (yard.x + dx as f32 * out, yard.z + dz as f32 * out);
        map.nearest_for(shared::Domain::Sea, x, z, 4)
    }

    /// The places under its population cap that one `unit` takes.
    fn places_of(&self, unit: UnitType) -> u32 {
        let def = self.rules.data.unit_defs.for_type(unit);
        def.map_or(1, |def| def.population)
    }

    /// And those its warships take, those on order among them.
    fn places_at_sea(&self) -> u32 {
        let places = |unit: UnitType| self.count_units(unit) * self.places_of(unit);
        SHIPS.into_iter().map(places).sum()
    }

    /// How many of `unit` an upgrade would make stronger. A warship counts
    /// for the places it takes: one is worth as many soldiers.
    pub(super) fn fielded(&self, unit: UnitType) -> u32 {
        let ship = self.profile.warships > 0 && is_ship(unit);
        self.count_units(unit) * if ship { self.places_of(unit) } else { 1 }
    }

    /// Whether it should have more warships, with `army` places of its army
    /// up: a share of that while its rivals live over the sea, and enough to
    /// beat the strongest fleet it has seen.
    fn lacks_ships(&self, army: u32) -> Lack {
        let overseas = self.rivals_overseas();
        if self.profile.warships == 0
            || !self.has_a_finished(BuildingType::Dockyard)
            || !(overseas || self.knows_of_ships())
        {
            return Lack::Nothing;
        }
        let modifiers = self.modifiers();
        let share = match (overseas, modifiers.strengthens(UnitType::Warship)) {
            (false, _) => 0,
            (true, false) => AT_SEA,
            (true, true) => AT_SEA_FOR_ADMIRALS,
        };
        // On paper: in good repair, with those on order.
        let each = |unit: UnitType| {
            let ship = self.might_of_a_new(unit, modifiers.tier(unit), &modifiers);
            (0..self.count_units(unit)).map(move |_| ship)
        };
        let ours: Might = SHIPS.into_iter().flat_map(each).sum();
        let outbuilt = !ours.beats(self.strongest_rival_fleet(), OUTBUILDS);
        let share = if outbuilt { MOST_AT_SEA } else { share };
        let most = self.profile.warships * self.places_of(UnitType::Warship);
        match self.places_at_sea() < (army * share / (100 - share)).min(most) {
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
        // Against ships the lighter ones, against what stands by the shore
        // a heavy one now and then.
        let heavies = self.count_units(UnitType::HeavyWarship);
        let heavy = lacks != Lack::Outbuilt
            && self.knows_a_dockyard()
            && heavies * HEAVY_PLACES < self.places_at_sea();
        if heavy && self.train(UnitType::HeavyWarship, u32::MAX) {
            return true;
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

    fn knows_a_dockyard(&self) -> bool {
        self.view.buildings.iter().any(|b| {
            b.owner != self.player
                && !b.owner.is_neutral()
                && b.building_type == BuildingType::Dockyard
        })
    }

    /// Where rivals' warships were in the last minute, but for those that
    /// what `ours` says it has there would beat.
    fn unbeaten(&self, ours: impl Fn(Point) -> Might) -> Vec<Point> {
        let foes = self.rival_ships_about(WARY);
        let together = |at: Point| -> Might {
            let near = |foe: &&Foe| distance(foe.at, at) <= NEAR;
            foes.iter().filter(near).map(|foe| foe.might).sum()
        };
        let all = foes.iter().map(|foe| foe.at);
        all.filter(|&at| !ours(at).beats(together(at), TAKES_ON))
            .collect()
    }

    /// Where a boat or a dockyard isn't safe from rivals' warships: too few
    /// of its own are by.
    pub(super) fn dangers(&self) -> Vec<Point> {
        if self.profile.warships == 0 {
            return vec![];
        }
        let ships = self.ships();
        self.unbeaten(|at| {
            let by = |u: &&&UnitView| distance(u.point(), at) <= NEAR;
            self.might_of(&ships.iter().filter(by).copied().collect::<Vec<_>>())
        })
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

    /// Its fishing boats near a rival's warship make for home, or away from
    /// it if it lies off their own dockyard.
    fn call_the_boats_in(&mut self, harbour: Option<Point>) {
        let dangers = self.dangers();
        if dangers.is_empty() {
            return;
        }
        let (me, boats) = (self.player, UnitType::FishingBoat);
        let own = self.view.units.iter().filter(|u| u.owner == me);
        for boat in own.filter(|u| u.unit_type == boats) {
            let far = |foe: &Point| distance(*foe, boat.point());
            let foe = dangers.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
            let foe = foe.filter(|foe| far(foe) <= NEAR);
            let under_way = boat.moving && !boat.fishing;
            if let Some(&foe) = foe.filter(|_| !under_way) {
                let refuge = self.refuge(boat.point(), None, foe, harbour);
                if let Some(at) = refuge.filter(|&at| distance(at, boat.point()) > ON_STATION) {
                    self.march(vec![boat.id], at);
                }
            }
        }
    }

    /// Where whoever is on the water at `at` goes to get away from a rival's
    /// ships at `foe`: to its `harbour`. With them off that, to where it was
    /// `told` to go already, if it gets there before them, or else to the
    /// water round about that is furthest from them.
    fn refuge(
        &self,
        at: Point,
        told: Option<Point>,
        foe: Point,
        harbour: Option<Point>,
    ) -> Option<Point> {
        let home = harbour.filter(|&port| distance(foe, port) > NEAR);
        let far = |p: Point| distance(p, foe);
        let first = |p: &Point| (ON_STATION..far(*p)).contains(&distance(*p, at));
        home.or(told.filter(first)).or_else(|| {
            let round = |out: f32| COMPASS.map(|(dx, dz)| (at.0 + dx * out, at.1 + dz * out));
            [round(NEAR), round(NEAR * 2.)]
                .into_iter()
                .flatten()
                .filter(|p| self.sails_to(at, *p) && first(p))
                .max_by(|&a, &b| far(a).total_cmp(&far(b)))
        })
    }

    /// Give its ships something to do.
    pub(super) fn command_fleet(&mut self, campaign: &Campaign) {
        if self.profile.warships == 0 {
            return;
        }
        let port = self.harbour();
        self.call_the_boats_in(port);
        let foes = self.rival_ships_about(LATELY);
        let ships = self.ships();
        let known = |id: &EntityId, _: &mut Tile| ships.iter().any(|u| u.id == *id);
        self.fleet.bound_for.retain(known);
        let at_home = |u: &UnitView| port.is_some_and(|port| distance(u.point(), port) <= NEAR);
        // Whoever is shot to pieces goes home to mend, unless a rival's ships
        // are off the dockyard.
        let quiet = port.filter(|&at| foes.iter().all(|foe| distance(foe.at, at) > NEAR));
        let limps = |u: &&UnitView| quiet.is_some() && u.health <= HURT && !at_home(u);
        let (hurt, mut rest): (Vec<_>, Vec<_>) = ships.iter().copied().partition(limps);
        if let Some(port) = quiet {
            self.sail(&hurt, port, true);
        }
        // Those who are near each other act together, the largest group first.
        let mut first: Option<Point> = None;
        while !rest.is_empty() {
            let at = heart(&rest);
            let near = |u: &&UnitView| distance(u.point(), at) <= NEAR;
            let (mut group, others): (Vec<_>, Vec<_>) = rest.into_iter().partition(near);
            rest = others;
            if !self.meets_or_flees(&group, at, port, &foes, first.is_none()) {
                // Nobody leaves port before it is whole.
                group.retain(|u| u.health >= MENDED || !at_home(u));
                match first {
                    _ if group.is_empty() => {}
                    // The others join them.
                    Some(first) => self.sail(&group, first, false),
                    None => self.lead(&group, at, port, campaign),
                }
            }
            first = first.or(Some(at));
        }
    }

    /// Have `ships`, which are at `at`, fight a rival's near them, or get
    /// away from those if they are too strong; and if they are the `first`
    /// group, go for a raid. Whether there is anybody to fight or flee from.
    fn meets_or_flees(
        &mut self,
        ships: &[&UnitView],
        at: Point,
        port: Option<Point>,
        foes: &[Foe],
        first: bool,
    ) -> bool {
        let close = |foe: &&Foe| distance(foe.at, at) <= NEAR;
        let raid = || self.raid(at, foes).filter(|_| first);
        let Some(foe) = nearest(foes.iter().filter(close), at).or_else(raid) else {
            return false;
        };
        let with_it = |other: &&Foe| close(other) || distance(other.at, foe.at) <= NEAR;
        let them: Might = foes.iter().filter(with_it).map(|foe| foe.might).sum();
        let grips = |u: &&UnitView| {
            let near = |foe: &Foe| distance(foe.at, u.point()) <= AT_GRIPS;
            foes.iter().any(near)
        };
        let odds = if ships.iter().any(grips) {
            BREAKS_OFF
        } else {
            TAKES_ON
        };
        if self.might_of(ships).beats(them, odds) {
            match foe.id {
                Some(id) => self.set_on(ships, id),
                // Where it was last seen.
                None => self.sail(ships, foe.at, false),
            }
            return true;
        }
        let mut told = ships.iter().filter_map(|u| self.fleet.bound_for.get(&u.id));
        let told = told.next().copied().map(middle);
        if let Some(refuge) = self.refuge(at, told, foe.at, port) {
            self.sail(ships, refuge, true);
        }
        true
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
            .filter(|u| !is_ship(u.unit_type) && u.inside.is_none() && !map.is_land(u.x, u.z))
            .map(UnitView::point);
        let by_the_sea = [BuildingType::Dockyard, BuildingType::TownCenter];
        let towns = self
            .own_buildings()
            .filter(|b| by_the_sea.contains(&b.building_type))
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

    /// Give the largest group of its ships, which is at `at` with nobody
    /// about, something to do.
    fn lead(&mut self, ships: &[&UnitView], at: Point, port: Option<Point>, campaign: &Campaign) {
        let ours = self.might_of(ships);
        let strongest = self.strongest_rival_fleet();
        // Where there are more of a rival's than it could beat it doesn't go.
        let avoids = self.unbeaten(|_| ours);
        // With its army on the way over the sea they go along, and shoot
        // whoever stands where it lands.
        let post = self
            .landing_under_way(campaign)
            .filter(|_| ours.beats(strongest, TAKES_ON))
            .filter(|&post| !in_danger(&avoids, post) && self.sails_to(at, post))
            .filter(|&post| distance(at, post) <= FAR_FOR_A_LANDING);
        let (around, within) = match post {
            Some(post) => (post, NEAR),
            None if ours.beats(strongest, RULES_THE_WAVES) => (at, f32::MAX),
            None => (at, NEAR),
        };
        if distance(at, around) <= NEAR {
            if let Some(prey) = self.prey(ships, at, around, within, &avoids) {
                self.strike_at(ships, &prey);
                return;
            }
        }
        let port = port.filter(|&port| !in_danger(&avoids, port));
        self.sail(ships, post.or(port).unwrap_or(at), false);
    }

    /// The water off where its army goes ashore, while it is on its way there.
    fn landing_under_way(&self, campaign: &Campaign) -> Option<Point> {
        let city = campaign.crosses_to()?;
        let t = self.enemy_cities().find(|t| t.id == city)?;
        self.beach(self.towns().next()?, t).map(|(_, sea)| sea)
    }

    /// How far a ship of its own shoots, in tiles.
    fn reach_of(&self, ship: &UnitView) -> f32 {
        let defs = &self.rules.data.unit_defs;
        let def = defs.for_tier(ship.unit_type, ship.tier);
        def.map_or(0., |def| def.attack_range)
    }

    /// What of its rivals' is most worth the time of `ships` at `at`, within
    /// so many tiles of `around`: boats and soldiers it sees, and buildings
    /// near the shore.
    fn prey(
        &self,
        ships: &[&UnitView],
        at: Point,
        around: Point,
        within: f32,
        avoids: &[Point],
    ) -> Option<Prey> {
        let reach = ships.iter().map(|u| self.reach_of(u) - SURE);
        let (shortest, longest) = (
            reach.clone().fold(f32::MAX, f32::min),
            reach.fold(0., f32::max),
        );
        let theirs = |owner: PlayerId| owner != self.player && !owner.is_neutral();
        let units = self.view.units.iter().filter_map(|u| {
            let worth = match u.unit_type {
                UnitType::FishingBoat => BOAT_WORTH,
                unit if unit.is_land_military() => SOLDIER_WORTH,
                _ => return None,
            };
            let there = theirs(u.owner) && u.inside.is_none();
            there.then(|| (u.id, u.point(), 0.3, worth))
        });
        let buildings = self.view.buildings.iter().filter_map(|b| {
            let worth = match b.building_type {
                BuildingType::Dockyard => DOCKYARD_WORTH,
                BuildingType::TownCenter => CITY_WORTH,
                other if other.is_wall() || self.def(other)?.is_wonder() => return None,
                _ => 1.,
            };
            theirs(b.owner).then(|| (b.id, b.point(), b.footprint as f32 / 2., worth))
        });
        units
            .chain(buildings)
            .filter(|&(_, p, ..)| distance(p, around) <= within && !in_danger(avoids, p))
            .filter_map(|(id, p, half, worth)| {
                // Everyone goes where those with the shortest reach can
                // strike it, or else those with the longest.
                let from = |reach: f32| self.firing_spot(at, p, reach + half);
                let spot = match self.sails_to(at, p) {
                    true => None,
                    false => Some(from(shortest).or_else(|| from(longest))?),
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
