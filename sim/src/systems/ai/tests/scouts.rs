//! Its scouts: hired, sent to find its rivals, and to look in on them.
use super::*;

const RIVAL: PlayerId = PlayerId(1);
const SECOND: u64 = 20;
const MINUTE: u64 = 60 * SECOND;
/// Half the side of the map a match is played on.
const HALF: i32 = 256;

/// An opponent at home in the middle of a large open map, of which it has
/// seen nothing but its own land, and a rival it knows nothing of.
fn alone() -> Table {
    let mut t = Table::new();
    t.map = GameMap::generate(MapKind::Open, 1, HALF);
    t.territory = Territory::compute(HALF, &[Claim::new(1, ME, 0., 0.)]);
    let mut explored = Exploration::new(HALF);
    explored.see_territory(&t.territory);
    t.explored = Some(explored);
    t.view.capitals = [(ME, t.view.buildings[0].id), (RIVAL, EntityId(9_000))].into();
    t
}

fn sees(t: &mut Table, (x, z): (f32, f32), far: f32) {
    t.explored.as_mut().unwrap().see(ME, x, z, far);
}

fn scout(t: &mut Table, at: (f32, f32)) -> EntityId {
    let id = t.unit(UnitType::Scout, None);
    place(t, id, at, false);
    id
}

fn place(t: &mut Table, id: EntityId, at: (f32, f32), moving: bool) {
    let unit = t.view.units.iter_mut().find(|u| u.id == id).unwrap();
    (unit.x, unit.z, unit.moving) = (at.0, at.1, moving);
}

/// A rival's city that it knows of, and how old its news of it is.
fn city(t: &mut Table, at: (f32, f32), news: u64) -> EntityId {
    let id = t.building(BuildingType::TownCenter, at, false);
    t.view.buildings.last_mut().unwrap().owner = RIVAL;
    t.view.news.insert(id, news);
    id
}

fn hard() -> AiProfile {
    AiProfile {
        strategy: Strategy::Warmonger,
        ..AiProfile::for_difficulty(AiDifficulty::Hard)
    }
}

/// Where its scouts are sent at tick `now`, those who are.
fn rides(t: &Table, mind: &mut Mind, now: u64) -> Vec<(EntityId, (f32, f32))> {
    rides_as(t, &hard(), mind, now)
}

/// The same for an opponent of `profile`.
fn rides_as(
    t: &Table,
    profile: &AiProfile,
    mind: &mut Mind,
    now: u64,
) -> Vec<(EntityId, (f32, f32))> {
    let scouts = t.view.units.iter();
    let scouts: Vec<EntityId> = scouts
        .filter(|u| u.unit_type == UnitType::Scout)
        .map(|u| u.id)
        .collect();
    t.decide_as(profile, now, mind)
        .iter()
        .filter_map(|command| match command {
            GameCommand::Move {
                entities,
                target_x,
                target_z,
                ..
            } => Some((entities[0], (*target_x, *target_z))),
            _ => None,
        })
        .filter(|(who, _)| scouts.contains(who))
        .collect()
}

/// The one ride ordered at tick `now`.
fn ride(t: &Table, mind: &mut Mind, now: u64) -> (EntityId, (f32, f32)) {
    let rides = rides(t, mind, now);
    assert_eq!(rides.len(), 1, "{rides:?}");
    rides[0]
}

fn apart(a: (f32, f32), b: (f32, f32)) -> f32 {
    shared::distance(a.0, a.1, b.0, b.1)
}

/// Whether it hires a scout at tick `now`, for food alone: with no wood it
/// can train nobody else but citizens.
fn hires(t: &Table, profile: &AiProfile, now: u64, mind: &mut Mind) -> bool {
    trains(&t.decide_as(profile, now, mind), UnitType::Scout)
}

#[test]
fn it_hires_its_scouts_before_its_soldiers_and_no_more_than_its_level_keeps() {
    for (level, keeps) in [
        (AiDifficulty::Easy, 1),
        (AiDifficulty::Medium, 2),
        (AiDifficulty::Hard, 2),
        (AiDifficulty::Peaceful, 0),
    ] {
        let profile = AiProfile::for_difficulty(level);
        assert_eq!(profile.scouts, keeps, "{level:?}");
        let (mut t, ..) = garrisoned(level);
        t.view.capitals = [(ME, t.view.buildings[0].id), (RIVAL, EntityId(9_000))].into();
        t.state.population_cap = 60;
        t.resources(500, 500, 500);
        // Easy sees to its guard first.
        if profile.work_share == 0 {
            t.unit(UnitType::Infantry, None);
        }
        let mut mind = fresh();
        for hired in 0..keeps {
            assert!(hires(&t, &profile, 1, &mut mind), "{level:?} {hired}");
            scout(&mut t, (0., 4.));
        }
        assert!(!hires(&t, &profile, 1, &mut mind), "{level:?}");
    }
}

#[test]
fn it_does_without_a_scout_it_has_lost_for_a_while() {
    let (mut t, ..) = garrisoned(AiDifficulty::Hard);
    t.view.capitals = [(ME, t.view.buildings[0].id), (RIVAL, EntityId(9_000))].into();
    t.state.population_cap = 60;
    t.resources(500, 0, 0);
    let mut mind = fresh();
    for now in [100, 200] {
        assert!(hires(&t, &hard(), now, &mut mind));
        scout(&mut t, (0., 4.));
    }
    t.view.units.pop();
    assert!(!hires(&t, &hard(), 200 + 2 * MINUTE - 1, &mut mind));
    assert!(hires(&t, &hard(), 200 + 2 * MINUTE, &mut mind));
    // One lost long after that: from when it is missed.
    scout(&mut t, (0., 4.));
    assert!(!hires(&t, &hard(), 10 * MINUTE, &mut mind));
    t.view.units.pop();
    assert!(!hires(&t, &hard(), 11 * MINUTE, &mut mind));
    assert!(!hires(&t, &hard(), 13 * MINUTE - 1, &mut mind));
    assert!(hires(&t, &hard(), 13 * MINUTE, &mut mind));
    // Neither: one is enough once it has found everyone.
    let found = city(&mut t, (60., 0.), 0);
    assert!(!hires(&t, &hard(), 20 * MINUTE, &mut mind));
    t.view.units.pop();
    assert!(!hires(&t, &hard(), 21 * MINUTE, &mut mind));
    assert!(hires(&t, &hard(), 23 * MINUTE, &mut mind));
    // And with nobody left to look for or at, none.
    t.view.buildings.retain(|b| b.id != found);
    t.view.capitals.remove(&RIVAL);
    assert!(!hires(&t, &hard(), 40 * MINUTE, &mut mind));
}

#[test]
fn it_looks_far_from_home_first_and_each_scout_elsewhere() {
    let mut t = alone();
    let mut mind = fresh();
    let first = scout(&mut t, (0., 4.));
    let second = scout(&mut t, (0., 5.));
    let rides = rides(&t, &mut mind, 100);
    let [(a, one), (b, other)] = rides[..] else {
        panic!("{rides:?}");
    };
    assert_eq!((a, b), (first, second));
    for to in [one, other] {
        assert!((200.0..300.).contains(&apart(to, (0., 0.))), "{to:?}");
    }
    assert!(apart(one, other) > 200., "{one:?} and {other:?}");
    // On their way they are left alone.
    place(&mut t, first, (20., 0.), true);
    place(&mut t, second, (-20., 0.), true);
    assert!(rides_none(&t, &mut mind, 300));
    // With everyone found they see the rest of the map, not the same of it.
    let mut t = alone();
    city(&mut t, (60., 0.), 0);
    for at in [(0., 4.), (0., 5.)] {
        scout(&mut t, at);
    }
    let rides = self::rides(&t, &mut fresh(), 100);
    let [(_, one), (_, other)] = rides[..] else {
        panic!("{rides:?}");
    };
    assert!(apart(one, other) >= 32., "{one:?} and {other:?}");
}

fn rides_none(t: &Table, mind: &mut Mind, now: u64) -> bool {
    rides(t, mind, now).is_empty()
}

#[test]
fn it_looks_away_from_the_cities_it_knows() {
    let mut t = alone();
    scout(&mut t, (0., 4.));
    let (_, first) = ride(&t, &mut fresh(), 100);
    // One rival found over there: the other began far from both of them.
    let at = (first.0 * 0.7, first.1 * 0.7);
    city(&mut t, at, 0);
    t.view.capitals.insert(PlayerId(3), EntityId(9_001));
    let (_, to) = ride(&t, &mut fresh(), 100);
    assert!(apart(to, at) > 240. && apart(to, (0., 0.)) > 200., "{to:?}");
}

#[test]
fn a_scout_rides_on_as_soon_as_it_has_seen_what_it_came_for() {
    let mut t = alone();
    let mut mind = fresh();
    let id = scout(&mut t, (0., 4.));
    let (_, to) = ride(&t, &mut mind, 100);
    let near = (to.0 * 0.9, to.1 * 0.9);
    place(&mut t, id, near, true);
    assert!(rides_none(&t, &mut mind, 200));
    sees(&mut t, to, 1.);
    let (_, next) = ride(&t, &mut mind, 220);
    assert!(apart(to, next) >= 40., "{to:?} then {next:?}");
}

#[test]
fn a_spot_nobody_gets_to_is_given_up() {
    let mut t = alone();
    let mut mind = fresh();
    let id = scout(&mut t, (0., 4.));
    let (_, to) = ride(&t, &mut mind, 100);
    // It stops short of it...
    place(&mut t, id, (30., 0.), false);
    let (_, next) = ride(&t, &mut mind, 200);
    assert_ne!(to, next);
    // ...or is still on its way much later.
    place(&mut t, id, (40., 0.), true);
    assert!(rides_none(&t, &mut mind, 200 + 4 * MINUTE - 1));
    let (_, last) = ride(&t, &mut mind, 200 + 4 * MINUTE);
    assert!(last != to && last != next);
    // Nobody else is sent there either.
    let other = scout(&mut t, (0., 4.));
    place(&mut t, id, (50., 0.), true);
    let (who, _) = ride(&t, &mut mind, 210 + 4 * MINUTE);
    assert_eq!(who, other);
    assert_eq!(mind.scouting.given_up(), 2);
}

#[test]
fn nobody_stays_hidden_between_the_spots_it_searches_from() {
    // All it can see from the widest spread of spots, and still nobody.
    let mut t = alone();
    for z in (-256..=256).step_by(64) {
        for x in (-256..=256).step_by(64) {
            sees(&mut t, (x as f32, z as f32), 12.);
        }
    }
    scout(&mut t, (0., 4.));
    let mut mind = fresh();
    let (_, to) = ride(&t, &mut mind, 100);
    assert!(!t.explored.as_ref().unwrap().has_seen(ME, to.0, to.1));
    // With the whole map seen there is nowhere left to go.
    t.explored.as_mut().unwrap().see_all(ME);
    assert!(rides_none(&t, &mut fresh(), 100));
}

/// One of the rival's units at `at`, in plain sight.
fn theirs(t: &mut Table, unit: UnitType, at: (f32, f32)) -> EntityId {
    let id = t.unit(unit, None);
    let last = t.view.units.last_mut().unwrap();
    (last.owner, last.x, last.z) = (RIVAL, at.0, at.1);
    id
}

#[test]
fn a_scout_gets_away_before_it_is_noticed() {
    // Infantry see 8 tiles far, archers 9.
    for (unit, far, runs) in [
        (UnitType::Infantry, 9.4, true),
        (UnitType::Infantry, 9.6, false),
        (UnitType::Archer, 10.4, true),
        (UnitType::Archer, 10.6, false),
        (UnitType::Citizen, 2., false),
        (UnitType::Catapult, 2., false),
    ] {
        let mut t = alone();
        let id = scout(&mut t, (100., 0.));
        let mut mind = fresh();
        let (_, to) = ride(&t, &mut mind, 100);
        place(&mut t, id, (100., 0.), true);
        theirs(&mut t, unit, (100., far));
        let out = rides(&t, &mut mind, 120);
        assert_eq!(!out.is_empty(), runs, "{unit:?} {far} tiles off");
        if runs {
            let away = out[0].1;
            assert!(apart(away, (100., far)) > far + 12., "{away:?}");
            // Its mind is made up, although it is still in sight.
            assert!(rides_none(&t, &mut mind, 130));
            // On its way it is left alone, and then it goes somewhere else.
            place(&mut t, id, (100., -6.), true);
            assert!(rides_none(&t, &mut mind, 140));
            place(&mut t, id, away, false);
            let (_, next) = ride(&t, &mut mind, 200);
            assert_ne!(next, to);
        }
    }
}

#[test]
fn a_cornered_scout_makes_for_home() {
    let mut t = alone();
    let corner = HALF as f32;
    scout(&mut t, (corner, corner));
    theirs(&mut t, UnitType::Infantry, (corner - 3., corner - 3.));
    let (_, to) = ride(&t, &mut fresh(), 100);
    assert!(apart(to, (0., 0.)) < 5., "{to:?}");
}

#[test]
fn it_keeps_to_its_own_land_until_it_can_row() {
    let mut t = Table::new();
    t.map = GameMap::generate_for_players(MapKind::Islands, 3, HALF, 4);
    let home = t.map.starts()[0];
    let regions = t.map.land_regions();
    let own = regions.at(home.0, home.1);
    (t.view.buildings[0].x, t.view.buildings[0].z) = home;
    t.view.nodes.clear();
    t.territory = Territory::compute(HALF, &[Claim::new(1, ME, home.0, home.1)]);
    let mut explored = Exploration::new(HALF);
    explored.see_territory(&t.territory);
    t.explored = Some(explored);
    t.view.capitals = [(ME, t.view.buildings[0].id), (RIVAL, EntityId(9_000))].into();
    scout(&mut t, (home.0, home.1 + 4.));
    let (_, to) = ride(&t, &mut fresh(), 100);
    assert_eq!(regions.at(to.0, to.1), own);
    t.building(BuildingType::Dockyard, (home.0 + 8., home.1), false);
    let (_, to) = ride(&t, &mut fresh(), 100);
    assert_ne!(regions.at(to.0, to.1), own);
}

#[test]
fn it_crosses_first_if_nobody_else_can_live_on_its_land() {
    // One empire to a side of the channel, or two.
    for (players, alone) in [(2, true), (4, false)] {
        let mut t = Table::new();
        t.map = GameMap::generate_for_players(MapKind::EastWest, 3, HALF, players);
        let regions = t.map.land_regions();
        let home = t.map.starts()[0];
        (t.view.buildings[0].x, t.view.buildings[0].z) = home;
        t.view.nodes.clear();
        t.territory = Territory::compute(HALF, &[Claim::new(1, ME, home.0, home.1)]);
        t.explored = Some(Exploration::new(HALF));
        sees(&mut t, home, 20.);
        t.view.capitals = [(ME, t.view.buildings[0].id), (RIVAL, EntityId(9_000))].into();
        scout(&mut t, (home.0, home.1 + 4.));
        t.building(BuildingType::Dockyard, (home.0 + 8., home.1), false);
        let (_, to) = ride(&t, &mut fresh(), 100);
        let crosses = regions.at(to.0, to.1) != regions.at(home.0, home.1);
        assert_eq!(crosses, alone, "{players} players: {to:?}");
        // With the other side searched, whoever is left must be on its own.
        for x in -HALF..=HALF {
            for z in -HALF..=HALF {
                let at = (x as f32, z as f32);
                if regions.at(at.0, at.1) != regions.at(home.0, home.1) {
                    sees(&mut t, at, 0.6);
                }
            }
        }
        let (_, to) = ride(&t, &mut fresh(), 100);
        assert_eq!(regions.at(to.0, to.1), regions.at(home.0, home.1));
    }
}

#[test]
fn it_looks_at_a_city_it_has_just_found_and_once_only() {
    let mut t = alone();
    let mut mind = fresh();
    let id = scout(&mut t, (150., 0.));
    t.view.capitals.insert(PlayerId(3), EntityId(9_001));
    let found = city(&mut t, (190., 0.), u64::MAX);
    // On the side it comes from, in sight of the town center and out of
    // reach of what shoots there.
    let (_, to) = ride(&t, &mut mind, 100);
    assert!(
        (9.0..11.).contains(&apart(to, (190., 0.))) && to.0 < 190.,
        "{to:?} for a city at 190, 0"
    );
    place(&mut t, id, (178., 0.), true);
    t.view.news.insert(found, 0);
    assert!(rides_none(&t, &mut mind, 200), "it goes on in for a look");
    // Then on to look for the other rival.
    place(&mut t, id, (179., 0.), true);
    let (_, next) = ride(&t, &mut mind, 220);
    assert!(apart(next, (190., 0.)) > 48., "{next:?}");
    // A city it could not get a look at isn't tried over and over.
    t.view.news.insert(found, u64::MAX);
    place(&mut t, id, (178., 0.), false);
    let (_, elsewhere) = ride(&t, &mut mind, 240);
    assert!(apart(elsewhere, (190., 0.)) > 48., "{elsewhere:?}");
}

#[test]
fn it_looks_at_the_city_its_army_is_about_to_go_for() {
    let mut t = alone();
    scout(&mut t, (0., 4.));
    let army = hard().soldiers as usize;
    for _ in 0..army {
        t.unit(UnitType::Infantry, None);
    }
    let near = city(&mut t, (100., 0.), MINUTE);
    city(&mut t, (0., 150.), MINUTE);
    t.view.capitals.insert(RIVAL, near);
    // In time of peace the rest of the map comes first...
    let first_attack = hard().first_attack;
    let (_, to) = ride(&t, &mut fresh(), first_attack - MINUTE - 1);
    let spots = [(100., 0.), (0., 150.)].map(|at| apart(to, at));
    assert!(spots.iter().all(|&far| far > 10.), "{to:?}");
    // ...a minute before it may set out, the city it would go for.
    let (_, to) = ride(&t, &mut fresh(), first_attack - MINUTE);
    assert!(apart(to, (100., 0.)) < 11., "{to:?}");
    // Not when it was there a moment ago.
    t.view.news.insert(near, MINUTE - 1);
    let (_, to) = ride(&t, &mut fresh(), first_attack - MINUTE);
    assert!(apart(to, (100., 0.)) > 20., "{to:?}");
    // Nor with half its army still to come.
    t.view.news.insert(near, MINUTE);
    t.view.units.truncate(1 + army / 3);
    let (_, to) = ride(&t, &mut fresh(), first_attack - MINUTE);
    assert!(apart(to, (100., 0.)) > 20., "{to:?}");
}

#[test]
fn an_army_that_is_out_needs_no_scout_and_neither_does_one_that_goes_anywhere() {
    let (t, mut mind) = setting_out();
    let may = |level: &AiProfile, campaign: &Campaign, now: u64| {
        let mut may = false;
        turn_orders_as(&t, level, |turn| {
            turn.now = now;
            may = turn.may_march_within(campaign, MINUTE);
        });
        may
    };
    let first_attack = hard().first_attack;
    let peace = Campaign::default();
    assert!(!may(&hard(), &peace, first_attack - MINUTE - 1));
    assert!(may(&hard(), &peace, first_attack - MINUTE));
    // It goes: those who do have the city in plain sight.
    t.decide_as(&hard(), first_attack, &mut mind);
    assert!(!may(&hard(), &mind.campaign, first_attack + 20));
    // Easy goes for the nearest city, whoever holds it.
    let easy = AiProfile {
        strategy: Strategy::Balanced,
        ..hard()
    };
    assert!(!may(&easy, &peace, first_attack));
}

/// An opponent with its whole army up and a city it outnumbers to go to.
fn setting_out() -> (Table, Mind) {
    let mut t = alone();
    for _ in 0..hard().soldiers {
        t.unit(UnitType::Infantry, None);
    }
    let near = city(&mut t, (100., 0.), 0);
    t.view.capitals.insert(RIVAL, near);
    (t, fresh())
}

#[test]
fn it_looks_in_on_the_cities_it_knows_every_few_minutes() {
    let mut t = alone();
    let id = scout(&mut t, (0., 4.));
    let near = city(&mut t, (100., 0.), 3 * MINUTE);
    let far = city(&mut t, (0., 150.), 9 * MINUTE);
    t.view.capitals.insert(RIVAL, near);
    let mut mind = fresh();
    // The nearer first, then the other.
    let (_, to) = ride(&t, &mut mind, 100);
    assert!(apart(to, (100., 0.)) < 11., "{to:?}");
    place(&mut t, id, to, true);
    t.view.news.insert(near, 0);
    let (_, to) = ride(&t, &mut mind, 200);
    assert!(apart(to, (0., 150.)) < 11., "{to:?}");
    // One found gone on the way is no longer worth the ride.
    place(&mut t, id, (0., 50.), true);
    t.view.buildings.retain(|b| b.id != far);
    let (_, to) = ride(&t, &mut mind, 300);
    assert!(apart(to, (0., 150.)) > 20., "{to:?}");
}

#[test]
fn medium_looks_in_every_minute_in_its_first_two_ages() {
    let medium = AiProfile {
        strategy: Strategy::Warmonger,
        ..AiProfile::for_difficulty(AiDifficulty::Medium)
    };
    let there = |rides: &[(EntityId, (f32, f32))]| {
        let mut to = rides.iter().map(|(_, to)| *to);
        to.any(|to| apart(to, (100., 0.)) < 11.)
    };
    let table = |age: &str, news: u64| {
        let mut t = alone();
        let near = city(&mut t, (100., 0.), news);
        t.view.capitals.insert(RIVAL, near);
        in_age(&mut t, age);
        scout(&mut t, (0., 4.));
        t
    };
    let looks = |profile: &AiProfile, age: &str, news: u64| {
        there(&rides_as(&table(age, news), profile, &mut fresh(), 100))
    };
    for (profile, age, every) in [
        (medium, "ancient_age", MINUTE),
        (medium, "classical_age", MINUTE),
        (medium, "medieval_age", 3 * MINUTE),
        (hard(), "ancient_age", 3 * MINUTE),
    ] {
        assert!(looks(&profile, age, every), "{age}");
        assert!(!looks(&profile, age, every - 1), "{age}");
    }
    // A scout chased off before it saw the city isn't sent back at once.
    let t = table("ancient_age", 9 * MINUTE);
    let mut mind = fresh();
    assert!(there(&rides_as(&t, &medium, &mut mind, 100)));
    assert!(!there(&rides_as(&t, &medium, &mut mind, 99 + MINUTE)));
    assert!(there(&rides_as(&t, &medium, &mut mind, 100 + MINUTE)));
}

#[test]
fn with_one_scout_searching_another_looks_in_on_who_they_know() {
    let mut t = alone();
    let near = city(&mut t, (100., 0.), 3 * MINUTE);
    t.view.capitals.insert(RIVAL, near);
    t.view.capitals.insert(PlayerId(3), EntityId(9_001));
    scout(&mut t, (0., 4.));
    scout(&mut t, (0., 5.));
    let rides = rides(&t, &mut fresh(), 100);
    assert_eq!(rides.len(), 2);
    assert!(apart(rides[0].1, (100., 0.)) > 48., "{rides:?}");
    assert!(apart(rides[1].1, (100., 0.)) < 11., "{rides:?}");
}

#[test]
fn a_scout_with_nothing_to_do_goes_home_and_waits() {
    let mut t = alone();
    let near = city(&mut t, (100., 0.), 0);
    t.view.capitals.insert(RIVAL, near);
    t.explored.as_mut().unwrap().see_all(ME);
    let id = scout(&mut t, (80., 0.));
    let mut mind = fresh();
    let (_, to) = ride(&t, &mut mind, 100);
    assert!(apart(to, (0., 0.)) < 5., "{to:?}");
    place(&mut t, id, (2., 6.), false);
    assert!(rides_none(&t, &mut mind, 101 + 10 * SECOND));
    // It thinks of it again only every ten seconds.
    t.view.news.insert(near, 3 * MINUTE);
    assert!(rides_none(&t, &mut mind, 110 + 10 * SECOND));
    let (_, to) = ride(&t, &mut mind, 101 + 20 * SECOND);
    assert!(apart(to, (100., 0.)) < 11., "{to:?}");
}

#[test]
fn it_goes_overseas_only_once_it_has_searched_the_land_it_shares() {
    // Two empires to a side of the channel.
    let mut t = Table::new();
    t.map = GameMap::generate_for_players(MapKind::EastWest, 3, HALF, 4);
    let regions = t.map.land_regions();
    let starts = t.map.starts().to_vec();
    let home = starts[0];
    let neighbour = starts[1..]
        .iter()
        .copied()
        .find(|s| regions.at(s.0, s.1) == regions.at(home.0, home.1))
        .expect("someone on the same side");
    (t.view.buildings[0].x, t.view.buildings[0].z) = home;
    t.territory = Territory::compute(HALF, &[Claim::new(1, ME, home.0, home.1)]);
    t.explored = Some(Exploration::new(HALF));
    sees(&mut t, home, 20.);
    let overseas = |t: &Table| {
        let mut answer = false;
        let rules = t.rules(Some(&regions));
        turn_orders_as(t, &hard(), |turn| {
            let turn = Turn {
                rules: &rules,
                commands: Vec::new(),
                idle: Vec::new(),
                crew: BTreeMap::new(),
                mending: BTreeMap::new(),
                laid: Vec::new(),
                trained: Vec::new(),
                reassigned: Vec::new(),
                given_up: Vec::new(),
                scouting: Scouting::default(),
                fleet: Fleet::default(),
                ..*turn
            };
            answer = turn.rivals_overseas();
        });
        answer
    };
    // Nobody to go to war with at all.
    assert!(!overseas(&t));
    t.view.capitals = [(ME, t.view.buildings[0].id), (RIVAL, EntityId(9_000))].into();
    assert!(!overseas(&t), "someone may be on its side");
    // Nobody is where its neighbour began: whoever is left is over the sea.
    sees(&mut t, neighbour, 2.);
    assert!(overseas(&t));
    // Until it finds someone on its side after all.
    city(&mut t, neighbour, 0);
    assert!(!overseas(&t));
}

#[test]
fn it_fishes_and_camps_only_where_it_has_been() {
    let mut t = alone();
    t.node(ResourceType::Food, 24., 0.);
    let found = |t: &Table| {
        let mut sites = 0;
        turn_orders(t, |turn| sites = turn.fish_sites().len());
        sites
    };
    assert_eq!(found(&t), 0);
    sees(&mut t, (24., 0.), 2.);
    assert_eq!(found(&t), 1);
    // Marble shows from the first age on.
    let site = rare_site(&mut t, shared::Rare::Marble, (-24., 0.));
    let camps = |t: &Table| {
        let mut sites = vec![];
        turn_orders(t, |turn| {
            sites = turn.open_rare_sites().iter().map(|site| site.id).collect();
        });
        sites
    };
    assert_eq!(camps(&t), []);
    sees(&mut t, (-24., 0.), 2.);
    assert_eq!(camps(&t), [site]);
}

#[test]
fn a_scouts_errands_count_in_the_state_hash_and_are_saved() {
    let mut t = alone();
    let mut mind = fresh();
    let id = scout(&mut t, (0., 4.));
    let mut hashes = vec![mind.scouting.fingerprint()];
    ride(&t, &mut mind, 100);
    hashes.push(mind.scouting.fingerprint());
    place(&mut t, id, (30., 0.), false);
    ride(&t, &mut mind, 200);
    hashes.push(mind.scouting.fingerprint());
    let near = city(&mut t, (60., 0.), u64::MAX);
    t.view.capitals.insert(RIVAL, near);
    place(&mut t, id, (31., 0.), false);
    ride(&t, &mut mind, 300);
    hashes.push(mind.scouting.fingerprint());
    hashes.sort_unstable();
    hashes.dedup();
    assert_eq!(hashes.len(), 4);
    // Whatever changes in it.
    let text = ron::to_string(&mind.scouting).unwrap();
    for changed in super::intel::with_one_change(&text) {
        let other: Scouting = ron::from_str(&changed).unwrap();
        let (its, own) = (other.fingerprint(), mind.scouting.fingerprint());
        assert_ne!(its, own, "{changed} for {text}");
    }
    // As part of the opponent, in both.
    let players = |scouting: &Scouting| {
        let mut players = AiPlayers::default();
        players.add(ME, AiDifficulty::Hard, 1);
        let mind = &mut players.controllers.get_mut(&ME.0).unwrap().mind;
        mind.scouting = scouting.clone();
        players
    };
    let sent_out = players(&mind.scouting);
    let mut others = players(&Scouting::default());
    assert!(!sent_out.fingerprint().eq(others.fingerprint()));
    let text = ron::to_string(&sent_out.saved()).unwrap();
    let saved: Vec<SavedOpponent> = ron::from_str(&text).unwrap();
    assert!(others.restore(&saved));
    assert!(sent_out.fingerprint().eq(others.fingerprint()));
    assert_eq!(others.controllers[&ME.0].mind.scouting, mind.scouting);
}
