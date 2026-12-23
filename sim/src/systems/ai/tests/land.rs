//! A match won by land: who settles for it, what a rival's countdown sets
//! off, and that no other match is played any differently.
use super::super::land::Standing;
use super::*;

const LEADER: PlayerId = PlayerId(1);
const BYSTANDER: PlayerId = PlayerId(3);
/// Three minutes, in ticks: a countdown just begun.
const HOLD: u64 = shared::TERRITORY_HOLD_SECONDS as u64 * 20;

fn plain(level: AiDifficulty) -> AiProfile {
    AiProfile {
        // No longer in its opening, so nothing it does is for want of time.
        first_attack: 1_000,
        strategy: match level {
            AiDifficulty::Easy | AiDifficulty::Peaceful => Strategy::Balanced,
            // With a stable up, it buys nothing for its style's sake.
            _ => Strategy::Warmonger,
        },
        ..AiProfile::for_difficulty(level)
    }
}

/// A table in a match won by land, in the `order`th age, with a barracks, a
/// stable, a library, everyone at work, and room for more.
fn realm(order: usize) -> Table {
    let mut table = Table::new();
    table.victory = VictoryCondition::Territory;
    let age = table.data.tech_tree.ages[order - 1].id.clone();
    in_age(&mut table, &age);
    table.state.population_cap = 60;
    table.building(BuildingType::Barracks, (6.0, -6.0), false);
    table.building(BuildingType::Stable, (-6.0, 6.0), false);
    table.building(BuildingType::Library, (-6.0, 0.0), false);
    let farm = table.building(BuildingType::Farm, (6.0, 0.0), false);
    for slot in 0..12 {
        table.worker(farm, slot);
    }
    table
}

fn soldiers(table: &mut Table, count: usize) -> Vec<EntityId> {
    (0..count)
        .map(|_| table.unit(UnitType::Infantry, None))
        .collect()
}

/// A finished town center of `owner`'s, and its claim on the land.
fn city(table: &mut Table, owner: PlayerId, at: (f32, f32)) -> EntityId {
    let id = table.building(BuildingType::TownCenter, at, false);
    table.view.buildings.last_mut().unwrap().owner = owner;
    draw_borders(table);
    id
}

fn draw_borders(table: &mut Table) {
    let claims: Vec<Claim> = table
        .view
        .buildings
        .iter()
        .filter(|b| b.building_type == BuildingType::TownCenter && !b.under_construction)
        .map(|b| Claim::new(b.id.0, b.owner, b.x, b.z))
        .collect();
    table.territory = Territory::compute(table.map.half(), &claims);
}

/// How everyone stands, as the match would tell them: from the borders, with
/// `leader`'s countdown ending at `wins_at`.
fn told(table: &mut Table, leader: PlayerId, wins_at: Option<u64>) {
    let map = &table.map;
    let land = table
        .territory
        .tally(|x, z| map.is_land(x as f32, z as f32));
    let settled: u32 = land.iter().skip(1).sum();
    for player in [LEADER, ME, BYSTANDER] {
        let cities = |b: &&BuildingView| {
            b.owner == player
                && b.building_type == BuildingType::TownCenter
                && !b.under_construction
        };
        let standing = Standing {
            share: land[usize::from(player.0)] * 1000 / settled.max(1),
            cities: table.view.buildings.iter().filter(cities).count() as u32,
            wins_at: wins_at.filter(|_| player == leader),
        };
        table.view.race.insert(player, standing);
    }
}

/// `realm` with a leader who holds four cities, near and far, and has just
/// begun to win.
fn losing(order: usize) -> Table {
    let mut table = realm(order);
    for at in [(50.0, 0.0), (50.0, 48.0), (50.0, -48.0), (-50.0, 48.0)] {
        city(&mut table, LEADER, at);
    }
    told(&mut table, LEADER, Some(5_000 + HOLD));
    let leader = table.view.race[&LEADER];
    assert!(leader.share > shared::TERRITORY_WIN_PERMILLE, "{leader:?}");
    table
}

/// The sites of the cities `commands` found, with their builders.
fn founded(commands: &[GameCommand]) -> Vec<((f32, f32), usize)> {
    commands
        .iter()
        .filter_map(|command| match command {
            GameCommand::Build {
                builders,
                building_type: BuildingType::TownCenter,
                grid_x,
                grid_z,
            } => Some((grid_position(*grid_x, *grid_z), builders.len())),
            _ => None,
        })
        .collect()
}

/// `commands`, to compare with others.
fn said(commands: &[GameCommand]) -> String {
    format!("{commands:?}")
}

/// Who is sent against a city, and which: straight at it, or round its side
/// first.
fn sent(table: &Table, commands: &[GameCommand]) -> Vec<(EntityId, (f32, f32))> {
    let theirs = |b: &&BuildingView| b.owner != ME && b.building_type == BuildingType::TownCenter;
    let cities = table.view.buildings.iter().filter(theirs);
    let cities: Vec<(f32, f32)> = cities.map(|b| (b.x, b.z)).collect();
    let mut sent = Vec::new();
    for command in commands {
        let (GameCommand::AttackMove {
            entities,
            target_x,
            target_z,
        }
        | GameCommand::Move {
            entities,
            target_x,
            target_z,
            ..
        }) = command
        else {
            continue;
        };
        let near = |c: &&(f32, f32)| shared::distance(c.0, c.1, *target_x, *target_z) < 12.0;
        if let Some(city) = cities.iter().find(near) {
            sent.extend(entities.iter().map(|id| (*id, *city)));
        }
    }
    sent
}

#[test]
fn a_match_won_by_land_is_settled_as_soon_as_half_the_army_is_up() {
    for level in [AiDifficulty::Medium, AiDifficulty::Hard] {
        // One that has what its style asks for, a temple, so that is no
        // reason to do anything.
        let profile = AiProfile {
            strategy: Strategy::Isolationist,
            ..plain(level)
        };
        let mut table = realm(2);
        table.building(BuildingType::Temple, (0.0, -8.0), false);
        table.state.researched_techs = vec!["civic_1".to_owned()];
        table.state.resources = ResourceBundle::new(0, 400, 300);
        let mut floor = 0;
        turn_orders_as(&table, &profile, |turn| floor = turn.army_floor());
        soldiers(&mut table, floor as usize);
        let orders = |table: &Table| table.decide_as(&profile, 5_000, &mut fresh());
        let sites = founded(&orders(&table));
        let [(site, settlers)] = sites[..] else {
            panic!("{level:?} founds one city: {sites:?}");
        };
        assert!(settlers > 1, "{level:?} sends {settlers}");
        // On its own land, clear of the city it has.
        assert!(
            shared::distance(site.0, site.1, 0.0, 0.0) >= 18.0,
            "{site:?}"
        );

        // Played for anything else, both wait: Hard for more of its army.
        for victory in [
            VictoryCondition::Capital,
            VictoryCondition::Conquest,
            VictoryCondition::Wonders,
        ] {
            table.victory = victory;
            assert_eq!(founded(&orders(&table)), vec![], "{level:?} {victory:?}");
        }
    }
}

#[test]
fn hard_settles_in_the_first_age_and_easy_plays_as_ever() {
    let mut table = realm(1);
    table.state.researched_techs = vec!["civic_1".to_owned()];
    // (No food: it would train a citizen first.)
    table.state.resources = ResourceBundle::new(0, 400, 300);
    soldiers(&mut table, 4);
    let cities = |table: &Table, level| {
        let opening = AiProfile {
            first_attack: 9_000,
            ..plain(level)
        };
        founded(&table.decide_as(&opening, 500, &mut fresh()))
    };
    assert_eq!(cities(&table, AiDifficulty::Hard).len(), 1);
    assert_eq!(cities(&table, AiDifficulty::Medium), vec![]);

    // Easy never looks at the race: with a rival about to win, it decides
    // as it would in any other match.
    let mut table = losing(2);
    table.state.resources = ResourceBundle::new(300, 400, 300);
    soldiers(&mut table, 4);
    let easy = plain(AiDifficulty::Easy);
    let by_land = said(&table.decide_as(&easy, 5_000, &mut fresh()));
    table.victory = VictoryCondition::Conquest;
    let otherwise = said(&table.decide_as(&easy, 5_000, &mut fresh()));
    assert_eq!(by_land, otherwise);
}

#[test]
fn no_other_match_is_played_any_differently_for_what_everyone_holds() {
    for victory in [
        VictoryCondition::Capital,
        VictoryCondition::Conquest,
        VictoryCondition::Wonders,
    ] {
        for level in AiDifficulty::ALL {
            for order in [1, 3, 5] {
                let mut table = losing(order);
                table.victory = victory;
                table.state.resources = ResourceBundle::new(900, 900, 900);
                soldiers(&mut table, 9);
                let decide = |table: &Table| {
                    let mut mind = fresh();
                    let orders = table.decide_as(&plain(level), 5_000, &mut mind);
                    (said(&orders), mind)
                };
                let told = decide(&table);
                table.view.race.clear();
                assert_eq!(told, decide(&table), "{victory:?} {level:?} age {order}");
            }
        }
    }
}

#[test]
fn a_city_goes_where_it_brings_the_most_land() {
    let mut table = realm(2);
    table.state.researched_techs = vec!["civic_1".to_owned()];
    // Rivals to the east and the north, so the open land lies the other way.
    city(&mut table, LEADER, (40.0, 0.0));
    city(&mut table, LEADER, (0.0, 40.0));
    let mut site = None;
    turn_orders_as(&table, &plain(AiDifficulty::Hard), |turn| {
        let def = turn.def(BuildingType::TownCenter).unwrap();
        site = turn.find_land_site(def);
    });
    let (x, z) = site.expect("a site");
    assert!(x < 0 && z < 0, "({x}, {z})");
}

#[test]
fn a_rivals_countdown_sends_everyone_to_their_nearest_or_weakest_city() {
    for level in [AiDifficulty::Medium, AiDifficulty::Hard] {
        // Without the price of a city, soldiers are all it has. It is too
        // early in the match for it to go to war for anything else.
        let profile = AiProfile {
            first_attack: 9_000,
            ..plain(level)
        };
        let decide = |table: &Table| {
            let orders = table.decide_as(&profile, 5_000, &mut fresh());
            sent(table, &orders)
        };
        let mut table = losing(2);
        let army = soldiers(&mut table, 10);
        let there = decide(&table);
        assert_eq!(there.len(), army.len(), "{level:?}: {there:?}");
        assert!(there.iter().all(|(_, at)| *at == (50.0, 0.0)), "{there:?}");

        // Held by many, another falls sooner.
        let mut held = losing(2);
        soldiers(&mut held, 10);
        for _ in 0..14 {
            held.unit(UnitType::Archer, None);
            let guard = held.view.units.last_mut().unwrap();
            (guard.owner, guard.x, guard.z) = (LEADER, 50.0, 4.0);
        }
        let there = decide(&held);
        assert_eq!(there.len(), army.len(), "{level:?}: {there:?}");
        assert!(there.iter().all(|(_, at)| *at != (50.0, 0.0)), "{there:?}");

        // Nobody sets out who can't be there in time, or without a
        // countdown to stop.
        for wins_at in [Some(5_000 + 20 * 20), None] {
            told(&mut table, LEADER, wins_at);
            assert_eq!(decide(&table), vec![], "{level:?} {wins_at:?}");
        }
    }
}

#[test]
fn a_wave_elsewhere_turns_on_the_rival_who_is_winning() {
    for level in [AiDifficulty::Medium, AiDifficulty::Hard] {
        let mut table = losing(2);
        city(&mut table, BYSTANDER, (-30.0, -30.0));
        told(&mut table, LEADER, None);
        let army = soldiers(&mut table, 12);
        // Sent out against someone nearer...
        let profile = AiProfile {
            foresees: false,
            ..plain(level)
        };
        let mut mind = fresh();
        let mut decide = |table: &Table, now| {
            let orders = table.decide_as(&profile, now, &mut mind);
            sent(table, &orders)
        };
        let out = decide(&table, 5_000);
        assert!(!out.is_empty() && out.len() < army.len(), "{out:?}");
        assert!(out.iter().all(|(_, at)| *at == (-30.0, -30.0)), "{out:?}");
        for unit in table.view.units.iter_mut().filter(|u| army.contains(&u.id)) {
            unit.moving = true;
        }
        // ...they turn round when the countdown starts, reserve and all.
        told(&mut table, LEADER, Some(5_100 + HOLD));
        let turned = decide(&table, 5_100);
        assert_eq!(turned.len(), army.len(), "{level:?}");
        assert!(
            turned.iter().all(|(_, at)| *at == (50.0, 0.0)),
            "{turned:?}"
        );
        // And are told once.
        assert_eq!(decide(&table, 5_140), vec![], "{level:?}");
    }
}

#[test]
fn a_city_that_stops_a_countdown_sooner_comes_first() {
    for level in [AiDifficulty::Medium, AiDifficulty::Hard] {
        let profile = AiProfile {
            first_attack: 9_000,
            ..plain(level)
        };
        let mut table = losing(2);
        table.state.researched_techs = vec!["civic_1".to_owned()];
        table.state.resources = ResourceBundle::new(200, 300, 150);
        // Another who has settled, so one more city is enough to take the
        // leader under.
        city(&mut table, BYSTANDER, (-50.0, -48.0));
        told(&mut table, LEADER, Some(5_000 + HOLD));
        soldiers(&mut table, 10);
        let mut mind = fresh();
        let orders = table.decide_as(&profile, 5_000, &mut mind);
        let sites = founded(&orders);
        let [(site, settlers)] = sites[..] else {
            panic!("{level:?} founds one city: {sites:?}");
        };
        assert!(settlers >= 5, "{level:?} sends {settlers}");
        assert_eq!(sent(&table, &orders), vec![], "the army stays");

        // Going up in time, it still does. It has the price of another, but
        // raises one at a time.
        table.state.researched_techs.push("civic_2".to_owned());
        let foundation = table.building(BuildingType::TownCenter, site, true);
        table.view.buildings.last_mut().unwrap().health = 40;
        for unit in table
            .view
            .units
            .iter_mut()
            .filter(|u| u.task.is_some())
            .take(5)
        {
            unit.task = Some(Task::Build(foundation));
        }
        let orders = table.decide_as(&profile, 5_100, &mut mind);
        assert_eq!(sent(&table, &orders), vec![], "{level:?}");
        // Barely begun, with a minute to go and more than that to the city,
        // it takes the army after all.
        table.view.buildings.last_mut().unwrap().health = 10;
        table
            .view
            .units
            .retain(|u| u.task.is_none() || u.task == Some(Task::Build(foundation)));
        let builders: Vec<EntityId> = table
            .view
            .units
            .iter()
            .filter(|u| u.task.is_some())
            .map(|u| u.id)
            .collect();
        table.view.units.retain(|u| !builders[1..].contains(&u.id));
        told(&mut table, LEADER, Some(5_200 + 55 * 20));
        let orders = table.decide_as(&profile, 5_200, &mut mind);
        assert!(!sent(&table, &orders).is_empty(), "{level:?}");
    }
}

#[test]
fn its_own_countdown_keeps_its_army_at_home() {
    for level in [AiDifficulty::Medium, AiDifficulty::Hard] {
        let mut table = realm(2);
        city(&mut table, LEADER, (60.0, 0.0));
        let army = soldiers(&mut table, 12);
        told(&mut table, ME, None);
        let mut mind = fresh();
        let mut decide = |table: &Table, now| table.decide_as(&plain(level), now, &mut mind);
        let out = sent(&table, &decide(&table, 5_000));
        assert!(!out.is_empty(), "{level:?} goes to war");
        // On their way, they are called home; those who come fresh stay.
        for unit in table.view.units.iter_mut().filter(|u| army.contains(&u.id)) {
            (unit.x, unit.moving) = (20.0, true);
        }
        told(&mut table, ME, Some(5_100 + HOLD));
        let orders = decide(&table, 5_100);
        let home: usize = orders
            .iter()
            .map(|command| match command {
                GameCommand::Move {
                    entities, target_x, ..
                } if *target_x < 15.0 => entities.len(),
                _ => 0,
            })
            .sum();
        assert_eq!(home, out.len(), "{level:?}: {orders:?}");
        for unit in table.view.units.iter_mut().filter(|u| army.contains(&u.id)) {
            (unit.x, unit.moving) = (0.0, false);
        }
        for now in (5_200..8_600).step_by(200) {
            let orders = decide(&table, now);
            assert_eq!(sent(&table, &orders), vec![], "{level:?} at {now}");
        }
        // Over, it goes back to war.
        told(&mut table, ME, None);
        let orders = decide(&table, 9_000);
        assert!(!sent(&table, &orders).is_empty(), "{level:?}");
    }
}

#[test]
fn hard_turns_on_a_rival_close_to_a_countdown_and_medium_waits_for_it() {
    let mut table = realm(2);
    city(&mut table, BYSTANDER, (38.0, 0.0));
    for at in [(-42.0, 0.0), (-42.0, 42.0), (-42.0, -42.0)] {
        city(&mut table, LEADER, at);
    }
    soldiers(&mut table, 12);
    told(&mut table, LEADER, None);
    let leader = table.view.race[&LEADER];
    assert!(leader.share >= 500 && leader.cities == 3, "{leader:?}");
    let goes = |level| {
        let orders = table.decide_as(&plain(level), 5_000, &mut fresh());
        let out = sent(&table, &orders);
        assert!(!out.is_empty(), "{level:?} goes to war");
        out[0].1
    };
    assert_eq!(goes(AiDifficulty::Medium), (38.0, 0.0));
    assert_eq!(goes(AiDifficulty::Hard), (-42.0, 0.0));
}

#[test]
fn settlers_are_the_nearest_on_the_sites_side_of_the_water_if_anyone_is() {
    // Islands: land in many pieces.
    let mut table = realm(2);
    table.map = GameMap::generate(MapKind::Islands, 4, 96);
    let regions = table.map.land_regions();
    let start = |i: usize| table.map.starts()[i];
    let (here, there) = (start(0), start(1));
    assert_ne!(regions.at(here.0, here.1), regions.at(there.0, there.1));
    table.view.units.clear();
    let far = table.citizen(Task::Idle);
    let near = table.citizen(Task::Idle);
    let across = table.citizen(Task::Idle);
    let at = [(here.0 + 6.0, here.1), (here.0 + 2.0, here.1), there];
    for (unit, at) in table.view.units.iter_mut().zip(at) {
        (unit.x, unit.z) = at;
    }
    let sent = |table: &Table, site: (f32, f32), count: u32| {
        let regions = table.map.land_regions();
        let mut settlers = Vec::new();
        turn_orders_as(table, &plain(AiDifficulty::Hard), |turn| {
            let rules = Rules {
                regions: Some(&regions),
                ..*turn.rules
            };
            let mut turn = Turn {
                rules: &rules,
                idle: vec![far, near, across],
                commands: Vec::new(),
                crew: BTreeMap::new(),
                mending: BTreeMap::new(),
                laid: Vec::new(),
                trained: Vec::new(),
                reassigned: Vec::new(),
                given_up: Vec::new(),
                ..*turn
            };
            settlers = turn.take_settlers(site, count);
        });
        settlers
    };
    assert_eq!(sent(&table, here, 1), vec![near]);
    assert_eq!(sent(&table, here, 3), vec![near, far]);
    assert_eq!(sent(&table, there, 3), vec![across]);
    // With nobody over there, someone crosses.
    table.view.units.pop();
    assert_eq!(sent(&table, there, 1).len(), 1);
}

#[test]
fn research_for_the_next_age_is_what_pays_for_land_and_makes_the_rest_cheaper() {
    // Three of an age's four lines take it to the next. For land they are
    // Science, Civic and Military, and the storage of Commerce is left out;
    // in any other match Civic is.
    for (victory, left_out) in [
        (VictoryCondition::Territory, "commerce"),
        (VictoryCondition::Capital, "civic"),
    ] {
        for order in 2..=4 {
            let mut table = realm(order);
            table.victory = victory;
            table.state.storage = ResourceBundle::new(2_000, 2_000, 2_000);
            table.state.resources = ResourceBundle {
                gold: 900,
                knowledge: 900,
                ..ResourceBundle::new(2_000, 2_000, 2_000)
            };
            let age = table.data.tech_tree.ages[order - 1].id.clone();
            // It has all that came before.
            for earlier in &table.data.tech_tree.ages[..order - 1] {
                for tech in table.data.tech_tree.library_tracks_in(&earlier.id) {
                    table.state.researched_techs.push(tech.id.clone());
                }
            }
            let next = table.data.tech_tree.next_age(&age).unwrap().clone();
            let mut lines = Vec::new();
            loop {
                let orders = turn_orders_as(&table, &plain(AiDifficulty::Medium), |turn| {
                    turn.research_for_the_advance(&next);
                });
                let [GameCommand::ResearchTech { tech_id, .. }] = &orders[..] else {
                    break;
                };
                let tech = table.data.tech_tree.get_tech(&tech_id.0).unwrap();
                lines.push(tech.line.clone().unwrap());
                table.state.researched_techs.push(tech_id.0.clone());
            }
            assert_eq!(lines.len(), 3, "{victory:?} {age}: {lines:?}");
            assert!(
                !lines.iter().any(|line| line == left_out),
                "{age}: {lines:?}"
            );
            assert!(
                lines.iter().any(|line| line == "science"),
                "{age}: {lines:?}"
            );
        }
    }
}

#[test]
fn borders_are_pushed_by_charters_temples_and_religion() {
    let mut table = realm(2);
    let second = table.building(BuildingType::TownCenter, (0.0, -19.0), false);
    draw_borders(&mut table);
    table.state.resources = ResourceBundle::new(900, 900, 900);
    table.state.resources.knowledge = 200;
    let next = |table: &Table| {
        let mut progress = Progress::OutOfReach;
        let orders = turn_orders_as(table, &plain(AiDifficulty::Medium), |turn| {
            progress = turn.push_borders();
        });
        (progress, orders)
    };
    // The library's charters first, one after the other...
    for charter in ["civic_1", "civic_2"] {
        let (_, orders) = next(&table);
        assert!(
            matches!(&orders[..], [GameCommand::ResearchTech { tech_id, .. }] if tech_id.0 == charter),
            "{charter}: {orders:?}"
        );
        table.state.researched_techs.push(charter.to_owned());
    }
    // ...then a temple in every city...
    let capital = table.view.buildings[0].id;
    for town in [capital, second] {
        let (_, orders) = next(&table);
        let sites = table.foundations(&orders);
        assert_eq!(sites.len(), 1, "{orders:?}");
        assert_eq!(sites[0].0, BuildingType::Temple);
        let GameCommand::Build { grid_x, grid_z, .. } = &orders[0] else {
            panic!("{orders:?}");
        };
        let at = grid_position(*grid_x, *grid_z);
        let city = table.territory.city_at(ME, at.0, at.1).map(|c| c.id);
        assert_eq!(city, Some(town.0));
        table.building(BuildingType::Temple, at, false);
    }
    // ...and the religion that takes them further.
    let (_, orders) = next(&table);
    assert!(
        matches!(&orders[..], [GameCommand::ResearchTech { tech_id, .. }] if tech_id.0 == "religion_1"),
        "{orders:?}"
    );
    // None of it in a match won any other way.
    table.victory = VictoryCondition::Capital;
    let (progress, orders) = next(&table);
    assert_eq!((progress, orders.len()), (Progress::OutOfReach, 0));
}
