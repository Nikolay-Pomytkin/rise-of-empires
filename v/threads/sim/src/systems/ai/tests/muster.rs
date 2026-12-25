//! Which soldiers it trains: by whom it may have to fight, and who rules it.
use super::*;
use shared::{EmpireId, LeaderId, Ruler};

const RIVAL: PlayerId = PlayerId(1);
use UnitType::{Archer, Cavalry, Infantry, MountedArcher};

fn mix(t: &Table) -> BTreeMap<UnitType, f32> {
    let profile = AiProfile::for_difficulty(AiDifficulty::Hard);
    let mut mix = [0.; 4];
    turn_orders_as(t, &profile, |turn| mix = turn.army_mix());
    LAND_ARMY.into_iter().zip(mix).collect()
}

/// A rival's army that it remembers.
fn against(army: &[(UnitType, usize)]) -> Table {
    let mut t = Table::new();
    for &(unit, count) in army {
        for _ in 0..count {
            t.unit(unit, None);
            let mut last = t.view.units.pop().unwrap();
            last.owner = RIVAL;
            t.view.remembered.push(Sighting::of(&last, 0));
        }
    }
    t
}

fn ruled(mut t: Table, empire: &str, leader: &str) -> Table {
    let ruler = Ruler {
        empire: EmpireId(empire.into()),
        leader: LeaderId(leader.into()),
    };
    assert!(t.data.empires.is_ruler(&ruler));
    t.state.ruler = Some(ruler);
    t
}

#[test]
fn knowing_nobody_it_trains_some_of_everyone_who_is_worth_it() {
    let mix = mix(&Table::new());
    for unit in [Infantry, Archer, Cavalry] {
        assert!(mix[&unit] >= 0.15, "{mix:?}");
    }
    // Mounted archers lose to all the others for the same price.
    assert!(mix[&MountedArcher] < 0.05, "{mix:?}");
    assert!((mix.values().sum::<f32>() - 1.).abs() < 0.01, "{mix:?}");
}

#[test]
fn it_trains_more_of_what_beats_the_army_it_has_seen() {
    let usual = mix(&Table::new());
    for (theirs, answer) in [(Infantry, Archer), (Archer, Cavalry), (Cavalry, Infantry)] {
        let few = mix(&against(&[(theirs, 4)]));
        let many = mix(&against(&[(theirs, 30)]));
        assert!(few[&answer] > usual[&answer], "{theirs:?}: {few:?}");
        assert!(many[&answer] > few[&answer], "{theirs:?}: {many:?}");
        let most = many.iter().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
        assert_eq!(*most.0, answer, "{theirs:?}: {many:?}");
        // Never without infantry: they take the cities.
        assert!(many[&Infantry] >= 0.24, "{theirs:?}: {many:?}");
        let all: f32 = many.values().sum();
        assert!((all - 1.).abs() < 0.001, "{theirs:?}: {many:?}");
    }
    // Everyone beats mounted archers, and infantry and cavalry most.
    let mix = mix(&against(&[(MountedArcher, 30)]));
    assert!(mix[&Infantry] + mix[&Cavalry] > 0.7, "{mix:?}");
}

#[test]
fn a_ruler_who_makes_a_kind_stronger_has_more_of_it() {
    let usual = mix(&Table::new());
    for (empire, leader, unit) in [
        ("romans", "julius_caesar", Infantry),
        ("greeks", "alexander", Cavalry),
        ("chinese", "wu_zetian", Archer),
        ("chinese", "qin_shi_huang", Archer),
        ("french", "louis_xiv", Cavalry),
    ] {
        let theirs = mix(&ruled(Table::new(), empire, leader));
        assert!(theirs[&unit] > usual[&unit] * 1.2, "{leader}: {theirs:?}");
        // Whoever they are known for is most of their army.
        let most = theirs.iter().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
        assert_eq!(*most.0, unit, "{leader}: {theirs:?}");
        // They answer what they see all the same.
        for (foe, answer) in [(Infantry, Archer), (Archer, Cavalry), (Cavalry, Infantry)] {
            let facing = mix(&ruled(against(&[(foe, 30)]), empire, leader));
            assert!(
                facing[&answer] > 0.3 && facing[&answer] > theirs[&answer],
                "{leader} against {foe:?}: {facing:?}, not {theirs:?}"
            );
        }
    }
}

#[test]
fn it_trains_next_what_its_army_is_shortest_of() {
    let profile = AiProfile::for_difficulty(AiDifficulty::Hard);
    let next = |t: &Table| {
        let mut kinds = Vec::new();
        turn_orders_as(t, &profile, |turn| kinds = turn.soldiers_shortest_first());
        kinds
    };
    let mut t = against(&[(Archer, 30)]);
    // Nobody yet: the order they are listed in. Mounted archers aren't
    // worth training at all.
    assert_eq!(next(&t), vec![Infantry, Archer, Cavalry]);
    // As many infantry as cavalry for the money is far too many.
    for unit in [Infantry, Infantry, Cavalry, Archer] {
        t.unit(unit, None);
    }
    assert_eq!(next(&t)[0], Cavalry);
    for _ in 0..12 {
        t.unit(Cavalry, None);
    }
    assert_eq!(next(&t)[0], Infantry);
    // What they cost counts, not how many they are: twelve horsemen are worth
    // more than nineteen on foot.
    let mut t = Table::new();
    for (unit, count) in [(Infantry, 19), (Archer, 12), (Cavalry, 12)] {
        for _ in 0..count {
            t.unit(unit, None);
        }
    }
    assert_eq!(next(&t)[0], Infantry);
}

#[test]
fn a_kind_is_stronger_with_a_better_blow_better_armour_or_faster_legs() {
    let of = |unit| BTreeMap::from([(unit, 10)]);
    for better in [
        Modifiers {
            attack_percent: of(Cavalry),
            ..Modifiers::default()
        },
        Modifiers {
            armor_bonus: of(Cavalry),
            ..Modifiers::default()
        },
        Modifiers {
            speed_percent: of(Cavalry),
            ..Modifiers::default()
        },
    ] {
        assert!(better.strengthens(Cavalry) && !better.strengthens(Infantry));
    }
    assert!(!Modifiers::default().strengthens(Cavalry));
}

#[test]
fn easy_keeps_to_the_usual_mix_and_so_does_whoever_has_no_riders() {
    let t = against(&[(Archer, 30)]);
    let profile = |level| AiProfile::for_difficulty(level);
    for (level, answers) in [
        (AiDifficulty::Peaceful, false),
        (AiDifficulty::Easy, false),
        (AiDifficulty::Medium, true),
        (AiDifficulty::Hard, true),
    ] {
        assert_eq!(profile(level).answers, answers, "{level:?}");
    }
    let afoot = AiProfile {
        rides: false,
        ..profile(AiDifficulty::Medium)
    };
    let mut mix = [0.; 4];
    turn_orders_as(&t, &afoot, |turn| mix = turn.army_mix());
    let mix: BTreeMap<UnitType, f32> = LAND_ARMY.into_iter().zip(mix).collect();
    assert_eq!((mix[&Cavalry], mix[&MountedArcher]), (0., 0.));
    assert!((mix[&Infantry] + mix[&Archer] - 1.).abs() < 0.01, "{mix:?}");
}

#[test]
fn a_stable_goes_up_early_when_horsemen_are_the_answer() {
    let profile = AiProfile::for_difficulty(AiDifficulty::Hard);
    let wants = |t: &Table, profile: &AiProfile| {
        let mut wants = false;
        turn_orders_as(t, profile, |turn| wants = turn.wants_to_ride());
        wants
    };
    assert!(!wants(&Table::new(), &profile));
    assert!(!wants(&against(&[(Cavalry, 30)]), &profile));
    let mut t = against(&[(Archer, 30)]);
    assert!(wants(&t, &profile));
    assert!(wants(&ruled(Table::new(), "greeks", "alexander"), &profile));
    // Not for a level that trains the same army against everyone.
    let same = AiProfile {
        answers: false,
        ..profile
    };
    assert!(!wants(&t, &same));
    t.building(BuildingType::Stable, (8.0, 8.0), true);
    assert!(!wants(&t, &profile));
}

#[test]
fn a_ruler_known_for_siege_engines_brings_one_more() {
    let profile = AiProfile::for_difficulty(AiDifficulty::Hard);
    let engines = |t: &Table| {
        let mut wanted = 0;
        turn_orders_as(t, &profile, |turn| wanted = turn.engines_wanted());
        wanted
    };
    let usual = engines(&Table::new());
    for (empire, leader, more) in [
        ("french", "napoleon", 1),
        ("russians", "ivan_the_terrible", 1),
        ("romans", "julius_caesar", 0),
    ] {
        let theirs = engines(&ruled(Table::new(), empire, leader));
        assert_eq!(theirs, usual + more, "{leader}");
    }
}

#[test]
fn it_buys_that_stable_before_the_rest_of_its_army() {
    // With as many citizens as it wants, and no next age to save up for.
    let profile = AiProfile {
        work_share: 1,
        last_age: 1,
        ..AiProfile::for_difficulty(AiDifficulty::Hard)
    };
    let buys = |known: &[(UnitType, usize)]| -> Vec<String> {
        let (mut t, ..) = garrisoned(AiDifficulty::Hard);
        t.view
            .buildings
            .retain(|b| b.building_type != BuildingType::Stable);
        // Its city improved already, which comes before.
        t.building(BuildingType::Granary, (3.0, -6.0), false);
        t.building(BuildingType::LumberMill, (-6.0, 0.0), false);
        t.building(BuildingType::Smelter, (-3.0, 6.0), false);
        t.building(BuildingType::Library, (-6.0, 6.0), false);
        t.view.remembered = against(known).view.remembered;
        t.state.researched_techs = vec!["commerce_1".to_owned(), "military_1".to_owned()];
        t.state.population_cap = 60;
        let mut guard = 0;
        turn_orders_as(&t, &profile, |turn| guard = turn.guard());
        for _ in 0..guard {
            t.unit(Infantry, None);
        }
        // Enough for one or the other.
        let stable = t.data.building_defs.for_type(BuildingType::Stable).unwrap();
        t.state.resources = stable.cost;
        t.state.resources.food += 100;
        let orders = t.decide_as(&profile, 0, &mut fresh());
        let laid = laid(&t, &orders).into_iter().map(|b| format!("{b:?}"));
        let others = orders.iter().filter_map(|order| match order {
            GameCommand::QueueUnit { unit_type, .. } => Some(format!("{unit_type:?}")),
            GameCommand::ResearchTech { tech_id, .. } => Some(tech_id.0.clone()),
            _ => None,
        });
        laid.chain(others).collect()
    };
    assert_eq!(buys(&[(Archer, 30)]), ["Stable"]);
    assert_eq!(buys(&[(Cavalry, 30)]), ["Infantry"]);
}
