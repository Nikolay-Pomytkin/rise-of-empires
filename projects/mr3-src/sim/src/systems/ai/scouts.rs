//! Its scouts. An opponent starts out knowing nobody (`intel.rs`): a scout
//! or two ride out to find its rivals, and then look in on their cities now
//! and then, so that it knows who holds them when it picks one to go for.
//!
//! They look where someone is most likely to be. Empires start far apart, so
//! that is far from everyone it knows of, itself included, and from where its
//! other scouts are looking, but not much out of the way
//! ([`Turn::spot_to_search`]).
use super::*;
use serde::{Deserialize, Serialize};

type Point = (f32, f32);

/// The map is searched from spots this far apart, in tiles. A scout on its
/// way from one to the next sees the borders of any city within 34 of it, so
/// hardly any fits in between. Whoever isn't found from those is looked for
/// from more and more of them.
const SPOTS: [i32; 3] = [64, 32, 16];
/// Tiles further it goes for a spot a tile further from everyone it knows
/// of, in percent, and how far off no longer makes it any likelier.
const APART_COUNTS: f32 = 1.5;
const FAR_APART: f32 = 256.;
/// It looks at each city again after this long, in ticks.
const LOOK_AGAIN: u64 = 3 * 60 * 20;
/// A level that keeps watch ([`AiProfile::watches`]) looks in again after
/// this long, up to this age (its order): an army that comes that early is
/// raised, and on its way, within two or three minutes.
const WATCHES_EVERY: u64 = 60 * 20;
const WATCHES_UNTIL: u32 = 2;
/// And at one its army is about to set out for after this long.
const LOOK_BEFORE_WAR: u64 = 60 * 20;
/// A city it has just found, this near to the scout, it looks at right away.
const JUST_FOUND: f32 = 64.;
/// A scout has seen a city once it is this near its town center, in tiles:
/// from there it sees it, and most of those who stand about it, and nothing
/// that shoots there reaches it.
const HAS_SEEN_IT: f32 = 11.5;
/// And makes for a place this far from it.
const RIDES_UP_TO: f32 = 10.;
/// A scout turns back from soldiers who are this much further off than they
/// see, in tiles, and rides this far before it thinks again.
const SHY: f32 = 1.5;
const FLEES: f32 = 16.;
/// An errand that has taken this long comes to nothing.
const GIVES_UP: u64 = 4 * 60 * 20;
/// It hires no scout for this long after the last, or after it has lost one,
/// in ticks: whoever kills its scouts keeps it in the dark for a while.
const HIRES_AGAIN: u64 = 2 * 60 * 20;
/// With nothing for its scouts to do, it thinks about them again after this
/// long.
const IDLES: u64 = 10 * 20;
/// A scout with nothing to do waits this near home.
const NEAR_HOME: f32 = 14.;

/// Where a scout has been sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Errand {
    /// The tile it makes for.
    to: (i16, i16),
    /// The city it is to look at. None to look for someone.
    city: Option<EntityId>,
    since: u64,
    /// It is getting away from someone.
    flees: bool,
}

impl Errand {
    fn point(&self) -> Point {
        (f32::from(self.to.0), f32::from(self.to.1))
    }
}

/// What it keeps about its scouts from one decision to the next.
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Scouting {
    errands: BTreeMap<EntityId, Errand>,
    /// When it last sent someone to look at each city, whatever came of it.
    sent: BTreeMap<EntityId, u64>,
    /// Spots nobody got to.
    out_of_reach: BTreeSet<(i16, i16)>,
    /// Scouts it has hired so far, and those it had at its last decision.
    hired: u32,
    had: u32,
    hires_again: u64,
    idle_until: u64,
}

impl Scouting {
    pub(super) fn fingerprint(&self) -> u64 {
        let mut h = shared::StateHasher::new();
        let tile = |h: &mut shared::StateHasher, (x, z): (i16, i16)| {
            h.i32(i32::from(x));
            h.i32(i32::from(z));
        };
        h.len(self.errands.len());
        for (scout, errand) in &self.errands {
            h.u64(scout.0);
            tile(&mut h, errand.to);
            h.u64(errand.city.map_or(0, |city| city.0));
            h.u64(errand.since);
            h.bool(errand.flees);
        }
        h.len(self.sent.len());
        for (city, when) in &self.sent {
            h.u64(city.0);
            h.u64(*when);
        }
        h.len(self.out_of_reach.len());
        for spot in &self.out_of_reach {
            tile(&mut h, *spot);
        }
        h.u32(self.hired);
        h.u32(self.had);
        h.u64(self.hires_again);
        h.u64(self.idle_until);
        h.finish()
    }

    /// How many spots it no longer sends anyone to.
    #[cfg(test)]
    pub(super) fn given_up(&self) -> usize {
        self.out_of_reach.len()
    }
}

fn distance(a: Point, b: Point) -> f32 {
    shared::distance(a.0, a.1, b.0, b.1)
}

fn tile((x, z): Point) -> (i16, i16) {
    (x.round() as i16, z.round() as i16)
}

impl<'a> Turn<'a> {
    fn scouts(&self) -> Vec<&'a UnitView> {
        self.view
            .units
            .iter()
            .filter(|u| u.owner == self.player && u.unit_type == UnitType::Scout)
            .filter(|u| u.inside.is_none())
            .collect()
    }

    /// Hire a scout if it should have more: all its level keeps while there
    /// is someone to find, and one after. One it has lost it does without for
    /// a while. Returns whether one was ordered.
    pub(super) fn hire_a_scout(&mut self) -> bool {
        let keeps = self.profile.scouts;
        let wanted = if self.has_someone_to_find() {
            keeps
        } else {
            keeps.min(u32::from(self.enemy_cities().next().is_some()))
        };
        if self.scouting.hired >= keeps && self.now < self.scouting.hires_again
            || !self.train(UnitType::Scout, wanted)
        {
            return false;
        }
        self.scouting.hired += 1;
        self.scouting.hires_again = self.now + HIRES_AGAIN;
        true
    }

    /// Give every scout that has done what it was sent for, or can't,
    /// something else to do. One that is about to be noticed has seen
    /// enough, and gets away first.
    pub(super) fn send_scouts(&mut self, campaign: &Campaign) {
        let marches = self.may_march_within(campaign, LOOK_BEFORE_WAR);
        let scouts = self.scouts();
        if scouts.len() < self.scouting.had as usize {
            self.scouting.hires_again = self.now + HIRES_AGAIN;
        }
        self.scouting.had = scouts.len() as u32;
        self.scouting
            .errands
            .retain(|scout, _| scouts.iter().any(|u| u.id == *scout));
        for scout in scouts {
            let getting_away = scout.moving
                && self
                    .scouting
                    .errands
                    .get(&scout.id)
                    .is_some_and(|e| e.flees);
            if let Some(to) = self.way_out(scout).filter(|_| !getting_away) {
                let errand = Errand {
                    to: tile(to),
                    city: None,
                    since: self.now,
                    flees: true,
                };
                let was = self.scouting.errands.insert(scout.id, errand);
                // Somewhere else then: whoever is about there now is likely
                // to stay.
                if let Some(was) = was.filter(|was| was.city.is_none() && !was.flees) {
                    self.scouting.out_of_reach.insert(was.to);
                }
                self.ride(scout, to);
                continue;
            }
            if let Some(errand) = self.scouting.errands.get(&scout.id).copied() {
                let done = match errand.city {
                    None if errand.flees => !scout.moving,
                    None => self.has_explored(errand.point()),
                    Some(city) => self
                        .enemy_cities()
                        .find(|t| t.id == city)
                        .is_none_or(|t| distance(scout.point(), t.point()) <= HAS_SEEN_IT),
                };
                if !done && scout.moving && self.now < errand.since + GIVES_UP {
                    continue;
                }
                if !done && errand.city.is_none() {
                    self.scouting.out_of_reach.insert(errand.to);
                }
                self.scouting.errands.remove(&scout.id);
            } else if self.now < self.scouting.idle_until {
                continue;
            }
            match self.next_errand(scout, marches) {
                Some(errand) => {
                    if let Some(city) = errand.city {
                        self.scouting.sent.insert(city, self.now);
                    }
                    self.scouting.errands.insert(scout.id, errand);
                    if std::env::var("ERRANDS").is_ok() { println!("ERRAND p{} s{} {}:{:02} at {:.0},{:.0} to {},{} {}", self.player.0, scout.id.0, self.now / 1200, self.now / 20 % 60, scout.x, scout.z, errand.to.0, errand.to.1, errand.city.map_or("search".to_owned(), |c| format!("city {}", c.0))); }
                    self.ride(scout, errand.point());
                }
                None => {
                    self.scouting.idle_until = self.now + IDLES;
                    let home = self.towns().next().map(BuildingView::point);
                    if let Some(home) = home
                        .filter(|&home| !scout.moving && distance(scout.point(), home) > NEAR_HOME)
                    {
                        self.ride(scout, home);
                    }
                }
            }
        }
    }

    fn ride(&mut self, scout: &UnitView, (x, z): Point) {
        let Some((target_x, target_z)) = self.rules.map.nearest_land(x, z, 4) else {
            return;
        };
        self.commands.push(GameCommand::Move {
            entities: vec![scout.id],
            target_x,
            target_z,
            facing: None,
        });
    }

    /// What `scout` does next: look at the city its army is about to go for,
    /// if it may set out soon (`marches`), or at one it has just found; find
    /// those it knows no city of, unless another scout is at that; look at a
    /// city it hasn't seen for a while; and with all that done, ride about
    /// the rest of the map.
    fn next_errand(&self, scout: &UnitView, marches: bool) -> Option<Errand> {
        let searching = self
            .scouting
            .errands
            .iter()
            .any(|(other, e)| *other != scout.id && e.city.is_none() && !e.flees);
        let looks = |city: &BuildingView| Errand {
            to: tile(self.before(city, scout.point())),
            city: Some(city.id),
            since: self.now,
            flees: false,
        };
        let searches = |spot: Point| Errand {
            to: tile(spot),
            city: None,
            since: self.now,
            flees: false,
        };
        if let Some(city) = self.city_worth_a_look(scout, marches) {
            return Some(looks(city));
        }
        let look = || self.city_to_look_at(scout).map(looks);
        let search = || {
            self.has_someone_to_find()
                .then(|| self.spot_to_search(scout, true))
                .flatten()
                .map(searches)
        };
        let first = if searching {
            look().or_else(search)
        } else {
            search().or_else(look)
        };
        first.or_else(|| self.spot_to_search(scout, false).map(searches))
    }

    /// Where `scout` goes to get away from the nearest of the soldiers and
    /// ships in sight that would notice it before long: straight away from
    /// them, or home if there is no way on there.
    fn way_out(&self, scout: &UnitView) -> Option<Point> {
        let at = scout.point();
        let defs = &self.rules.data.unit_defs;
        let (far, from) = self
            .view
            .units
            .iter()
            .filter(|u| u.owner != self.player && !u.owner.is_neutral())
            .filter(|u| u.unit_type.is_military() && !ENGINES.contains(&u.unit_type))
            .filter_map(|u| {
                let far = distance(at, u.point());
                let sees = defs.for_type(u.unit_type).map_or(0., |def| def.sight);
                (far <= sees + SHY).then_some((far, u.point()))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        let away = FLEES / far.max(0.1);
        let out = (at.0 + (at.0 - from.0) * away, at.1 + (at.1 - from.1) * away);
        let half = self.rules.map.half() as f32;
        let out = (out.0.clamp(-half, half), out.1.clamp(-half, half));
        let land = self.rules.map.nearest_land(out.0, out.1, 6);
        land.filter(|&to| self.can_ride_to(scout, to) && distance(to, from) > far)
            .or_else(|| self.towns().next().map(BuildingView::point))
    }

    /// Where a scout at `from` rides up to for a look at `city`.
    fn before(&self, city: &BuildingView, from: Point) -> Point {
        let far = distance(from, city.point()).max(1.);
        let part = (RIDES_UP_TO / far).min(1.);
        (
            city.x + (from.0 - city.x) * part,
            city.z + (from.1 - city.z) * part,
        )
    }

    /// Whether `scout` can get to `at`: over water only once it can row.
    fn can_ride_to(&self, scout: &UnitView, at: Point) -> bool {
        self.rows_to(scout.point(), at)
    }

    /// Whether nobody has been sent to look at `city` for `long`.
    fn unvisited(&self, city: &BuildingView, long: u64) -> bool {
        let sent = self.scouting.sent.get(&city.id);
        sent.is_none_or(|&sent| self.now >= sent + long)
    }

    /// A city that can't wait: the one its army is about to set out for, if
    /// what it knows of that is getting old, or one nobody has looked at yet
    /// that is close by.
    fn city_worth_a_look(&self, scout: &UnitView, marches: bool) -> Option<&'a BuildingView> {
        let aim = marches.then(|| self.war_aim()).flatten();
        let goal = aim.filter(|city| {
            self.news_of(city) >= LOOK_BEFORE_WAR
                && self.unvisited(city, LOOK_BEFORE_WAR)
                && self.can_ride_to(scout, city.point())
        });
        goal.or_else(|| {
            self.nearest_city(scout.point(), |city| {
                self.news_of(city) == u64::MAX
                    && distance(scout.point(), city.point()) <= JUST_FOUND
                    && self.unvisited(city, LOOK_AGAIN)
                    && self.can_ride_to(scout, city.point())
            })
        })
    }

    /// How long it leaves a rival's city before somebody looks in again.
    fn looks_again_after(&self) -> u64 {
        if let Some(seconds) = lab_percent("LOOKS", self.player).filter(|_| self.age_order() <= lab_percent("EARLY", self.player).unwrap_or(WATCHES_UNTIL)) {
            return u64::from(seconds) * 20;
        }
        if self.profile.watches && self.age_order() <= WATCHES_UNTIL {
            WATCHES_EVERY
        } else {
            LOOK_AGAIN
        }
    }

    /// The rival city nearest home of those it hasn't looked at for a while.
    fn city_to_look_at(&self, scout: &UnitView) -> Option<&'a BuildingView> {
        let home = self.towns().next()?;
        let long = self.looks_again_after();
        self.nearest_city(home.point(), |city| {
            self.news_of(city) >= long
                && self.unvisited(city, long)
                && self.can_ride_to(scout, city.point())
        })
    }

    fn nearest_city(
        &self,
        from: Point,
        wanted: impl Fn(&BuildingView) -> bool,
    ) -> Option<&'a BuildingView> {
        self.enemy_cities()
            .filter(|city| wanted(city))
            .min_by(|a, b| {
                distance(from, a.point())
                    .total_cmp(&distance(from, b.point()))
                    .then(a.id.cmp(&b.id))
            })
    }

    /// The unexplored spot `scout` rides to next ([`SPOTS`]), clear of where
    /// the others are going: the nearest, or, to find `someone`, one far from
    /// them and from every city it knows of but not much further to ride, and
    /// not on its own land if nobody else can live there.
    fn spot_to_search(&self, scout: &UnitView, someone: bool) -> Option<Point> {
        let spots = SPOTS.into_iter();
        spots
            .take(if someone { SPOTS.len() } else { 2 })
            .find_map(|spacing| self.spot_among(scout, someone, spacing))
    }

    /// [`Self::spot_to_search`], among those `spacing` apart.
    fn spot_among(&self, scout: &UnitView, someone: bool, spacing: i32) -> Option<Point> {
        let map = self.rules.map;
        let from = scout.point();
        let home = self.towns().next()?;
        let alone = someone && !self.may_share_its_land(home);
        let others: Vec<Point> = self
            .scouting
            .errands
            .iter()
            .filter(|(other, _)| **other != scout.id)
            .map(|(_, errand)| errand.point())
            .collect();
        let cities: Vec<Point> = self
            .view
            .buildings
            .iter()
            .filter(|b| b.building_type == BuildingType::TownCenter)
            .map(BuildingView::point)
            .collect();
        let sails = self.has_a_finished(BuildingType::Dockyard);
        let reach = map.half() / spacing;
        let along = |step: i32| (step * spacing) as f32;
        let mut best: Option<(f32, Point)> = None;
        for row in -reach..=reach {
            for column in -reach..=reach {
                // One a little way out at sea counts for the land there.
                let Some(spot) = map.nearest_land(along(column), along(row), spacing / 4) else {
                    continue;
                };
                if self.has_explored(spot) || self.scouting.out_of_reach.contains(&tile(spot)) {
                    continue;
                }
                if alone && self.same_ground(home.point(), spot) {
                    continue;
                }
                let near = |at: &Point| distance(*at, spot) < spacing as f32;
                if others.iter().any(near) || !(sails || self.same_ground(from, spot)) {
                    continue;
                }
                let mut ride = distance(from, spot);
                if someone {
                    let known = cities.iter().chain(&others);
                    let apart = known.map(|&at| distance(at, spot));
                    ride -= APART_COUNTS * apart.fold(FAR_APART, f32::min);
                }
                if best.is_none_or(|(least, _)| ride < least) {
                    best = Some((ride, spot));
                }
            }
        }
        best.map(|(_, spot)| spot)
    }
}
