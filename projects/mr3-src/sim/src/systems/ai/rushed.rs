//! What an opponent does about an army at its gates before it has one of its
//! own. In the first ages a few men on foot bring a town center down in half
//! a minute, sooner than it can train any to meet them. So the citizens
//! nearest to it mend it while they strike it, and the first soldiers wait
//! for one another instead of dying one by one.
use super::*;

type Point = (f32, f32);

/// All of this up to this age (its order). Later on a city stands longer,
/// and a wave brings more than a few menders make good.
const EARLY: u32 = 2;
/// A town center with less than this much of its health left, in percent, is
/// mended under fire.
const MENDS_BELOW: u32 = 90;
/// Enemies this near the middle of a town center are at it, in tiles.
const AT_THE_TOWN: f32 = 8.;
/// One citizen makes good what so many men on foot do to it.
const TO_A_MENDER: u32 = 4;
/// Citizens further from it than this don't come running, in tiles.
const COMES_RUNNING: f32 = 24.;
/// The soldiers wait this far from the town center, in tiles, and no nearer
/// than that to an enemy: soldiers go at whoever they see, nine tiles off.
const WAITS_AT: f32 = 15.;
const OUT_OF_SIGHT: f32 = 12.;
/// With less than this much of a town center's health left, in percent, they
/// go at the enemy however few they are.
const LAST_STAND: u32 = 35;
/// Eight ways out from a place, a tile long.
const WAYS_OUT: [Point; 8] = [
    (1., 0.),
    (0.7, 0.7),
    (0., 1.),
    (-0.7, 0.7),
    (-1., 0.),
    (-0.7, -0.7),
    (0., -1.),
    (0.7, -0.7),
];

fn distance(a: Point, b: Point) -> f32 {
    shared::distance(a.0, a.1, b.0, b.1)
}

impl<'a> Turn<'a> {
    /// Send the citizens nearest to a town center that is struck to mend it,
    /// one for every [`TO_A_MENDER`] enemies, but a few at the most
    /// ([`AiProfile::menders_under_fire`]).
    pub(super) fn mend_under_fire(&mut self) {
        let most = self.profile.menders_under_fire;
        if most == 0 || self.age_order() > lab_percent("EARLY", self.player).unwrap_or(EARLY) {
            return;
        }
        let at_it = |t: &BuildingView, u: &UnitView| {
            u.owner != self.player
                && !u.owner.is_neutral()
                && u.inside.is_none()
                && u.unit_type.is_land_military()
                && distance(u.point(), t.point()) <= AT_THE_TOWN
        };
        let struck: Vec<(&'a BuildingView, u32)> = self
            .towns()
            .filter(|t| !t.assimilating && t.health < MENDS_BELOW)
            .map(|t| {
                let enemies = self.view.units.iter().filter(|u| at_it(t, u)).count() as u32;
                (t, enemies.div_ceil(TO_A_MENDER).min(most))
            })
            .collect();
        for (town, crew) in struck {
            let there = self.mending.get(&town.id).copied().unwrap_or(0);
            let far = |u: &UnitView| distance(u.point(), town.point());
            let mut hands: Vec<&UnitView> = self
                .view
                .units
                .iter()
                .filter(|u| u.owner == self.player && !self.reassigned.contains(&u.id))
                .filter(|u| u.task.is_some_and(|task| !matches!(task, Task::Repair(_))))
                .filter(|u| far(u) <= COMES_RUNNING)
                .collect();
            hands.sort_by(|a, b| far(a).total_cmp(&far(b)).then(a.id.cmp(&b.id)));
            for hand in hands.into_iter().take(crew.saturating_sub(there) as usize) {
                let left = match hand.task {
                    Some(Task::Build(b) | Task::Work { building: b, .. }) => self.crew.get_mut(&b),
                    _ => None,
                };
                if let Some(crew) = left {
                    *crew = crew.saturating_sub(1);
                }
                self.idle.retain(|idle| *idle != hand.id);
                if std::env::var("WATCH").is_ok() { println!("MEND {}:{:02} p{} citizen {} from {:.0} tiles off to the town center, {}% left", self.now / 1200, self.now / 20 % 60, self.player.0, hand.id.0, far(hand), town.health); }
                self.reassigned.push(hand.id);
                *self.mending.entry(town.id).or_default() += 1;
                self.commands.push(GameCommand::Work {
                    entities: vec![hand.id],
                    building: town.id,
                });
            }
        }
    }

    /// Where its `guard` waits until there are enough of them, while
    /// `threats` on its land outnumber it ([`AiProfile::rallies_at`]): on its
    /// land out of their sight, as near to its barracks as that allows.
    /// Nowhere once a town center is about to fall.
    pub(super) fn waits_for_more(
        &self,
        guard: &[&UnitView],
        threats: &[&UnitView],
    ) -> Option<Point> {
        // Horsemen go for its citizens, and nobody may stand by for that.
        let afoot = |u: &&&UnitView| !RIDDEN.contains(&u.unit_type);
        let threats: Vec<&UnitView> = threats.iter().filter(afoot).copied().collect();
        let enough = guard.len() * 100 >= threats.len() * self.profile.rallies_at as usize;
        if self.profile.rallies_at == 0 || enough || self.age_order() > lab_percent("EARLY", self.player).unwrap_or(EARLY) {
            return None;
        }
        // The town they are at.
        let near = |t: &BuildingView| {
            let far = threats.iter().map(|u| distance(u.point(), t.point()));
            far.min_by(f32::total_cmp).unwrap_or(f32::MAX)
        };
        let town = self
            .towns()
            .min_by(|a, b| near(a).total_cmp(&near(b)).then(a.id.cmp(&b.id)))?;
        if town.health < LAST_STAND {
            return None;
        }
        let camp = self
            .own_buildings()
            .find(|b| b.building_type == BuildingType::Barracks && !b.under_construction)
            .map_or(town.point(), |b| b.point());
        let safe = |p: Point| {
            let mut far = threats.iter().map(|t| distance(t.point(), p));
            far.all(|far| far >= OUT_OF_SIGHT)
        };
        WAYS_OUT
            .into_iter()
            .map(|(dx, dz)| (town.x + dx * WAITS_AT, town.z + dz * WAITS_AT))
            .filter_map(|(x, z)| self.rules.map.nearest_land(x, z, 3))
            .filter(|&(x, z)| self.rules.territory.owner_at(x, z) == Some(self.player))
            .filter(|&p| self.same_ground(p, town.point()) && safe(p))
            .min_by(|a, b| distance(*a, camp).total_cmp(&distance(*b, camp)))
    }
}
