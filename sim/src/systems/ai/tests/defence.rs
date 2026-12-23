//! How it meets those who come onto its land.
use super::*;
use UnitType::{Archer, Cavalry, Citizen, Infantry};

const RIVAL: PlayerId = PlayerId(1);

/// An opponent that picks its fights, and may set out from tick 100.
fn hard() -> AiProfile {
    AiProfile {
        strategy: Strategy::Expansionist,
        first_attack: 100,
        ..AiProfile::for_difficulty(AiDifficulty::Hard)
    }
}

/// Its capital in the middle, a rival's at the far end of the map, and
/// `army` at home.
fn at_home(army: &[(UnitType, usize)]) -> Table {
    let mut t = Table::new();
    t.view.buildings[0].hit_points = 2400;
    t.building(BuildingType::TownCenter, (60., 0.), false);
    t.view.buildings.last_mut().unwrap().owner = RIVAL;
    for &(unit, count) in army {
        for _ in 0..count {
            t.unit(unit, None);
        }
    }
    t
}

/// Rivals' soldiers around `at`.
fn come(t: &mut Table, unit: UnitType, count: usize, at: (f32, f32)) -> Vec<EntityId> {
    let one = |n: usize| {
        let id = t.unit(unit, None);
        let u = t.view.units.last_mut().unwrap();
        (u.owner, u.x, u.z) = (RIVAL, at.0, at.1 + n as f32 * 0.5);
        id
    };
    (0..count).map(one).collect()
}

/// Who is sent to fight, and where.
fn sent(orders: &[GameCommand]) -> Vec<(EntityId, (f32, f32))> {
    let one = |order: &GameCommand| match order {
        GameCommand::AttackMove {
            entities,
            target_x,
            target_z,
        } => entities
            .iter()
            .map(|id| (*id, (*target_x, *target_z)))
            .collect(),
        _ => Vec::new(),
    };
    orders.iter().flat_map(one).collect()
}

/// Citizens at work around `at`.
fn work(t: &mut Table, count: usize, at: (f32, f32)) {
    for n in 0..count {
        t.unit(Citizen, None);
        let u = t.view.units.last_mut().unwrap();
        (u.x, u.z) = (at.0, at.1 + n as f32);
    }
}

/// An expedition of 13 is `far` tiles from (8, 0) and one soldier at home
/// when `others` come: how many are sent to `x`, and how many are still with
/// the expedition.
fn while_away(far: f32, x: f32, others: impl Fn(&mut Table)) -> (usize, usize) {
    let mut t = at_home(&[(Infantry, 14)]);
    let mut mind = fresh();
    t.decide_as(&hard(), 100, &mut mind);
    let wave: Vec<EntityId> = t.view.units[..13].iter().map(|u| u.id).collect();
    let still = |mind: &Mind| {
        let saved = ron::to_string(&mind.campaign).unwrap();
        let is_with_it = |id: &&EntityId| saved.contains(&format!("({})", id.0));
        wave.iter().filter(is_with_it).count()
    };
    assert_eq!(still(&mind), 13);
    for u in &mut t.view.units[..13] {
        (u.x, u.z, u.moving) = (8., -far, true);
    }
    others(&mut t);
    let back = sent(&t.decide_as(&hard(), 110, &mut mind));
    let back = back.iter().filter(|(_, at)| at.0 == x).count();
    (back, still(&mind))
}

fn kinds(t: &Table, who: &[(EntityId, (f32, f32))]) -> Vec<UnitType> {
    who.iter()
        .map(|(id, _)| t.view.units.iter().find(|u| u.id == *id).unwrap().unit_type)
        .collect()
}

#[test]
fn a_few_go_for_a_raider_and_the_rest_stay() {
    // A horseman is met by horsemen, though those on foot stand nearer.
    let mut t = at_home(&[(Infantry, 8), (Cavalry, 4)]);
    for u in t.view.units.iter_mut().filter(|u| u.unit_type == Infantry) {
        u.x = 6.;
    }
    come(&mut t, Cavalry, 1, (14., 0.));
    let meets = sent(&t.decide_as(&hard(), 1, &mut fresh()));
    assert_eq!(kinds(&t, &meets), [Cavalry; 3]);
    assert!(meets.iter().all(|(_, at)| *at == (14., 0.)), "{meets:?}");
    // One on foot by whoever is nearest.
    t.view.units.pop();
    come(&mut t, Infantry, 1, (14., 0.));
    let meets = sent(&t.decide_as(&hard(), 1, &mut fresh()));
    assert_eq!(kinds(&t, &meets), [Infantry; 3]);
    // Fewer go for those they beat, and more for those who beat them. Nobody
    // on foot goes along after horsemen who aren't near.
    let against = |unit: UnitType| {
        let mut t = at_home(&[(Infantry, 12)]);
        come(&mut t, unit, 3, (16., 0.));
        sent(&t.decide_as(&hard(), 1, &mut fresh())).len()
    };
    assert_eq!([Cavalry, Infantry, Archer].map(against), [4, 8, 9]);
    // The other levels send everybody.
    let all = AiProfile {
        measured: false,
        ..hard()
    };
    assert_eq!(sent(&t.decide_as(&all, 1, &mut fresh())).len(), 12);
    for (level, measured) in [
        (AiDifficulty::Peaceful, false),
        (AiDifficulty::Easy, false),
        (AiDifficulty::Medium, true),
        (AiDifficulty::Hard, true),
    ] {
        let profile = AiProfile::for_difficulty(level);
        assert_eq!(profile.measured, measured, "{level:?}");
    }
}

#[test]
fn those_who_fight_already_count() {
    let mut t = at_home(&[(Infantry, 8)]);
    come(&mut t, Infantry, 2, (14., 0.));
    assert_eq!(sent(&t.decide_as(&hard(), 1, &mut fresh())).len(), 5);
    for u in &mut t.view.units[..2] {
        (u.x, u.engaged) = (13., true);
    }
    assert_eq!(sent(&t.decide_as(&hard(), 1, &mut fresh())).len(), 3);
    // Not those who fight somewhere else.
    for u in &mut t.view.units[..2] {
        u.x = -16.;
    }
    assert_eq!(sent(&t.decide_as(&hard(), 1, &mut fresh())).len(), 5);
}

#[test]
fn every_band_is_met_the_one_at_the_city_first() {
    let mut t = at_home(&[(Infantry, 9)]);
    // Two on one side of its land, and three at its gates.
    come(&mut t, Infantry, 2, (-18., 0.));
    come(&mut t, Infantry, 3, (9., 0.));
    let meets = sent(&t.decide_as(&hard(), 1, &mut fresh()));
    let near = |x: f32| meets.iter().filter(|(_, at)| at.0 == x).count();
    // Four and three are needed, and the other two help at the city.
    assert_eq!((near(9.), near(-18.)), (4 + 2, 3));
    // With hands for one of them only, the city comes first.
    t.view.units.drain(..4);
    let meets = sent(&t.decide_as(&hard(), 1, &mut fresh()));
    assert!(meets.len() == 4 && meets.iter().all(|(_, at)| at.0 == 9.));
    // They needn't stand in one place to have come together: ten go for these
    // four, not three for each of them.
    let mut t = at_home(&[(Infantry, 14)]);
    for step in 0..4 {
        come(&mut t, Infantry, 1, (-8. - 4. * step as f32, 8.));
    }
    let meets = sent(&t.decide_as(&hard(), 1, &mut fresh()));
    assert_eq!(meets.len(), 10, "{meets:?}");
}

#[test]
fn whoever_is_right_behind_them_counts_as_well() {
    // An army crosses the border, 22 tiles out, one after another.
    let sent_against = |far: [f32; 6]| {
        let mut t = at_home(&[(Infantry, 14)]);
        for x in far {
            come(&mut t, Infantry, 1, (x, 0.));
        }
        sent(&t.decide_as(&hard(), 1, &mut fresh())).len()
    };
    // Two are over it, and four follow on their heels: all go.
    assert_eq!(sent_against([18., 21., 24., 27., 30., 33.]), 14);
    // Four who are somewhere else are no concern of theirs.
    assert_eq!(sent_against([18., 21., 34., 37., 40., 43.]), 5);
    assert_eq!(sent_against([24., 27., 30., 33., 36., 39.]), 0);
}

#[test]
fn whoever_has_nothing_better_to_do_goes_along() {
    // Two are needed for a raider, and a third goes along if it isn't far.
    let go = |far: f32| {
        let mut t = at_home(&[(Infantry, 9)]);
        for u in &mut t.view.units {
            (u.x, u.z) = (20. - far, 4.);
        }
        come(&mut t, Infantry, 1, (20., 4.));
        sent(&t.decide_as(&hard(), 1, &mut fresh())).len()
    };
    assert_eq!([10., 39., 40.].map(go), [3, 3, 2]);
    // They set out all the same when it is time to.
    let mut t = at_home(&[(Infantry, 14)]);
    come(&mut t, Infantry, 1, (18., 0.));
    let mut mind = fresh();
    let orders = sent(&t.decide_as(&hard(), 100, &mut mind));
    assert_ne!(mind.campaign, Campaign::default());
    // Two meet the raider, one keeps watch, and everyone else goes.
    let to = |x: f32| orders.iter().filter(|(_, at)| at.0 == x).count();
    assert_eq!((to(18.), to(60.)), (2, 11), "{orders:?}");
}

#[test]
fn too_few_wait_in_the_city_until_it_comes_to_that() {
    let mut t = at_home(&[(Infantry, 4)]);
    for u in &mut t.view.units {
        (u.x, u.z) = (-12., 0.);
    }
    come(&mut t, Infantry, 9, (18., 0.));
    // Outside: together to the town center, not at them.
    let waits = sent(&t.decide_as(&hard(), 1, &mut fresh()));
    assert_eq!(waits.len(), 4);
    assert!(waits.iter().all(|(_, at)| *at == (0., 0.)), "{waits:?}");
    // There they stand by.
    for u in &mut t.view.units[..4] {
        (u.x, u.z) = (0., 4.);
    }
    assert!(sent(&t.decide_as(&hard(), 1, &mut fresh())).is_empty());
    // They don't stand by while its citizens are killed.
    let mut hunted = at_home(&[(Infantry, 4)]);
    come(&mut hunted, Infantry, 9, (18., 0.));
    work(&mut hunted, 3, (18., 8.));
    let meets = sent(&hunted.decide_as(&hard(), 1, &mut fresh()));
    assert!(meets.len() == 4 && meets.iter().all(|(_, at)| at.0 == 18.));
    // When they are at its gates everyone fights.
    for u in t.view.units.iter_mut().filter(|u| u.owner == RIVAL) {
        u.x = 8.;
    }
    let meets = sent(&t.decide_as(&hard(), 1, &mut fresh()));
    assert!(meets.len() == 4 && meets.iter().all(|(_, at)| at.0 == 8.));
}

#[test]
fn a_few_raiders_do_not_keep_its_army_at_home() {
    let mut t = at_home(&[(Infantry, 14)]);
    come(&mut t, Cavalry, 3, (18., 0.));
    let goes = |t: &Table, profile: &AiProfile| {
        let mut mind = fresh();
        let orders = t.decide_as(profile, 100, &mut mind);
        (mind.campaign != Campaign::default(), sent(&orders))
    };
    let (out, orders) = goes(&t, &hard());
    assert!(out);
    let meets = orders.iter().filter(|(_, at)| at.0 == 18.).count();
    assert!((3..=6).contains(&meets), "{orders:?}");
    // As it was, they did.
    let all = AiProfile {
        measured: false,
        ..hard()
    };
    assert!(!goes(&t, &all).0);
    // Everyone stays while its city is in danger, or while they hide from
    // more than they can meet.
    for x in [8., 18.] {
        let mut t = at_home(&[(Infantry, 14)]);
        come(&mut t, Infantry, 30, (x, 0.));
        assert!(!goes(&t, &hard()).0, "{x}");
    }
}

#[test]
fn its_guards_follow_nobody_home() {
    // One of its soldiers, `x` tiles from its town, is after a horseman at
    // `foe`.
    let turns_back = |x: f32, foe: Option<f32>, at_blows: bool, profile: &AiProfile| {
        let mut t = at_home(&[(Infantry, 3)]);
        let target = foe.map(|foe| come(&mut t, Cavalry, 1, (foe, 0.))[0]);
        let u = &mut t.view.units[0];
        (u.x, u.engaged, u.moving, u.in_range) = (x, true, true, at_blows);
        u.target = target;
        let id = u.id;
        let orders = t.decide_as(profile, 1, &mut fresh());
        let back = |order: &GameCommand| match order {
            GameCommand::Move {
                entities, target_x, ..
            } => entities.contains(&id) && target_x.abs() < 14.,
            _ => false,
        };
        orders.iter().any(back)
    };
    // Its land ends 22 tiles out.
    let after = |x: f32| turns_back(x, Some(x + 6.), false, &hard());
    assert_eq!([18., 29., 31.].map(after), [false, false, true]);
    // Whoever is at blows fights on, and whoever is on the way to somebody
    // on its land goes on, also one who hasn't met him yet.
    assert!(!turns_back(31., Some(32.), true, &hard()));
    assert!(!turns_back(40., Some(18.), false, &hard()));
    assert!(!turns_back(40., None, false, &hard()));
    // One that never sets out calls back everyone who is that far off, and
    // the other levels let theirs run.
    let peaceful = AiProfile::for_difficulty(AiDifficulty::Peaceful);
    let far = |x: f32| turns_back(x, None, true, &peaceful);
    assert_eq!([29., 31.].map(far), [false, true]);
    let all = AiProfile {
        measured: false,
        ..hard()
    };
    assert!(!turns_back(31., Some(37.), false, &all));
}

#[test]
fn it_calls_back_as_many_as_its_city_needs_and_only_in_time() {
    let away = |far: f32, siege: (UnitType, usize), hit_points: u32| {
        while_away(far, 8., |t| {
            t.view.buildings[0].hit_points = hit_points;
            come(t, siege.0, siege.1, (8., 0.));
        })
    };
    // Four at a city that falls to them in a minute: five turn back, and the
    // others go on.
    assert_eq!(away(20., (Infantry, 4), 2400), (1 + 5, 8));
    assert_eq!(away(60., (Infantry, 4), 2400), (1 + 5, 8));
    // So they do from a city they have just taken.
    let from_there = while_away(60., 8., |t| {
        let city = &mut t.view.buildings[1];
        (city.owner, city.assimilating) = (ME, true);
        come(t, Infantry, 4, (8., 0.));
    });
    assert_eq!(from_there, (1 + 5, 8));
    // Three horsemen need two minutes: the one at home has to do.
    assert_eq!(away(20., (Cavalry, 3), 2400), (1, 13));
    // Nor does anyone turn back when the city falls long before they are
    // there, or when all of them would make no difference.
    assert_eq!(away(60., (Infantry, 4), 80), (1, 13));
    assert_eq!(away(20., (Infantry, 60), 2400), (1, 13));
    // Archers hardly scratch a town center.
    assert_eq!(away(20., (Archer, 6), 2400), (1, 13));
}

#[test]
fn it_calls_some_back_for_its_citizens_as_well() {
    // Two horsemen in the fields, too many for the one who is at home.
    let away = |citizens: usize, inside: bool| {
        while_away(20., 20., |t| {
            work(t, citizens, (24., 0.));
            if inside {
                let home = t.view.buildings[0].id;
                t.view.units.last_mut().unwrap().inside = Some(home);
            }
            come(t, Cavalry, 2, (20., 0.));
        })
    };
    // He goes, and two come back to help him.
    assert_eq!(away(3, false), (1 + 2, 11));
    // Not for a couple of them, nor for those they can't get at.
    assert_eq!(away(2, false), (0, 13));
    assert_eq!(away(3, true), (0, 13));
    // Those among its citizens don't wait for others, who are more.
    let mut t = at_home(&[(Infantry, 4)]);
    come(&mut t, Infantry, 3, (-20., 0.));
    come(&mut t, Infantry, 2, (20., 0.));
    let to = |t: &Table| -> Vec<f32> {
        let orders = sent(&t.decide_as(&hard(), 1, &mut fresh()));
        orders.into_iter().map(|(_, at)| at.0).collect()
    };
    assert_eq!(to(&t), [-20.; 4]);
    work(&mut t, 3, (24., 0.));
    assert_eq!(to(&t), [20.; 3]);
}
