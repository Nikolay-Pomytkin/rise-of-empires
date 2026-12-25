//! What an opponent's first soldiers do about an army at its gates before it
//! has one of its own: they wait for one another instead of dying one by one.
use super::*;

type Point = (f32, f32);

/// They do up to this age (its order). Later on a city stands longer, and it
/// has more of them.
const EARLY: u32 = 2;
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

impl Turn<'_> {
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
        if self.profile.rallies_at == 0 || enough || self.age_order() > EARLY {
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
