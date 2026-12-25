//! How an opponent grows: its targets, its workforce, its stores, and that
//! nothing it can't have holds up the rest.
use super::*;

const LEVELS: [AiDifficulty; 3] = AiDifficulty::ALL;

/// A table in the `order`th age with room for `cap` people.
fn aged(order: usize, cap: u32) -> Table {
    let mut table = Table::new();
    let age = table.data.tech_tree.ages[order - 1].id.clone();
    in_age(&mut table, &age);
    table.state.population_cap = cap;
    table
}

/// The population cap of each age, first to last, with a level of military
/// research more in every one.
fn caps(data: &GameData) -> Vec<u32> {
    let ages = data.tech_tree.ages.iter().enumerate();
    ages.map(|(i, age)| age.population_cap + 10 * i as u32)
        .collect()
}

/// What `ask` says of a turn of a `difficulty` opponent's at `table`.
fn asked<T: Default>(
    table: &Table,
    difficulty: AiDifficulty,
    ask: impl FnOnce(&mut Turn) -> T,
) -> T {
    let mut answer = T::default();
    turn_orders_as(table, &AiProfile::for_difficulty(difficulty), |turn| {
        answer = ask(turn);
    });
    answer
}

#[test]
fn an_army_grows_with_the_ages_to_its_levels_share_of_the_population_cap() {
    let caps = caps(&GameData::default());
    let mut before = [0; 3];
    for (i, cap) in caps.into_iter().enumerate() {
        let table = aged(i + 1, cap);
        let army = LEVELS.map(|level| asked(&table, level, |turn| turn.army_wanted()));
        let share = army.map(|soldiers| soldiers * 100 / cap);
        let [easy, medium, hard] = share;
        if i == 0 {
            assert_eq!(
                army,
                LEVELS.map(|l| AiProfile::for_difficulty(l).soldiers),
                "the opening's"
            );
        }
        // From the Industrial Age on, two fifths of its cap for Hard and a
        // fifth to a quarter for Medium; Easy never has more than a tenth.
        if i >= 5 {
            assert!((38..=42).contains(&hard), "age {}: {hard}%", i + 1);
            assert!((20..=25).contains(&medium), "age {}: {medium}%", i + 1);
        }
        assert!(easy <= 10, "age {}: {easy}%", i + 1);
        assert!(army[0] < army[1] && army[1] < army[2], "{army:?}");
        assert!(
            army.iter().zip(before).all(|(now, before)| *now >= before),
            "age {}: {army:?} after {before:?}",
            i + 1
        );
        before = army;
    }
    assert!(before[0] <= 20 && before[2] >= 80, "{before:?}");
}

#[test]
fn a_workforce_grows_with_its_room_unless_someone_has_nothing_to_do() {
    let caps = caps(&GameData::default());
    let mut before = [0; 3];
    for (i, cap) in caps.into_iter().enumerate() {
        let mut table = aged(i + 1, cap);
        let hands = LEVELS.map(|level| asked(&table, level, |turn| turn.citizens_wanted()));
        assert!(hands[0] <= hands[1] && hands[1] < hands[2], "{hands:?}");
        assert!(hands.iter().zip(before).all(|(now, was)| *now >= was));
        // There is room for its army, its scholars and its boats besides.
        let army = asked(&table, AiDifficulty::Hard, |turn| turn.army_wanted());
        assert!(hands[2] + army < cap, "age {}: {hands:?} {army}", i + 1);
        before = hands;

        // With a citizen it has no work for, no more of them than it began
        // with and the few each age adds.
        let idle = table.citizen(Task::Idle);
        let few = asked(&table, AiDifficulty::Hard, |turn| {
            turn.idle.push(idle);
            turn.citizens_wanted()
        });
        let profile = AiProfile::for_difficulty(AiDifficulty::Hard);
        assert_eq!(few, profile.citizens + CITIZENS_PER_AGE * i as u32);
    }
}

/// Farms, camps and mines with room for more, and this many at each.
fn working(table: &mut Table, farmers: u32, cutters: u32, quarrymen: u32) -> [EntityId; 3] {
    let sites = [
        (BuildingType::Farm, (6.0, 0.0), farmers),
        (BuildingType::LumberCamp, (-5.0, -5.0), cutters),
        (BuildingType::Mine, (5.0, 4.0), quarrymen),
    ];
    table.building(BuildingType::Barracks, (6.0, -6.0), false);
    sites.map(|(kind, at, workers)| {
        let place = table.building(kind, at, false);
        table.view.buildings.last_mut().unwrap().slots = Some(20);
        for slot in 0..workers {
            table.worker(place, slot);
        }
        place
    })
}

/// Who `difficulty`'s opponent moves to another job at `table`, at a tick it
/// looks at that.
fn moves(table: &Table, difficulty: AiDifficulty) -> Vec<(EntityId, EntityId)> {
    let commands = turn_orders_as(table, &AiProfile::for_difficulty(difficulty), |turn| {
        // Each player's own time to look: a second later for each of them.
        turn.now = 5 * 20 - u64::from(ME.0) * 20;
        for unit in &table.view.units {
            if let Some(Task::Work { building, .. }) = unit.task {
                *turn.crew.entry(building).or_default() += 1;
            }
        }
        turn.move_workers();
    });
    work_orders(&commands)
}

#[test]
fn hands_go_where_its_stores_run_short() {
    // Shares of three, three and two, nine workers, and even stores: as
    // they should be, so nobody moves.
    let mut table = Table::new();
    let [_, camp, mine] = working(&mut table, 4, 3, 2);
    table.resources(200, 200, 200);
    assert_eq!(moves(&table, AiDifficulty::Hard), vec![]);
    // Nor for a hand more here and one less there: they would always be on
    // their way.
    let mut uneven = Table::new();
    working(&mut uneven, 4, 4, 1);
    uneven.resources(200, 200, 200);
    assert_eq!(moves(&uneven, AiDifficulty::Hard), vec![]);

    // Food and wood pile up and there is no stone: off to the mine.
    table.resources(1200, 1000, 0);
    let moved = moves(&table, AiDifficulty::Hard);
    assert_eq!(moved.len(), 1, "{moved:?}");
    assert_eq!(moved[0].1, mine);

    // Out of wood instead, whoever is newest at the resource there is most
    // of goes to the camp.
    table.resources(1200, 0, 900);
    let moved = moves(&table, AiDifficulty::Hard);
    assert_eq!(moved.len(), 1, "{moved:?}");
    assert_eq!(moved[0].1, camp);

    // What it is saving up counts as wanted: nobody leaves the fields while
    // the food is for its next age.
    table.resources(600, 150, 150);
    let toward_the_age = |saving: u32| {
        asked(&table, AiDifficulty::Hard, |turn| {
            turn.saving.food = saving;
            for unit in &table.view.units {
                if let Some(Task::Work { building, .. }) = unit.task {
                    *turn.crew.entry(building).or_default() += 1;
                }
            }
            turn.share_of(ResourceType::Food)
        })
    };
    assert!(toward_the_age(800) > 2 * toward_the_age(0));
}

#[test]
fn easy_leaves_its_hands_alone_in_its_first_age() {
    let mut table = Table::new();
    working(&mut table, 4, 3, 2);
    table.resources(1200, 1000, 0);
    assert_eq!(moves(&table, AiDifficulty::Easy), vec![]);
    in_age(&mut table, "classical_age");
    assert_eq!(moves(&table, AiDifficulty::Easy).len(), 1);
}

#[test]
fn it_mends_what_was_damaged_once_the_enemy_has_gone() {
    let mut table = Table::new();
    let [farm, ..] = working(&mut table, 4, 8, 4);
    let town = table.view.buildings[0].id;
    let damage = |table: &mut Table, id: EntityId, health: u32| {
        let building = table.view.buildings.iter_mut().find(|b| b.id == id);
        building.unwrap().health = health;
    };
    damage(&mut table, farm, 30);
    damage(&mut table, town, 60);
    let mends = |table: &Table, difficulty: AiDifficulty| {
        let commands = turn_orders_as(table, &AiProfile::for_difficulty(difficulty), |turn| {
            for unit in &table.view.units {
                match unit.task {
                    Some(Task::Work { building, .. }) => {
                        *turn.crew.entry(building).or_default() += 1;
                    }
                    Some(Task::Repair(building)) => {
                        *turn.mending.entry(building).or_default() += 1;
                    }
                    _ => {}
                }
            }
            turn.mend();
        });
        work_orders(&commands)
            .into_iter()
            .map(|(_, building)| building)
            .collect::<Vec<_>>()
    };
    // Its town center first, though the farm is worse off. Sixteen citizens
    // spare two, and both are needed there.
    assert_eq!(mends(&table, AiDifficulty::Medium), vec![town, town]);
    // The tutorial's rival mends nothing.
    assert_eq!(mends(&table, AiDifficulty::Peaceful), vec![]);
    // A scratch is left alone.
    damage(&mut table, town, 85);
    assert_eq!(mends(&table, AiDifficulty::Medium), vec![farm]);
    // Two at it already: no more leave their work.
    for _ in 0..2 {
        table.citizen(Task::Repair(farm));
    }
    assert_eq!(mends(&table, AiDifficulty::Medium), vec![]);
    table
        .view
        .units
        .retain(|u| !matches!(u.task, Some(Task::Repair(_))));
    // Nobody goes out to it with an enemy soldier by; a scout is no threat.
    let intruder = table.unit(UnitType::Archer, None);
    let at = |table: &mut Table, kind: UnitType| {
        let unit = table
            .view
            .units
            .iter_mut()
            .find(|u| u.id == intruder)
            .unwrap();
        (unit.owner, unit.x, unit.z, unit.unit_type) = (PlayerId(3), 10.0, 0.0, kind);
    };
    at(&mut table, UnitType::Archer);
    assert_eq!(mends(&table, AiDifficulty::Medium), vec![]);
    at(&mut table, UnitType::Scout);
    assert_eq!(mends(&table, AiDifficulty::Medium), vec![farm]);
}

#[test]
fn short_of_gold_it_sells_what_it_has_plenty_of_and_buys_what_it_is_out_of() {
    let mut table = aged(3, 85);
    table.state.storage = ResourceBundle::splat(2000);
    table.building(BuildingType::Market, (8.0, -8.0), false);
    let mut trade = |food: u32, wood: u32, stone: u32, gold: u32| {
        table.state.resources = ResourceBundle::new(food, wood, stone);
        table.state.resources.gold = gold;
        trades(&turn_orders(&table, |turn| turn.trade_at_the_market()))
    };
    // The next age costs gold, and there is more food than it has use for,
    // though its stores are far from full.
    let sold = vec![(ResourceType::Food, shared::Deal::Sell)];
    assert_eq!(trade(900, 300, 200, 0), sold);
    // Enough gold: it keeps the food. No food to spare: no sale.
    assert_eq!(trade(900, 300, 200, 200), vec![]);
    assert_eq!(trade(350, 300, 200, 0), vec![]);
    // Gold to spare, and no stone at all.
    let bought = vec![(ResourceType::Stone, shared::Deal::Buy)];
    assert_eq!(trade(350, 300, 20, 600), bought);
}

/// Everything within its borders built up, so there is room for nothing.
fn built_up(table: &mut Table) {
    let reach = SITE_REACH + 3;
    for z in (-reach..=reach).step_by(3) {
        for x in (-reach..=reach).step_by(3) {
            if x.abs() > 3 || z.abs() > 3 {
                table.building(BuildingType::Barracks, (x as f32, z as f32), false);
            }
        }
    }
}

#[test]
fn with_nowhere_for_another_city_it_carries_on_with_the_rest() {
    // Its army is up, its charter allows another city and it can pay for
    // one, but there is nowhere to put it.
    let mut table = ready_to_expand(AiDifficulty::Hard, 1, &["civic_1", "commerce_1"]);
    built_up(&mut table);
    table.state.storage = ResourceBundle::splat(2000);
    let library = table.building(BuildingType::Library, (-60.0, 60.0), false);
    let mut mind = fresh();
    let hard = AiProfile::for_difficulty(AiDifficulty::Hard);
    let commands = table.decide_as(&hard, 100, &mut mind);
    assert!(!laid(&table, &commands).contains(&BuildingType::TownCenter));
    assert!(
        commands.iter().any(|command| matches!(
            command,
            GameCommand::ResearchTech { building, .. } if *building == library
        )),
        "{commands:?}"
    );
    // It doesn't look for a place again at every decision.
    let town = BuildingType::TownCenter;
    assert!(mind
        .given_up
        .iter()
        .any(|given_up| given_up.building == town));
}

#[test]
fn what_it_saves_up_for_holds_back_only_what_it_is_short_of() {
    // The Classical Age's research done, and food short of the Medieval
    // Age's price: that is saved up for...
    let mut table = advancing(AiDifficulty::Medium);
    table.building(BuildingType::Library, (-6.0, 6.0), false);
    table.building(BuildingType::University, (6.0, 6.0), true);
    in_age_with_research_done(&mut table, "classical_age");
    table.state.resources = ResourceBundle::splat(1000);
    table.state.resources.food = 300;
    table.state.resources.knowledge = 200;
    let mut mind = fresh();
    let medium = AiProfile::for_difficulty(AiDifficulty::Medium);
    let commands = table.decide_as(&medium, 0, &mut mind);
    assert!(researches(&commands).is_empty(), "{commands:?}");
    assert_eq!(mind.saving.food, 500);
    // ...and a siege factory, which takes none, goes up meanwhile.
    assert_eq!(laid(&table, &commands), vec![BuildingType::SiegeFactory]);
    // With stone enough for the age alone, it waits.
    table.state.resources.stone = 160;
    let commands = table.decide_as(&medium, 0, &mut fresh());
    assert!(laid(&table, &commands).is_empty(), "{commands:?}");
}

#[test]
fn a_building_the_sim_refused_is_left_for_a_while() {
    // It ordered a town center at its last decision, and none came.
    let table = ready_to_expand(AiDifficulty::Hard, 1, &["civic_1"]);
    let hard = AiProfile::for_difficulty(AiDifficulty::Hard);
    let founds = |mind: &mut Mind, now: u64| {
        let commands = table.decide_as(&hard, now, mind);
        laid(&table, &commands).contains(&BuildingType::TownCenter)
    };
    let mut mind = fresh();
    assert!(founds(&mut mind, 100));
    assert_eq!(mind.ordered, vec![(BuildingType::TownCenter, 1)]);
    assert!(!founds(&mut mind, 120));
    assert!(!founds(&mut mind, 100 + REFUSED_FOR));
    // After that it tries again.
    assert!(founds(&mut mind, 120 + REFUSED_FOR));

    // One that came (it had no barracks then, and has one now) is no refusal.
    let mut mind = fresh();
    mind.ordered = vec![(BuildingType::Barracks, 0)];
    table.decide_as(&hard, 100, &mut mind);
    assert!(mind.given_up.is_empty(), "{:?}", mind.given_up);

    // The same goes for a wonder: the next one it can have instead.
    let mut table = advancing(AiDifficulty::Medium);
    table.requirements = false;
    in_age(&mut table, "classical_age");
    let wonder = |given_up: &[BuildingType]| {
        let commands = turn_orders(&table, |turn| {
            turn.given_up = given_up
                .iter()
                .map(|&building| GivenUp {
                    building,
                    town: None,
                    until: u64::MAX,
                })
                .collect();
            turn.build_a_wonder();
        });
        laid(&table, &commands)
    };
    let first = wonder(&[]);
    assert_eq!(first.len(), 1);
    let second = wonder(&first);
    assert_eq!(second.len(), 1);
    assert_ne!(first, second);
}

#[test]
fn the_order_of_two_units_at_once_counts_the_first() {
    // Late on it may order several units at a decision, each at a building
    // of its own and within its room and its purse.
    let mut table = aged(7, 0);
    for x in [-9.0, -5.0, 6.0] {
        table.building(BuildingType::Barracks, (x, 10.0), false);
    }
    table.state.resources = ResourceBundle::splat(1000);
    // Its first scholars are there, so no places are kept for them.
    for _ in 0..3 {
        table.unit(UnitType::Scholar, None);
    }
    table.state.population_cap = table.state.population + 2;
    let trained = |table: &Table| -> Vec<(EntityId, UnitType)> {
        turn_orders_as(
            table,
            &AiProfile::for_difficulty(AiDifficulty::Hard),
            |turn| {
                turn.spend_some();
            },
        )
        .into_iter()
        .filter_map(|command| match command {
            GameCommand::QueueUnit {
                building,
                unit_type,
            } => Some((building, unit_type)),
            _ => None,
        })
        .collect()
    };
    let orders = trained(&table);
    assert_eq!(orders.len(), 2, "room for two: {orders:?}");
    assert_ne!(orders[0].0, orders[1].0);
    // In the first age, one at a time.
    in_age(&mut table, "ancient_age");
    assert_eq!(trained(&table).len(), 1);
}

#[test]
fn engines_come_with_the_army_once_there_is_a_siege_factory() {
    let mut table = aged(5, 130);
    table.building(BuildingType::Barracks, (6.0, -6.0), false);
    table.state.resources = ResourceBundle::splat(2000);
    table.state.storage = ResourceBundle::splat(2000);
    table.state.researched_techs = vec!["military_1".into(), "military_2".into()];
    let citizen = table.citizen(Task::Idle);
    let siege = |table: &Table, difficulty: AiDifficulty| {
        turn_orders_as(table, &AiProfile::for_difficulty(difficulty), |turn| {
            turn.idle.push(citizen);
            turn.prepare_a_siege();
        })
    };
    for difficulty in [AiDifficulty::Medium, AiDifficulty::Hard] {
        let commands = siege(&table, difficulty);
        assert_eq!(laid(&table, &commands), vec![BuildingType::SiegeFactory]);
    }
    assert!(siege(&table, AiDifficulty::Easy).is_empty());

    // With one: two catapults to each of the heavy ones, up to as many as go
    // with its army.
    table.building(BuildingType::SiegeFactory, (-9.0, 9.0), false);
    let mut built = Vec::new();
    loop {
        let commands = siege(&table, AiDifficulty::Hard);
        let Some(unit) = ENGINES.into_iter().find(|unit| trains(&commands, *unit)) else {
            break;
        };
        built.push(unit);
        table.unit(unit, None);
        assert!(built.len() < 20);
    }
    let [catapult, trebuchet] = ENGINES;
    assert_eq!(built[..3], [catapult, trebuchet, catapult]);
    let most = asked(&table, AiDifficulty::Hard, |turn| turn.engines_wanted());
    assert_eq!(built.len() as u32, most);
    assert!(most >= 3);
    // They take their places in its army.
    let places = asked(&table, AiDifficulty::Hard, |turn| turn.army_size());
    assert!(places >= 3 * most);
}

#[test]
fn its_first_wave_is_up_in_time_for_its_first_attack() {
    let table = Table::new();
    for level in LEVELS {
        let first_attack = AiProfile::for_difficulty(level).first_attack;
        let floor = |now: u64| {
            asked(&table, level, |turn| {
                turn.now = now;
                turn.army_floor()
            })
        };
        // A guard, and its next age before any more; its first wave from two
        // minutes before it may set out.
        let (guard, wave) = (floor(0), floor(first_attack));
        assert!(guard < wave, "{level:?}: {guard} then {wave}");
        assert_eq!(floor(first_attack - 2 * 60 * 20 - 1), guard);
        assert_eq!(floor(first_attack - 2 * 60 * 20), wave);
    }
}

#[test]
fn barracks_boats_and_universities_come_with_the_ages() {
    let at = |order: usize, ask: &dyn Fn(&mut Turn) -> u32| {
        let mut table = aged(order, 150);
        for i in 0..10 {
            table.node(ResourceType::Food, 10.0 + i as f32, 20.0);
        }
        LEVELS.map(|level| asked(&table, level, ask))
    };
    let barracks = |order: usize| at(order, &|turn| turn.barracks_wanted());
    assert_eq!(barracks(2), [1, 1, 1]);
    assert_eq!(barracks(3), [1, 2, 2]);
    assert_eq!(barracks(6), [1, 2, 3]);
    let boats = |order: usize| at(order, &|turn| turn.boats_wanted());
    assert_eq!([boats(2)[2], boats(4)[2], boats(8)[2]], [3, 4, 6]);

    // Another university only while knowledge is what it is short of, and
    // one at a time: a second city's in the Gunpowder Age, a third's in the
    // Enlightenment Age. A level that founds no cities has its second last
    // of all.
    let universities = |order: usize, has: u32, knowledge: u32| {
        let mut table = aged(order, 150);
        table.state.resources.knowledge = knowledge;
        for i in 0..has {
            table.building(BuildingType::University, (6.0 * i as f32, 9.0), false);
        }
        let [_, medium, hard] = LEVELS.map(|l| asked(&table, l, |turn| turn.universities_wanted()));
        [medium, hard]
    };
    assert_eq!(universities(3, 0, 0), [1, 1]);
    assert_eq!(universities(3, 1, 0), [1, 1]);
    assert_eq!(universities(4, 1, 0), [1, 2]);
    assert_eq!(universities(4, 1, 1000), [1, 1]);
    assert_eq!(universities(5, 2, 0), [2, 3]);
    assert_eq!(universities(8, 1, 0), [2, 2]);
}

#[test]
fn a_scholar_is_trained_where_there_is_a_place_for_one() {
    let mut table = aged(5, 150);
    table.state.resources = ResourceBundle::splat(1000);
    let [full, open] =
        [(6.0, 9.0), (-6.0, 9.0)].map(|at| table.building(BuildingType::University, at, false));
    let inside = |table: &mut Table, university: EntityId, count: u32| {
        for _ in 0..count {
            table.unit(UnitType::Scholar, None);
            table.view.units.last_mut().unwrap().inside = Some(university);
        }
    };
    let trained_at = |table: &Table| {
        let commands = turn_orders_as(
            table,
            &AiProfile::for_difficulty(AiDifficulty::Hard),
            |turn| {
                turn.train_scholars();
            },
        );
        commands.into_iter().find_map(|command| match command {
            GameCommand::QueueUnit { building, .. } => Some(building),
            _ => None,
        })
    };
    inside(&mut table, full, MOST_SCHOLARS);
    inside(&mut table, open, 1);
    assert_eq!(trained_at(&table), Some(open));
    inside(&mut table, open, MOST_SCHOLARS - 1);
    assert_eq!(trained_at(&table), None);
}

#[test]
fn once_its_ages_cost_gold_it_builds_a_market_to_earn_some() {
    let earns = |order: usize, resources: u32| {
        let mut table = aged(order, 85);
        working(&mut table, 4, 3, 2);
        table.state.resources = ResourceBundle::splat(resources);
        table.state.storage = ResourceBundle::splat(1000);
        table.state.resources.gold = 0;
        let commands = turn_orders(&table, |turn| {
            turn.earn_gold();
        });
        laid(&table, &commands)
    };
    // Nothing costs any in its first age.
    assert_eq!(earns(1, 300), vec![]);
    // Its stores are far from overflowing: it is for what it can sell there.
    assert_eq!(earns(3, 300), vec![BuildingType::Market]);

    // What comes in some other way (taxes, a merchant's camp) counts as a way
    // to come by it, if it brings enough before long.
    let mut table = aged(3, 85);
    let price = ResourceBundle {
        gold: 100,
        ..ResourceBundle::ZERO
    };
    let comes_by = |table: &Table| asked(table, AiDifficulty::Hard, |t| t.can_come_by(&price));
    assert!(!comes_by(&table));
    table.state.income.gold = 5;
    assert!(!comes_by(&table));
    table.state.income.gold = 20;
    assert!(comes_by(&table));
}

/// A barracks and three infantry in the second age, so archers are what its
/// army is shortest of (it has no stable), and what one costs.
fn short_of_archers() -> (Table, ResourceBundle) {
    let mut table = aged(2, 40);
    table.building(BuildingType::Barracks, (6.0, -6.0), false);
    for _ in 0..3 {
        table.unit(UnitType::Infantry, None);
    }
    let archer = asked(&table, AiDifficulty::Hard, |turn| {
        turn.price_of(UnitType::Archer).unwrap_or_default()
    });
    assert!(archer.wood > 25);
    (table, archer)
}

#[test]
fn its_army_keeps_its_mix_though_one_kind_is_cheaper() {
    let (mut table, archer) = short_of_archers();
    // Food in plenty, and wood for infantry but not quite for an archer.
    table.state.resources = archer;
    table.state.resources.food = 1000;
    table.state.resources.wood = archer.wood - 10;
    let trained = |table: &Table| {
        let commands = turn_orders_as(
            table,
            &AiProfile::for_difficulty(AiDifficulty::Hard),
            |turn| {
                turn.train_army(20);
            },
        );
        LAND_ARMY.into_iter().find(|unit| trains(&commands, *unit))
    };
    // With wood coming in, it waits for the archer.
    table.state.income.wood = 60;
    assert_eq!(trained(&table), None);
    // With none, it takes what it can have.
    table.state.income.wood = 0;
    assert_eq!(trained(&table), Some(UnitType::Infantry));
    table.state.resources.wood = archer.wood;
    assert_eq!(trained(&table), Some(UnitType::Archer));
}

#[test]
fn what_its_next_soldier_costs_is_not_spent_on_anything_after() {
    let (mut table, archer) = short_of_archers();
    table.state.resources = ResourceBundle::splat(0);
    table.state.resources.food = archer.food + 5;
    table.state.income.wood = 60;
    let left = |target: u32| {
        asked(&table, AiDifficulty::Hard, |turn| {
            assert!(!turn.muster_toward(target));
            turn.budget.food
        })
    };
    assert_eq!(left(20), 5);
    // Its army is up: nothing to set aside.
    assert_eq!(left(3), archer.food + 5);
}

#[test]
fn it_upgrades_the_soldiers_it_has_most_of_first() {
    for (many, few, upgrade) in [
        (UnitType::Infantry, UnitType::Archer, "infantry_2"),
        (UnitType::Archer, UnitType::Infantry, "archer_2"),
    ] {
        let mut table = aged(3, 60);
        table.building(BuildingType::Barracks, (6.0, -6.0), false);
        table.state.resources = ResourceBundle::splat(1000);
        table.state.storage = ResourceBundle::splat(1000);
        for _ in 0..6 {
            table.unit(many, None);
        }
        table.unit(few, None);
        let commands = turn_orders(&table, |turn| {
            turn.upgrade_its_soldiers();
        });
        assert_eq!(researches(&commands), [upgrade]);
    }
}

#[test]
fn it_saves_up_for_a_wonder_only_if_it_will_have_it_before_long() {
    let mut table = advancing(AiDifficulty::Medium);
    table.requirements = false;
    in_age(&mut table, "classical_age");
    table.state.resources = ResourceBundle::splat(100);
    let saves = |table: &Table| {
        asked(table, AiDifficulty::Medium, |turn| {
            assert!(!turn.a_wonder_in_reach());
            turn.saving.total()
        })
    };
    // Hours away with nothing coming in: its stores are for other things.
    assert_eq!(saves(&table), 0);
    table.state.income = ResourceBundle::splat(200);
    assert!(saves(&table) > 0);
}

#[test]
fn with_an_enemy_on_its_land_it_trains_soldiers_before_citizens() {
    let mut table = aged(3, 85);
    table.building(BuildingType::Barracks, (6.0, -6.0), false);
    table.state.resources = ResourceBundle::splat(1000);
    for _ in 0..AiProfile::for_difficulty(AiDifficulty::Hard).citizens {
        table.citizen(Task::Idle);
    }
    let floor = asked(&table, AiDifficulty::Hard, |turn| turn.army_floor());
    for _ in 1..floor {
        table.unit(UnitType::Infantry, None);
    }
    let next = |table: &Table| {
        let commands = turn_orders_as(
            table,
            &AiProfile::for_difficulty(AiDifficulty::Hard),
            |turn| {
                turn.spend();
            },
        );
        (trains(&commands, UnitType::Citizen), trains_army(&commands))
    };
    assert_eq!(next(&table), (true, false));
    let foe = table.unit(UnitType::Cavalry, None);
    let foe = table.view.units.iter_mut().find(|u| u.id == foe).unwrap();
    (foe.owner, foe.x) = (PlayerId(3), 12.0);
    assert_eq!(next(&table), (false, true));
}

#[test]
fn it_keeps_pace_with_the_largest_army_it_has_seen() {
    let mut table = aged(3, 85);
    table.building(BuildingType::Barracks, (6.0, -6.0), false);
    // Not so much that nothing need wait for soldiers.
    table.state.resources = ResourceBundle::splat(900);
    // One for one, to count by.
    let one_for_one = AiProfile {
        keeps_pace: 100,
        ..AiProfile::for_difficulty(AiDifficulty::Hard)
    };
    for _ in 0..one_for_one.citizens {
        table.citizen(Task::Idle);
    }
    let floor = |table: &Table, profile: &AiProfile| {
        let mut floor = 0;
        turn_orders_as(table, profile, |turn| floor = turn.army_floor());
        floor
    };
    let easy = AiProfile::for_difficulty(AiDifficulty::Easy);
    let [least, usual] = [&easy, &one_for_one].map(|profile| floor(&table, profile));
    let army = |table: &mut Table, owner, count, unit| {
        for _ in 0..count {
            let id = table.unit(unit, None);
            let u = table.view.units.iter_mut().find(|u| u.id == id).unwrap();
            (u.owner, u.x) = (owner, if owner == ME { 4.0 } else { 60.0 });
            // Theirs take none of its room.
            table.state.population -= u32::from(owner != ME);
        }
    };
    // As many as it wants anyway: its workforce comes next.
    army(&mut table, ME, usual, UnitType::Infantry);
    army(&mut table, PlayerId(3), usual, UnitType::Infantry);
    let next = |table: &Table| {
        let commands = turn_orders_as(table, &one_for_one, |turn| {
            turn.spend();
        });
        (trains(&commands, UnitType::Citizen), trains_army(&commands))
    };
    assert_eq!(floor(&table, &one_for_one), usual);
    assert_eq!(next(&table), (true, false));
    // Those of another rival are another army, and ships are none at all.
    army(&mut table, PlayerId(4), usual, UnitType::Archer);
    army(&mut table, PlayerId(3), 5, UnitType::Warship);
    assert_eq!(floor(&table, &one_for_one), usual);
    // One more, somewhere on the map: soldiers first, until it has as many.
    army(&mut table, PlayerId(3), 1, UnitType::Cavalry);
    assert_eq!(floor(&table, &one_for_one), usual + 1);
    assert_eq!(next(&table), (false, true));
    army(&mut table, ME, 1, UnitType::Infantry);
    assert_eq!(next(&table), (true, false));
    // A catapult counts for the three places it takes, like its own.
    army(&mut table, PlayerId(3), 1, UnitType::Catapult);
    assert_eq!(floor(&table, &one_for_one), usual + 4);

    // Of forty, Medium keeps 32 and Hard 38. Easy takes no notice.
    army(
        &mut table,
        PlayerId(3),
        40 - (usual + 4),
        UnitType::Infantry,
    );
    for (level, keeps) in [
        (AiDifficulty::Medium, 32),
        (AiDifficulty::Hard, 38),
        (AiDifficulty::Easy, least),
    ] {
        let profile = AiProfile::for_difficulty(level);
        assert_eq!(floor(&table, &profile), keeps, "{level:?}");
    }
}

#[test]
fn with_no_room_for_more_soldiers_it_goes_on_to_its_next_age() {
    // It has all that the Medieval Age takes, and a rival twenty soldiers.
    let mut table = advancing(AiDifficulty::Hard);
    table.building(BuildingType::Library, (-6.0, 6.0), false);
    table.building(BuildingType::University, (6.0, 6.0), true);
    in_age_with_research_done(&mut table, "classical_age");
    // But not so much that nothing need wait for soldiers.
    table.state.resources = ResourceBundle::splat(800);
    table.state.storage = ResourceBundle::splat(1000);
    for _ in 0..20 {
        let id = table.unit(UnitType::Infantry, None);
        let u = table.view.units.iter_mut().find(|u| u.id == id).unwrap();
        (u.owner, u.x) = (PlayerId(3), 60.0);
    }
    // None of its places are kept for scholars.
    for _ in 0..3 {
        table.unit(UnitType::Scholar, None);
    }
    // It stays in its city, or another would come first.
    let hard = AiProfile {
        expands: false,
        ..AiProfile::for_difficulty(AiDifficulty::Hard)
    };
    let next = |table: &Table| {
        let mut short = false;
        let commands = turn_orders_as(table, &hard, |turn| {
            short = turn.army_size() < turn.army_to_match();
            turn.spend();
        });
        assert!(short, "it has fewer than they");
        (trains_army(&commands), researches(&commands))
    };
    // With room for one more, a soldier comes first.
    table.state.population_cap = table.state.population + 1;
    assert_eq!(next(&table), (true, vec![]));
    // With none, only the next age brings any.
    table.state.population_cap -= 1;
    assert_eq!(next(&table), (false, vec!["medieval_age".to_string()]));
}

/// Whoever loses soldiers as fast as it trains them never has as many as it
/// wants first. Its stores filled up, and it stayed in its age for good.
#[test]
fn with_more_in_store_than_its_army_can_use_nothing_waits_for_more_soldiers() {
    let mut table = advancing(AiDifficulty::Hard);
    table.building(BuildingType::Library, (-6.0, 6.0), false);
    table.building(BuildingType::University, (6.0, 6.0), true);
    in_age_with_research_done(&mut table, "classical_age");
    for _ in 0..20 {
        let id = table.unit(UnitType::Infantry, None);
        let u = table.view.units.iter_mut().find(|u| u.id == id).unwrap();
        (u.owner, u.x) = (PlayerId(3), 60.0);
    }
    // Room for twenty more, and its barracks busy with the next one.
    fully_staffed(&mut table, AiDifficulty::Hard, 20);
    let barracks = |b: &&mut BuildingView| b.building_type == BuildingType::Barracks;
    let barracks = table.view.buildings.iter_mut().find(barracks).unwrap();
    let soldier = QueueKind::Unit(UnitType::Infantry);
    barracks.queue.push((soldier, 1));
    let hard = AiProfile::for_difficulty(AiDifficulty::Hard);
    let next = |table: &mut Table, stock: u32, storage: u32| {
        table.state.resources = ResourceBundle::splat(stock);
        table.state.storage = ResourceBundle::splat(storage);
        let commands = turn_orders_as(table, &hard, |turn| {
            assert!(turn.army_size() < turn.army_floor());
            turn.spend();
        });
        let ages = researches(&commands).contains(&"medieval_age".to_string());
        (ages, trains(&commands, UnitType::Citizen))
    };
    // A dozen soldiers cost 720 food, and it likes to have 180 besides.
    assert_eq!(next(&mut table, 899, 2000), (false, false));
    assert_eq!(next(&mut table, 900, 2000), (true, false));
    // Storehouses that hold less than that are all but full at some point.
    assert_eq!(next(&mut table, 629, 700), (false, false));
    assert_eq!(next(&mut table, 630, 700), (true, false));
    // Nor does a citizen it has lost wait for them.
    let is_citizen = |u: &UnitView| u.unit_type == UnitType::Citizen;
    let citizen = table.view.units.iter().position(is_citizen).unwrap();
    table.view.units.remove(citizen);
    assert_eq!(next(&mut table, 899, 2000), (false, false));
    assert_eq!(next(&mut table, 900, 2000), (false, true));
}

/// With every place taken by citizens and soldiers it could never train a
/// scholar, and without knowledge it stayed in the second age.
#[test]
fn the_last_places_in_a_full_house_are_for_its_first_scholars_and_a_scout() {
    let mut table = aged(2, 60);
    table.building(BuildingType::Barracks, (6.0, -6.0), false);
    table.building(BuildingType::University, (6.0, 9.0), false);
    table.state.resources = ResourceBundle::splat(1000);
    while table.state.population < 57 {
        table.citizen(Task::Idle);
    }
    let trains_one = |table: &Table, unit: UnitType, kept: u32| {
        let level = AiDifficulty::Hard;
        assert_eq!(asked(table, level, |turn| turn.places_kept()), kept);
        asked(table, level, |turn| turn.train(unit, u32::MAX))
    };
    // Room for three: no citizen and no soldier gets it.
    for unit in [UnitType::Citizen, UnitType::Infantry] {
        assert!(!trains_one(&table, unit, 3), "{unit:?}");
    }
    assert!(trains_one(&table, UnitType::Scholar, 3));
    // Nor does it wait for soldiers who have no room but those places.
    let floor = |table: &Table| {
        asked(table, AiDifficulty::Hard, |turn| {
            (turn.army_floor(), turn.army_size())
        })
    };
    assert_eq!(floor(&table), (0, 0));
    // Once it has them, the places are anybody's.
    for _ in 0..3 {
        table.unit(UnitType::Scholar, None);
    }
    table.state.population_cap = 61;
    assert!(trains_one(&table, UnitType::Infantry, 0));
    // One is for a scout, with somebody to look for.
    table.view.capitals.insert(PlayerId(3), EntityId(999));
    assert!(!trains_one(&table, UnitType::Infantry, 1));
    assert!(trains_one(&table, UnitType::Scout, 1));
    table.unit(UnitType::Scout, None);
    table.state.population_cap = 62;
    assert!(trains_one(&table, UnitType::Infantry, 0));
    // In its first age, or its last, it can do without scholars.
    for order in [1, 8] {
        let table = aged(order, 60);
        assert_eq!(
            asked(&table, AiDifficulty::Hard, |turn| turn.places_kept()),
            0
        );
    }
}

/// These only ever went into its capital: with that full there was no next
/// age, no gold, no taxes and no siege.
#[test]
fn with_its_capital_full_what_it_needs_goes_into_the_next_city() {
    type Act = fn(&mut Turn) -> Progress;
    let needs: [(BuildingType, Act); 5] = [
        (BuildingType::Library, |turn| turn.climb()),
        (BuildingType::Market, |turn| turn.earn_gold()),
        (BuildingType::Market, |turn| turn.trade_for_gold()),
        (BuildingType::Temple, |turn| turn.build_a_temple()),
        (BuildingType::SiegeFactory, |turn| turn.prepare_a_siege()),
    ];
    let mut table = aged(3, 85);
    let capital = table.view.buildings[0].id;
    let other = second_city(&mut table, (30.0, 0.0));
    let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
    table.worker(farm, 0);
    // A siege factory takes one.
    table.building(BuildingType::Barracks, (6.0, -6.0), false);
    table.state.resources = ResourceBundle::splat(1000);
    table.state.storage = ResourceBundle::splat(1000);
    for tech in ["military_1", "military_2"] {
        table.state.researched_techs.push(tech.into());
    }
    for (kind, act) in needs {
        // The city it lays one in, with no room in those that are `full`.
        let lays = |full: &[EntityId]| {
            let hard = AiProfile::for_difficulty(AiDifficulty::Hard);
            let commands = turn_orders_as(&table, &hard, |turn| {
                for town in full {
                    turn.give_up_on(kind, Some(*town), 100);
                }
                act(turn);
            });
            commands.iter().find_map(|command| match command {
                GameCommand::Build {
                    building_type,
                    grid_x,
                    grid_z,
                    ..
                } if *building_type == kind => {
                    let (x, z) = grid_position(*grid_x, *grid_z);
                    table.territory.city_at(ME, x, z).map(|city| city.id)
                }
                _ => None,
            })
        };
        let home = table.territory.city_at(ME, 0.0, 0.0).map(|city| city.id);
        assert_eq!(lays(&[]), home, "{kind:?}");
        assert_eq!(lays(&[capital]), Some(other.0), "{kind:?}");
        assert_eq!(lays(&[capital, other]), None, "{kind:?}");
    }
}

#[test]
fn most_of_its_army_comes_before_the_rest_of_its_realm_and_the_last_of_it_after() {
    let mut table = ready_to_expand(AiDifficulty::Medium, 1, &[]);
    in_age(&mut table, "medieval_age");
    table.state.resources = ResourceBundle::splat(900);
    table.state.storage = ResourceBundle::splat(900);
    // Its library is busy, there is a market, and no knowledge to be had for
    // its soldiers' upgrades.
    table.state.resources.knowledge = 0;
    let library = table.building(BuildingType::Library, (-6.0, 6.0), false);
    let queue = |table: &mut Table, id: EntityId| {
        let building = table.view.buildings.iter_mut().find(|b| b.id == id);
        let research = QueueKind::Research("civic_1".into());
        building.unwrap().queue.push((research, 0));
    };
    queue(&mut table, library);
    table.building(BuildingType::Market, (9.0, -9.0), false);
    let medium = AiProfile::for_difficulty(AiDifficulty::Medium);
    fully_staffed(&mut table, AiDifficulty::Medium, 40);
    let spends = |table: &Table, no_room: bool| {
        let commands = turn_orders_as(table, &medium, |turn| {
            if no_room {
                let kinds = turn.rules.data.building_defs.buildings.iter();
                turn.given_up = kinds
                    .map(|def| GivenUp {
                        building: def.building_type,
                        town: None,
                        until: u64::MAX,
                    })
                    .collect();
            }
            turn.spend();
        });
        (trains_army(&commands), laid(table, &commands))
    };
    let [half, most, all] = asked(&table, AiDifficulty::Medium, |turn| {
        [
            turn.army_floor(),
            turn.most_of_the_army(),
            turn.army_wanted(),
        ]
    });
    assert!(half < most && most < all);
    let army = |table: &Table| asked(table, AiDifficulty::Medium, |turn| turn.army_size());
    while army(&table) < half {
        table.unit(UnitType::Infantry, None);
    }
    assert!(army(&table) < most);
    assert_eq!(spends(&table, false), (true, vec![]));
    while army(&table) < most {
        table.unit(UnitType::Infantry, None);
    }
    assert_eq!(spends(&table, false), (false, vec![BuildingType::Temple]));
    // With all that seen to, or nowhere to put it, the rest of its army.
    assert_eq!(spends(&table, true), (true, vec![]));
    while army(&table) < all {
        table.unit(UnitType::Infantry, None);
    }
    assert_eq!(spends(&table, true), (false, vec![]));
}

#[test]
fn it_sees_what_stands_in_the_corners_of_where_it_looks_for_a_site() {
    // Land enough for a city as far off as it looks, a tree in every corner
    // of that square: the sim would refuse a town center laid on one.
    let mut table = ready_to_expand(AiDifficulty::Hard, 1, &["civic_1"]);
    let claim = Claim {
        radius: 40.0,
        ..Claim::new(1, ME, 0.0, 0.0)
    };
    table.territory = Territory::compute(table.map.half(), &[claim]);
    let corner = SITE_REACH as f32;
    for (x, z) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        table.node(ResourceType::Wood, x * corner, z * corner);
    }
    let commands = turn_orders_as(
        &table,
        &AiProfile::for_difficulty(AiDifficulty::Hard),
        |turn| {
            assert_eq!(turn.found_city(), Progress::Ordered);
        },
    );
    // `laid` checks each site by the sim's own rules.
    assert_eq!(laid(&table, &commands), vec![BuildingType::TownCenter]);
}
