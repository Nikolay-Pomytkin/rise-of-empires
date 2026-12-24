//! How its soldiers get into a city that is walled in.
//!
//! Ordered at a city they can't get to, soldiers walk up to its walls, or row
//! before them, to wherever is nearest to it, and stop there. By themselves
//! they make for whoever they see behind the wall, or each hack at a piece of
//! its own: one of them needs a minute for a piece, eight together a few
//! seconds. So whoever stands before a wall, with no way past it that they
//! see, goes for the same piece as those near it.
//!
//! Nobody strikes from a boat, and a wall may run along the beach. So once it
//! knows of one where it would land, a wave lands where there is none.
use super::assault::AT_BLOWS;
use super::*;
use shared::walls::{TileGround, WallGround};

type Point = (f32, f32);
type Tile = (i32, i32);

/// A wall this near is before them, in tiles, unless there is a way past it.
const AT_A_WALL: f32 = 5.;
/// Every soldier sees at least this far, in tiles, and a wall there as well.
const IN_VIEW: f32 = 7.;
/// No soldier sees further than this, in tiles.
const SIGHT: f32 = 10.;
/// Those before a wall this near to one another go for the same piece of it,
/// in tiles.
const TOGETHER: f32 = 20.;
/// How far from its town center a city's land may reach, in tiles, with the
/// beach beside it.
const LAND_REACH: i32 = 64;
/// Nobody lands where a wall is nearer to the water than this, in tiles.
const BEACH: f32 = 2.;

/// The four tiles beside one.
const SIDES: [Tile; 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

fn apart(a: Point, b: Point) -> f32 {
    shared::distance(a.0, a.1, b.0, b.1)
}

fn tile(at: Point) -> Tile {
    (at.0.round() as i32, at.1.round() as i32)
}

fn middle((x, z): Tile) -> Point {
    (x as f32, z as f32)
}

/// Whether somebody who goes from `a` to `b` comes nearer to `goal`, at
/// first.
fn leads_on(a: Point, b: Point, goal: Point) -> bool {
    (b.0 - a.0) * (goal.0 - a.0) + (b.1 - a.1) * (goal.1 - a.1) > 0.
}

/// Whether there is a way in once `wall` is gone, with all of it on the tiles
/// that are `shut`. Where a wall runs aslant it goes in steps, and behind the
/// corner of one there is more of it.
fn lets_in(wall: &BuildingView, shut: &BTreeSet<Tile>) -> bool {
    let (x, z) = tile(wall.point());
    let free = |(dx, dz): Tile| !shut.contains(&(x + dx, z + dz));
    free((1, 0)) && free((-1, 0)) || free((0, 1)) && free((0, -1))
}

/// Where a wave goes ashore at a city, as far as it knows of walls there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Shore {
    /// Where the straight way there meets the land, or it comes by land.
    Open,
    /// That is walled up, but not the shore here.
    Beside(Point),
    /// It is walled up all along.
    Closed,
}

impl Shore {
    /// Where to land, with `beach` on the straight way there.
    pub(super) fn or(self, beach: Point) -> Point {
        match self {
            Shore::Beside(at) => at,
            _ => beach,
        }
    }
}

/// Soldiers whom a wall keeps out of a city.
#[derive(Default)]
pub(super) struct HeldUp {
    /// The piece of it that each of them is to bring down.
    pub(super) at: BTreeMap<EntityId, EntityId>,
    /// The ground they can get to as long as it stands.
    open: BTreeSet<Tile>,
}

impl HeldUp {
    /// Whether `u` can get at `foe`: across a wall only an archer does.
    pub(super) fn reaches(&self, u: &UnitView, foe: &UnitView) -> bool {
        let shoots = matches!(u.unit_type, UnitType::Archer | UnitType::MountedArcher);
        !self.at.contains_key(&u.id)
            || self.open.contains(&tile(foe.point()))
            || shoots && apart(u.point(), foe.point()) <= AT_BLOWS
    }
}

impl<'a> Turn<'a> {
    /// The finished walls and gates that it knows of on the stretch of land
    /// city `t` stands on.
    fn walls_of(&self, t: &BuildingView) -> Vec<&'a BuildingView> {
        if lab_fixes("nowall", self.player) { return vec![] }
        let wall = |b: &&BuildingView| {
            b.owner == t.owner
                && b.building_type.is_wall()
                && !b.under_construction
                && apart(b.point(), t.point()) <= LAND_REACH as f32
                && self.same_ground(b.point(), t.point())
        };
        self.view.buildings.iter().filter(wall).collect()
    }

    pub(super) fn is_afloat(&self, u: &UnitView) -> bool {
        !self.rules.map.is_land(u.x, u.z)
    }

    /// Where somebody who comes from `here` goes ashore at city `t`. If it is
    /// walled up where the straight way there meets the land, it follows the
    /// water's edge from there and takes the beach that makes the shortest
    /// way, one beside the city's land if it can: no wall goes much further
    /// than that.
    pub(super) fn shore(&self, here: Point, t: &BuildingView) -> Shore {
        if lab_fixes("noland", self.player) { return Shore::Open }
        let walls = self.walls_of(t);
        if walls.is_empty() || self.same_ground(here, t.point()) {
            return Shore::Open;
        }
        let len = apart(here, t.point()).max(1.);
        let on_the_way = |step: i32| {
            let part = step as f32 / len;
            let between = |a: f32, b: f32| (a + (b - a) * part).round();
            (between(here.0, t.x), between(here.1, t.z))
        };
        let open = |at: Point| walls.iter().all(|w| apart(w.point(), at) >= BEACH);
        let ashore = |&step: &i32| self.same_ground(on_the_way(step), t.point());
        let sea = match (1..=len as i32).find(ashore) {
            Some(first) if !open(on_the_way(first)) => tile(on_the_way(first - 1)),
            _ => return Shore::Open,
        };
        let (cx, cz) = tile(t.point());
        let side = 2 * LAND_REACH + 1;
        let mut seen = vec![false; (side * side) as usize];
        let mut next = vec![sea];
        let mut best: Option<((bool, f32), Point)> = None;
        while let Some((x, z)) = next.pop() {
            for (x, z) in SIDES.map(|(dx, dz)| (x + dx, z + dz)) {
                let (column, row) = (x - cx + LAND_REACH, z - cz + LAND_REACH);
                let at = middle((x, z));
                if column.min(row) < 0
                    || column.max(row) >= side
                    || !self.rules.map.on_map(at.0, at.1)
                    || std::mem::replace(&mut seen[(row * side + column) as usize], true)
                {
                    continue;
                }
                if !self.rules.map.is_land(at.0, at.1) {
                    next.push((x, z));
                    continue;
                }
                let theirs = self.rules.territory.owner(x, z) == Some(t.owner) && !lab_fixes("anybeach", self.player);
                let far = (theirs, apart(here, at) + apart(at, t.point()));
                if best.is_none_or(|(nearest, _)| far < nearest)
                    && self.same_ground(at, t.point())
                    && open(at)
                {
                    best = Some((far, at));
                }
            }
        }
        best.map_or(Shore::Closed, |(_, at)| Shore::Beside(at))
    }

    /// Those of `group` whom a wall keeps out of city `t`, and the piece of it
    /// they go for: all near each other for the same one.
    pub(super) fn held_up(&self, group: &[&UnitView], t: &BuildingView) -> HeldUp {
        let walls = self.walls_of(t);
        let ashore = |u: &&UnitView| self.same_ground(u.point(), t.point());
        let ashore: Vec<&UnitView> = group.iter().copied().filter(ashore).collect();
        let mut held = HeldUp::default();
        let mut before = self.before_a_wall(&ashore, &walls, t, &mut held.open);
        let shut: BTreeSet<Tile> = walls.iter().map(|w| tile(w.point())).collect();
        while let Some(&first) = before.first() {
            // One that lets them in, and of those the one that somebody is
            // after already, or else the nearest.
            let far = |w: &BuildingView| apart(first.point(), w.point());
            let after = |w: &BuildingView| before.iter().any(|u| u.target == Some(w.id));
            let fits = |w: &&BuildingView| {
                far(w) <= TOGETHER && after(w)
                    || far(w) <= AT_A_WALL && leads_on(first.point(), w.point(), t.point())
            };
            let order = |a: &&BuildingView, b: &&BuildingView| {
                let last = |w: &BuildingView| (!lets_in(w, &shut) && !lab_fixes("anypiece", self.player), !after(w));
                (last(a).cmp(&last(b)))
                    .then(far(a).total_cmp(&far(b)))
                    .then(a.id.cmp(&b.id))
            };
            let Some(piece) = walls.iter().copied().filter(fits).min_by(order) else {
                break;
            };
            // The first in any case, so that this comes to an end.
            let near =
                |u: &UnitView| u.id == first.id || apart(u.point(), piece.point()) <= TOGETHER;
            let them = before.iter().filter(|u| near(u));
            held.at.extend(them.map(|u| (u.id, piece.id)));
            before.retain(|u| !near(u));
        }
        held
    }

    /// Those of `group` with one of the `walls` between them and city `t`, and
    /// no way past it as far as they see. (Further off there may be more of it
    /// that they know nothing of.) Adds the ground they can get to to `open`.
    fn before_a_wall<'u>(
        &self,
        group: &[&'u UnitView],
        walls: &[&BuildingView],
        t: &BuildingView,
        open: &mut BTreeSet<Tile>,
    ) -> Vec<&'u UnitView> {
        let far = |u: &UnitView, w: &BuildingView| apart(u.point(), w.point());
        let before = |u: &UnitView| {
            let near = walls.iter().filter(|w| far(u, w) <= AT_A_WALL);
            near.min_by(|a, b| far(u, a).total_cmp(&far(u, b)).then(a.id.cmp(&b.id)))
                .filter(|w| leads_on(u.point(), w.point(), t.point()))
        };
        let mut before: Vec<_> = (group.iter())
            .filter_map(|&u| Some((u, before(u)?)))
            .collect();
        if before.is_empty() {
            return vec![];
        }
        let in_view = |at: Point, by: f32| group.iter().any(|u| apart(u.point(), at) <= by);
        let ground = TileGround::new(&self.occupants(|x, z| in_view((x, z), IN_VIEW + 3.)));
        // As a rule one stretch of ground for all of them.
        let mut ways: Vec<BTreeSet<Tile>> = Vec::new();
        before.retain(|(u, wall)| {
            let here = tile(u.point());
            let known = ways.iter().position(|way| way.contains(&here));
            let way = known.unwrap_or_else(|| {
                ways.push(self.way_from(here, &ground, |at| in_view(at, IN_VIEW)));
                ways.len() - 1
            });
            // The ground on the other side of it.
            let by = far(u, wall).max(0.1);
            let past = |here: f32, wall: f32| wall + (wall - here) * 2. / by;
            let (x, z) = tile((past(u.x, wall.x), past(u.z, wall.z)));
            let mut behind = (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (x + dx, z + dz)));
            let gets_in = behind.any(|at| ways[way].contains(&at));
            if !gets_in {
                open.extend(&ways[way]);
            }
            !gets_in
        });
        before.into_iter().map(|(u, _)| u).collect()
    }

    /// The tiles there is a way to from `here` without leaving those
    /// `in_view`, past whatever stands on the `ground`.
    fn way_from(
        &self,
        here: Tile,
        ground: &TileGround,
        in_view: impl Fn(Point) -> bool,
    ) -> BTreeSet<Tile> {
        let (mut way, mut next) = (BTreeSet::from([here]), vec![here]);
        while let Some((x, z)) = next.pop() {
            for to in SIDES.map(|(dx, dz)| (x + dx, z + dz)) {
                let stops = matches!(ground.at(to.0, to.1), WallGround::Solid | WallGround::Node);
                let at = middle(to);
                let open = !stops && self.rules.map.on_map(at.0, at.1) && in_view(at);
                if open && way.insert(to) {
                    next.push(to);
                }
            }
        }
        way
    }

    /// Sends those of `group` who aren't ashore at city `t` yet to where they
    /// can land, if the nearest beach is walled up. Returns the others.
    pub(super) fn go_round<'u>(
        &mut self,
        group: Vec<&'u UnitView>,
        t: &BuildingView,
    ) -> Vec<&'u UnitView> {
        let at_sea = |u: &&UnitView| !self.same_ground(u.point(), t.point());
        let first = group.iter().copied().find(at_sea);
        let Some(Shore::Beside(at)) = first.map(|u| self.shore(u.point(), t)) else {
            return group;
        };
        let (at_sea, ashore): (Vec<&'u UnitView>, Vec<_>) = group.into_iter().partition(at_sea);
        // Whoever is on its way there needs no second order.
        let stopped = |u: &&&UnitView| !u.moving || u.target.is_some();
        self.march(at_sea.iter().filter(stopped).map(|u| u.id).collect(), at);
        ashore
    }

    /// For Easy, whose soldiers find their fights themselves: whoever of
    /// `army` a wall keeps out of city `t` and nobody keeps busy brings it
    /// down. Then each of them would hack at the next piece of it, so whoever
    /// is at one that doesn't keep them out makes for the town center, until
    /// the wall is out of sight: on the way there they strike at nobody.
    /// Returns whoever is free to march on.
    pub(super) fn break_through<'u>(
        &mut self,
        mut army: Vec<&'u UnitView>,
        t: &BuildingView,
    ) -> Vec<&'u UnitView> {
        let held = self.held_up(&army, t).at;
        let walls = self.walls_of(t);
        let at_one = |u: &UnitView| walls.iter().any(|w| u.target == Some(w.id));
        let fights = |u: &UnitView| self.view.units.iter().any(|foe| u.target == Some(foe.id));
        let mut told: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
        for u in &army {
            let goal = match held.get(&u.id) {
                Some(&wall) => Some(wall).filter(|_| !fights(u)),
                None => Some(t.id).filter(|_| at_one(u)),
            };
            if let Some(goal) = goal.filter(|&goal| u.target != Some(goal)) {
                told.entry(goal).or_default().push(u.id);
            }
        }
        for (goal, group) in told {
            self.strike(group, goal);
        }
        let out_of_sight = |u: &UnitView| walls.iter().all(|w| apart(u.point(), w.point()) > SIGHT);
        let is_past = |u: &UnitView| u.attacking == Some(t.id) && out_of_sight(u);
        army.retain(|u| !held.contains_key(&u.id) && (is_past(u) || !u.engaged && !u.moving));
        army
    }
}
