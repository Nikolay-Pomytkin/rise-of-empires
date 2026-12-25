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

/// A town with a barracks, whose center has `health` percent left.
fn town(health: u32) -> Table {
    let mut t = Table::new();
    t.building(BuildingType::Barracks, (6., -6.), false);
    t.view.buildings[0].health = health;
    t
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
        in_age(&mut it, age);
        let first = soldiers(&mut it, ME, guards, (0., 6.))[0];
        soldiers(&mut it, RIVAL, 10, (-4., 0.));
        sent(&it, profile, first).expect("an order")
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
    let first = soldiers(&mut it, ME, 3, (0., 6.))[0];
    let riders = soldiers(&mut it, RIVAL, 10, (-4., 0.));
    for u in &mut it.view.units {
        if riders.contains(&u.id) {
            u.unit_type = UnitType::Cavalry;
        }
    }
    assert!(sent(&it, &medium(), first).expect("an order").1);
}
