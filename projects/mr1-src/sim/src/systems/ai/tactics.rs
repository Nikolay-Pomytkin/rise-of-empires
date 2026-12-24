//! A sortie is a fixed roster. Replacements train at home instead of
//! crossing the map one at a time. Only this module issues military orders
//! for the strategic profiles. All orders still go through the command queue.
use super::intel::OLD_NEWS;
use super::*;
use serde::{Deserialize, Serialize};

type Point = (f32, f32);
const SECOND: u64 = 20;
const RECOVER: u64 = 30 * SECOND;
const MAX_MARCH: u64 = 6 * 60 * SECOND;
/// A wave of at least this many gathers short of the city it goes for
/// before the assault, so its horsemen don't arrive alone and its engines
/// last of all.
const GATHERS_FROM: usize = 8;
/// One that set out with at least this many sends home whoever has no more
/// than [`HURT`] percent of its health left, to come again. A smaller one
/// takes nothing without them.
const SPARES_ITS_WOUNDED: u32 = 12;
const HURT: u32 = 35;
/// How far an enemy's land may reach from its town center, in tiles, the
/// least and the most.
const LAND_REACH: std::ops::RangeInclusive<u32> = 23..=59;
/// Whoever comes first halts this many tiles short of it and waits for the
/// rest: out of sight of the guards there, who would fall on them one by one.
const HALT_SHORT: f32 = 12.;
/// A target nearer than this is gone for at once.
const NEAR_TARGET: f32 = 60.;
/// How fast the slowest march, at the least, in tiles a second; and how long
/// past that the rest wait for them.
const SLOWEST: f32 = 1.3;
const CAMP_PATIENCE: u64 = 40 * SECOND;
/// Those this near a city's town center are at grips with it.
const CLOSE_QUARTERS: f32 = 14.;
/// Seconds of a head start for every tile of a crossing that those on foot
/// have on the horsemen, who go half as fast again.
const HEAD_START: f32 = 0.14;
/// Soldiers this near a city are there to defend it.
const HOLDS_WITHIN: f32 = 26.;
/// A rival's soldiers who are out are as good as its wave from this part of
/// it on, in percent: then it stays home, or turns back.
const WARY: usize = 80;
/// That is up to this age (its order). Later on its cities hold out for a
/// while, and if everyone stayed home for everyone no match would end.
const WARY_UNTIL: u32 = 3;
/// Those who hold a city they have just taken stay this near its town
/// center.
const STAYS_WITHIN: f32 = 7.;
/// Soldiers a castle, and a town center armed by a temple, are worth to
/// whoever attacks them.
const CASTLE_WORTH: usize = 5;
const TEMPLE_WORTH: usize = 2;
/// Soldiers a rival that trains any will have more of by the time a wave
/// gets there, besides one for each of its own ages.
const REINFORCED: usize = 2;
/// Tiles further it goes for a capital that puts its owner out of the match.
const CAPITAL_PULL: f32 = 40.;
/// And for a city of a rival close to winning by land, for a level that
/// foresees it.
const LEADER_PULL: f32 = 40.;
/// Tiles further it goes for a city with one defender fewer.
const DEFENDER_COST: f32 = 3.;
/// How long a wave needs to take a city once it is there, at a guess: one
/// sent to stop a countdown leaves, and closes in, in time for that.
const SIEGE: u64 = 75 * SECOND;
/// Whoever has this much of their health, in percent, goes with that one.
const FIT_FOR_A_RUSH: u32 = 50;
/// After this long at home without a city it outnumbers, it sets out against
/// one as strong as it is, and after twice as long against anyone: an army
/// that only waits is no threat.
pub(super) const PATIENCE: u64 = 3 * 60 * SECOND;
/// It sets out only with this many soldiers to each intruder on its land:
/// those who stay deal with a few (or can't get at them, on another island).
const FEW_INTRUDERS: usize = 5;
/// A soldier already on its way to an intruder is sent after it again only
/// this often.
const CHASE_AGAIN: u64 = 3 * SECOND;
/// Up to this age (its order) its guards wait for one another when they are
/// outnumbered at home ([`AiProfile::rallies_at`]).
const RALLIES_UNTIL: u32 = 2;
/// They wait this far from the town center, in tiles, and no nearer than that
/// to an enemy: soldiers go at whoever they see, nine tiles off.
const WAITS_AT: f32 = 15.0;
const OUT_OF_SIGHT: f32 = 12.0;
/// With less than this much of a town center's health left, in percent, they
/// go at them however few they are.
const LAST_STAND: u32 = 35;
/// How far past the border its guards follow anyone, in tiles.
const CHASE: f32 = 8.0;
/// Raiders seen this lately, and this near its land in tiles, may come back.
const LURKS: u64 = 20 * SECOND;
const LURKS_WITHIN: i32 = 30;
/// Its guards wait for them so many tiles inside the border.
const WAITS_INSIDE: i32 = 4;

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Campaign {
    retry_at: u64,
    sortie: Option<Sortie>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Sortie {
    city: EntityId,
    enemy: PlayerId,
    started: u64,
    main: Vec<EntityId>,
    wing: Vec<EntityId>,
    phase: Phase,
    /// Siege engines sent along: they strike the city itself, from behind
    /// the troops.
    #[serde(default)]
    engines: Vec<EntityId>,
    /// Soldiers it set out with.
    #[serde(default)]
    sent: u32,
    /// Sent to stop a rival's countdown in a match won by land.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    rush: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    Crossing,
    Turning,
    Raid {
        plot: EntityId,
        until: u64,
    },
    Assault,
    /// On the way to the city, those who are nearly there waiting for the
    /// rest just short of its owner's land.
    Gathering,
    /// In the city they took, until it has settled: its old owner may yet
    /// take it back.
    Holding,
    /// Those on foot going for the city, the horsemen behind them until they
    /// are at grips.
    Closing,
}

impl Campaign {
    pub(super) fn fingerprint(&self) -> u64 {
        let mut h = shared::StateHasher::new();
        h.u64(self.retry_at);
        h.bool(self.sortie.is_some());
        if let Some(s) = &self.sortie {
            h.u64(s.city.0);
            h.u8(s.enemy.0);
            h.u64(s.started);
            h.u32(s.sent);
            for group in [&s.main, &s.wing, &s.engines] {
                h.len(group.len());
                for id in group {
                    h.u64(id.0);
                }
            }
            match s.phase {
                Phase::Crossing => h.u8(0),
                Phase::Turning => h.u8(1),
                Phase::Raid { plot, until } => {
                    h.u8(2);
                    h.u64(plot.0);
                    h.u64(until);
                }
                Phase::Assault => h.u8(3),
                Phase::Gathering => h.u8(4),
                Phase::Holding => h.u8(5),
                Phase::Closing => h.u8(6),
            }
            if s.rush {
                h.u8(7);
            }
        }
        h.finish()
    }
}

fn distance(a: Point, b: Point) -> f32 {
    shared::distance(a.0, a.1, b.0, b.1)
}

/// Eight ways out from a place, a tile long.
fn ways_out() -> [Point; 8] {
    [
        (1., 0.),
        (0.7, 0.7),
        (0., 1.),
        (-0.7, 0.7),
        (-1., 0.),
        (-0.7, -0.7),
        (0., -1.),
        (0.7, -0.7),
    ]
}
impl UnitView {
    pub(super) fn point(&self) -> Point {
        (self.x, self.z)
    }
}
impl BuildingView {
    pub(super) fn point(&self) -> Point {
        (self.x, self.z)
    }
}

pub(super) fn ids(group: &[&UnitView]) -> Vec<EntityId> {
    group.iter().map(|u| u.id).collect()
}

/// Those of `group` who ride, and those who walk.
fn by_mount<'u>(group: &[&'u UnitView]) -> (Vec<&'u UnitView>, Vec<&'u UnitView>) {
    let rides = |u: &&UnitView| RIDDEN.contains(&u.unit_type);
    group.iter().copied().partition(rides)
}

impl<'a> Turn<'a> {
    pub(super) fn same_ground(&self, a: Point, b: Point) -> bool {
        self.rules.map.is_land(a.0, a.1)
            && self.rules.map.is_land(b.0, b.1)
            && self
                .rules
                .regions
                .is_none_or(|r| r.at(a.0, a.1) == r.at(b.0, b.1))
    }

    /// Whether a soldier under way is given its orders afresh at this
    /// decision: about once every [`CHASE_AGAIN`], each at a time of its own.
    pub(super) fn turn_comes(&self, u: &UnitView) -> bool {
        (self.now + u.id.0 * SECOND) % CHASE_AGAIN < self.profile.think_interval.max(1)
    }

    pub(super) fn march(&mut self, entities: Vec<EntityId>, (target_x, target_z): Point) {
        if !entities.is_empty() {
            self.commands.push(GameCommand::Move {
                entities,
                target_x,
                target_z,
                facing: None,
            });
        }
    }

    pub(super) fn advance_on(&mut self, entities: Vec<EntityId>, (target_x, target_z): Point) {
        if !entities.is_empty() {
            self.commands.push(GameCommand::AttackMove {
                entities,
                target_x,
                target_z,
            });
        }
    }

    fn closest_town(&self, at: Point) -> Option<&'a BuildingView> {
        self.towns()
            .filter(|t| {
                self.same_ground(t.point(), at) || self.has_a_finished(BuildingType::Dockyard)
            })
            .min_by(|a, b| {
                distance(at, a.point())
                    .total_cmp(&distance(at, b.point()))
                    .then(a.id.cmp(&b.id))
            })
    }

    /// Pick a gate or a strip of dry land with water on opposite sides.
    /// Do not mistake a single coastline for a pass. Keep the post on
    /// our side, inside the border and out of building footprints.
    fn guard_post(&self, town: &BuildingView) -> Option<Point> {
        let here = town.point();
        let holds = |p: Point| {
            self.rules.territory.owner_at(p.0, p.1) == Some(self.player)
                && self.same_ground(here, p)
        };
        let clear = |p: Point| {
            holds(p)
                && !self
                    .view
                    .buildings
                    .iter()
                    .any(|b| shared::squares_overlap(p.0, p.1, 1, b.x, b.z, b.footprint))
        };
        let enemy = self
            .enemy_cities()
            .min_by(|a, b| distance(here, a.point()).total_cmp(&distance(here, b.point())))?;
        let gate = self
            .own_buildings()
            .filter(|g| {
                g.building_type == BuildingType::Gate
                    && !g.under_construction
                    && distance(here, g.point()) <= BORDER_RADIUS + 5.
                    && holds(g.point())
            })
            .min_by(|a, b| {
                distance(enemy.point(), a.point()).total_cmp(&distance(enemy.point(), b.point()))
            });
        if let Some(g) = gate {
            let to_town = distance(here, g.point()).max(1.);
            for steps in [3., 4., 5.] {
                let p = (
                    g.x + (town.x - g.x) * steps / to_town,
                    g.z + (town.z - g.z) * steps / to_town,
                );
                if clear(p) {
                    return Some(p);
                }
            }
        }
        let map = self.rules.map;
        let mut best = None;
        for (dx, dz) in [
            (1., 0.),
            (0., 1.),
            (-1., 0.),
            (0., -1.),
            (0.7, 0.7),
            (-0.7, 0.7),
            (-0.7, -0.7),
            (0.7, -0.7),
        ] {
            for r in [9., 12., 15., 18.] {
                let p = (town.x + dx * r, town.z + dz * r);
                if !holds(p)
                    || ![-1., 1.].into_iter().all(|sign| {
                        map.is_land(p.0 + sign * dx * 2., p.1 + sign * dz * 2.)
                            && (1..=4).any(|n| {
                                let x = p.0 + sign * dz * n as f32;
                                let z = p.1 - sign * dx * n as f32;
                                map.on_map(x, z) && !map.is_land(x, z)
                            })
                    })
                {
                    continue;
                }
                let d = distance(p, enemy.point());
                if d < distance(here, enemy.point()) && best.is_none_or(|(s, _)| d < s) && clear(p)
                {
                    best = Some((d, p));
                }
            }
        }
        best.map(|(_, p)| p)
    }

    /// Local troops protect their own island. A soldier busy on another
    /// front or inside a castle never suppresses a local response.
    fn home_guard(&mut self, guard: &[&UnitView], threats: &[&UnitView]) {
        if lab_fixes("leash", self.player) { self.lab_turn_back(guard); }
        let mut posts = BTreeMap::new();
        let mut groups: BTreeMap<EntityId, (Point, Vec<EntityId>)> = BTreeMap::new();
        let mut intercepts: BTreeMap<EntityId, (Point, Vec<EntityId>)> = BTreeMap::new();
        let rally = self.waits_for_more(guard, threats);
        for (index, u) in guard.iter().enumerate() {
            if u.engaged {
                continue;
            }
            if let Some(post) = rally.filter(|&p| self.same_ground(p, u.point())) {
                if distance(post, u.point()) > 3. && (!u.moving || self.turn_comes(u)) {
                    self.march(vec![u.id], post);
                }
                continue;
            }
            let threat = threats
                .iter()
                .filter(|t| self.same_ground(t.point(), u.point()))
                .min_by(|a, b| {
                    distance(a.point(), u.point())
                        .total_cmp(&distance(b.point(), u.point()))
                        .then(a.id.cmp(&b.id))
                });
            if let Some(t) = threat.filter(|_| u.health > 35) {
                if u.moving && !self.turn_comes(u) {
                    continue;
                }
                intercepts
                    .entry(t.id)
                    .or_insert_with(|| (t.point(), vec![]))
                    .1
                    .push(u.id);
                continue;
            }
            if u.moving {
                continue;
            }
            let Some(town) = self.closest_town(u.point()) else {
                continue;
            };
            let post = posts.entry(town.id).or_insert_with(|| {
                let raided = self.where_raiders_would_come_back(town);
                raided.or_else(|| self.guard_post(town))
            });
            // A single order at a narrow post lets formation placement
            // spread the soldiers. Wounded troops recover near the town.
            if let Some(p) = post.filter(|_| u.health >= 75) {
                if distance(p, u.point()) > 3. {
                    groups
                        .entry(town.id)
                        .or_insert_with(|| (p, vec![]))
                        .1
                        .push(u.id);
                }
                continue;
            }
            let p = muster_post(town, index);
            if let Some(dest) = self
                .rules
                .map
                .nearest_land(p.0, p.1, 4)
                .filter(|&p| self.same_ground(town.point(), p))
            {
                if distance(dest, u.point()) > MUSTER_SLACK {
                    self.march(vec![u.id], dest);
                }
            }
        }
        for (_, (p, group)) in groups {
            self.march(group, p);
        }
        for (_, (p, group)) in intercepts {
            self.advance_on(group, p);
        }
    }

    /// Where its `guard` waits until it is enough of them, when `threats` on
    /// its land outnumber it ([`AiProfile::rallies_at`]): one by one they
    /// would only die one by one. On its land out of their sight, as near
    /// to where it trains the others as that allows. Nowhere once a town
    /// center is about to fall.
    fn waits_for_more(&self, guard: &[&UnitView], threats: &[&UnitView]) -> Option<Point> {
        let enough = guard.len() * 100 >= threats.len() * self.profile.rallies_at as usize;
        if self.profile.rallies_at == 0 || enough || self.age_order() > RALLIES_UNTIL {
            return None;
        }
        let nearest = threats.iter().min_by(|a, b| {
            let far = |t: &UnitView| {
                self.closest_town(t.point())
                    .map(|c| distance(c.point(), t.point()))
            };
            far(a)
                .unwrap_or(f32::MAX)
                .total_cmp(&far(b).unwrap_or(f32::MAX))
                .then(a.id.cmp(&b.id))
        })?;
        let town = self.closest_town(nearest.point())?;
        if town.health < LAST_STAND {
            return None;
        }
        let camp = self
            .own_buildings()
            .find(|b| b.building_type == BuildingType::Barracks && !b.under_construction)
            .map_or(town.point(), |b| b.point());
        let safe = |p: Point| {
            threats
                .iter()
                .all(|t| distance(t.point(), p) >= OUT_OF_SIGHT)
        };
        ways_out()
            .into_iter()
            .map(|(dx, dz)| (town.x + dx * WAITS_AT, town.z + dz * WAITS_AT))
            .filter_map(|(x, z)| self.rules.map.nearest_land(x, z, 3))
            .filter(|&p| self.rules.territory.owner_at(p.0, p.1) == Some(self.player))
            .filter(|&p| self.same_ground(p, town.point()) && safe(p))
            .min_by(|a, b| distance(*a, camp).total_cmp(&distance(*b, camp)))
    }

    /// Where the nearest raiders who are still about would come back to
    /// `town`: just inside the border, on their way there. Its guards wait
    /// for them here instead of at home, from where they would come too
    /// late.
    fn where_raiders_would_come_back(&self, town: &BuildingView) -> Option<Point> {
        let owner = |p: Point| self.rules.territory.owner_at(p.0, p.1);
        let about = |s: &Sighting| {
            s.unit_type.is_land_military()
                && s.seen_within(LURKS, self.now)
                && owner(s.point()) != Some(s.owner)
                && self.same_ground(s.point(), town.point())
        };
        let far = |p: &Point| distance(*p, town.point());
        let at = self
            .known_soldiers()
            .filter(|s| about(s))
            .map(|s| s.point())
            .min_by(|a, b| far(a).total_cmp(&far(b)))?;
        let on_the_way = |tiles: i32| {
            let part = (tiles as f32 / far(&at).max(1.)).min(1.);
            (at.0 + (town.x - at.0) * part, at.1 + (town.z - at.1) * part)
        };
        let border = (0..=LURKS_WITHIN).find(|t| owner(on_the_way(*t)) == Some(self.player))?;
        let (x, z) = on_the_way(border + WAITS_INSIDE);
        self.rules.map.nearest_land(x, z, 3)
    }

    /// An order to meet an intruder has no leash, so a soldier would follow
    /// one who runs all the way home, to where the others wait for him. Past
    /// [`CHASE`] he walks back to his post instead, unless he is at blows. An
    /// opponent that never sets out calls everyone back who is that far off,
    /// and Easy lets them run.
    fn call_off_the_chase(&mut self, guard: &[&UnitView], threats: &[&UnitView]) {
        let stays_home = self.profile.first_attack == u64::MAX;
        if self.profile.strategy == Strategy::Balanced && !stays_home {
            return;
        }
        let on_its_land = |id: EntityId| threats.iter().any(|t| t.id == id);
        for (index, u) in guard.iter().enumerate() {
            let follows = !u.in_range && u.target.is_some_and(|id| !on_its_land(id));
            if !follows && !(stays_home && u.engaged) {
                continue;
            }
            let Some(town) = self.closest_town(u.point()) else {
                continue;
            };
            if !self.has_strayed(u.point(), town.point()) {
                continue;
            }
            let (x, z) = muster_post(town, index);
            if let Some(post) = self.rules.map.nearest_land(x, z, 4) {
                self.march(vec![u.id], post);
            }
        }
    }

    /// Whether `at` is more than [`CHASE`] tiles outside the land around
    /// `town`, its nearest city.
    fn has_strayed(&self, at: Point, town: Point) -> bool {
        let far = distance(at, town);
        let back = (far - CHASE).max(0.) / far.max(1.);
        let x = town.0 + (at.0 - town.0) * back;
        let z = town.1 + (at.1 - town.1) * back;
        self.rules.territory.owner_at(x, z) != Some(self.player)
    }

    fn rally(&mut self, units: &[&UnitView]) {
        let mut rallies: BTreeMap<EntityId, (Point, Vec<EntityId>)> = BTreeMap::new();
        for u in units {
            let Some(t) = self.closest_town(u.point()) else {
                continue;
            };
            let rally = rallies.entry(t.id).or_insert_with(|| {
                let p = muster_post(t, 2);
                let dest = self
                    .rules
                    .map
                    .nearest_land(p.0, p.1, 4)
                    .filter(|&p| self.same_ground(p, t.point()))
                    .unwrap_or(t.point());
                (dest, vec![])
            });
            rally.1.push(u.id);
        }
        for (_, (p, group)) in rallies {
            self.march(group, p);
        }
    }

    /// Wait for a viable wave, and send everyone who is fit for it. Only an
    /// isolationist leaves a guard at home.
    pub(super) fn command_army(&mut self, campaign: &mut Campaign) {
        let Some(home) = self.towns().next() else {
            return;
        };
        if self.retake_the_capital() {
            campaign.sortie = None;
            return;
        }
        let threats: Vec<_> = self
            .view
            .units
            .iter()
            .filter(|u| {
                u.owner != self.player
                    && !u.owner.is_neutral()
                    && u.inside.is_none()
                    && u.unit_type.is_land_military()
                    && self.rules.map.is_land(u.x, u.z)
                    && self.rules.territory.owner_at(u.x, u.z) == Some(self.player)
            })
            .collect();
        self.open_its_castles(&threats);
        let (engines, mut army): (Vec<_>, Vec<_>) = self
            .army()
            .into_iter()
            .partition(|u| ENGINES.contains(&u.unit_type));
        if army.is_empty() {
            if campaign.sortie.take().is_some() {
                campaign.retry_at = self.now + RECOVER;
            }
            self.park(&engines);
            return;
        }
        // Keep the tutorial and Easy attack orders simple. All levels
        // answer intruders with troops on the correct island.
        if self.profile.strategy == Strategy::Balanced {
            self.call_off_the_chase(&army, &threats);
            self.lab_held(threats.len(), army.len(), !threats.is_empty(), self.profile.soldiers.max(self.army_wanted() * 2 / 3).max(2) as usize);
            if !threats.is_empty() {
                self.home_guard(&army, &threats);
            } else if !self.attack() {
                self.muster_soldiers();
            }
            return;
        }
        let sails = self.has_a_finished(BuildingType::Dockyard);
        if campaign.sortie.is_none() && self.now >= campaign.retry_at { self.lab_held(threats.len(), army.len(), threats.len() * FEW_INTRUDERS > army.len(), self.least_wave()); }
        let mut besieging = vec![];
        // In a match won by land: a rival who wins it before long unless a
        // city of theirs falls, and a countdown of its own to sit out.
        let (rush, winning) = (self.must_take_a_city(), self.winning());
        if let Some((leader, _)) = rush {
            // Wherever its soldiers are, they go there: from another rival's
            // city, and on from one of the leader's that wasn't enough.
            let elsewhere = |s: &Sortie| s.enemy != leader || self.towns().any(|t| t.id == s.city);
            if campaign.sortie.as_ref().is_some_and(elsewhere) {
                campaign.sortie = None;
                campaign.retry_at = self.now;
            }
        }
        if let Some(mut s) = campaign.sortie.take() {
            let mut field = vec![];
            army.retain(|u| {
                if s.main.contains(&u.id) || s.wing.contains(&u.id) {
                    field.push(*u);
                    false
                } else {
                    true
                }
            });
            let with = |s: &Sortie| -> Vec<&UnitView> {
                let along = engines.iter().copied();
                along.filter(|u| s.engines.contains(&u.id)).collect()
            };
            let taken = self
                .towns()
                .find(|t| t.id == s.city && t.assimilating)
                .filter(|_| !field.is_empty());
            let target = self
                .enemy_cities()
                .find(|t| t.id == s.city && t.owner == s.enemy);
            let age = self.now.saturating_sub(s.started);
            // An army with a city all but in its hands takes it first: that
            // may well put whoever is at its own gates out of the match.
            let at_the_city = target.map_or(0, |t| {
                let near = |u: &&&UnitView| distance(u.point(), t.point()) <= CLOSE_QUARTERS;
                field.iter().filter(near).count()
            });
            // Nothing at home matters more than a countdown it can stop.
            let against_the_clock = self.rival_winning().is_some_and(|(r, _)| r == s.enemy);
            let emergency = !against_the_clock
                && threats.len() > army.len()
                && threats
                    .iter()
                    .any(|u| distance(home.point(), u.point()) < 12.)
                && (at_the_city < 3 || at_the_city < 2 * self.enemy_near(&field));
            let mut emergency = emergency;
            if emergency && lab_fixes("trade", self.player) && !field.is_empty() {
                let far = field.iter().map(|u| distance(u.point(), home.point())).sum::<f32>() / field.len() as f32;
                if let Some(t) = target.filter(|t| far > 90. && field.iter().any(|u| distance(u.point(), t.point()) < far)) {
                    emergency = false;
                    if s.phase == Phase::Gathering { s.phase = Phase::Assault; self.close_in(&mut s, home.point(), t, &field); }
                }
            }
            // A long crossing can use most of the march allowance. Keep
            // fighting at the objective instead of lifting a working siege:
            // one with half of those who set out still at it, not the last
            // archer, whose arrows a city hardly feels.
            let works = field.iter().any(|u| u.in_range) && field.len() * 2 >= s.sent as usize;
            let timed_out = age >= MAX_MARCH && !works || age >= 2 * MAX_MARCH;
            let stalled =
                s.phase == Phase::Assault && field.iter().all(|u| !u.engaged && !u.moving);
            // Its own countdown calls everyone home who isn't at the city. So
            // does a rival's that has stopped, if they were sent out for that
            // against more than they can beat.
            let outnumbered = target.is_some_and(|t| field.len() * 10 < self.held_by(t) * 9);
            let over = s.rush && !against_the_clock;
            let stays_home = at_the_city < 3 && (winning || over && outnumbered);
            let overtaken = !against_the_clock
                && target.is_some_and(|t| self.is_overtaken(home, t, &field, army.len()));
            s.rush |= against_the_clock;
            s.rush &= !over;
            if let Some(t) = taken {
                s.phase = Phase::Holding;
                self.hold(&field, t, &threats);
                besieging.clone_from(&s.engines);
                campaign.sortie = Some(s);
            } else if let Some(t) = target.filter(|t| {
                !(emergency || timed_out || stalled || stays_home || overtaken)
                    && (sails || !self.across_water(home, t))
            }) {
                let mut wounded = vec![];
                field.retain(|u| {
                    let leaves = u.health as f32 <= lab_count("HURT", self.player, HURT as f32) && s.sent as f32 >= lab_count("SPARES", self.player, SPARES_ITS_WOUNDED as f32);
                    if leaves {
                        wounded.push(*u);
                    }
                    !leaves
                });
                // Whoever recovers stays behind, even after healing.
                let mut hurt = vec![];
                if lab_fixes("wounded", self.player) { field.retain(|u| if u.health <= 35 { hurt.push(*u); false } else { true }); }
                self.rally(&hurt);
                s.main.retain(|id| field.iter().any(|u| u.id == *id));
                s.wing.retain(|id| field.iter().any(|u| u.id == *id));
                s.engines.retain(|id| engines.iter().any(|u| u.id == *id));
                self.rally(&wounded);
                let sent = (s.sent as usize).max(2);
                let broken = field.len() * 2 < sent && self.enemy_near(&field) > field.len();
                if broken || field.is_empty() || !self.continue_sortie(&mut s, home, t, &field) {
                    self.rally(&field);
                    self.rally(&with(&s));
                    campaign.retry_at = self.now + RECOVER;
                } else {
                    besieging.clone_from(&s.engines);
                    campaign.sortie = Some(s);
                }
            } else {
                // Recall a threatened capital's field army; leave successful
                // attackers near their newly captured town.
                if !self.towns().any(|t| t.id == s.city) {
                    if overtaken && self.enemy_near(&field) > 0 {
                        // Whoever turns his back on them is shot at all the
                        // way home.
                        self.advance_on(ids(&field), home.point());
                    } else {
                        self.rally(&field);
                    }
                    self.rally(&with(&s));
                }
                campaign.retry_at = self.now + RECOVER;
            }
        } else if let Some((leader, left)) = rush {
            if self.now >= campaign.retry_at {
                campaign.sortie = self.rush_a_city(leader, left, home, sails, (&army, &engines));
            }
            if let Some(s) = &campaign.sortie {
                army.retain(|u| !s.main.contains(&u.id) && !s.wing.contains(&u.id));
                besieging.clone_from(&s.engines);
            }
        } else if threats.len() * FEW_INTRUDERS <= army.len()
            && !winning
            && self.now >= campaign.retry_at
            && self.now >= self.profile.first_attack
        {
            let fit = |u: &&UnitView| {
                u.health >= 75 && !u.engaged && (sails || self.same_ground(u.point(), home.point()))
            };
            let mut ready: Vec<_> = army.iter().copied().filter(fit).collect();
            let wave = self.wave_size(ready.len());
            if ready.len() >= self.least_wave() {
                // For a city it outnumbers, at once. For one held about as
                // well as it could attack it, only after waiting for a
                // better chance, and for a stronger one after twice as long.
                // With most of its army up and plenty in store to replace
                // it, it needn't wait: whoever can't keep up breaks first.
                let relentless = self.can_replace_an_army()
                    && self.army_size() >= self.most_of_the_army()
                    && !self.climbs_early();
                let since = campaign.retry_at.max(self.profile.first_attack);
                let waited = self.now.saturating_sub(since);
                let patience = self.patience();
                let close = self.rival_close();
                // Never with an army about as large on its way here instead.
                let goal = self.objective(home, sails).filter(|(t, _)| {
                    let way = distance(home.point(), t.point());
                    self.army_about(home, way) * 100 < ready.len() * lab_percent("WARY", self.player).map_or(WARY, |n| n as usize)
                });
                if let Some((t, _)) = goal.filter(|(t, held)| {
                    wave * 3 >= held * 4
                        || relentless
                        || close == Some(t.owner) && wave * 10 >= held * 9
                        || waited >= patience && wave * 10 >= held * 9
                        || waited >= 2 * patience
                }) {
                    // Horsemen first, who make up the wing. Whoever is
                    // trained from now on stays home.
                    ready.sort_by_key(|u| (!RIDDEN.contains(&u.unit_type), u.id));
                    ready.truncate(wave);
                    let train: Vec<_> = engines.iter().copied().filter(fit).collect();
                    let s = self.launch(home, t, &ready, &train);
                    army.retain(|u| !ready.iter().any(|v| v.id == u.id));
                    besieging.clone_from(&s.engines);
                    campaign.sortie = Some(s);
                }
            }
        }
        self.man_its_castles(&mut army, &threats);
        self.call_off_the_chase(&army, &threats);
        self.home_guard(&army, &threats);
        let parked: Vec<_> = engines
            .into_iter()
            .filter(|u| !besieging.contains(&u.id))
            .collect();
        self.park(&parked);
    }

    /// Everyone who can go, off to the city of `leader` whose fall stops
    /// their countdown soonest: near, or held by few. At once if they
    /// outnumber those who hold it, or else when they must leave to have it
    /// in the `left` ticks there are. Nobody goes who can't be there by then.
    fn rush_a_city(
        &mut self,
        leader: PlayerId,
        left: u64,
        home: &BuildingView,
        sails: bool,
        (army, engines): (&[&UnitView], &[&UnitView]),
    ) -> Option<Sortie> {
        let fit = |u: &&UnitView| {
            u.health >= FIT_FOR_A_RUSH
                && !u.in_range
                && (sails || self.same_ground(u.point(), home.point()))
        };
        let ready: Vec<_> = army.iter().copied().filter(fit).collect();
        let train: Vec<_> = engines.iter().copied().filter(fit).collect();
        if ready.len() < 2 {
            return None;
        }
        let far = |t: &BuildingView| {
            let all: f32 = ready.iter().map(|u| distance(u.point(), t.point())).sum();
            all / ready.len() as f32
        };
        let (_, t, far, held) = self
            .enemy_cities()
            .filter(|t| t.owner == leader && (sails || !self.across_water(home, t)))
            .map(|t| {
                let (far, held) = (far(t), self.held_by(t));
                (far + held as f32 * DEFENDER_COST, t, far, held)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)))?;
        let march = (far / SLOWEST) as u64 * SECOND;
        let must_leave = left <= march + SIEGE + RECOVER;
        if left <= march || !(must_leave || ready.len() * 3 >= held * 4) {
            return None;
        }
        let mut s = self.launch(home, t, &ready, &train);
        s.rush = true;
        Some(s)
    }

    /// The most soldiers of one rival who are out and could be at `home` before
    /// an army with so long a `way` to go is where it is going. Those who
    /// have left the place it last saw them at may be anywhere. Those on their
    /// own land guard that. After [`WARY_UNTIL`] it minds none of them.
    fn army_about(&self, home: &BuildingView, way: f32) -> usize {
        if self.age_order() > WARY_UNTIL {
            return 0;
        }
        if lab_named("OLD", self.player) && lab_undoes("wary") { return 0; }
        if lab_percent("WARYAGES", self.player).is_some_and(|last| self.age_order() as u32 > last) { return 0; }
        let mut about: BTreeMap<PlayerId, usize> = BTreeMap::new();
        for s in self.known_soldiers() {
            let (x, z) = s.point();
            let is_out = self.rules.territory.owner_at(x, z) != Some(s.owner);
            let comes = !s.there || is_out && distance((x, z), home.point()) < way;
            if s.unit_type.is_land_military() && comes {
                *about.entry(s.owner).or_default() += 1;
            }
        }
        about.into_values().max().unwrap_or(0)
    }

    /// Whether `field`, on its way to `t`, had better turn back: it is nearer
    /// to `home`, and a rival's army about as large could be there before it
    /// is at `t`, with a `guard` of fewer at home.
    fn is_overtaken(
        &self,
        home: &BuildingView,
        t: &BuildingView,
        field: &[&UnitView],
        guard: usize,
    ) -> bool {
        let far = |to: Point| {
            field.iter().map(|u| distance(u.point(), to)).sum::<f32>() / field.len().max(1) as f32
        };
        let left = far(t.point());
        let about = self.army_about(home, left);
        far(home.point()) < left && about > guard && about * 100 >= field.len() * lab_percent("WARY", self.player).map_or(WARY, |n| n as usize)
    }

    /// How long it waits for a city it outnumbers ([`PATIENCE`], as its
    /// strategy has it).
    fn patience(&self) -> u64 {
        match self.profile.strategy {
            Strategy::Warmonger => PATIENCE / 2,
            Strategy::Isolationist => PATIENCE * 3 / 2,
            _ => PATIENCE,
        }
    }

    /// Keep city `t`, just taken, until it has settled: meet whoever comes to
    /// take it back, and otherwise stay close by.
    fn hold(&mut self, field: &[&UnitView], t: &BuildingView, threats: &[&UnitView]) {
        let near = |u: &UnitView| distance(u.point(), t.point()) <= HOLDS_WITHIN;
        let mut back = vec![];
        let mut meets: BTreeMap<EntityId, (Point, Vec<EntityId>)> = BTreeMap::new();
        for u in field {
            if u.engaged || u.moving && !self.turn_comes(u) {
                continue;
            }
            let threat = threats.iter().filter(|t| near(t)).min_by(|a, b| {
                distance(a.point(), u.point())
                    .total_cmp(&distance(b.point(), u.point()))
                    .then(a.id.cmp(&b.id))
            });
            if let Some(threat) = threat {
                let (_, group) = meets
                    .entry(threat.id)
                    .or_insert_with(|| (threat.point(), vec![]));
                group.push(u.id);
            } else if !u.moving && distance(u.point(), t.point()) > STAYS_WITHIN {
                back.push(u.id);
            }
        }
        for (at, group) in meets.into_values() {
            self.advance_on(group, at);
        }
        self.advance_on(back, t.point());
    }

    /// The fewest soldiers it sets out with: two thirds of its opening army
    /// in the first age, and half of what it wants after.
    fn least_wave(&self) -> usize {
        let grown = if self.climbs_early() {
            0
        } else {
            self.army_wanted() / 2
        };
        self.first_wave().max(grown).max(2) as usize
    }

    /// How many of `ready` soldiers go: everyone, since one more there does
    /// more than one left at home. Those it trains meanwhile guard its
    /// cities. Only an isolationist keeps a quarter of them back.
    fn wave_size(&self, ready: usize) -> usize {
        match self.profile.strategy {
            Strategy::Isolationist => ready - ready / 4,
            _ => ready,
        }
    }

    /// Whether its army may set out within `ticks` for a city it picks by who
    /// holds it: nobody is out now, and most of those it goes with are up.
    /// Easy goes for the nearest, whoever holds it.
    pub(super) fn may_march_within(&self, campaign: &Campaign, ticks: u64) -> bool {
        self.profile.strategy != Strategy::Balanced
            && campaign.sortie.is_none()
            && self.goes_to_war_within(ticks)
            && self.now + ticks >= campaign.retry_at
            && self.soldiers().count() * 4 >= self.least_wave() * 3
    }

    /// The enemy city its army goes for next, as far as it can tell now.
    pub(super) fn war_aim(&self) -> Option<&'a BuildingView> {
        let home = self.towns().next()?;
        let sails = self.has_a_finished(BuildingType::Dockyard);
        self.objective(home, sails).map(|(city, _)| city)
    }

    /// The enemy city to go for, and what holds it, in soldiers: the
    /// nearest, but one held by few before one held by many, and a capital
    /// that puts its owner out of the match before either.
    fn objective(&self, home: &BuildingView, sails: bool) -> Option<(&'a BuildingView, usize)> {
        self.enemy_cities()
            .filter(|t| sails || !self.across_water(home, t))
            .map(|t| {
                let held = self.held_by(t);
                let decisive = self.rules.victory == VictoryCondition::Capital
                    && self.view.capitals.get(&t.owner) == Some(&t.id);
                let close = self.rival_close() == Some(t.owner);
                let pull = match (decisive, close) {
                    (true, _) => CAPITAL_PULL,
                    (false, true) => LEADER_PULL,
                    (false, false) => 0.,
                };
                let far = distance(home.point(), t.point());
                (far + held as f32 * DEFENDER_COST - pull, t, held)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)))
            .map(|(_, t, held)| (t, held))
    }

    /// What stands between an attacker and city `t`, as far as it knows: its
    /// owner's soldiers near it, a quarter of those further off (few of whom
    /// come back in time), those it trains meanwhile, and what shoots there,
    /// in soldiers. Without a look at it lately, it counts on half as many
    /// as it has itself.
    fn held_by(&self, t: &BuildingView) -> usize {
        let near = |at: Point| distance(at, t.point()) <= HOLDS_WITHIN;
        let quarters: usize = self
            .known_soldiers()
            .filter(|s| s.owner == t.owner && s.unit_type.is_land_military())
            .map(|s| if s.there && near(s.point()) { 4 } else { 1 })
            .sum();
        let guess = if self.news_of(t) > OLD_NEWS {
            self.soldiers().count() / 2
        } else {
            0
        };
        // Where they are trained, there will be more by the time it comes.
        let trained = self.view.buildings.iter().any(|b| {
            b.owner == t.owner
                && !b.under_construction
                && matches!(
                    b.building_type,
                    BuildingType::Barracks | BuildingType::Stable
                )
        });
        let coming = if trained {
            REINFORCED + self.age_order() as usize
        } else {
            0
        };
        let soldiers = quarters.div_ceil(4).max(guess) + coming;
        let walls: usize = self
            .view
            .buildings
            .iter()
            .filter(|b| b.owner == t.owner && !b.under_construction && near(b.point()))
            .map(|b| match b.building_type {
                BuildingType::Castle => CASTLE_WORTH,
                BuildingType::Temple => TEMPLE_WORTH,
                _ => 0,
            })
            .sum();
        soldiers + walls
    }

    /// Its capital in a rival's hands, in a match where that puts it out
    /// once the city has settled (or with no other city left): every soldier
    /// who can get there goes to take it back. Returns whether there is one
    /// to take back.
    pub(super) fn retake_the_capital(&mut self) -> bool {
        let last = self.towns().next().is_none();
        if self.profile.strategy == Strategy::Balanced
            || !(last || self.rules.victory == VictoryCondition::Capital)
        {
            return false;
        }
        let capital = self.view.capitals.get(&self.player).copied();
        let Some(lost) = self
            .view
            .buildings
            .iter()
            .find(|b| Some(b.id) == capital && b.owner != self.player)
        else {
            return false;
        };
        let sails = self.has_a_finished(BuildingType::Dockyard);
        let troops: Vec<EntityId> = self
            .army()
            .into_iter()
            .filter(|u| sails || self.same_ground(u.point(), lost.point()))
            .filter(|u| !u.in_range && ((!u.engaged && !u.moving) || self.turn_comes(u)))
            .map(|u| u.id)
            .collect();
        if !troops.is_empty() {
            self.commands.push(GameCommand::Attack {
                entities: troops,
                target: lost.id,
            });
        }
        true
    }

    /// Engines with no siege to go to wait by the nearest town, out of the
    /// way of its soldiers.
    fn park(&mut self, engines: &[&UnitView]) {
        for (index, u) in engines.iter().enumerate() {
            if u.engaged || u.moving {
                continue;
            }
            let Some(town) = self.closest_town(u.point()) else {
                continue;
            };
            let (x, z) = muster_post(town, index);
            let post = self
                .rules
                .map
                .nearest_land(x, z + 6., 4)
                .filter(|&p| self.same_ground(town.point(), p));
            if let Some(p) = post.filter(|&p| distance(p, u.point()) > 4.) {
                self.march(vec![u.id], p);
            }
        }
    }

    fn enemy_near(&self, group: &[&UnitView]) -> usize {
        self.view
            .units
            .iter()
            .filter(|e| {
                e.owner != self.player
                    && !e.owner.is_neutral()
                    && e.inside.is_none()
                    && e.unit_type.is_land_military()
                    && group.iter().any(|u| distance(e.point(), u.point()) <= 7.)
            })
            .count()
    }

    /// Trace from the objective towards home until leaving its island.
    /// The landing order is on land; the escort's order is on the wet side.
    pub(super) fn beach(&self, home: &BuildingView, t: &BuildingView) -> Option<(Point, Point)> {
        let len = distance(home.point(), t.point()).max(1.);
        let mut land = t.point();
        for step in 1..=len.ceil() as u32 {
            let f = step as f32 / len;
            let p = (
                (t.x + (home.x - t.x) * f).round(),
                (t.z + (home.z - t.z) * f).round(),
            );
            if !self.rules.map.is_land(p.0, p.1) {
                return Some((land, p));
            }
            if !self.same_ground(p, t.point()) {
                break;
            }
            land = p;
        }
        None
    }

    fn escort(&mut self, sea: Point) {
        if self.profile.warships > 0 {
            return; // They have their own orders (`fleet.rs`).
        }
        let ships = self
            .view
            .units
            .iter()
            .filter(|u| {
                u.owner == self.player
                    && u.unit_type == UnitType::Warship
                    && u.inside.is_none()
                    && !u.engaged
                    && !u.moving
                    && distance(u.point(), sea) > 3.
            })
            .map(|u| u.id)
            .collect();
        self.advance_on(ships, sea);
    }

    fn launch(
        &mut self,
        home: &BuildingView,
        t: &BuildingView,
        ready: &[&UnitView],
        engines: &[&UnitView],
    ) -> Sortie {
        let mut s = Sortie {
            city: t.id,
            enemy: t.owner,
            started: self.now,
            main: ids(ready),
            wing: vec![],
            phase: Phase::Assault,
            engines: ids(engines),
            sent: ready.len() as u32,
            rush: false,
        };
        if self.across_water(home, t) {
            if let Some((beach, sea)) = self.beach(home, t) {
                let land = self.shore(home.point(), t).or(beach);
                self.escort(sea);
                // The horsemen wait, to land with the rest.
                let (_, afoot) = by_mount(ready);
                self.march(ids(&afoot), land);
                self.march(s.engines.clone(), land);
                s.phase = Phase::Crossing;
                return s;
            }
        }
        let far = distance(home.point(), t.point()) >= NEAR_TARGET;
        if far && (s.main.len() + s.engines.len()) as f32 >= lab_count("GATHERS", self.player, GATHERS_FROM as f32) {
            self.advance_on(s.main.clone(), t.point());
            self.march(s.engines.clone(), t.point());
            s.phase = Phase::Gathering;
            return s;
        }
        self.split_attack(&mut s, home.point(), t);
        s
    }

    /// How far from city `t` a wave coming from the direction of `from` halts
    /// to gather: [`HALT_SHORT`] of its owner's land.
    fn halts_at(&self, from: Point, t: &BuildingView) -> f32 {
        let len = distance(from, t.point()).max(1.);
        let border = LAND_REACH.step_by(3).map(|out| out as f32).find(|out| {
            let x = t.x + (from.0 - t.x) * out / len;
            let z = t.z + (from.1 - t.z) * out / len;
            self.rules.territory.owner_at(x, z) != Some(t.owner)
        });
        border.unwrap_or(*LAND_REACH.end() as f32) + lab_count("HALT", self.player, HALT_SHORT)
    }

    pub(super) fn strike(&mut self, entities: Vec<EntityId>, target: EntityId) {
        if !entities.is_empty() {
            self.commands.push(GameCommand::Attack { entities, target });
        }
    }

    /// The assault of a wave that has got together: the engines and those on
    /// foot go for the city, and the horsemen follow once those are at grips
    /// ([`Phase::Closing`]). Sent off at once they would be there first, and
    /// alone.
    fn close_in(&mut self, s: &mut Sortie, from: Point, t: &BuildingView, field: &[&UnitView]) {
        let (mounted, afoot) = by_mount(field);
        if mounted.is_empty() || afoot.is_empty() {
            self.split_attack(s, from, t);
            return;
        }
        (s.main, s.wing) = (ids(&afoot), ids(&mounted));
        self.advance_on(s.main.clone(), t.point());
        self.strike(s.engines.clone(), t.id);
        s.phase = Phase::Closing;
    }

    /// A dry spot beside city `t`, on its landmass, for a wing coming from
    /// the direction of `from` to turn in from.
    fn flank(&self, from: Point, t: &BuildingView) -> Option<Point> {
        let len = distance(from, t.point()).max(1.);
        let (dx, dz) = ((from.0 - t.x) / len, (from.1 - t.z) / len);
        let side = if self.player.0.is_multiple_of(2) {
            1.
        } else {
            -1.
        };
        [side, -side].into_iter().find_map(|sign| {
            let (x, z) = (
                t.x + dx * 4. - sign * dz * 10.,
                t.z + dz * 4. + sign * dx * 10.,
            );
            let p = self.rules.map.nearest_land(x, z, 3)?;
            self.same_ground(p, t.point()).then_some(p)
        })
    }

    /// Turn one wing off the direct approach, then converge from two sides.
    /// Pick a dry turning point belonging to the target's landmass.
    fn split_attack(&mut self, s: &mut Sortie, from: Point, t: &BuildingView) {
        let n = s.main.len();
        if n >= 3 {
            let riders = s.main.iter().filter(|id| self.view.units.iter().any(|u| u.id == **id && RIDDEN.contains(&u.unit_type))).count();
            let whole = lab_fixes("split", self.player) && (riders < 2 || riders.min((n / 3).clamp(2, 8)) >= n);
            if let Some(p) = self.flank(from, t).filter(|_| !whole) {
                let wing = if n == 3 { 1 } else { (n / 3).clamp(2, 8) };
                let wing = if lab_fixes("split", self.player) { wing.min(riders) } else { wing };
                s.wing = s.main.drain(..wing).collect();
                self.march(s.wing.clone(), p);
                s.phase = Phase::Turning;
            }
        }
        // The engines strike the city itself, from as far off as they
        // reach: behind the troops.
        self.advance_on(s.main.clone(), t.point());
        self.strike(s.engines.clone(), t.id);
    }

    /// Only raid a staffed, exposed workplace the wing can actually see
    /// on its approach. Do not chase a worker through the whole empire.
    fn raid_target(&self, wing: &[&UnitView], t: &BuildingView) -> Option<&'a BuildingView> {
        self.view
            .buildings
            .iter()
            .filter(|b| {
                b.owner == t.owner
                    && b.slots.is_some()
                    && !b.under_construction
                    && !b.assimilating
                    && distance(t.point(), b.point()) > 5.
                    && distance(t.point(), b.point()) <= BORDER_RADIUS
                    && self.same_ground(t.point(), b.point())
                    && wing.iter().any(|u| {
                        self.rules
                            .data
                            .unit_defs
                            .for_type(u.unit_type)
                            .is_some_and(|d| distance(b.point(), u.point()) <= d.sight)
                    })
                    && self.view.units.iter().any(|u| {
                        u.owner == t.owner
                            && (u.inside == Some(b.id)
                                || matches!(u.task, Some(Task::Work { building, .. }) if building == b.id))
                    })
                    && !self.view.units.iter().any(|u| {
                        u.owner == t.owner
                            && u.inside.is_none()
                            && u.unit_type.is_land_military()
                            && distance(u.point(), b.point()) < 5.
                    })
                    && !self.view.buildings.iter().any(|g| {
                        g.owner == t.owner
                            && g.building_type == BuildingType::Castle
                            && !g.under_construction
                            && distance(g.point(), b.point()) < 8.
                    })
            })
            .min_by(|a, b| {
                distance(wing[0].point(), a.point())
                    .total_cmp(&distance(wing[0].point(), b.point()))
                    .then(a.id.cmp(&b.id))
            })
    }

    /// The next step of a wave in the field. False once there is none: it
    /// never got together.
    fn continue_sortie(
        &mut self,
        s: &mut Sortie,
        home: &BuildingView,
        t: &BuildingView,
        field: &[&UnitView],
    ) -> bool {
        let age = self.now.saturating_sub(s.started);
        let shore = self.shore(home.point(), t);
        let ashore = |u: &&UnitView| self.same_ground(u.point(), t.point());
        if shore == Shore::Closed && !field.iter().any(ashore) {
            return false;
        }
        if matches!(
            s.phase,
            Phase::Closing | Phase::Turning | Phase::Raid { .. }
        ) {
            // The horsemen come in from the side, unless the others need
            // them at once.
            let main = field.iter().copied().filter(|u| s.main.contains(&u.id));
            let main: Vec<&UnitView> = main.collect();
            if self.resisted(&main, t) || !self.held_up(&main, t).at.is_empty() {
                s.phase = Phase::Assault;
            }
        }
        if matches!(s.phase, Phase::Closing | Phase::Turning | Phase::Raid { .. }) && lab_fixes("early", self.player) {
            let main: Vec<&UnitView> = field.iter().copied().filter(|u| s.main.contains(&u.id)).collect();
            self.press_the_assault(&main, t);
        }
        match s.phase {
            Phase::Gathering => {
                if lab_fixes("leash", self.player) { self.lab_march_on(field, t); }
                let engines: Vec<&UnitView> = self
                    .view
                    .units
                    .iter()
                    .filter(|u| s.engines.contains(&u.id))
                    .collect();
                // Whoever is nearly there halts, unless it has a fight on
                // its hands.
                let steady = if lab_fixes("there", self.player) { 4. } else { 0. };
                let there = |u: &UnitView| distance(u.point(), t.point()) <= self.halts_at(u.point(), t) + if u.moving { 0. } else { steady };
                let left_behind: Vec<EntityId> = field.iter().filter(|u| steady > 0. && !u.moving && !u.engaged && !there(u)).map(|u| u.id).collect();
                let halting: Vec<EntityId> = field
                    .iter()
                    .chain(&engines)
                    .filter(|u| u.moving && !u.in_range && there(u))
                    .map(|u| u.id)
                    .collect();
                let (come, behind): (Vec<&UnitView>, Vec<&UnitView>) =
                    field.iter().partition(|u| there(u));
                let engines_come = engines.iter().filter(|u| there(u)).count();
                let all =
                    come.len() as f32 * 100. >= field.len() as f32 * lab_count("COME", self.player, 75.) && (lab_fixes("engines", self.player) || engines_come * 4 >= engines.len() * 3);
                let march = (distance(home.point(), t.point()) / SLOWEST) as u64 * SECOND;
                // Nor do they wait past the time a countdown leaves them.
                let clock = self.rival_winning().filter(|(rival, _)| *rival == s.enemy);
                let short = clock.is_some_and(|(_, left)| left <= SIEGE);
                // The way round a lake or a mountain takes longer than that:
                // nobody is late while most of them are still walking.
                let walking = behind.iter().filter(|u| u.moving).count();
                let late = short || age >= march + CAMP_PATIENCE && (walking * 2 <= field.len() || lab_fixes("nolate", self.player));
                if all || late {
                    // Whoever hasn't come by now isn't coming: enough of
                    // them for the city, or none of them go.
                    let enough = clock.is_some()
                        || come.len() * 2 >= field.len()
                        || come.len() >= 2 && come.len() * 3 >= self.held_by(t) * 4;
                    if !enough {
                        return false;
                    }
                    s.phase = Phase::Assault;
                    let from = come.first().map_or(home.point(), |u| u.point());
                    self.close_in(s, from, t, field);
                } else {
                    if !halting.is_empty() {
                        self.commands.push(GameCommand::Stop { entities: halting });
                    }
                    if !lab_fixes("nomarch", self.player) { self.march_on(&behind, t.point()); }
                }
            }
            Phase::Crossing => {
                let landed: Vec<_> = field
                    .iter()
                    .filter(|u| self.same_ground(u.point(), t.point()))
                    .collect();
                if landed.len() * 3 >= field.len() * 2 || age >= MAX_MARCH / 2 {
                    // Keep the formation together until the bulk is ashore.
                    let point = landed.first().map_or(field[0].point(), |u| u.point());
                    s.phase = Phase::Assault;
                    self.close_in(s, point, t, field);
                } else if let Some((beach, sea)) = self.beach(home, t) {
                    // Whoever has found the beach walled up rows on.
                    let afloat = field.iter().copied().filter(|u| self.is_afloat(u));
                    self.go_round(afloat.collect(), t);
                    let land = shore.or(beach);
                    // A ship commissioned after departure can still help.
                    self.escort(sea);
                    let (mounted, afoot) = by_mount(field);
                    let lead = distance(home.point(), land) * HEAD_START;
                    if afoot.is_empty() || age >= lead as u64 * SECOND {
                        let waiting: Vec<_> = mounted
                            .into_iter()
                            .filter(|u| !u.moving && !u.engaged)
                            .filter(|u| self.same_ground(u.point(), home.point()))
                            .collect();
                        self.march(ids(&waiting), land);
                    }
                }
            }
            Phase::Closing => {
                let (horsemen, afoot): (Vec<&UnitView>, Vec<&UnitView>) =
                    field.iter().partition(|u| s.wing.contains(&u.id));
                let first = afoot
                    .iter()
                    .find(|u| u.in_range || distance(u.point(), t.point()) <= CLOSE_QUARTERS);
                if first.is_some() || afoot.is_empty() {
                    let from = first.map_or(home.point(), |u| u.point());
                    match self.flank(from, t).filter(|_| horsemen.len() >= 2) {
                        Some(p) => {
                            self.march(ids(&horsemen), p);
                            s.phase = Phase::Turning;
                        }
                        None => {
                            self.advance_on(ids(&horsemen), t.point());
                            s.phase = Phase::Assault;
                        }
                    }
                }
            }
            Phase::Turning => {
                let wing: Vec<_> = field
                    .iter()
                    .copied()
                    .filter(|u| s.wing.contains(&u.id))
                    .collect();
                if wing.is_empty() {
                    s.phase = Phase::Assault;
                    return true;
                }
                if let Some(b) = self.raid_target(&wing, t) {
                    self.commands.push(GameCommand::Attack {
                        entities: ids(&wing),
                        target: b.id,
                    });
                    s.phase = Phase::Raid {
                        plot: b.id,
                        until: self.now + 18 * SECOND,
                    };
                } else if wing.iter().filter(|u| !u.moving).count() * 2 >= wing.len() {
                    self.advance_on(ids(&wing), t.point());
                    s.phase = Phase::Assault;
                }
            }
            Phase::Raid { plot, until } => {
                let wing: Vec<_> = field
                    .iter()
                    .copied()
                    .filter(|u| s.wing.contains(&u.id))
                    .collect();
                if self.now >= until
                    || !self
                        .view
                        .buildings
                        .iter()
                        .any(|b| b.id == plot && b.owner == t.owner)
                    || self.enemy_near(&wing) >= wing.len()
                    || wing.iter().all(|u| !u.engaged)
                {
                    self.advance_on(ids(&wing), t.point());
                    s.phase = Phase::Assault;
                }
            }
            Phase::Assault => self.press_the_assault(field, t),
            // Taken back from it: at it again.
            Phase::Holding => {
                s.phase = Phase::Assault;
                self.press_the_assault(field, t);
            }
        }
        true
    }
}

impl Campaign {
    /// For the lab: its expedition in a few words.
    #[allow(dead_code)]
    pub(super) fn lab_says(&self) -> String {
        self.sortie.as_ref().map_or("at home".into(), |s| format!("for city {} of p{}, {} and {} strong, {:?}", s.city.0, s.enemy.0, s.main.len(), s.wing.len(), s.phase))
    }
    #[allow(dead_code)]
    pub(super) fn lab_sortie(&self) -> Option<(u64, u32)> {
        self.sortie.as_ref().map(|s| (s.city.0, (s.main.len() + s.wing.len()) as u32))
    }
}

impl Turn<'_> {
    /// For the lab: how many of `ready` stay at home, by STAY.
    #[allow(dead_code)]
    fn lab_stay(&self, ready: usize, usual: usize) -> usize {
        if !super::lab_named("FIXED", self.player) || !std::env::var("FIX").is_ok_and(|list| list.split(',').any(|w| w == "stay")) { return usual }
        match std::env::var("STAY").as_deref() {
            Ok("quarter") => usual.max((ready / 4).max(3)).min(ready / 2),
            Ok("band") => {
                let seen: Vec<Point> = self.known_soldiers().filter(|s| s.unit_type.is_land_military()).map(|s| s.point()).collect();
                let most = seen.iter().map(|a| seen.iter().filter(|b| distance(*a, **b) <= 15.).count()).max().unwrap_or(0);
                usual.max(most).min(ready / 2)
            }
            Ok("castle") if !self.has_a_finished(BuildingType::Castle) => usual.max(ready / 3),
            _ => usual,
        }
    }

    /// For the lab: a line when only intruders keep an army of a wave's size at home.
    #[allow(dead_code)]
    fn lab_held(&self, intruders: usize, soldiers: usize, held: bool, wave: usize) {
        if held && soldiers >= wave && self.now >= self.profile.first_attack && super::lab_named("WATCH", self.player) && self.now % 200 < self.profile.think_interval { println!("HELD p{} {}:{:02} {intruders} intruders keep {soldiers} soldiers at home", self.player.0, self.now / 1200, self.now / 20 % 60); }
    }

    /// Those of a wave on its way who run after somebody who is no soldier, or no longer in sight, go on; with soldiers about they fight on their way again.
    #[allow(dead_code)]
    fn lab_march_on(&mut self, field: &[&UnitView], t: &BuildingView) {
        let me = self.player;
        let foes: Vec<&UnitView> = self.view.units.iter().filter(|e| e.owner != me && !e.owner.is_neutral() && e.inside.is_none() && e.unit_type.is_land_military()).collect();
        let (mut on, mut ready) = (vec![], vec![]);
        for u in field {
            let soldiers = foes.iter().any(|f| distance(f.point(), u.point()) <= 9.);
            if u.engaged && !u.in_range && u.target.is_some_and(|foe| !foes.iter().any(|f| f.id == foe && distance(f.point(), u.point()) <= 10.) && !self.view.buildings.iter().any(|b| b.id == foe)) { on.push(u.id); }
            else if soldiers && !u.engaged && u.moving { ready.push(u.id); }
        }
        self.march(on, t.point()); self.advance_on(ready, t.point());
    }

    /// Guards who have followed someone well off their land go back to their posts.
    #[allow(dead_code)]
    fn lab_turn_back(&mut self, guard: &[&UnitView]) {
        for (index, u) in guard.iter().enumerate().filter(|(_, u)| u.engaged && !u.in_range) {
            let Some(town) = self.closest_town(u.point()) else { continue };
            if self.rules.territory.owner_at(u.x, u.z) == Some(self.player) || distance(town.point(), u.point()) <= BORDER_RADIUS + CHASE { continue }
            let (x, z) = muster_post(town, index);
            if let Some(post) = self.rules.map.nearest_land(x, z, 4) { self.march(vec![u.id], post); }
        }
    }

    /// Whoever hacks at a building turns on the enemy soldiers in sight, but for those on foot at the town center.
    #[allow(dead_code)]
    fn lab_answer(&mut self, field: &[&UnitView], t: &BuildingView) {
        let me = self.player;
        let foes: Vec<&UnitView> = self.view.units.iter().filter(|e| e.owner != me && !e.owner.is_neutral() && e.inside.is_none() && e.unit_type.is_land_military()).collect();
        let mut turns: BTreeMap<EntityId, (Point, Vec<EntityId>)> = BTreeMap::new();
        for u in field {
            let Some(target) = u.target else { continue };
            let hacks = self.view.buildings.iter().any(|b| b.id == target) && !(target == t.id && u.unit_type == UnitType::Infantry);
            if !hacks { continue }
            let near = foes.iter().filter(|f| distance(f.point(), u.point()) <= 9. && self.same_ground(f.point(), u.point()));
            if let Some(f) = near.min_by(|a, b| distance(a.point(), u.point()).total_cmp(&distance(b.point(), u.point())).then(a.id.cmp(&b.id))) {
                turns.entry(f.id).or_insert_with(|| (f.point(), vec![])).1.push(u.id);
            }
        }
        for (_, (at, group)) in turns { self.advance_on(group, at); }
    }

    /// For the lab: where those on its expedition are.
    #[allow(dead_code)]
    pub(super) fn lab_field(&self, campaign: &Campaign) -> Option<String> {
        let s = campaign.sortie.as_ref()?;
        let t = self.view.buildings.iter().find(|b| b.id == s.city)?;
        let mut men: Vec<(f32, &UnitView)> = self.view.units.iter().filter(|u| s.main.contains(&u.id) || s.wing.contains(&u.id)).map(|u| (distance(u.point(), t.point()), u)).collect();
        men.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (first, half, last) = (men.first()?, men.get(men.len() / 2)?, men.last()?);
        let there = men.iter().filter(|m| m.0 <= self.halts_at(m.1.point(), t)).count();
        Some(format!("{} for city {}: {:.0}, {:.0} and {:.0} tiles off (first, middle, last), {there} count as there, {} on the move, {} at blows, the middle one at {:.0},{:.0}", men.len(), s.city.0, first.0, half.0, last.0, men.iter().filter(|m| m.1.moving).count(), men.iter().filter(|m| m.1.in_range).count(), half.1.x, half.1.z))
    }
}
