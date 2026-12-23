//! Its warships, for the levels that keep any ([`AiProfile::warships`]).
//!
//! Only ships fight on the water: a soldier who rows across strikes nothing,
//! not even back. So the one with the ships decides who fishes, whose
//! dockyard stands and who gets across. An opponent keeps a few while its
//! rivals live over the sea, and builds more once it has seen a rival's
//! ([`Turn::build_a_fleet`]). They lie off the shore its army lands on, and
//! clear the way there first if it takes that
//! ([`Turn::waits_for_its_ships`]); meet a rival's who come for its boats, its
//! dockyards or its people if there are enough of them, and lie together at
//! home, with the boats called in, if there aren't; and with the sea to
//! themselves go for a rival's boats, dockyards and whoever stands near the
//! shore ([`Turn::command_fleet`]).
//!
//! It knows of a rival's ships what it has seen (`intel.rs`), and weighs both
//! sides alike ([`Might`]). Where no rival lives over the sea and nobody has
//! a warship, it does nothing at all.
use super::*;
use crate::data::UnitDef;
use serde::{Deserialize, Serialize};
use shared::Terrain;
use std::{cell::RefCell, collections::VecDeque, sync::Arc};

type Point = (f32, f32);

const SECOND: u64 = 20;
/// Both kinds of warship.
const SHIPS: [UnitType; 2] = [UnitType::Warship, UnitType::HeavyWarship];

/// Of the places its army has, in percent, those that go to warships while
/// every rival is over the sea; and for a ruler who makes them stronger.
const AT_SEA: u32 = 15;
const AT_SEA_FOR_ADMIRALS: u32 = 25;
/// Never more of them than this, whatever a rival has.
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
/// And its boats keep away from there for this long, in ticks.
const WARY: u64 = 60 * SECOND;
/// This far, in tiles.
const BERTH: f32 = 16.;
/// Ships this near each other, in tiles, fight side by side.
const SIDE_BY_SIDE: f32 = 14.;
/// Rivals' ships this near its own, in tiles, are met or fled from.
const IN_THE_WAY: f32 = 16.;
/// And this near anything of its own, they are a raid. Its ships come for one
/// that is no further than this to sail, in tiles.
const RAIDS_WITHIN: f32 = 18.;
const FAR_FOR_A_RAID: f32 = 150.;
/// It takes on ships it is worth this many times as much as, and breaks off
/// a fight once it is worth less than this many times as much.
const TAKES_ON: f32 = 1.2;
const BREAKS_OFF: f32 = 0.6;
/// Once made up its mind it doesn't change it over a trifle: on the way to a
/// fight this much is enough to go on, and on the way home it takes this much
/// to turn round.
const GOES_ON: f32 = 1.;
const TURNS_ROUND: f32 = 1.7;
/// Ships this near each other, in tiles, are at grips.
const AT_GRIPS: f32 = 8.;
/// It leaves home for a rival's waters with this many times what the
/// strongest rival it knows of has at sea.
const RULES_THE_WAVES: f32 = 1.5;

/// A ship with this much of its health or less, in percent, goes home to
/// mend, and stays there until it has this much.
const HURT: u32 = 30;
const MENDED: u32 = 85;
/// A ship this near its post, in tiles, is there.
const ON_STATION: f32 = 4.;
/// A shot from this much less than its reach, in tiles, is sure to carry.
const SURE: f32 = 0.7;

/// What it would give, in resources, to have a rival's dockyard gone: without
/// one their army stays at home.
const DOCKYARD_WORTH: f32 = 600.;
/// A fishing boat, for what it brings in; and a soldier on the water or near
/// the shore, who can hardly strike back.
const BOAT_WORTH: f32 = 150.;
const SOLDIER_WORTH: f32 = 160.;
/// A warship on its own or with a few others: whatever they went for next is
/// safe from it.
const WARSHIP_WORTH: f32 = 400.;
/// A city: whoever brings its town center down has it, ships too.
const CITY_WORTH: f32 = 2500.;
/// Of what another building cost, the share that counts, in percent.
const BUILDING_SHARE: f32 = 40.;
/// It sails this far for people, in tiles, and to a landing. For a building
/// or a warship it goes round a whole land.
const FAR_FOR_PEOPLE: f32 = 60.;
const FAR_FOR_A_LANDING: f32 = 100.;
/// Tiles to a side of the squares it reckons a voyage by.
const SQUARE: i32 = 8;
/// The chart remembers this many voyages: a fleet asks again and again from
/// about the same place.
const REMEMBERS: usize = 16;
/// Seconds it takes to aim and turn about, on top of sailing and shooting.
const TURNS_ABOUT: f32 = 4.;
/// It leaves what it is at for something worth this many times as much.
const BETTER: f32 = 1.6;
/// Of what it could go for, it looks into this many, the likeliest first.
const LOOKS_INTO: usize = 12;
/// It leaves alone what would cost it this share of its hulls.
const TOO_DEAR: f32 = 0.35;

/// It sails along a rival's shore from one look-out to the next, no longer
/// than this for each, and rests this long after a round that found nothing.
const LOOK_OUT_FOR: u64 = 600 * SECOND;
const RESTS: u64 = 90 * SECOND;
/// How far from a city the shore it looks at may be, in tiles.
const SHORE_WITHIN: i32 = 44;

/// Soldiers go ashore this far from the water, in tiles, out of reach of a
/// warship, and everyone of a wave has dry land to stand on there.
const ASHORE: f32 = 6.;
/// Ships this near the way across, in tiles, will meet whoever rows there.
const ON_THE_WAY: f32 = 14.;
/// A wave rows past ships that would sink this share of it, in percent.
const PUTS_UP_WITH: f32 = 25.;
/// Seconds a ship has rowers in reach as they come past, who are as fast as
/// it is: past three of them at most one is lost of a wave that lands
/// inland, past eight one or two.
const WITHIN_REACH: f32 = 4.;

/// The eight directions it looks for a shore in, from a city.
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

/// How far `at` is from the straight way from `a` to `b`.
fn off_the_way(at: Point, a: Point, b: Point) -> f32 {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dz * dz;
    if len < 1. {
        return distance(at, a);
    }
    let along = (((at.0 - a.0) * dx + (at.1 - a.1) * dz) / len).clamp(0., 1.);
    distance(at, (a.0 + dx * along, a.1 + dz * along))
}

/// The water of a map, worked out from the map alone.
pub struct Waters {
    /// Which sea, lake or river each tile of water is on.
    seas: LandRegions,
    half: i32,
    /// How many steps inland each tile is, row by row: none for water, and a
    /// step to a corner is one too.
    inland: Vec<u8>,
    /// The chart: the water in squares of [`SQUARE`] tiles, and with land
    /// across one in pieces that hang together. For each tile the piece it is
    /// in, 0 for land.
    pieces: Vec<u16>,
    /// For each piece those beside it, with the tiles from the middle of the
    /// one to the middle of the other.
    beside: Vec<Vec<(u16, u16)>>,
    /// The first piece of each square, row by row, and squares to a row.
    first: Vec<u16>,
    squares: i32,
    /// The last voyages worked out: from which piece, and the tiles to each.
    /// They are the same whenever they are worked out, so this is no part of
    /// the state.
    voyages: RefCell<VecDeque<(u16, Arc<[u16]>)>>,
}

impl Waters {
    pub(super) fn of(map: &GameMap) -> Self {
        // The tiles before one, going row by row.
        const BEFORE: [(i32, i32); 4] = [(-1, 0), (-1, -1), (0, -1), (1, -1)];
        let half = map.half();
        let side = (2 * half + 1) as usize;
        let tiles: Vec<(i32, i32)> = (-half..=half)
            .flat_map(|z| (-half..=half).map(move |x| (x, z)))
            .collect();
        let far = |&(x, z): &(i32, i32)| match map.terrain(x, z) {
            Terrain::Land => u8::MAX,
            Terrain::Water => 0,
        };
        let mut inland: Vec<u8> = tiles.iter().map(far).collect();
        let index = |x: i32, z: i32| (z + half) as usize * side + (x + half) as usize;
        // A step further in than the nearest of those beside it: from the
        // first tile to the last, and back.
        let mut step = |&(x, z): &(i32, i32), way: i32| {
            for (dx, dz) in BEFORE {
                let (nx, nz) = (x + dx * way, z + dz * way);
                if nx.abs() <= half && nz.abs() <= half {
                    let beside = inland[index(nx, nz)].saturating_add(1);
                    let here = &mut inland[index(x, z)];
                    *here = beside.min(*here);
                }
            }
        };
        tiles.iter().for_each(|tile| step(tile, 1));
        tiles.iter().rev().for_each(|tile| step(tile, -1));
        let mut waters = Self {
            seas: map.water_regions(),
            half,
            inland,
            pieces: vec![0; side * side],
            beside: vec![vec![]],
            first: vec![],
            squares: 2 * half / SQUARE + 1,
            voyages: RefCell::default(),
        };
        waters.draw_the_chart();
        waters
    }

    /// The tile at `x`, `z` in the lists that have one entry for each.
    fn index(&self, x: i32, z: i32) -> Option<usize> {
        let half = self.half;
        let on_map = x.abs() <= half && z.abs() <= half;
        on_map.then(|| ((z + half) * (2 * half + 1) + x + half) as usize)
    }

    fn draw_the_chart(&mut self) {
        // The water of each square, piece by piece.
        let mut middles: Vec<Point> = vec![(0., 0.)];
        let mut next = vec![];
        for square in 0..self.squares * self.squares {
            self.first.push(middles.len() as u16);
            let x0 = square % self.squares * SQUARE - self.half;
            let z0 = square / self.squares * SQUARE - self.half;
            let here =
                |x: i32, z: i32| (x0..x0 + SQUARE).contains(&x) && (z0..z0 + SQUARE).contains(&z);
            for tile in 0..SQUARE * SQUARE {
                next.push((x0 + tile % SQUARE, z0 + tile / SQUARE));
                let (mut tiles, mut sum) = (0., (0., 0.));
                while let Some((x, z)) = next.pop() {
                    let Some(i) = self.index(x, z).filter(|_| here(x, z)) else {
                        continue;
                    };
                    if self.inland[i] == 0 && self.pieces[i] == 0 {
                        self.pieces[i] = middles.len() as u16;
                        tiles += 1.;
                        sum = (sum.0 + x as f32, sum.1 + z as f32);
                        next.extend([(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)]);
                    }
                }
                if tiles > 0. {
                    middles.push((sum.0 / tiles, sum.1 / tiles));
                }
            }
        }
        self.first.push(middles.len() as u16);
        // Two pieces are beside each other where their tiles are, at the edge
        // of a square, and over a corner if there is nothing but water round
        // it.
        self.beside.resize(middles.len(), vec![]);
        let side = -self.half..=self.half;
        let edge = |c: i32| (c + self.half) % SQUARE == SQUARE - 1;
        for (x, z) in side
            .clone()
            .flat_map(|z| side.clone().map(move |x| (x, z)))
            .filter(|&(x, z)| edge(x) || edge(z))
        {
            let piece = |x, z| self.index(x, z).map_or(0, |i| self.pieces[i]);
            let [a, b, c, d] = [
                piece(x, z),
                piece(x + 1, z),
                piece(x, z + 1),
                piece(x + 1, z + 1),
            ];
            let open = [a, b, c, d].iter().all(|&piece| piece != 0);
            let over = [(a, d), (b, c)].into_iter().filter(|_| open);
            for (p, q) in [(a, b), (a, c)].into_iter().chain(over) {
                let known = |(other, _): &(u16, u16)| *other == q;
                if p == 0 || q == 0 || p == q || self.beside[p as usize].iter().any(known) {
                    continue;
                }
                let far = distance(middles[p as usize], middles[q as usize]);
                let far = far.round().max(1.) as u16;
                self.beside[p as usize].push((q, far));
                self.beside[q as usize].push((p, far));
            }
        }
    }

    /// The square `at` is in, or the nearest to it off the map.
    fn square(&self, at: Point) -> (i32, i32) {
        let along = |c: f32| {
            let c = ((c + 0.5).floor() as i32).clamp(-self.half, self.half);
            (c + self.half) / SQUARE
        };
        (along(at.0), along(at.1))
    }

    /// The piece of water `at` is in.
    fn piece(&self, at: Point) -> Option<u16> {
        let (x, z) = ((at.0 + 0.5).floor() as i32, (at.1 + 0.5).floor() as i32);
        let piece = self.pieces[self.index(x, z)?];
        (piece != 0).then_some(piece)
    }

    /// How far ships at `from` have to sail to wherever they can get.
    pub(super) fn voyage(&self, from: Point) -> Voyage<'_> {
        let start = self.piece(from);
        let far = match start {
            Some(start) => self.tiles_from(start),
            None => vec![u16::MAX; self.beside.len()].into(),
        };
        Voyage {
            waters: self,
            from,
            far,
        }
    }

    /// Tiles from piece `start` to every other.
    fn tiles_from(&self, start: u16) -> Arc<[u16]> {
        let mut voyages = self.voyages.borrow_mut();
        if let Some((_, far)) = voyages.iter().find(|(from, _)| *from == start) {
            return far.clone();
        }
        let mut far = vec![u16::MAX; self.beside.len()];
        far[start as usize] = 0;
        let mut next = VecDeque::from([start]);
        while let Some(here) = next.pop_front() {
            for &(there, tiles) in &self.beside[here as usize] {
                let sails = far[here as usize].saturating_add(tiles);
                if sails < far[there as usize] {
                    far[there as usize] = sails;
                    next.push_back(there);
                }
            }
        }
        let far: Arc<[u16]> = far.into();
        voyages.truncate(REMEMBERS - 1);
        voyages.push_front((start, far.clone()));
        far
    }

    /// Whether a ship can sail from `a` to `b`.
    pub(super) fn join(&self, a: Point, b: Point) -> bool {
        let sea = self.seas.at(a.0, a.1);
        sea.is_some() && sea == self.seas.at(b.0, b.1)
    }

    /// `at` is no nearer to the water than this, in tiles.
    pub(super) fn inland(&self, at: Point) -> f32 {
        let (x, z) = ((at.0 + 0.5).floor() as i32, (at.1 + 0.5).floor() as i32);
        let steps = self.index(x, z).map_or(0, |i| self.inland[i]);
        (f32::from(steps) - 1.).max(0.)
    }
}

/// How far it is from one place on the water to others for a ship, round
/// whatever land is between: by the pieces of the chart, so not to the tile.
pub(super) struct Voyage<'w> {
    waters: &'w Waters,
    from: Point,
    /// Tiles to each piece, `u16::MAX` where no ship gets to.
    far: Arc<[u16]>,
}

impl Voyage<'_> {
    /// Tiles to the water at `at`. `None` if no ship gets there.
    pub(super) fn to(&self, at: Point) -> Option<f32> {
        let far = self.far[self.waters.piece(at)? as usize];
        let straight = distance(self.from, at);
        (far < u16::MAX).then(|| straight.max(f32::from(far) - SQUARE as f32))
    }

    /// Tiles to the nearest water within `reach` of `at`, or less. `None` if
    /// there is none a ship gets to.
    fn toward(&self, at: Point, reach: f32) -> Option<f32> {
        let waters = self.waters;
        let (x0, z0) = waters.square((at.0 - reach, at.1 - reach));
        let (x1, z1) = waters.square((at.0 + reach, at.1 + reach));
        // Those of the squares of a row follow one another.
        let row = |z: i32| {
            let first = |x: i32| waters.first[(z * waters.squares + x) as usize] as usize;
            self.far[first(x0)..first(x1 + 1)].iter().min().copied()
        };
        let least = (z0..=z1).filter_map(row).min()?;
        let straight = (distance(self.from, at) - reach).max(0.);
        (least < u16::MAX).then(|| straight.max(f32::from(least) - 1.5 * SQUARE as f32))
    }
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

    fn times(self, count: u32) -> Self {
        Self {
            stands: self.stands * count as f32,
            strikes: self.strikes * count as f32,
        }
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
    /// How long ago that was, in ticks. `None` if it has gone from there
    /// since, who knows where.
    news: Option<u64>,
    might: Might,
}

/// The share of `wave`, in percent, that `foes` would sink on its way past
/// them.
fn toll(foes: Might, wave: &[&UnitView]) -> f32 {
    let stands: f32 = wave.iter().map(|u| u.hit_points as f32).sum();
    100. * foes.strikes * SECOND as f32 * WITHIN_REACH / stands.max(1.)
}

/// Whether `at` is too near one of the `dangers` for boats and dockyards.
pub(super) fn in_danger(dangers: &[Point], at: Point) -> bool {
    dangers.iter().any(|&danger| distance(danger, at) <= BERTH)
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

/// The one of `foes` nearest to `at`.
fn nearest<'f>(foes: impl Iterator<Item = &'f Foe>, at: Point) -> Option<Foe> {
    foes.min_by(|a, b| {
        distance(a.at, at)
            .total_cmp(&distance(b.at, at))
            .then(a.id.cmp(&b.id))
    })
    .copied()
}

/// Something of a rival's its ships may go for.
#[derive(Clone, Copy, Debug)]
struct Prey {
    id: EntityId,
    at: Point,
    /// From its middle to its edge, in tiles.
    half: f32,
    /// Whether it is on the water they sail, or on the shore.
    afloat: bool,
    /// Whether it is a building.
    wall: bool,
    /// What it would give, in resources, to have it gone.
    worth: f32,
    /// Its hit points.
    stands: f32,
}

impl Prey {
    /// What it is worth a second of the time of ships `far` tiles from it,
    /// that take so many hit points a second and sail at `pace`.
    fn a_second(&self, far: f32, shoots: f32, pace: f32) -> f32 {
        let seconds = far.max(0.) / pace + self.stands / shoots.max(0.01) + TURNS_ABOUT;
        self.worth / seconds
    }
}

/// What ships of one kind do to a person and to a building in a second, and
/// from how far.
struct Gun {
    reach: f32,
    person: f32,
    building: f32,
}

impl Gun {
    fn at(&self, wall: bool) -> f32 {
        if wall {
            self.building
        } else {
            self.person
        }
    }
}

struct Guns {
    each: BTreeMap<UnitType, Gun>,
    /// Hit points of all the ships.
    hulls: f32,
    /// How fast the slowest of them sails, in tiles a second.
    pace: f32,
}

/// What its ships are doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Errand {
    /// Lie at a place.
    Lie(Tile),
    /// Get to a place without a fight.
    Flee(Tile),
    /// Fight a rival's warships, this one first.
    Fight(EntityId),
    /// Strike something else of a rival's.
    Strike(EntityId),
    /// Look for something to strike, off a rival's shore.
    LookOut(Tile),
}

/// Where a wave goes ashore.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Landing {
    /// The city it goes for.
    city: EntityId,
    /// Where it gathers, and the water off it, where its ships lie.
    land: Tile,
    sea: Tile,
    /// When a wave last asked for the way there.
    asked: u64,
}

/// What it keeps about its ships from one decision to the next.
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Fleet {
    errand: Option<Errand>,
    /// Since when.
    since: u64,
    /// The ships told to go after whatever they see. The others strike only
    /// what comes within their reach.
    bold: BTreeSet<EntityId>,
    /// Those that went home to mend.
    mending: BTreeSet<EntityId>,
    landing: Option<Landing>,
    /// Look-outs it has been to since it last went looking.
    rounds: u32,
    /// It doesn't go looking again before this.
    rests_until: u64,
}

impl Fleet {
    /// `None` while there is nothing to it, so that a match without ships
    /// hashes as it did before there were any.
    pub(super) fn fingerprint(&self) -> Option<u64> {
        if *self == Self::default() {
            return None;
        }
        let mut h = shared::StateHasher::new();
        let tile = |h: &mut shared::StateHasher, (x, z): Tile| {
            h.i32(i32::from(x));
            h.i32(i32::from(z));
        };
        match self.errand {
            None => h.u8(0),
            Some(Errand::Lie(at)) => {
                h.u8(1);
                tile(&mut h, at);
            }
            Some(Errand::Flee(at)) => {
                h.u8(2);
                tile(&mut h, at);
            }
            Some(Errand::Strike(at)) => {
                h.u8(3);
                h.u64(at.0);
            }
            Some(Errand::LookOut(at)) => {
                h.u8(4);
                tile(&mut h, at);
            }
            Some(Errand::Fight(at)) => {
                h.u8(5);
                h.u64(at.0);
            }
        }
        h.u64(self.since);
        for ships in [&self.bold, &self.mending] {
            h.len(ships.len());
            for ship in ships {
                h.u64(ship.0);
            }
        }
        h.bool(self.landing.is_some());
        if let Some(landing) = &self.landing {
            h.u64(landing.city.0);
            tile(&mut h, landing.land);
            tile(&mut h, landing.sea);
            h.u64(landing.asked);
        }
        h.u32(self.rounds);
        h.u64(self.rests_until);
        Some(h.finish())
    }
}

impl<'a> Turn<'a> {
    /// Its warships, in id order.
    fn ships(&self) -> Vec<&'a UnitView> {
        self.view
            .units
            .iter()
            .filter(|u| u.owner == self.player && is_ship(u.unit_type))
            .collect()
    }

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
        ships
            .iter()
            .map(|u| self.might(u.unit_type, u.tier, u.hit_points, &modifiers))
            .sum()
    }

    /// Its rivals' warships that it knows of: those in sight, and those it
    /// has seen in the last few minutes.
    fn rival_ships(&self) -> Vec<Foe> {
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
                news: Some(0),
                might: self.might(u.unit_type, u.tier, u.hit_points, &plain),
            });
        let gone = self
            .view
            .remembered
            .iter()
            .filter(|s| is_ship(s.unit_type))
            .map(|s| {
                let whole = self.rules.data.unit_defs.for_tier(s.unit_type, s.tier);
                Foe {
                    owner: s.owner,
                    id: None,
                    at: s.point(),
                    news: s.there.then(|| s.age(self.now)),
                    might: self.might(s.unit_type, s.tier, whole.map_or(0, |d| d.hp), &plain),
                }
            });
        in_sight.chain(gone).collect()
    }

    /// Those it knows the whereabouts of: seen there in the last `ticks`,
    /// and not gone from there since.
    fn rival_ships_about(&self, ticks: u64) -> Vec<Foe> {
        let mut ships = self.rival_ships();
        ships.retain(|foe| foe.news.is_some_and(|age| age <= ticks));
        ships
    }

    /// The strongest fleet a rival has, of what it has seen in the last few
    /// minutes.
    fn strongest_rival_fleet(&self) -> Might {
        let mut fleets: BTreeMap<PlayerId, Might> = BTreeMap::new();
        for foe in self.rival_ships() {
            let fleet = fleets.entry(foe.owner).or_default();
            *fleet = [*fleet, foe.might].into_iter().sum();
        }
        fleets
            .into_values()
            .max_by(|a, b| a.worth().total_cmp(&b.worth()))
            .unwrap_or_default()
    }

    /// Whether `at` is on the same water as `from`: a ship can't leave a sea
    /// for a lake.
    fn sails_to(&self, from: Point, at: Point) -> bool {
        !self.rules.map.is_land(at.0, at.1)
            && self.rules.map.on_map(at.0, at.1)
            && (self.rules.waters).is_none_or(|waters| waters.join(from, at))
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

    /// Whether it has seen a rival's warship in the last few minutes.
    pub(super) fn knows_of_ships(&self) -> bool {
        !self.rival_ships().is_empty()
    }

    /// Whether it has a use for warships: every rival is over the sea, or a
    /// rival has some.
    fn has_a_use_for_ships(&self) -> bool {
        self.rivals_overseas() || self.knows_of_ships()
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

    /// What a `unit` it orders now will be worth.
    fn a_new(&self, unit: UnitType, modifiers: &Modifiers) -> Might {
        let tier = modifiers.tier(unit);
        let def = self.rules.data.unit_defs.for_tier(unit, tier);
        def.map_or(Might::default(), |def| {
            self.might(unit, tier, def.hp, modifiers)
        })
    }

    /// What its warships are worth in good repair, with those on order.
    fn on_paper(&self, modifiers: &Modifiers) -> Might {
        let all = |unit: UnitType| self.a_new(unit, modifiers).times(self.count_units(unit));
        SHIPS.into_iter().map(all).sum()
    }

    /// Whether it should have more warships, with `army` places of its army
    /// up: a share of that while its rivals live over the sea, and enough to
    /// beat the strongest fleet it has seen. If it can't have that many it
    /// wants none: they would be no use but to hide.
    fn lacks_ships(&self, army: u32) -> Lack {
        if self.profile.warships == 0
            || !self.has_a_finished(BuildingType::Dockyard)
            || !self.has_a_use_for_ships()
        {
            return Lack::Nothing;
        }
        let modifiers = self.modifiers();
        // Whether its ruler makes warships stronger.
        let stronger = |bonus: &BTreeMap<UnitType, u32>| bonus.contains_key(&UnitType::Warship);
        let admiral = stronger(&modifiers.attack_percent)
            || stronger(&modifiers.armor_bonus)
            || stronger(&modifiers.speed_percent);
        let share = match (self.rivals_overseas(), admiral) {
            (false, _) => 0,
            (true, false) => AT_SEA,
            (true, true) => AT_SEA_FOR_ADMIRALS,
        };
        let each = self.places_of(UnitType::Warship);
        let most = self.profile.warships * each;
        let of_all = |share: u32| (army * share / (100 - share)).min(most);
        let (have, ours) = (self.places_at_sea(), self.on_paper(&modifiers));
        let strongest = self.strongest_rival_fleet();
        if ours.beats(strongest, OUTBUILDS) {
            return if have < of_all(share) {
                Lack::Ships
            } else {
                Lack::Nothing
            };
        }
        let more = of_all(MOST_AT_SEA).saturating_sub(have) / each;
        let one = self.a_new(UnitType::Warship, &modifiers);
        let all: Might = [ours, one.times(more)].into_iter().sum();
        if all.beats(strongest, OUTBUILDS) {
            Lack::Outbuilt
        } else {
            Lack::Nothing
        }
    }

    /// Gold it likes to have in store for its next warships while it lacks
    /// some. In the first ages nothing else it buys costs any.
    pub(super) fn gold_for_ships(&self) -> u32 {
        let lacks = self.lacks_ships(self.army_size());
        if lacks == Lack::Nothing {
            return 0;
        }
        let price = self.price_of(UnitType::Warship);
        let ahead = price.map_or(0, |cost| cost.gold) * SHIPS_AHEAD;
        let at_once = self.price_at_once().map_or(0, |cost| cost.gold);
        ahead.max(at_once)
    }

    /// What it has to pay for ships against a fleet it couldn't beat, while
    /// it lacks the gold.
    pub(super) fn unpaid_ships(&self) -> Option<ResourceBundle> {
        if self.lacks_ships(self.army_size()) != Lack::Outbuilt {
            return None;
        }
        self.price_at_once()
            .filter(|cost| cost.gold > self.budget.gold)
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
        let Some(mut cost) = self.price_at_once() else {
            return false;
        };
        if self.budget.can_afford(&cost) && self.train(UnitType::Warship, u32::MAX) {
            return true;
        }
        if lacks == Lack::Outbuilt {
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
                let gold = cost.gold;
                cost = ResourceBundle::ZERO;
                cost.gold = gold;
            }
            self.set_aside(cost);
        }
        false
    }

    /// The price of the warships it takes at once ([`Self::at_once`]), or of
    /// as many of them as its stores hold the price of.
    fn price_at_once(&self) -> Option<ResourceBundle> {
        let (at_once, each) = (self.at_once()?, self.price_of(UnitType::Warship)?);
        let mut cost = each;
        for _ in 1..at_once {
            let mut more = cost;
            more.add(&each);
            if self.fits(&more) {
                cost = more;
            }
        }
        Some(cost)
    }

    /// How many more warships it takes before one of them can leave port: one,
    /// or with a rival's off its dockyard as many as beat them together with
    /// those it has. One after another, they would be sunk as they came out.
    /// `None` if it can't have that many.
    fn at_once(&self) -> Option<u32> {
        let port = self.harbour()?;
        let modifiers = self.modifiers();
        let one = self.a_new(UnitType::Warship, &modifiers);
        let off_port: Might = self
            .rival_ships_about(LATELY)
            .iter()
            .filter(|foe| distance(foe.at, port) <= IN_THE_WAY)
            .map(|foe| foe.might)
            .sum();
        let ours = self.on_paper(&modifiers);
        (1..=self.profile.warships).find(|&more| {
            let all: Might = [ours, one.times(more)].into_iter().sum();
            all.beats(off_port, TAKES_ON)
        })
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
            let near = |foe: &&Foe| distance(foe.at, at) <= SIDE_BY_SIDE;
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
        if self.rival_ships_about(WARY).is_empty() {
            return vec![];
        }
        let modifiers = self.modifiers();
        let worth = |u: &UnitView| self.might(u.unit_type, u.tier, u.hit_points, &modifiers);
        let ships = self.ships().into_iter().map(|u| (u.point(), worth(u)));
        let ships: Vec<(Point, Might)> = ships.collect();
        self.unbeaten(|at| {
            let by = ships
                .iter()
                .filter(|(ship, _)| distance(*ship, at) <= SIDE_BY_SIDE);
            by.map(|(_, might)| *might).sum()
        })
    }

    /// Whether one of the `dangers` lies off its port: no boat gets out.
    pub(super) fn shut_in(&self, dangers: &[Point]) -> bool {
        let port = self.harbour().filter(|_| !dangers.is_empty());
        port.is_some_and(|port| in_danger(dangers, port))
    }

    /// Its fishing boats near a rival's warship make for home, or away from
    /// it if it lies off their own dockyard.
    fn call_the_boats_in(&mut self, harbour: Option<Point>) {
        let dangers = self.dangers();
        if dangers.is_empty() {
            return;
        }
        let boats: Vec<&UnitView> = self
            .view
            .units
            .iter()
            .filter(|u| u.owner == self.player && u.unit_type == UnitType::FishingBoat)
            .collect();
        for boat in boats {
            let near = dangers
                .iter()
                .map(|&at| (distance(at, boat.point()), at))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, foe)) = near.filter(|(far, _)| *far <= BERTH) else {
                continue;
            };
            if boat.moving && !boat.fishing {
                continue; // On its way already.
            }
            let refuge = self.refuge(boat.point(), foe, harbour);
            if let Some(at) = refuge.filter(|&at| distance(at, boat.point()) > ON_STATION) {
                self.march(vec![boat.id], at);
            }
        }
    }

    /// Where whoever is on the water at `at` goes to get away from a rival's
    /// ships at `foe`: to its `harbour`, or, with them off that, to the
    /// water round about that is furthest from them.
    fn refuge(&self, at: Point, foe: Point, harbour: Option<Point>) -> Option<Point> {
        let home = harbour.filter(|&port| distance(foe, port) > BERTH);
        home.or_else(|| {
            let far = |p: Point| distance(p, foe);
            let round = |out: f32| COMPASS.map(|(dx, dz)| (at.0 + dx * out, at.1 + dz * out));
            [round(BERTH), round(BERTH * 1.5)]
                .into_iter()
                .flatten()
                .filter(|&p| self.sails_to(at, p) && far(p) > far(at))
                .max_by(|&a, &b| far(a).total_cmp(&far(b)))
        })
    }

    /// The ship with the most others side by side with it, of `ships`.
    fn heart(&self, ships: &[&UnitView]) -> Point {
        let company = |u: &UnitView| {
            let near = |v: &&&UnitView| distance(u.point(), v.point()) <= SIDE_BY_SIDE;
            ships.iter().filter(near).count()
        };
        ships
            .iter()
            .max_by_key(|u| (company(u), std::cmp::Reverse(u.id)))
            .map_or((0., 0.), |u| u.point())
    }

    /// Give its ships something to do.
    pub(super) fn command_fleet(&mut self, campaign: &Campaign) {
        if self.profile.warships == 0 {
            return;
        }
        // A landing nobody asked for lately, and nobody is on the way to, is
        // over.
        let crossing = campaign.crosses_to();
        let now = self.now;
        self.fleet
            .landing
            .take_if(|l| crossing != Some(l.city) && now > l.asked + 10 * SECOND);
        let ships = self.ships();
        let foes = self.rival_ships_about(LATELY);
        let harbour = self.harbour();
        self.call_the_boats_in(harbour);
        if ships.is_empty() {
            let landing = self.fleet.landing;
            self.fleet = Fleet {
                landing,
                ..Fleet::default()
            };
            return;
        }
        let known = |id: &EntityId| ships.iter().any(|u| u.id == *id);
        self.fleet.bold.retain(known);
        let mended = |id: &EntityId| !ships.iter().any(|u| u.id == *id && u.health < MENDED);
        self.fleet.mending.retain(|id| !mended(id));
        for ship in ships.iter().filter(|u| u.health <= HURT) {
            self.fleet.mending.insert(ship.id);
        }
        // Nobody mends with a rival's ships off the dockyard.
        let quiet = harbour.filter(|&at| foes.iter().all(|foe| distance(foe.at, at) > BERTH));
        let (hurt, fit): (Vec<_>, Vec<_>) = ships
            .iter()
            .copied()
            .partition(|u| quiet.is_some() && self.fleet.mending.contains(&u.id));
        if let Some(port) = quiet {
            self.send_home(&hurt, port);
        }
        if fit.is_empty() {
            self.fleet.errand = None;
            return;
        }
        let Some(waters) = self.rules.waters else {
            return;
        };
        let heart = self.heart(&fit);
        let voyage = waters.voyage(heart);
        let foes: Vec<Foe> = foes
            .into_iter()
            .filter(|foe| voyage.to(foe.at).is_some())
            .collect();
        let (here, behind): (Vec<_>, Vec<_>) = fit
            .iter()
            .copied()
            .partition(|u| distance(u.point(), heart) <= SIDE_BY_SIDE);
        // Everything is judged by the ships that are together here: those on
        // their way to them would come too late.
        let (ours, strongest) = (self.might_of(&here), self.strongest_rival_fleet());
        self.lead_the_rest(behind, heart, harbour, &foes, strongest);

        // Somebody in its way, or else at what is its own.
        let close = |foe: &&Foe| distance(foe.at, heart) <= IN_THE_WAY;
        let met = nearest(foes.iter().filter(close), heart);
        if let Some(foe) = met.or_else(|| self.raid(&voyage, &foes)) {
            let with_it = |other: &&Foe| close(other) || distance(other.at, foe.at) <= SIDE_BY_SIDE;
            let them: Vec<Foe> = foes.iter().filter(with_it).copied().collect();
            let might: Might = them.iter().map(|foe| foe.might).sum();
            if ours.beats(might, self.odds_for(&here, heart, &them)) {
                self.fight(&here, heart, &them);
            } else {
                self.flee(&here, heart, &them, harbour);
            }
            return;
        }
        // Where there are more of a rival's than it could beat it doesn't go,
        // and whoever runs from them doesn't turn round half way.
        let avoids = self.unbeaten(|_| ours);
        if let Some(to) = self.runs_to(heart).filter(|_| !avoids.is_empty()) {
            self.run(&here, to);
            return;
        }
        let port = harbour.filter(|&at| !in_danger(&avoids, at));
        // The way its army goes, if they are there in time and nobody is
        // about whom they couldn't meet there.
        let landing = self.fleet.landing.map(|landing| middle(landing.sea));
        let landing = landing.filter(|&post| {
            ours.beats(strongest, TAKES_ON)
                && !in_danger(&avoids, post)
                && (voyage.to(post)).is_some_and(|far| far <= FAR_FOR_A_LANDING)
        });
        if let Some(post) = landing {
            // Whoever is within reach of there, and no further.
            let near = (IN_THE_WAY, IN_THE_WAY);
            let there = distance(heart, post) <= IN_THE_WAY;
            let prey = there.then(|| self.prey(&here, &voyage, post, near, &avoids));
            match prey.flatten() {
                Some(prey) => self.strike_at(&here, &voyage, prey),
                None => self.lie(&here, post),
            }
            return;
        }
        // Whatever of a rival's it can get at: far from home only with nobody
        // about who could stop it.
        let rules = ours.beats(strongest, RULES_THE_WAVES);
        let within = if rules {
            (FAR_FOR_PEOPLE, f32::MAX)
        } else {
            (FAR_FOR_PEOPLE / 2., 0.)
        };
        if let Some(prey) = self.prey(&here, &voyage, heart, within, &avoids) {
            self.strike_at(&here, &voyage, prey);
        } else if !(rules && self.look_for_prey(&here, &voyage, &avoids)) {
            self.lie(&here, port.unwrap_or(heart));
        }
    }

    /// Where its ships at `heart` are running to, until they are there.
    fn runs_to(&self, heart: Point) -> Option<Point> {
        match self.fleet.errand {
            Some(Errand::Flee(to)) => Some(middle(to)),
            _ => None,
        }
        .filter(|&to| distance(heart, to) > ON_STATION * 1.5)
    }

    /// How many times what `them` are worth its `ships`, which are at
    /// `heart`, must be to fight them.
    fn odds_for(&self, ships: &[&UnitView], heart: Point, them: &[Foe]) -> f32 {
        let at_grips = |u: &&UnitView| {
            let near = |foe: &Foe| distance(foe.at, u.point()) <= AT_GRIPS;
            them.iter().any(near)
        };
        match self.fleet.errand {
            Some(Errand::Fight(_)) if ships.iter().any(at_grips) => BREAKS_OFF,
            Some(Errand::Fight(_)) => GOES_ON,
            _ if self.runs_to(heart).is_some() => TURNS_ROUND,
            _ => TAKES_ON,
        }
    }

    /// Tell those of `ships` who don't know yet whether to go after whatever
    /// they see.
    fn embolden(&mut self, ships: &[&UnitView], bold: bool) {
        let entities: Vec<EntityId> = ships
            .iter()
            .map(|u| u.id)
            .filter(|id| self.fleet.bold.contains(id) != bold)
            .collect();
        if entities.is_empty() {
            return;
        }
        for id in &entities {
            if bold {
                self.fleet.bold.insert(*id);
            } else {
                self.fleet.bold.remove(id);
            }
        }
        let stance = if bold {
            shared::Stance::Aggressive
        } else {
            shared::Stance::Defensive
        };
        self.commands
            .push(GameCommand::SetStance { entities, stance });
    }

    /// Take on an errand. Whether it is another than before.
    fn begins(&mut self, errand: Errand) -> bool {
        if self.fleet.errand == Some(errand) {
            return false;
        }
        self.fleet.errand = Some(errand);
        self.fleet.since = self.now;
        true
    }

    /// Those that can't fight on make for home, one by one.
    fn send_home(&mut self, hurt: &[&UnitView], port: Point) {
        self.embolden(hurt, false);
        let away: Vec<EntityId> = hurt
            .iter()
            .filter(|u| distance(u.point(), port) > ON_STATION && (!u.moving || u.engaged))
            .map(|u| u.id)
            .collect();
        self.march(away, port);
    }

    /// The ships that aren't with the others: left behind, or just built. Each
    /// group of them meets whoever comes near it, or gets away. Else it joins
    /// the others if they are near. On a longer way one ship after another
    /// would be sunk, so it waits in port until there are enough to meet the
    /// `strongest` fleet it knows of on their own.
    fn lead_the_rest(
        &mut self,
        mut rest: Vec<&'a UnitView>,
        heart: Point,
        harbour: Option<Point>,
        foes: &[Foe],
        strongest: Might,
    ) {
        let port = harbour.unwrap_or(heart);
        let clear = |foe: &Foe| off_the_way(foe.at, port, heart) > IN_THE_WAY;
        let clear = foes.iter().all(clear);
        // The others may be under way: then to where they are going.
        let bound_for = match self.fleet.errand {
            Some(Errand::Lie(at) | Errand::LookOut(at) | Errand::Flee(at)) => middle(at),
            _ => heart,
        };
        while let Some(at) = rest.first().map(|u| u.point()) {
            let with_it = |u: &&UnitView| distance(u.point(), at) <= SIDE_BY_SIDE;
            let (group, others): (Vec<&UnitView>, Vec<&UnitView>) =
                rest.into_iter().partition(with_it);
            rest = others;
            let ours = self.might_of(&group);
            let near = || foes.iter().filter(|foe| distance(foe.at, at) <= IN_THE_WAY);
            if let Some(foe) = nearest(near(), at) {
                let bold = group.iter().any(|u| self.fleet.bold.contains(&u.id));
                let odds = if bold { GOES_ON } else { TAKES_ON };
                let fights = ours.beats(near().map(|foe| foe.might).sum(), odds);
                self.embolden(&group, fights);
                if let Some(id) = foe.id.filter(|_| fights) {
                    let others = group.iter().filter(|u| u.attacking != Some(id));
                    self.strike(others.map(|u| u.id).collect(), id);
                } else if !fights {
                    let told = group.iter().filter(|u| !u.moving || u.engaged);
                    let told = told.map(|u| u.id).collect();
                    if let Some(to) = self.refuge(at, foe.at, harbour) {
                        self.march(told, to);
                    }
                }
                continue;
            }
            let able = ours.beats(strongest, TAKES_ON);
            let joins = clear && (able || distance(at, heart) <= 2. * SIDE_BY_SIDE);
            let to = if joins { bound_for } else { port };
            let told = group
                .iter()
                .filter(|u| !u.engaged && !u.moving && distance(u.point(), to) > ON_STATION);
            self.march(told.map(|u| u.id).collect(), to);
        }
    }

    /// Go for the nearest of `foes`, everyone for the same one.
    fn fight(&mut self, ships: &[&UnitView], heart: Point, foes: &[Foe]) {
        self.embolden(ships, true);
        // It stays with the one it is at until that has sunk.
        let same = match self.fleet.errand {
            Some(Errand::Fight(at)) => foes
                .iter()
                .find(|foe| foe.id == Some(at) && distance(foe.at, heart) <= SIDE_BY_SIDE),
            _ => None,
        };
        let in_sight = foes.iter().filter(|foe| foe.id.is_some());
        let seen = same.copied().or_else(|| nearest(in_sight, heart));
        if let Some(id) = seen.and_then(|foe| foe.id) {
            self.begins(Errand::Fight(id));
            let others = ships.iter().filter(|u| u.attacking != Some(id));
            self.strike(others.map(|u| u.id).collect(), id);
        } else if let Some(foe) = nearest(foes.iter(), heart) {
            // Where it was last seen.
            self.sail(ships, Errand::Lie(tile(foe.at)), foe.at);
        }
    }

    /// Get away from `foes` without a fight. In port, or with nowhere to go,
    /// they stand together and shoot who comes within reach.
    fn flee(&mut self, ships: &[&UnitView], heart: Point, foes: &[Foe], harbour: Option<Point>) {
        let Some(foe) = nearest(foes.iter(), heart) else {
            return;
        };
        // Where they went already, unless that is where the foe goes.
        let same = match self.fleet.errand {
            Some(Errand::Flee(at)) => Some(middle(at)),
            _ => None,
        };
        let refuge = same
            .filter(|&at| distance(foe.at, at) > BERTH)
            .or_else(|| self.refuge(heart, foe.at, harbour))
            .filter(|&at| distance(heart, at) > ON_STATION * 1.5);
        match refuge {
            Some(at) => self.run(ships, at),
            None => self.embolden(ships, false),
        }
    }

    /// Make for `at` without a fight.
    fn run(&mut self, ships: &[&UnitView], at: Point) {
        self.embolden(ships, false);
        let anew = self.begins(Errand::Flee(tile(at)));
        let told = ships.iter().filter(|u| anew || !u.moving || u.engaged);
        self.march(told.map(|u| u.id).collect(), at);
    }

    /// Lie at `at`.
    fn lie(&mut self, ships: &[&UnitView], at: Point) {
        self.sail(ships, Errand::Lie(tile(at)), at);
    }

    /// Everyone not at it yet sets out on `errand`, which is at `at`.
    fn sail(&mut self, ships: &[&UnitView], errand: Errand, at: Point) {
        let anew = self.begins(errand);
        let told: Vec<EntityId> = ships
            .iter()
            .filter(|u| distance(u.point(), at) > ON_STATION)
            .filter(|u| anew && !u.in_range || !u.moving && !u.engaged)
            .map(|u| u.id)
            .collect();
        self.march(told, at);
    }

    /// The nearest on this `voyage` of a rival's ships that are at its boats,
    /// its dockyards, its people on the water or its towns.
    fn raid(&self, voyage: &Voyage, foes: &[Foe]) -> Option<Foe> {
        if foes.is_empty() {
            return None;
        }
        let map = self.rules.map;
        let units = self
            .view
            .units
            .iter()
            .filter(|u| u.owner == self.player && !is_ship(u.unit_type))
            .filter(|u| u.inside.is_none() && !map.is_land(u.x, u.z))
            .map(UnitView::point);
        let buildings = self
            .own_buildings()
            .filter(|b| {
                matches!(
                    b.building_type,
                    BuildingType::Dockyard | BuildingType::TownCenter
                )
            })
            .map(BuildingView::point);
        let own: Vec<Point> = units.chain(buildings).collect();
        let raids = |foe: &Foe| own.iter().any(|&at| distance(foe.at, at) <= RAIDS_WITHIN);
        foes.iter()
            .filter(|foe| raids(foe))
            .filter_map(|foe| Some((voyage.to(foe.at)?, foe)))
            .filter(|(far, _)| *far <= FAR_FOR_A_RAID)
            .min_by(|(a, p), (b, q)| a.total_cmp(b).then(p.id.cmp(&q.id)))
            .map(|(_, foe)| *foe)
    }

    /// The first water on this `voyage` that a ship with this `reach` can
    /// strike something at `at` from, and how far that is.
    fn firing_spot(&self, voyage: &Voyage, at: Point, reach: f32) -> Option<(f32, Point)> {
        let far = reach.ceil() as i32;
        let (cx, cz) = (at.0.round() as i32, at.1.round() as i32);
        let spots = (-far..=far).flat_map(|dz| (-far..=far).map(move |dx| (cx + dx, cz + dz)));
        spots
            .map(|(x, z)| (x as f32, z as f32))
            .filter(|&spot| distance(spot, at) <= reach)
            .filter_map(|spot| Some((voyage.to(spot)?, spot)))
            .min_by(|(a, p), (b, q)| {
                let straight = |spot: &Point| distance(voyage.from, *spot);
                a.total_cmp(b).then(straight(p).total_cmp(&straight(q)))
            })
    }

    /// The definition of a ship of its own, at its tier.
    fn def_of(&self, ship: &UnitView) -> Option<&'a UnitDef> {
        let defs = &self.rules.data.unit_defs;
        defs.for_tier(ship.unit_type, ship.tier)
    }

    /// What `ships` do to who stands within their reach.
    fn guns(&self, ships: &[&UnitView]) -> Guns {
        let modifiers = self.modifiers();
        let mut guns = Guns {
            each: BTreeMap::new(),
            hulls: 0.,
            pace: f32::MAX,
        };
        for ship in ships {
            let Some(def) = self.def_of(ship) else {
                continue;
            };
            let bonus = modifiers.attack_bonus(ship.unit_type, def.attack);
            let a_second = SECOND as f32 / def.attack_cooldown_ticks.max(1) as f32;
            let gun = guns.each.entry(ship.unit_type).or_insert(Gun {
                reach: def.attack_range - SURE,
                person: 0.,
                building: 0.,
            });
            gun.person += def.damage_to_unit(UnitType::Infantry, 1, bonus) as f32 * a_second;
            gun.building += def.damage_to_building(1, bonus) as f32 * a_second;
            guns.hulls += ship.hit_points as f32;
            let pace = modifiers.speed_on_water(ship.unit_type, def.speed);
            guns.pace = guns.pace.min(pace);
        }
        guns.pace = guns.pace.clamp(0.5, 10.);
        guns
    }

    /// What of its rivals' is most worth the `voyage` for `ships`: boats and
    /// soldiers on the water or near it within `people` tiles of `around`,
    /// and warships and buildings by the shore within `others` tiles.
    fn prey(
        &self,
        ships: &[&UnitView],
        voyage: &Voyage,
        around: Point,
        (people, others): (f32, f32),
        avoids: &[Point],
    ) -> Option<Prey> {
        let guns = self.guns(ships);
        let theirs = |owner: PlayerId| owner != self.player && !owner.is_neutral();
        let longest = guns.each.values().map(|gun| gun.reach).fold(0., f32::max);
        let at_it = match self.fleet.errand {
            Some(Errand::Strike(at)) => Some(at),
            _ => None,
        };
        let mut offers: Vec<(f32, Prey)> = Vec::new();
        let mut offer = |mut prey: Prey, farthest: f32| {
            let reach = longest + prey.half;
            let inland = !prey.afloat && voyage.waters.inland(prey.at) > reach;
            if inland || in_danger(avoids, prey.at) {
                return;
            }
            let Some(far) = voyage.toward(prey.at, reach).filter(|&far| far <= farthest) else {
                return;
            };
            if Some(prey.id) == at_it {
                prey.worth *= BETTER;
            }
            // At best: with all of them, from the nearest water there is.
            let shoots: f32 = guns.each.values().map(|gun| gun.at(prey.wall)).sum();
            offers.push((prey.a_second(far, shoots, guns.pace), prey));
        };
        for u in self.view.units.iter().filter(|u| theirs(u.owner)) {
            let (worth, farthest) = match u.unit_type {
                UnitType::FishingBoat => (BOAT_WORTH, people),
                unit if unit.is_land_military() => (SOLDIER_WORTH, people),
                unit if is_ship(unit) => (WARSHIP_WORTH, others),
                _ => continue,
            };
            if u.inside.is_none() && distance(u.point(), around) <= farthest {
                let prey = Prey {
                    id: u.id,
                    at: u.point(),
                    half: 0.3,
                    afloat: voyage.waters.join(voyage.from, u.point()),
                    wall: false,
                    worth,
                    stands: u.hit_points as f32,
                };
                offer(prey, farthest);
            }
        }
        for b in self.view.buildings.iter().filter(|b| theirs(b.owner)) {
            if distance(b.point(), around) > others || b.building_type.is_wall() {
                continue;
            }
            let Some(def) = self.def(b.building_type) else {
                continue;
            };
            if def.is_wonder() {
                continue;
            }
            let prey = Prey {
                id: b.id,
                at: b.point(),
                half: b.footprint as f32 / 2.,
                afloat: false,
                wall: true,
                worth: match b.building_type {
                    BuildingType::Dockyard => DOCKYARD_WORTH,
                    BuildingType::TownCenter => CITY_WORTH,
                    _ => def.cost.total() as f32 * BUILDING_SHARE / 100.,
                },
                stands: def.hp as f32 * b.health.max(1) as f32 / 100.,
            };
            offer(prey, others);
        }
        offers.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.id.cmp(&b.1.id)));
        let mut best: Option<(f32, Prey)> = None;
        for (most, prey) in offers.into_iter().take(LOOKS_INTO) {
            if best.is_some_and(|(least, _)| least >= most) {
                break;
            }
            let worth = self.worth_going_for(&prey, voyage, &guns);
            if let Some(worth) = worth.filter(|&w| best.is_none_or(|(least, _)| w > least)) {
                best = Some((worth, prey));
            }
        }
        best.map(|(_, prey)| prey)
    }

    /// What going for `prey` on this `voyage` is worth a second, or `None` if
    /// none of its `guns` can get at it, or it would cost too much of its
    /// hulls.
    fn worth_going_for(&self, prey: &Prey, voyage: &Voyage, guns: &Guns) -> Option<f32> {
        let mut shoots = 0.;
        let mut far = f32::MAX;
        for gun in guns.each.values() {
            let sails = if prey.afloat {
                voyage.to(prey.at)
            } else {
                let spot = self.firing_spot(voyage, prey.at, gun.reach + prey.half);
                spot.map(|(sails, _)| sails)
            };
            if let Some(sails) = sails {
                shoots += gun.at(prey.wall);
                far = far.min(sails);
            }
        }
        if shoots <= 0. {
            return None;
        }
        let fire = self.shore_fire(prey.at, prey.half);
        let dear = fire * prey.stands / shoots > guns.hulls * TOO_DEAR;
        (!dear).then(|| prey.a_second(far, shoots, guns.pace))
    }

    /// What those who shoot from the shore would do in a second to a ship
    /// that strikes something at `at`: castles, and towns a temple arms.
    fn shore_fire(&self, at: Point, half: f32) -> f32 {
        let defs = &self.rules.data.building_defs;
        let reach = half + 6.;
        self.view
            .buildings
            .iter()
            .filter(|b| b.owner != self.player && !b.owner.is_neutral() && !b.under_construction)
            .filter_map(|b| {
                let attack = defs.for_type(b.building_type)?.attack?;
                let far = attack.range + b.footprint as f32 / 2.;
                (distance(b.point(), at) <= far + reach).then(|| {
                    let blow = attack.attack.saturating_sub(2).max(1) * attack.max_arrows / 2;
                    blow as f32 * SECOND as f32 / attack.cooldown_ticks.max(1) as f32
                })
            })
            .sum()
    }

    /// Go for `prey`: whoever has it within reach strikes it, the others make
    /// for the nearest water they can do that from.
    fn strike_at(&mut self, ships: &[&UnitView], voyage: &Voyage, prey: Prey) {
        self.embolden(ships, true);
        let anew = self.begins(Errand::Strike(prey.id));
        if prey.afloat {
            let others = ships.iter().filter(|u| u.attacking != Some(prey.id));
            self.strike(others.map(|u| u.id).collect(), prey.id);
            return;
        }
        let mut strikes = vec![];
        let mut sails: BTreeMap<UnitType, (f32, Vec<EntityId>)> = BTreeMap::new();
        for ship in ships {
            let Some(def) = self.def_of(ship) else {
                continue;
            };
            let reach = def.attack_range + prey.half;
            if distance(ship.point(), prey.at) <= reach {
                if ship.attacking != Some(prey.id) {
                    strikes.push(ship.id);
                }
            } else if anew || !ship.moving {
                let group = sails.entry(ship.unit_type);
                let (_, group) = group.or_insert((reach - SURE, vec![]));
                group.push(ship.id);
            }
        }
        self.strike(strikes, prey.id);
        for (reach, group) in sails.into_values() {
            if let Some((_, spot)) = self.firing_spot(voyage, prey.at, reach) {
                self.march(group, spot);
            }
        }
    }

    /// Sail along the shores of its rivals' cities, from one look-out to the
    /// next, until something turns up. False when it has just done so.
    fn look_for_prey(&mut self, ships: &[&UnitView], voyage: &Voyage, avoids: &[Point]) -> bool {
        if self.now < self.fleet.rests_until {
            return false;
        }
        let mut shores = self.look_outs(voyage);
        shores.retain(|&at| !in_danger(avoids, at));
        let far = |p: &Point| voyage.to(*p).unwrap_or(f32::MAX);
        let first = shores.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        let Some(&first) = first else {
            return false;
        };
        let at = match self.fleet.errand {
            Some(Errand::LookOut(at)) => at,
            _ => {
                self.fleet.rounds = 0;
                tile(first)
            }
        };
        let there = distance(middle(at), voyage.from) <= ON_STATION * 1.5;
        let late = self.fleet.errand == Some(Errand::LookOut(at))
            && self.now > self.fleet.since + LOOK_OUT_FOR;
        let next = if there || late {
            self.fleet.rounds += 1;
            if self.fleet.rounds as usize >= shores.len() {
                self.fleet.rounds = 0;
                self.fleet.rests_until = self.now + RESTS;
                return false;
            }
            let index = shores.iter().position(|&p| tile(p) == at).unwrap_or(0);
            tile(shores[(index + 1) % shores.len()])
        } else {
            at
        };
        self.embolden(ships, true);
        self.sail(ships, Errand::LookOut(next), middle(next));
        true
    }

    /// Places off the shores of its rivals' cities, one after another round
    /// each, that are on this `voyage`.
    fn look_outs(&self, voyage: &Voyage) -> Vec<Point> {
        let from = voyage.from;
        let mut cities: Vec<&BuildingView> = self.enemy_cities().collect();
        cities.sort_by(|a, b| {
            distance(a.point(), from)
                .total_cmp(&distance(b.point(), from))
                .then(a.id.cmp(&b.id))
        });
        cities.truncate(3);
        let shore = |city: &BuildingView, (dx, dz): Point| {
            let at = |out: i32| {
                let out = out as f32;
                ((city.x + dx * out).round(), (city.z + dz * out).round())
            };
            (4..SHORE_WITHIN)
                .find(|&out| {
                    [out, out + 3]
                        .iter()
                        .all(|&out| self.sails_to(from, at(out)))
                })
                .map(|out| at(out + 3))
                .filter(|&at| voyage.to(at).is_some())
        };
        cities
            .iter()
            .flat_map(|city| COMPASS.iter().filter_map(|&way| shore(city, way)))
            .collect()
    }

    /// Whether its army, about to row over to city `t`, has to wait: it
    /// won't row past a fleet that would sink a good part of it. It goes
    /// ashore somewhere else if it can, and else its ships clear the way
    /// first, or it stays at home until there are enough of them.
    pub(super) fn waits_for_its_ships(
        &mut self,
        home: &BuildingView,
        t: &BuildingView,
        wave: &[&UnitView],
    ) -> bool {
        if self.profile.warships == 0 || !self.across_water(home, t) {
            return false;
        }
        let foes = self.rival_ships_about(WARY);
        let ways = self.ways_ashore(home, t);
        let on_the_way = |(_, sea, from): &(Point, Point, Point)| -> Might {
            let near = |foe: &&Foe| off_the_way(foe.at, *from, *sea) <= ON_THE_WAY;
            foes.iter().filter(near).map(|foe| foe.might).sum()
        };
        let safe = |way: &&(Point, Point, Point)| toll(on_the_way(way), wave) <= PUTS_UP_WITH;
        let clear = ways.iter().find(safe);
        // Its ships go ahead, unless they would be sunk there themselves.
        let ours = self.might_of(&self.ships());
        let able = ours.beats(self.strongest_rival_fleet(), TAKES_ON);
        let way = clear.or_else(|| ways.first().filter(|_| able));
        self.fleet.landing = way.map(|&(land, sea, _)| Landing {
            city: t.id,
            land: tile(land),
            sea: tile(sea),
            asked: self.now,
        });
        clear.is_none()
    }

    /// Where a wave from `home` goes ashore for city `t`, and the water off
    /// that place.
    pub(super) fn landing(&self, home: &BuildingView, t: &BuildingView) -> Option<(Point, Point)> {
        let chosen = self.fleet.landing.filter(|l| l.city == t.id);
        let chosen = chosen.map(|l| (middle(l.land), middle(l.sea)));
        chosen.or_else(|| self.shore_toward(t, (home.x - t.x, home.z - t.z)))
    }

    /// Where a wave for city `t` can go ashore, the straight way over first:
    /// the place on dry land, the water off it, and where on its own shore
    /// the way over begins.
    fn ways_ashore(&self, home: &BuildingView, t: &BuildingView) -> Vec<(Point, Point, Point)> {
        let (dx, dz) = (home.x - t.x, home.z - t.z);
        let from = self
            .shore_toward(home, (-dx, -dz))
            .map_or(home.point(), |s| s.1);
        // Whole steps, no angles: straight, then to either side of it, and
        // round at the back.
        let side = |right: f32, ahead: f32| (dx * ahead - dz * right, dz * ahead + dx * right);
        [
            side(0., 1.),
            side(1., 1.),
            side(-1., 1.),
            side(1., 0.),
            side(-1., 0.),
        ]
        .into_iter()
        .filter_map(|way| {
            let (land, sea) = self.shore_toward(t, way)?;
            Some((land, sea, from))
        })
        .collect()
    }

    /// The shore of the land city `t` is on, from there in the direction
    /// `way`: a place on dry land [`ASHORE`] of the water, and that water.
    fn shore_toward(&self, t: &BuildingView, way: (f32, f32)) -> Option<(Point, Point)> {
        let len = distance((0., 0.), way).max(1.);
        let at = |out: f32| {
            (
                (t.x + way.0 * out / len).round(),
                (t.z + way.1 * out / len).round(),
            )
        };
        let steps = self.rules.map.half() * 2;
        for out in 1..steps {
            let sea = at(out as f32);
            if !self.rules.map.on_map(sea.0, sea.1) {
                return None;
            }
            if self.rules.map.is_land(sea.0, sea.1) {
                continue;
            }
            // As far from the water as the land and the city leave room for.
            let land = (1..=out)
                .map(|back| at((out - back) as f32))
                .take_while(|&p| self.same_ground(p, t.point()))
                .take(ASHORE as usize)
                .last()?;
            return Some((land, sea));
        }
        None
    }
}
