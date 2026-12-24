//! Whom a wave fights, on its way and at the city it has come for.
//!
//! An attack-move takes on whoever is nearest, a scout or a citizen as soon
//! as a soldier, or with nobody in sight the nearest building, and stays at
//! that whoever strikes meanwhile. Left to it, one rider leads a whole wave
//! away, and a wave hacks at the first fields of a city until a few guards
//! have shot it down. So each decision looks at every soldier anew: whoever
//! has an enemy soldier in the way fights that one, and the rest go on, or
//! take the city.
use super::*;

type Point = (f32, f32);

/// Two soldiers this near come to blows, in tiles: one of them can shoot
/// the other, or is about to walk up to it.
pub(super) const AT_BLOWS: f32 = 6.;
/// How far soldiers see one another, in tiles.
const IN_SIGHT: f32 = 9.;
/// So many take on each defender of a city, if there are any to spare for
/// it: those on foot who aren't needed for that take the town center.
const ENOUGH: usize = 3;
/// A wave that could bring the town center down within this many seconds
/// storms it: those who are good at that leave the defenders to the others.
/// With it falls all that sends them more.
#[allow(dead_code)]
const STORMS_WITHIN: f32 = 10.;
/// It counts on those who are this near to it, in tiles.
const STORMS_FROM: f32 = 18.;

/// Whether `foe` is in the way of `u` to `goal`: at blows with it, or in
/// sight and no further from there than it is itself. Nobody it could only
/// catch by turning back leads it away.
fn bars(foe: &UnitView, u: &UnitView, goal: Point) -> bool {
    let to = |a: Point, b: Point| shared::distance(a.0, a.1, b.0, b.1);
    let far = to(u.point(), foe.point());
    far <= AT_BLOWS || far <= IN_SIGHT && to(foe.point(), goal) <= to(u.point(), goal)
}

/// Whether `u` does a building any harm: those on foot do most, and horsemen
/// with a lance half as much. Those who shoot do next to nothing.
fn storms(u: &UnitView) -> bool {
    matches!(u.unit_type, UnitType::Infantry | UnitType::Cavalry)
}

/// Those it sends against each enemy.
type Fights = BTreeMap<EntityId, Vec<EntityId>>;

impl<'a> Turn<'a> {
    /// The rivals' soldiers it sees, out in the open.
    fn enemy_soldiers(&self) -> Vec<&'a UnitView> {
        let hostile = |u: &&UnitView| {
            u.owner != self.player
                && !u.owner.is_neutral()
                && u.inside.is_none()
                && u.unit_type.is_land_military()
        };
        self.view.units.iter().filter(hostile).collect()
    }

    /// The nearest of `foes` in the way of `u` to `goal`, on its side of the
    /// water.
    fn has_to_fight<'f>(
        &self,
        u: &UnitView,
        foes: impl Iterator<Item = &'f UnitView>,
        goal: Point,
    ) -> Option<EntityId> {
        let far = |foe: &UnitView| shared::distance(u.x, u.z, foe.x, foe.z);
        foes.filter(|foe| bars(foe, u, goal) && self.same_ground(u.point(), foe.point()))
            .min_by(|a, b| far(a).total_cmp(&far(b)).then(a.id.cmp(&b.id)))
            .map(|foe| foe.id)
    }

    /// Whether `group`, at city `t`, has more defenders in its way than it
    /// can send [`ENOUGH`] to.
    pub(super) fn resisted(&self, group: &[&UnitView], t: &BuildingView) -> bool {
        let foes = self.enemy_soldiers();
        let in_the_way = |foe: &&&UnitView| group.iter().any(|u| bars(foe, u, t.point()));
        foes.iter().filter(in_the_way).count() * ENOUGH > group.len()
    }

    /// Whether those of `group` who are near city `t` could bring its town
    /// center down within [`STORMS_WITHIN`] seconds. How strong the religion
    /// of its owner makes it nobody sees: it reckons with its own.
    pub(super) fn can_storm(&self, group: &[&UnitView], t: &BuildingView) -> bool {
        let Some(town) = self.def(t.building_type) else {
            return false;
        };
        let modifiers = self.modifiers();
        let within = lab_count("STORM", self.player, 0.);
        if within <= 0. { return false; }
        let blows: f32 = group
            .iter()
            .filter(|u| storms(u) || ENGINES.contains(&u.unit_type) && u.in_range)
            .filter(|u| shared::distance(u.x, u.z, t.x, t.z) <= lab_count("FROM", self.player, STORMS_FROM))
            .filter_map(|u| {
                let def = self.rules.data.unit_defs.for_tier(u.unit_type, u.tier)?;
                let bonus = modifiers.attack_bonus(u.unit_type, def.attack);
                let blow = def.damage_to_building(town.armor, bonus);
                Some(blow as f32 / def.attack_cooldown_ticks.max(1) as f32)
            })
            .sum();
        let stands = town.hp * (100 + modifiers.city_hp_bonus) / 100 * t.health / 100;
        blows * 20. * within >= stands as f32
    }

    fn fight(&mut self, fights: Fights) {
        for (foe, group) in fights {
            self.strike(group, foe);
        }
    }

    /// Those of a wave who are still on their way to `goal`: whoever has
    /// soldiers in the way fights them, and whoever has stopped, or runs
    /// after anybody else, goes on.
    pub(super) fn march_on(&mut self, field: &[&UnitView], goal: Point) {
        let foes = self.enemy_soldiers();
        let (mut fights, mut on) = (Fights::new(), Vec::new());
        for u in field {
            let at_it = |foe: &&UnitView| u.target == Some(foe.id) && bars(foe, u, goal);
            if foes.iter().any(at_it) {
                continue;
            }
            if let Some(foe) = self.has_to_fight(u, foes.iter().copied(), goal) {
                fights.entry(foe).or_default().push(u.id);
            } else if u.target.is_some() || !u.engaged && !u.moving {
                on.push(u.id);
            }
        }
        self.march(on, goal);
        self.fight(fights);
    }

    /// The assault on city `t`. Archers and horsemen fight whichever
    /// defender is in their way, and those on foot help until it is
    /// [`ENOUGH`]. The others take the town center, whose fall brings them
    /// the whole city, or bring down the wall that keeps them out of it. If
    /// that takes them no more than [`STORMS_WITHIN`], all who are good at it
    /// do nothing else.
    pub(super) fn press_the_assault(&mut self, field: &[&UnitView], t: &BuildingView) {
        let field = self.go_round(field.to_vec(), t);
        let held = self.held_up(&field, t);
        let (goal, foes) = (t.point(), self.enemy_soldiers());
        let storm = self.can_storm(&field, t);
        // How many are after each defender.
        let mut met: BTreeMap<EntityId, usize> = BTreeMap::new();
        let mut free = Vec::new();
        for u in field {
            if storm && storms(u) && !held.at.contains_key(&u.id) {
                free.push(u);
                continue;
            }
            let at_it = |foe: &&&UnitView| {
                u.target == Some(foe.id) && bars(foe, u, goal) && held.reaches(u, foe)
            };
            match foes.iter().find(at_it) {
                Some(foe) => *met.entry(foe.id).or_default() += 1,
                None => free.push(u),
            }
        }
        let afoot = |u: &UnitView| u.unit_type == UnitType::Infantry;
        free.sort_by_key(|u| afoot(u));
        let (mut fights, mut takes) = (Fights::new(), Vec::new());
        for u in free {
            if storm && storms(u) && !held.at.contains_key(&u.id) {
                if u.attacking != Some(t.id) {
                    takes.push(u.id);
                }
                continue;
            }
            let wanted = |foe: &&UnitView| {
                held.reaches(u, foe)
                    && (!afoot(u) || met.get(&foe.id).copied().unwrap_or(0) < ENOUGH)
            };
            if let Some(foe) = self.has_to_fight(u, foes.iter().copied().filter(wanted), goal) {
                *met.entry(foe).or_default() += 1;
                fights.entry(foe).or_default().push(u.id);
            } else if let Some(&wall) = held.at.get(&u.id) {
                if u.target != Some(wall) {
                    fights.entry(wall).or_default().push(u.id);
                }
            } else if u.attacking != Some(t.id) && (afoot(u) || !self.hunts(u)) {
                takes.push(u.id);
            }
        }
        self.strike(takes, t.id);
        self.fight(fights);
    }

    /// Whether `u` is after somebody who is no soldier.
    fn hunts(&self, u: &UnitView) -> bool {
        let after = |e: &UnitView| u.target == Some(e.id) && !e.unit_type.is_land_military();
        u.target.is_some() && self.view.units.iter().any(after)
    }
}
