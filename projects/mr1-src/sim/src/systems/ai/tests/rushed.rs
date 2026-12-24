//! What an opponent does about soldiers at its gates in its first ages.
use super::*;

const RIVAL: PlayerId = PlayerId(3);

fn medium() -> AiProfile {
    AiProfile {
        strategy: Strategy::Merchant,
        first_attack: 1_000_000,
        ..AiProfile::for_difficulty(AiDifficulty::Medium)
    }
}

/// `count` infantry of `owner`'s round (`x`, `z`).
fn soldiers(t: &mut Table, owner: PlayerId, count: usize, (x, z): (f32, f32)) -> Vec<EntityId> {
    let one = |t: &mut Table, i: usize| {
        let id = t.unit(UnitType::Infantry, None);
        let u = t.view.units.last_mut().unwrap();
        (u.owner, u.x, u.z) = (owner, x, z + i as f32 * 0.5);
        id
    };
    (0..count).map(|i| one(t, i)).collect()
}

/// A town whose center has `health` percent left, with six citizens at a farm
/// near it and one, the first, at a camp further off.
struct Town {
    t: Table,
    center: EntityId,
    hands: Vec<EntityId>,
}

fn town(health: u32) -> Town {
    let mut t = Table::new();
    t.building(BuildingType::Barracks, (6., -6.), false);
    let center = t.view.buildings[0].id;
    t.view.buildings[0].health = health;
    let farm = t.building(BuildingType::Farm, (-7., 0.), false);
    let camp = t.building(BuildingType::LumberCamp, (-12., -5.), false);
    let mut hands = vec![t.worker(camp, 0)];
    hands.extend((0..6).map(|slot| t.worker(farm, slot)));
    for (i, u) in t.view.units.iter_mut().enumerate() {
        (u.x, u.z) = if i == 0 {
            (-12., -5.)
        } else {
            (-6., i as f32 * 0.1)
        };
    }
    Town { t, center, hands }
}

impl Town {
    /// Whom it sends to mend the town center.
    fn menders(&self, profile: &AiProfile) -> Vec<EntityId> {
        let orders = self.t.decide_as(profile, 100, &mut fresh());
        let sent = work_orders(&orders).into_iter();
        sent.filter(|(_, at)| *at == self.center)
            .map(|(who, _)| who)
            .collect()
    }
}

#[test]
fn citizens_mend_a_town_center_while_it_is_struck() {
    let mut it = town(60);
    soldiers(&mut it.t, RIVAL, 4, (4., 0.));
    // The two who are nearest.
    assert_eq!(it.menders(&medium()), it.hands[1..3]);
    // No more than that at a time.
    it.t.view.units[1].task = Some(Task::Repair(it.center));
    assert_eq!(it.menders(&medium()), it.hands[2..3]);
    it.t.view.units[2].task = Some(Task::Repair(it.center));
    assert!(it.menders(&medium()).is_empty());
}

#[test]
fn only_medium_mends_under_fire_and_only_early() {
    let struck = |health: u32| {
        let mut it = town(health);
        soldiers(&mut it.t, RIVAL, 4, (4., 0.));
        it
    };
    for level in [AiDifficulty::Easy, AiDifficulty::Hard] {
        let sent = struck(60).menders(&AiProfile::for_difficulty(level));
        assert!(sent.is_empty(), "{level:?}");
    }
    // A scratch can wait, and so can an enemy who is only passing.
    assert!(struck(95).menders(&medium()).is_empty());
    let mut it = town(60);
    soldiers(&mut it.t, RIVAL, 4, (10., 0.));
    assert!(it.menders(&medium()).is_empty());
    // Its third age has other answers.
    for (age, mends) in [("classical_age", true), ("medieval_age", false)] {
        let mut it = struck(60);
        in_age(&mut it.t, age);
        assert_eq!(!it.menders(&medium()).is_empty(), mends, "{age}");
    }
}

/// Where the first of `who` is sent, and whether to fight.
fn sent(t: &Table, profile: &AiProfile, who: EntityId) -> Option<((f32, f32), bool)> {
    let orders = t.decide_as(profile, 100, &mut fresh());
    orders.into_iter().find_map(|order| match order {
        GameCommand::Move {
            entities,
            target_x,
            target_z,
            ..
        } if entities.contains(&who) => Some(((target_x, target_z), false)),
        GameCommand::AttackMove {
            entities,
            target_x,
            target_z,
        } if entities.contains(&who) => Some(((target_x, target_z), true)),
        _ => None,
    })
}

#[test]
fn outnumbered_guards_wait_for_one_another_out_of_sight() {
    let against = |guards: usize, health: u32, age: &str, profile: &AiProfile| {
        let mut it = town(health);
        in_age(&mut it.t, age);
        let first = soldiers(&mut it.t, ME, guards, (0., 6.))[0];
        soldiers(&mut it.t, RIVAL, 10, (-4., 0.));
        sent(&it.t, profile, first).expect("an order")
    };
    let first = "ancient_age";
    // Six against ten wait, near the barracks and well away from them.
    let (post, fights) = against(6, 90, first, &medium());
    assert!(!fights);
    assert!(shared::distance(post.0, post.1, -4., 0.) >= 12., "{post:?}");
    assert!(shared::distance(post.0, post.1, 6., -6.) <= 12., "{post:?}");
    // Seven are enough. So is one when the city is about to fall.
    assert!(against(7, 90, first, &medium()).1);
    assert!(against(1, 30, first, &medium()).1);
    // From the Medieval Age on, and at Hard, everyone goes at once.
    assert!(against(6, 90, "medieval_age", &medium()).1);
    let hard = AiProfile {
        rallies_at: 0,
        ..medium()
    };
    assert!(against(6, 90, first, &hard).1);
    assert_eq!(AiProfile::for_difficulty(AiDifficulty::Hard).rallies_at, 0);
}

#[test]
fn guards_go_at_horsemen_at_once() {
    let mut it = town(90);
    let first = soldiers(&mut it.t, ME, 3, (0., 6.))[0];
    let riders = soldiers(&mut it.t, RIVAL, 10, (-4., 0.));
    for u in &mut it.t.view.units {
        if riders.contains(&u.id) {
            u.unit_type = UnitType::Cavalry;
        }
    }
    assert!(sent(&it.t, &medium(), first).expect("an order").1);
}
