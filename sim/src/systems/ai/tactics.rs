//! A sortie is a fixed roster. Replacements train at home instead of
//! crossing the map one at a time. Only this module issues military orders
//! for the strategic profiles. All orders still go through the command queue.
use super::*;
use serde::{Deserialize, Serialize};

type Point = (f32, f32);
const SECOND: u64 = 20;
const RECOVER: u64 = 30 * SECOND;
const MAX_MARCH: u64 = 6 * 60 * SECOND;
/// How far past its city's border an opponent that never sets out follows
/// anyone, in tiles.
const CHASE: f32 = 8.0;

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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    Crossing,
    Turning,
    Raid { plot: EntityId, until: u64 },
    Assault,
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
            for group in [&s.main, &s.wing] {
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
            }
        }
        h.finish()
    }
}

fn distance(a: Point, b: Point) -> f32 {
    shared::distance(a.0, a.1, b.0, b.1)
}
impl UnitView {
    fn point(&self) -> Point {
        (self.x, self.z)
    }
}
impl BuildingView {
    fn point(&self) -> Point {
        (self.x, self.z)
    }
}

fn ids(group: &[&UnitView]) -> Vec<EntityId> {
    group.iter().map(|u| u.id).collect()
}

impl<'a> Turn<'a> {
    fn same_ground(&self, a: Point, b: Point) -> bool {
        self.rules.map.is_land(a.0, a.1)
            && self.rules.map.is_land(b.0, b.1)
            && self
                .rules
                .regions
                .is_none_or(|r| r.at(a.0, a.1) == r.at(b.0, b.1))
    }

    fn march(&mut self, entities: Vec<EntityId>, (target_x, target_z): Point) {
        if !entities.is_empty() {
            self.commands.push(GameCommand::Move {
                entities,
                target_x,
                target_z,
                facing: None,
            });
        }
    }

    fn advance_on(&mut self, entities: Vec<EntityId>, (target_x, target_z): Point) {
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
        let mut posts = BTreeMap::new();
        let mut groups: BTreeMap<EntityId, (Point, Vec<EntityId>)> = BTreeMap::new();
        let mut intercepts: BTreeMap<EntityId, (Point, Vec<EntityId>)> = BTreeMap::new();
        for (index, u) in guard.iter().enumerate() {
            if u.engaged {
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
            let post = posts
                .entry(town.id)
                .or_insert_with(|| self.guard_post(town));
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

    /// An opponent that never sets out stays by its own land. An order to
    /// meet an intruder has no leash, so a soldier would follow one who runs
    /// all the way home: past [`CHASE`] it walks back to its post instead.
    fn call_off_the_chase(&mut self, army: &[&UnitView]) {
        if self.profile.first_attack < u64::MAX {
            return;
        }
        for (index, u) in army.iter().enumerate().filter(|(_, u)| u.engaged) {
            let Some(town) = self.closest_town(u.point()) else {
                continue;
            };
            if distance(town.point(), u.point()) <= BORDER_RADIUS + CHASE {
                continue;
            }
            let (x, z) = muster_post(town, index);
            if let Some(post) = self.rules.map.nearest_land(x, z, 4) {
                self.march(vec![u.id], post);
            }
        }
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

    /// Wait for a viable wave. Always leave a local defense in a large
    /// army, with a bigger reserve for an isolationist.
    pub(super) fn command_army(&mut self, campaign: &mut Campaign) {
        let Some(home) = self.towns().next() else {
            return;
        };
        let mut army = self.army();
        if army.is_empty() {
            if campaign.sortie.take().is_some() {
                campaign.retry_at = self.now + RECOVER;
            }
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
        // Keep the tutorial and Easy attack orders simple. All levels
        // answer intruders with troops on the correct island.
        if self.profile.strategy == Strategy::Balanced {
            self.call_off_the_chase(&army);
            if !threats.is_empty() {
                self.home_guard(&army, &threats);
            } else if !self.attack() {
                self.muster_soldiers();
            }
            return;
        }
        let sails = self.has_a_finished(BuildingType::Dockyard);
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
            let target = self
                .enemy_cities()
                .find(|t| t.id == s.city && t.owner == s.enemy);
            let age = self.now.saturating_sub(s.started);
            let emergency = threats.len() > army.len()
                && threats
                    .iter()
                    .any(|u| distance(home.point(), u.point()) < 12.);
            // A long crossing can use most of the march allowance. Keep
            // fighting at the objective instead of lifting a working siege.
            let timed_out = age >= MAX_MARCH && !field.iter().any(|u| u.in_range);
            let stalled =
                s.phase == Phase::Assault && field.iter().all(|u| !u.engaged && !u.moving);
            if let Some(t) = target.filter(|t| {
                !emergency && !timed_out && !stalled && (sails || !self.across_water(home, t))
            }) {
                let mut wounded = vec![];
                field.retain(|u| {
                    if u.health <= 35 {
                        wounded.push(*u);
                        false
                    } else {
                        true
                    }
                });
                // A recovering soldier stays behind, even after healing.
                s.main.retain(|id| field.iter().any(|u| u.id == *id));
                s.wing.retain(|id| field.iter().any(|u| u.id == *id));
                self.rally(&wounded);
                let broken =
                    field.len() * 2 < self.wave_size() && self.enemy_near(&field) > field.len();
                if broken || field.is_empty() {
                    self.rally(&field);
                    campaign.retry_at = self.now + RECOVER;
                } else {
                    self.continue_sortie(&mut s, home, t, &field);
                    campaign.sortie = Some(s);
                }
            } else {
                // Recall a threatened capital's field army; leave successful
                // attackers near their newly captured town.
                if !self.towns().any(|t| t.id == s.city) {
                    self.rally(&field);
                }
                campaign.retry_at = self.now + RECOVER;
            }
        } else if threats.is_empty()
            && self.now >= campaign.retry_at
            && self.now >= self.profile.first_attack
        {
            let mut ready: Vec<_> = army
                .iter()
                .copied()
                .filter(|u| {
                    u.health >= 75
                        && !u.engaged
                        && (sails || self.same_ground(u.point(), home.point()))
                })
                .collect();
            let strength = self.profile.soldiers.max(2) as usize;
            if ready.len() >= strength {
                if let Some(t) = self
                    .enemy_cities()
                    .filter(|t| sails || !self.across_water(home, t))
                    .min_by(|a, b| {
                        distance(home.point(), a.point())
                            .total_cmp(&distance(home.point(), b.point()))
                            .then(a.id.cmp(&b.id))
                    })
                {
                    // Send mobile troops first. Freshly trained replacements stay home.
                    ready.sort_by_key(|u| (!RIDDEN.contains(&u.unit_type), u.id));
                    ready.truncate(self.wave_size());
                    let s = self.launch(home, t, &ready);
                    army.retain(|u| !ready.iter().any(|v| v.id == u.id));
                    campaign.sortie = Some(s);
                }
            }
        }
        self.home_guard(&army, &threats);
    }

    fn wave_size(&self) -> usize {
        let n = self.profile.soldiers.max(2) as usize;
        let reserve = match self.profile.strategy {
            Strategy::Isolationist => n / 3,
            Strategy::Warmonger => n / 10,
            _ => n / 6,
        }
        .max(usize::from(n >= 4));
        (n - reserve).max(2)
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
    fn beach(&self, home: &BuildingView, t: &BuildingView) -> Option<(Point, Point)> {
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

    fn launch(&mut self, home: &BuildingView, t: &BuildingView, ready: &[&UnitView]) -> Sortie {
        let mut s = Sortie {
            city: t.id,
            enemy: t.owner,
            started: self.now,
            main: ids(ready),
            wing: vec![],
            phase: Phase::Assault,
        };
        if self.across_water(home, t) {
            if let Some((land, sea)) = self.beach(home, t) {
                self.escort(sea);
                self.march(s.main.clone(), land);
                s.phase = Phase::Crossing;
                return s;
            }
        }
        self.split_attack(&mut s, home.point(), t);
        s
    }

    /// Turn one wing off the direct approach, then converge from two sides.
    /// Pick a dry turning point belonging to the target's landmass.
    fn split_attack(&mut self, s: &mut Sortie, from: Point, t: &BuildingView) {
        let n = s.main.len();
        if n >= 3 {
            let len = distance(from, t.point()).max(1.);
            let (dx, dz) = ((from.0 - t.x) / len, (from.1 - t.z) / len);
            let side = if self.player.0.is_multiple_of(2) {
                1.
            } else {
                -1.
            };
            for sign in [side, -side] {
                let Some(p) = self.rules.map.nearest_land(
                    t.x + dx * 4. - sign * dz * 10.,
                    t.z + dz * 4. + sign * dx * 10.,
                    3,
                ) else {
                    continue;
                };
                if !self.same_ground(p, t.point()) {
                    continue;
                }
                let wing = if n == 3 { 1 } else { (n / 3).clamp(2, 4) };
                s.wing = s.main.drain(..wing).collect();
                self.march(s.wing.clone(), p);
                s.phase = Phase::Turning;
                break;
            }
        }
        self.advance_on(s.main.clone(), t.point());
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

    fn continue_sortie(
        &mut self,
        s: &mut Sortie,
        home: &BuildingView,
        t: &BuildingView,
        field: &[&UnitView],
    ) {
        let age = self.now.saturating_sub(s.started);
        match s.phase {
            Phase::Crossing => {
                let landed: Vec<_> = field
                    .iter()
                    .filter(|u| self.same_ground(u.point(), t.point()))
                    .collect();
                if landed.len() * 3 >= field.len() * 2 || age >= MAX_MARCH / 2 {
                    // Keep the formation together until the bulk is ashore.
                    let point = landed.first().map_or(field[0].point(), |u| u.point());
                    s.phase = Phase::Assault;
                    self.split_attack(s, point, t);
                } else if let Some((_, sea)) = self.beach(home, t) {
                    // A ship commissioned after departure can still help.
                    self.escort(sea);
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
                    return;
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
            Phase::Assault => {}
        }
    }
}
