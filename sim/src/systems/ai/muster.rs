//! Which soldiers it trains. Every kind beats another, so the best army is
//! the one that suits whom it has to beat. As far as it knows nobody that is
//! some of everyone. What its scouts and soldiers see of its rivals' armies
//! (`intel.rs`) tips the balance, and so does its ruler: a kind they make
//! stronger is worth more to it, and has pride of place besides.
use super::*;
use crate::data::{UnitDef, UnitDefs};

/// The kinds of soldier it trains, and the engines and soldiers it may face.
const FOES: [UnitType; 6] = [
    UnitType::Infantry,
    UnitType::Archer,
    UnitType::Cavalry,
    UnitType::MountedArcher,
    UnitType::Catapult,
    UnitType::Trebuchet,
];
/// It reckons with soldiers it hasn't seen as well, worth this many of its
/// own infantry, as many of each of the three kinds everyone trains.
const UNSEEN: f32 = 6.;
/// A kind its ruler makes stronger counts for this much more, in percent.
const PRIDE: f32 = 50.;
/// A kind that would be less than this share of its army isn't worth
/// training.
const TOO_FEW: f32 = 0.05;
/// Infantry are at least this share of it: they take cities.
const INFANTRY: f32 = 0.25;
/// With at least this share of it on horseback, its stable comes before the
/// rest of its army. Knowing nobody it wants a third.
const RIDERS: f32 = 0.4;

/// A soldier as good as its owner makes it.
#[derive(Clone, Copy)]
struct Fighter<'d> {
    def: &'d UnitDef,
    attack: i32,
    armor: u32,
    speed: f32,
}

impl<'d> Fighter<'d> {
    fn of(def: &'d UnitDef, modifiers: &Modifiers) -> Self {
        let unit = def.unit_type;
        Self {
            def,
            attack: modifiers.attack_bonus(unit, def.attack),
            armor: modifiers.armor(unit),
            speed: modifiers.speed(unit, def.speed),
        }
    }

    /// The hit points it takes from `other` in a second.
    fn harm(&self, other: &Self) -> f32 {
        let armor = other.def.armor + other.armor;
        let blow = self
            .def
            .damage_to_unit(other.def.unit_type, armor, self.attack);
        blow as f32 * 20. / self.def.attack_cooldown_ticks.max(1) as f32
    }
}

/// How `one` fares against `other` when each side has the same price in
/// them and they walk into each other: the share of its own that `one` has
/// left once the others are gone, or, below nothing, the share they have.
///
/// Whoever shoots further has the others in range for as long as those take
/// to come up. After that each side wears the other down in proportion to its
/// own numbers, so that numbers count twice (Lanchester's square law).
/// `tests/counters.rs` holds this against fights the sim plays.
fn fares(one: &Fighter, other: &Fighter) -> f32 {
    let count = |f: &Fighter| 1000. / f.def.cost.total().max(1) as f32;
    let (ones, others) = (count(one), count(other));
    let (ours, theirs) = (one.harm(other), other.harm(one));
    let (mut left, mut right) = (ones, others);
    let reach = one.def.attack_range - other.def.attack_range;
    if reach > 0. {
        right -= ones * ours * reach / other.speed.max(0.1) / other.def.hp.max(1) as f32;
    } else {
        left += others * theirs * reach / one.speed.max(0.1) / one.def.hp.max(1) as f32;
    }
    if left <= 0. || right <= 0. {
        return if left <= 0. { -1. } else { 1. };
    }
    let mine = ours / other.def.hp.max(1) as f32 * left * left;
    let yours = theirs / one.def.hp.max(1) as f32 * right * right;
    if mine >= yours {
        (1. - yours / mine).sqrt()
    } else {
        -(1. - mine / yours).sqrt()
    }
}

/// How many times its price one of `one` counts for against `other`, both of
/// their tiers and `one` with `modifiers`: less than once if `other` beats
/// it for the same price. Numbers count twice, so those who are left with
/// the share `e` of an even fight would have won it with the root of
/// `1 - e * e` as many.
pub(super) fn counts_for(
    defs: &UnitDefs,
    (one, tier): (UnitType, u8),
    modifiers: &Modifiers,
    (other, theirs): (UnitType, u8),
) -> f32 {
    let (Some(one), Some(other)) = (defs.for_tier(one, tier), defs.for_tier(other, theirs)) else {
        return 1.;
    };
    let plain = Modifiers::default();
    let edge = fares(&Fighter::of(one, modifiers), &Fighter::of(other, &plain));
    let even = (1. - edge * edge).max(0.2).sqrt();
    if edge >= 0. {
        1. / even
    } else {
        even
    }
}

/// What the sides of a match may have in the field, each kind of [`FOES`] at
/// what it costs.
type Worth = [f32; FOES.len()];
/// The shares of an army that each kind of [`LAND_ARMY`] should be, of what it
/// costs. They come to 1.
type Mix = [f32; LAND_ARMY.len()];

/// The best army against `facing` for a player with `modifiers`, of soldiers
/// on foot alone unless it `rides`.
///
/// Its rivals' soldiers are taken to be as far along as its own, with
/// nothing special about them.
fn best_mix(defs: &UnitDefs, modifiers: &Modifiers, rides: bool, facing: &Worth) -> Mix {
    let fighter = |unit: UnitType, modifiers: &Modifiers| {
        let def = defs.for_tier(unit, modifiers.tier(unit));
        def.map(|def| Fighter::of(def, modifiers))
    };
    let plain = Modifiers {
        unit_tiers: modifiers.unit_tiers.clone(),
        ..Modifiers::default()
    };
    let all: f32 = facing.iter().sum();
    let mut mix = LAND_ARMY.map(|unit| {
        let Some(own) = fighter(unit, modifiers).filter(|_| rides || !RIDDEN.contains(&unit))
        else {
            return 0.;
        };
        let edge: f32 = FOES
            .iter()
            .zip(facing)
            .filter_map(|(&foe, worth)| {
                let foe = fighter(foe, &plain)?;
                Some(fares(&own, &foe) * worth / all.max(1.))
            })
            .sum();
        let suits = (1. + edge).max(0.);
        let suits = suits * suits;
        let pride = if modifiers.strengthens(unit) {
            1. + PRIDE / 100.
        } else {
            1.
        };
        // To the fourth power, so that it leans hard toward what wins: in
        // staged fights an army that leans less loses more.
        suits * suits * pride
    });
    let all: f32 = mix.iter().sum();
    for share in &mut mix {
        *share /= all.max(f32::MIN_POSITIVE);
        if *share < TOO_FEW {
            *share = 0.;
        }
    }
    // Infantry have at least their share, and the others what is left.
    mix[0] = mix[0].max(INFANTRY);
    let others: f32 = mix[1..].iter().sum();
    let left = (1. - mix[0]) / others.max(f32::MIN_POSITIVE);
    for share in &mut mix[1..] {
        *share *= left;
    }
    mix
}

impl Turn<'_> {
    /// What its rivals may bring against it: everyone it knows of, and the
    /// few it doesn't.
    fn may_face(&self, modifiers: &Modifiers) -> Worth {
        let price = |unit: UnitType| {
            let defs = &self.rules.data.unit_defs;
            let def = defs.for_tier(unit, modifiers.tier(unit));
            def.map_or(0., |def| def.cost.total() as f32)
        };
        let mut worth = [0.; FOES.len()];
        for usual in &mut worth[..3] {
            *usual = UNSEEN * price(UnitType::Infantry) / 3.;
        }
        for soldier in self.known_soldiers() {
            if let Some(kind) = FOES.iter().position(|&foe| foe == soldier.unit_type) {
                worth[kind] += price(soldier.unit_type);
            }
        }
        worth
    }

    /// What its army should be made of, as far as it knows now.
    pub(super) fn army_mix(&self) -> [f32; LAND_ARMY.len()] {
        let modifiers = self.modifiers();
        let facing = self.may_face(&modifiers);
        let defs = &self.rules.data.unit_defs;
        best_mix(defs, &modifiers, self.profile.rides, &facing)
    }

    /// Whether it has no stable, and its army should be horsemen above all.
    pub(super) fn wants_to_ride(&self) -> bool {
        let riders = || {
            let mix = LAND_ARMY.into_iter().zip(self.army_mix());
            mix.filter(|(unit, _)| RIDDEN.contains(unit))
                .map(|(_, share)| share)
                .sum::<f32>()
        };
        self.profile.answers
            && self.profile.rides
            && !self.has_any(BuildingType::Stable)
            && riders() >= RIDERS
    }

    /// Whether its ruler makes any of `units` stronger than others have them.
    pub(super) fn is_known_for(&self, units: &[UnitType]) -> bool {
        let modifiers = self.modifiers();
        units.iter().any(|&unit| modifiers.strengthens(unit))
    }

    /// The kinds of soldier it trains, the one it has least of for its share
    /// of [`Self::army_mix`] first, by what they cost.
    pub(super) fn answer_shortest_first(&self) -> Vec<UnitType> {
        let price = |unit| self.price_of(unit).map_or(0, |cost| cost.total());
        let mut kinds: Vec<(f32, UnitType)> = LAND_ARMY
            .into_iter()
            .zip(self.army_mix())
            .filter(|(_, share)| *share > 0.)
            .map(|(unit, share)| ((self.count_units(unit) * price(unit)) as f32 / share, unit))
            .collect();
        // Stable, so ties keep the order of `LAND_ARMY`.
        kinds.sort_by(|a, b| a.0.total_cmp(&b.0));
        kinds.into_iter().map(|(_, unit)| unit).collect()
    }
}

/// For the tests that hold this against staged fights: how `one` should fare
/// against `other` for the same price, both of tier `tier`.
#[cfg(test)]
pub(crate) fn expected(one: UnitType, other: UnitType, tier: u8) -> f32 {
    let (data, modifiers) = (GameData::embedded(), Modifiers::default());
    let [one, other] = [one, other].map(|unit| {
        let def = data.unit_defs.for_tier(unit, tier).expect("a tier");
        Fighter::of(def, &modifiers)
    });
    fares(&one, &other)
}

/// And the army an opponent would raise against one of `theirs` alone, with
/// everyone of tier `tier`: what share of its price goes on each kind.
#[cfg(test)]
pub(crate) fn answer_to(theirs: UnitType, tier: u8) -> Vec<(UnitType, f32)> {
    let modifiers = Modifiers {
        unit_tiers: LAND_ARMY.into_iter().map(|unit| (unit, tier)).collect(),
        ..Modifiers::default()
    };
    let facing = FOES.map(|foe| if foe == theirs { 1. } else { 0. });
    let mix = best_mix(&GameData::embedded().unit_defs, &modifiers, true, &facing);
    LAND_ARMY.into_iter().zip(mix).collect()
}
