use super::*;
use crate::{load_empire_data, GameData};

#[test]
fn every_homeland_has_a_neutral_exit() {
    let empires = load_empire_data();
    let map = Board::world(&empires).unwrap();
    let capitals = map.capitals(Starts::default(), 0);
    assert!((25..=40).contains(&map.provinces().len()));
    assert_eq!(capitals, map.capitals(Starts::Historical, 99));
    assert_eq!(capitals.len(), empires.empires.len());
    assert_eq!(capitals["italy"], EmpireId::from("romans"));
    assert_eq!(capitals["korea"], EmpireId::from("koreans"));
    for (id, province) in map.provinces() {
        assert!(province.routes.len() >= 2, "{id} is a dead end");
        if capitals.contains_key(id) {
            assert!(
                province
                    .routes
                    .keys()
                    .any(|other| !capitals.contains_key(other)),
                "{id} is boxed in"
            );
        }
        for (other, kind) in &province.routes {
            assert_eq!(map.provinces()[other].routes[id], *kind);
        }
    }
    assert_eq!(map.provinces()["britain"].routes["gaul"], Route::Sea);
    assert_eq!(map.provinces()["iberia"].routes["gaul"], Route::Land);
}

#[test]
fn expansion_does_not_require_crossing_a_rival_capital() {
    let map = Board::world(&load_empire_data()).unwrap();
    // Seed 49 used to put capitals on both approaches to Australasia.
    for capitals in [
        map.capitals(Starts::Historical, 0),
        map.capitals(Starts::Shuffled, 49),
    ] {
        for home in capitals.keys() {
            let mut seen = BTreeSet::new();
            let mut frontier = vec![home];
            while let Some(here) = frontier.pop() {
                for other in map.provinces()[here].routes.keys() {
                    if !capitals.contains_key(other) && seen.insert(other) {
                        frontier.push(other);
                    }
                }
            }
            assert_eq!(seen.len(), map.provinces().len() - capitals.len(), "{home}");
        }
    }
}

#[test]
fn shuffled_starts_use_the_whole_map_and_keep_the_same_empires() {
    let empires = load_empire_data();
    let map = Board::world(&empires).unwrap();
    let expected: BTreeSet<_> = empires.empires.keys().map(|id| &id.0).collect();
    let mut sites = BTreeSet::new();
    for seed in 0..64 {
        let seats = map.capitals(Starts::Shuffled, seed);
        assert_eq!(seats, map.capitals(Starts::Shuffled, seed));
        assert_eq!(seats.len(), expected.len());
        assert_eq!(
            seats.values().map(|id| &id.0).collect::<BTreeSet<_>>(),
            expected
        );
        for site in seats.keys() {
            assert!(
                map.provinces()[site]
                    .routes
                    .keys()
                    .all(|id| !seats.contains_key(id)),
                "adjacent capitals at {site}, seed {seed}"
            );
        }
        sites.extend(seats.into_keys());
    }
    assert!(sites.contains("cape") && sites.contains("canada") && sites.contains("australasia"));
}

#[test]
fn invalid_routes_are_rejected() {
    let empires = EmpireData::default();
    for bad in [
        r#"[(id:"a",name:"A",neutral:Claim,land:["b"])]"#,
        r#"[(id:"a",name:"A",neutral:Claim,sea:["a"])]"#,
        r#"[(id:"a",name:"A",neutral:Claim),(id:"b",name:"B",neutral:Hold)]"#,
        r#"[(id:"a",name:"A",neutral:Claim),(id:"a",name:"B",neutral:Hold)]"#,
        r#"[(id:"a",name:"A",neutral:Claim,land:["b"]),(id:"b",name:"B",neutral:Hold,sea:["a"])]"#,
        r#"[(id:"a",name:"A",neutral:Claim,home:Some("unknown"))]"#,
    ] {
        assert!(Board::read(bad, &empires).is_err(), "{bad}");
    }
}

#[test]
fn the_whole_world_moves_one_age_every_three_turns_and_stops_at_information() {
    let data = GameData::embedded();
    let ages = |turns| {
        let (start, end) = battle_ages(&data.tech_tree, turns);
        (start.order, end.order)
    };
    assert_eq!(ages(0), (1, 2));
    assert_eq!(ages(2), (1, 2));
    assert_eq!(ages(3), (2, 3));
    assert_eq!(ages(20), (7, 8));
    assert_eq!(ages(21), (8, 8));
    assert_eq!(ages(u32::MAX), (8, 8));
}

#[test]
fn preview_is_free_and_a_capture_moves_the_attacking_army_once() {
    let board = Board::world(&load_empire_data()).unwrap();
    let mut map = Position::new(&board, Starts::Historical, 0);
    let before = map.clone();
    let attack = map.preview(&board, "italy", "maghreb").unwrap();
    assert_eq!(attack.route, Route::Sea);
    assert_eq!(attack.target, Target::Neutral(Neutral::Stronghold));
    assert!(attack.attacking_support.is_empty());
    assert!(attack.defending_support.is_empty());
    assert!(map.preview(&board, "italy", "japan").is_none());
    assert!(map.preview(&board, "rhine", "italy").is_none());
    assert_eq!(map, before);
    assert!(map.capture(&board, &attack));
    assert!(map.has_army("maghreb"));
    assert!(!map.has_army("italy"));
    assert!(map.preview(&board, "maghreb", "italy").is_none());
    assert!(!map.capture(&board, &attack));
}

#[test]
fn a_capital_transfers_its_empire_once_and_disbands_the_losing_army() {
    let board = Board::world(&load_empire_data()).unwrap();
    let mut map = Position::new(&board, Starts::Historical, 0);
    let north = map.preview(&board, "gaul", "rhine").unwrap();
    assert_eq!(north.target, Target::Neutral(Neutral::Hold));
    assert!(map.capture(&board, &north));
    let attack = map.preview(&board, "italy", "gaul").unwrap();
    assert_eq!(attack.defending_support, ["rhine"]);
    assert!(!attack.defended_by_army);
    assert!(map.capture(&board, &attack));
    let rome = EmpireId::from("romans");
    assert_eq!(map.owner("rhine"), Some(&rome));
    assert!(!map.has_army("rhine"));
    assert!(map.has_army("gaul"));
    assert_eq!(map.capital_of("gaul"), Some(&EmpireId::from("french")));
    let text = ron::to_string(&map).unwrap();
    let mut loaded: Position = ron::from_str(&text).unwrap();
    assert_eq!(map, loaded);
    let attack = loaded.preview(&board, "iberia", "gaul").unwrap();
    assert!(matches!(
        attack.target,
        Target::Rival {
            capital_site: true,
            annexes_empire: false,
            ..
        }
    ));
    assert!(loaded.capture(&board, &attack));
    assert_eq!(loaded.owner("gaul"), Some(&EmpireId::from("spanish")));
    assert_eq!(loaded.owner("italy"), Some(&rome));
    assert_eq!(loaded.owner("rhine"), Some(&rome));
    assert!(loaded.winner().is_none());
}
