//! How its soldiers get into a city that is walled in.
use super::assault::{raider, sent_at, Wave, RIVAL};
use super::*;
use UnitType::{Archer, Cavalry, Infantry};

/// The pieces of a wall, and where each stands.
type Ring = Vec<(EntityId, (f32, f32))>;

/// Walls all round the rival's land, with a gate every ninth tile.
fn walled_in(w: &mut Wave) -> Ring {
    let half = w.t.map.half();
    let tiles = (-half..=half).flat_map(|z| (-half..=half).map(move |x| (x, z)));
    let on_the_border =
        |&(x, z): &(i32, i32)| shared::walls::on_border(&w.t.map, &w.t.territory, RIVAL, x, z);
    let ring: Vec<(i32, i32)> = tiles.filter(on_the_border).collect();
    let mut walls = Vec::new();
    for (x, z) in ring {
        let gate = (x + z).rem_euclid(9) == 0;
        let kind = if gate {
            BuildingType::Gate
        } else {
            BuildingType::Wall
        };
        let at = (x as f32, z as f32);
        walls.push((w.t.building(kind, at, false), at));
        w.t.view.buildings.last_mut().unwrap().owner = RIVAL;
    }
    walls
}

/// The wave two tiles before the walls round its city. Where they stand, and
/// the walls.
fn before_those_round(mut w: Wave) -> (Wave, f32, Ring) {
    let walls = walled_in(&mut w);
    let first = walls
        .iter()
        .filter(|(_, at)| at.1 == 0.)
        .map(|(_, at)| at.0);
    let before = first.fold(f32::MAX, f32::min) - 2.;
    w.put((before, 0.), true);
    (w, before, walls)
}

/// `army` before the walls round a city 40 tiles off, in the assault on it.
fn before_the_walls(army: &[(UnitType, usize)]) -> (Wave, f32, Ring) {
    before_those_round(Wave::at_the_city(army))
}

/// Whom `orders` send at each piece of wall.
fn at_walls(
    orders: &[GameCommand],
    walls: &[(EntityId, (f32, f32))],
) -> Vec<(EntityId, Vec<EntityId>)> {
    let sent = walls
        .iter()
        .map(|(wall, _)| (*wall, sent_at(orders, *wall)));
    sent.filter(|(_, who)| !who.is_empty()).collect()
}

#[test]
fn those_before_a_closed_wall_break_through_it_at_one_place() {
    let (mut w, before, walls) = before_the_walls(&[(Infantry, 9)]);
    // Spread along it, and in sight of them somebody behind it whom they
    // can't get at.
    for (i, id) in w.who.clone().into_iter().enumerate() {
        w.put_those(&[id], (before, i as f32 - 3.), true);
    }
    w.meet(Archer, (before + 5., 0.));
    let orders = w.orders(420);
    let sent = at_walls(&orders, &walls);
    assert_eq!(sent.len(), 1, "{orders:?}");
    assert_eq!(sent[0].1, w.who);
    // At it they need no second order, and whoever comes along helps them.
    let late = w.who[7];
    w.all_at(sent[0].0);
    w.put_those(&[late], (before, 5.), false);
    assert_eq!(at_walls(&w.orders(440), &walls), [(sent[0].0, vec![late])]);
    // Those far off have a piece of their own.
    w.put_those(&[late], (before + 11., 21.), false);
    let own = at_walls(&w.orders(440), &walls);
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].1, [late]);
    assert_ne!(own[0].0, sent[0].0);
}

#[test]
fn where_nobody_has_looked_yet_is_no_gap() {
    let (mut w, before, walls) = before_the_walls(&[(Infantry, 9)]);
    // They have seen no more of the wall than what is in sight of them.
    let far = |at: (f32, f32)| shared::distance(at.0, at.1, before, 0.) > 8.;
    let unseen = walls.iter().filter(|(_, at)| far(*at));
    let unseen: Vec<EntityId> = unseen.map(|(wall, _)| *wall).collect();
    w.t.view.buildings.retain(|b| !unseen.contains(&b.id));
    let sent = at_walls(&w.orders(420), &walls);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, w.who);
}

#[test]
fn a_corner_of_the_wall_lets_nobody_in() {
    let (mut w, before, _) = before_the_walls(&[(Infantry, 9)]);
    w.t.view.buildings.retain(|b| !b.building_type.is_wall());
    // Up to a corner, a step to the side, and on.
    let (corner, side) = ((before + 2., 0.), (before + 3., 0.));
    let up = (-12..=0).map(|z| (corner.0, z as f32));
    let on = (0..=12).map(|z| (side.0, z as f32));
    let mut walls = Vec::new();
    for at in up.chain(on) {
        walls.push((w.t.building(BuildingType::Wall, at, false), at));
        w.t.view.buildings.last_mut().unwrap().owner = RIVAL;
    }
    w.put((before, 0.), true);
    let sent = at_walls(&w.orders(420), &walls);
    assert_eq!(sent.len(), 1);
    let at = |at: (f32, f32)| walls.iter().find(|wall| wall.1 == at).unwrap().0;
    assert_eq!(sent[0].0, at((corner.0, -1.)));
    // Not even if somebody has begun on it, and once somebody is at one that
    // does, it is that one.
    w.all_at(at(corner));
    assert_eq!(
        at_walls(&w.orders(420), &walls),
        [(sent[0].0, w.who.clone())]
    );
    w.put((before, 0.), true);
    let other = at((corner.0, -4.));
    let first = w.t.view.units.iter_mut().find(|u| u.id == w.who[4]);
    first.unwrap().target = Some(other);
    let rest: Vec<_> = w.who.iter().copied().filter(|u| *u != w.who[4]).collect();
    assert_eq!(at_walls(&w.orders(420), &walls), [(other, rest)]);
    // One at their backs leads nowhere, though it is nearer.
    w.t.building(BuildingType::Wall, (before - 2., 0.), false);
    w.t.view.buildings.last_mut().unwrap().owner = RIVAL;
    w.put((before + 0.1, 0.), true);
    assert_eq!(
        at_walls(&w.orders(420), &walls),
        [(sent[0].0, w.who.clone())]
    );
}

#[test]
fn a_gap_nearby_is_the_way_in() {
    let (mut w, _, walls) = before_the_walls(&[(Infantry, 9)]);
    let without = |w: &mut Wave, side: f32| {
        let gap = walls.iter().filter(|(_, at)| at.1 == side && at.0 < 40.);
        let gap: Vec<_> = gap.map(|(wall, _)| *wall).collect();
        w.t.view.buildings.retain(|b| !gap.contains(&b.id));
    };
    without(&mut w, 12.);
    assert!(sent_at(&w.orders(420), w.city).is_empty());
    without(&mut w, 6.);
    assert_eq!(sent_at(&w.orders(420), w.city), w.who);
}

#[test]
fn whoever_is_inside_leaves_the_wall_to_the_others() {
    let (mut w, before, walls) = before_the_walls(&[(Infantry, 9)]);
    let piece = at_walls(&w.orders(420), &walls)[0].0;
    w.all_at(piece);
    let inside = w.who[4];
    w.put_those(&[inside], (before + 6., 0.), true);
    let orders = w.orders(440);
    assert!(at_walls(&orders, &walls).is_empty(), "{orders:?}");
    assert_eq!(sent_at(&orders, w.city), [inside]);
}

#[test]
fn a_guard_behind_the_wall_is_for_the_archers() {
    let (mut w, before, walls) = before_the_walls(&[(Infantry, 7), (Archer, 3)]);
    let (afoot, archers) = (w.all(Infantry), w.all(Archer));
    let guard = w.meet(Archer, (before + 5., 0.));
    let orders = w.orders(420);
    assert_eq!(sent_at(&orders, guard), archers);
    let sent = at_walls(&orders, &walls);
    assert_eq!(sent.len(), 1, "{orders:?}");
    assert_eq!(sent[0].1, afoot);
    // One who has come out is for everybody: three take him on, and the rest
    // go on.
    let (mut w, before, walls) = before_the_walls(&[(Infantry, 9)]);
    let guard = w.meet(Infantry, (before - 1., 0.));
    let orders = w.orders(420);
    let (three, rest) = w.who.split_at(3);
    assert_eq!(sent_at(&orders, guard), three);
    assert_eq!(at_walls(&orders, &walls)[0].1, rest);
}

#[test]
fn a_gap_that_one_of_them_sees_is_known_to_all() {
    let (mut w, before, walls) = before_the_walls(&[(Infantry, 9)]);
    let sent = at_walls(&w.orders(420), &walls);
    let gap = walls.iter().find(|(wall, _)| *wall == sent[0].0).unwrap().1;
    w.t.view.buildings.retain(|b| b.id != sent[0].0);
    let (first, others) = (w.who[0], w.who[1..].to_vec());
    w.put_those(&[first], (gap.0 + 2., gap.1), true);
    for (i, id) in others.into_iter().enumerate() {
        w.put_those(&[id], (before, 2. * i as f32), true);
    }
    let orders = w.orders(440);
    assert!(at_walls(&orders, &walls).is_empty(), "{orders:?}");
    assert_eq!(sent_at(&orders, w.city), w.who);
}

#[test]
fn horsemen_do_not_wait_for_those_a_wall_holds_up() {
    let mut w = Wave::of(&[(Infantry, 7), (Cavalry, 3)], 200.);
    let (riders, afoot) = (w.all(Cavalry), w.all(Infantry));
    w.put((168., 0.), false);
    w.decide(2000);
    let mut wall = |z: f32| {
        w.t.building(BuildingType::Wall, (177., z), false);
        w.t.view.buildings.last_mut().unwrap().owner = RIVAL;
    };
    (-12..=12).for_each(|z| wall(z as f32));
    w.put_those(&afoot, (175., 0.), true);
    w.put_those(&riders, (172., 0.), false);
    let sent: Vec<_> = w.orders(2020).iter().map(|c| format!("{c:?}")).collect();
    assert_eq!(sent.len(), 1, "{sent:?}");
}

/// Two long coasts, and islands small enough for one city to hold.
const COASTS: (MapKind, i32) = (MapKind::EastWest, 96);
const ISLANDS: (MapKind, i32) = (MapKind::Islands, 64);

/// Find the last and first dry tiles across a channel. An army coming
/// by land also needs room for its home city behind the target.
fn channel((kind, half): (MapKind, i32), by_sea: bool) -> (GameMap, f32, f32, f32) {
    let far = if by_sea { 16 } else { 54 };
    for (seed, z) in (1..40).flat_map(|seed| [0, 20, -20].map(|z| (seed, z))) {
        let map = GameMap::generate_for_players(kind, seed, half, 2);
        let is_dry = |x: i32| map.is_land(x as f32, z as f32);
        let Some(first) = (-20..60).find(|&x| !is_dry(x - 1) && is_dry(x)) else {
            continue;
        };
        let Some(last) = (-60..first - 1).rev().find(|&x| is_dry(x)) else {
            continue;
        };
        // For the mainland assaults, the wall must meet a beach at
        // either end. At a headland the wave can land behind the wall.
        let reach = BORDER_RADIUS as i32;
        if by_sea
            && kind == MapKind::EastWest
            && [z - reach, z + reach].into_iter().any(|along| {
                !map.is_land((first + 12) as f32, along as f32)
                    || map.is_land((first - 12) as f32, along as f32)
            })
        {
            continue;
        }
        if (first..first + far).all(is_dry) && (last - 16..last).all(is_dry) {
            return (map, last as f32, first as f32, z as f32);
        }
    }
    panic!("no channel with land on both sides");
}

/// A wave of foot soldiers on its way over a channel to a city twelve tiles
/// inland, whose land reaches `radius` tiles; and the first dry tile there.
fn over_the_channel(kind: (MapKind, i32), radius: f32) -> (Wave, (f32, f32)) {
    let (map, last, first, z) = channel(kind, true);
    let army = [(Infantry, 10)];
    let w = Wave::between(map, (last - 12., z), (first + 12., z), radius, &army);
    assert!(w.who.len() >= 9);
    (w, (first, z))
}

/// One that comes to such a city by land, with it between them and the sea.
fn along_the_coast() -> (Wave, (f32, f32)) {
    let (map, _, first, z) = channel(COASTS, false);
    let (home, city) = ((first + 52., z), (first + 12., z));
    let mut w = Wave::between(map, home, city, BORDER_RADIUS, &[(Infantry, 10)]);
    assert!(w.who.len() >= 9);
    w.put((city.0 + 18., z), false);
    w.decide(400);
    (w, (first, z))
}

/// Where `orders` send whom, walking.
fn walks(orders: &[GameCommand]) -> Vec<((f32, f32), Vec<EntityId>)> {
    let one = |order: &GameCommand| match order {
        GameCommand::Move {
            entities,
            target_x,
            target_z,
            ..
        } => Some(((*target_x, *target_z), entities.clone())),
        _ => None,
    };
    orders.iter().filter_map(one).collect()
}

/// Whether `at` is a beach just outside the rival's land, with no wall by it.
fn is_beside(w: &Wave, at: (f32, f32)) -> bool {
    let by_it = |b: &&BuildingView| shared::distance(b.x, b.z, at.0, at.1) < 2.;
    let mut near_it = w.t.view.buildings.iter().filter(by_it);
    let walled = near_it.any(|b| b.building_type.is_wall());
    let near = |by: f32| {
        let steps = [(by, 0.), (-by, 0.), (0., by), (0., -by)];
        steps.map(|(dx, dz)| (at.0 + dx, at.1 + dz))
    };
    let theirs = |&(x, z): &(f32, f32)| w.t.territory.owner_at(x, z) == Some(RIVAL);
    let wet = |&(x, z): &(f32, f32)| !w.t.map.is_land(x, z);
    let close = (1..=3).any(|by| near(by as f32).iter().any(theirs));
    !walled && !wet(&at) && !theirs(&at) && near(1.).iter().any(wet) && close
}

#[test]
fn a_wave_that_finds_the_shore_walled_up_lands_beside_the_citys_land() {
    let (mut w, (x, z)) = over_the_channel(COASTS, BORDER_RADIUS);
    // On their way, and nobody knows of a wall.
    w.put((x - 3., z), true);
    assert!(w.orders(400).is_empty());
    let walls = walled_in(&mut w);
    // Rowing on, and stopped by the wall at the beach.
    assert!(w.orders(400).is_empty());
    w.put((x - 1., z), false);
    let orders = w.orders(400);
    let sent = walks(&orders);
    assert_eq!(sent.len(), 1, "{orders:?}");
    let (at, who) = &sent[0];
    assert_eq!(*who, w.who);
    assert!(is_beside(&w, *at), "{at:?}");
    // Ashore there they break through.
    w.put(*at, false);
    w.decide(420);
    let orders = w.orders(440);
    let sent = at_walls(&orders, &walls);
    assert_eq!(sent.len(), 1, "{orders:?}");
    assert_eq!(sent[0].1, w.who);
}

#[test]
fn a_gap_in_the_wall_along_the_beach_is_no_place_to_land() {
    // It is nearer than the shore beside the city's land, but on it.
    let (mut w, (x, z)) = over_the_channel(COASTS, BORDER_RADIUS);
    let walls = walled_in(&mut w);
    let gap = walls.iter().filter(|(_, at)| (at.1 - z - 8.).abs() <= 4.);
    let gap: Vec<EntityId> = gap.map(|(wall, _)| *wall).collect();
    w.t.view.buildings.retain(|b| !gap.contains(&b.id));
    w.put((x - 1., z), false);
    let sent = walks(&w.orders(400));
    let [(at, who)] = &sent[..] else {
        panic!("{sent:?}");
    };
    assert_eq!(*who, w.who);
    assert!(is_beside(&w, *at), "{at:?}");
}

#[test]
fn a_wave_that_knows_of_the_wall_sails_for_the_beach_beside_it() {
    let (map, last, first, z) = channel(COASTS, true);
    let (home, city) = ((last - 12., z), (first + 12., z));
    let army = [(Infantry, 7), (Cavalry, 3)];
    let mut w = Wave::between(map, home, city, BORDER_RADIUS, &army);
    walled_in(&mut w);
    let (riders, afoot) = (w.all(Cavalry), w.all(Infantry));
    let land_beside = |w: &Wave, orders: &[GameCommand], group: &[EntityId]| {
        let sent = walks(orders);
        sent.iter()
            .any(|(at, who)| who == group && is_beside(w, *at))
    };
    let orders = w.t.decide_as(&raider(), 100, &mut fresh());
    assert!(land_beside(&w, &orders, &afoot), "{orders:?}");
    // The horsemen set off later, to land with the others.
    w.put_those(&afoot, (last + 2., z), true);
    let orders = w.orders(1000);
    assert!(land_beside(&w, &orders, &riders), "{orders:?}");
}

#[test]
fn a_wave_turns_back_from_a_shore_that_is_walled_up_all_round() {
    // A city that holds its whole island.
    let (mut w, (x, z)) = over_the_channel(ISLANDS, 60.);
    walled_in(&mut w);
    w.put((x - 1., z), false);
    let home = w.t.view.buildings[0].point();
    let sent = walks(&w.orders(400));
    let [(to, who)] = &sent[..] else {
        panic!("{sent:?}");
    };
    assert_eq!(*who, w.who);
    assert!(
        shared::distance(to.0, to.1, home.0, home.1) < 16.,
        "{to:?} from {home:?}, city {:?}",
        w.t.view.buildings[1].point()
    );
}

/// They set out for it, turned back at once and half a minute later set out
/// for it again, whoever else there was to go for.
#[test]
fn no_wave_sets_out_for_an_island_that_is_walled_in_all_round() {
    let (mut w, _) = over_the_channel(ISLANDS, 60.);
    let leaves = |w: &Wave| {
        let mut mind = fresh();
        w.t.decide_as(&raider(), 100, &mut mind);
        let out = ron::to_string(&mind.campaign).unwrap();
        w.who.iter().any(|id| out.contains(&format!("({})", id.0)))
    };
    assert!(leaves(&w));
    walled_in(&mut w);
    assert!(!leaves(&w));
}

#[test]
fn nobody_strikes_at_a_wall_from_a_boat() {
    // A city that holds its whole island, and all but one are inside.
    let (mut w, (x, z)) = over_the_channel(ISLANDS, 60.);
    let walls = walled_in(&mut w);
    for now in [400, 420] {
        w.put((x + 4., z), false);
        w.decide(now);
    }
    w.put((x + 4., z), true);
    let last = w.who[0];
    w.put_those(&[last], (x - 1., z), false);
    let orders = w.orders(440);
    assert!(at_walls(&orders, &walls).is_empty(), "{orders:?}");
    assert_eq!(sent_at(&orders, w.city), w.who);
}

#[test]
fn easy_breaks_through_as_well() {
    let easy = AiProfile {
        first_attack: 100,
        soldiers: 4,
        ..AiProfile::for_difficulty(AiDifficulty::Easy)
    };
    let orders = |w: &mut Wave| w.t.decide_as(&easy, 420, &mut fresh());
    let (mut w, before, walls) = before_those_round(Wave::of(&[(Infantry, 10)], 80.));
    w.put((before, 0.), false);
    let sent = at_walls(&orders(&mut w), &walls);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, w.who);
    // Whoever is at it already needs no second order.
    w.all_at(sent[0].0);
    assert!(at_walls(&orders(&mut w), &walls).is_empty());
    w.put((before, 0.), false);
    // Whoever has somebody to fight is left to it.
    let guard = w.meet(Infantry, (before - 1., 0.));
    let fights = |u: &&mut UnitView| u.id == w.who[0];
    let first = w.t.view.units.iter_mut().find(fights).unwrap();
    (first.target, first.in_range, first.engaged) = (Some(guard), true, true);
    let sent = at_walls(&orders(&mut w), &walls);
    assert_eq!(sent[0].1, w.who[1..]);
    // Once there is a way in, nobody stays for the next piece.
    let ahead = |z: f32| walls.iter().filter(move |(_, at)| at.1 == z && at.0 < 80.);
    let gap: Vec<EntityId> = ahead(0.).map(|(wall, _)| *wall).collect();
    w.t.view.buildings.retain(|b| !gap.contains(&b.id));
    w.all_at(ahead(1.).next().unwrap().0);
    assert_eq!(sent_at(&orders(&mut w), w.city), w.who);
    // Under that order they strike back at nobody, so it lasts no longer
    // than the wall is in sight.
    let attack = |order: &GameCommand| match order {
        GameCommand::AttackMove { entities, .. } => entities.clone(),
        _ => Vec::new(),
    };
    let attacks = |orders: &[GameCommand]| orders.iter().flat_map(attack).collect::<Vec<_>>();
    for (into, go_on) in [(8., 0), (14., w.who.len())] {
        w.put((before + into, 0.), true);
        let city = Some(w.city);
        for u in w.t.view.units.iter_mut().filter(|u| w.who.contains(&u.id)) {
            (u.engaged, u.target, u.attacking) = (true, city, city);
        }
        let mut sent = attacks(&orders(&mut w));
        sent.retain(|id| w.who.contains(id));
        assert_eq!(sent, w.who[..go_on]);
    }

    // Over the water it lands beside the city's land.
    let (mut w, _) = over_the_channel(COASTS, BORDER_RADIUS);
    assert!(!attacks(&orders(&mut w)).is_empty());
    walled_in(&mut w);
    let sent = orders(&mut w);
    assert!(attacks(&sent).is_empty());
    let [(at, who)] = &walks(&sent)[..] else {
        panic!("{sent:?}");
    };
    assert_eq!(who.len(), 10);
    assert!(is_beside(&w, *at), "{at:?}");

    // From an island that is walled in all round it stays away.
    let (mut w, _) = over_the_channel(ISLANDS, 60.);
    assert!(!attacks(&orders(&mut w)).is_empty());
    walled_in(&mut w);
    assert!(attacks(&orders(&mut w)).is_empty());
}

#[test]
fn whoever_rows_before_the_wall_comes_ashore_again() {
    let (mut w, (x, z)) = along_the_coast();
    let home = w.t.view.buildings[0].point();
    w.t.building(BuildingType::Dockyard, home, false);
    walled_in(&mut w);
    // The nearest they could get to the city was the water before the wall.
    w.put((x - 1., z), false);
    // The last of them is still under way, and the first ashore.
    let who = w.who.clone();
    let (last, others) = who.split_last().unwrap();
    w.put_those(&[*last], (x - 5., z), true);
    let (first, others) = others.split_first().unwrap();
    w.put_those(&[*first], (x + 30., z), true);
    let orders = w.orders(420);
    let sent = walks(&orders);
    assert_eq!(sent.len(), 1, "{orders:?}");
    assert!(is_beside(&w, sent[0].0));
    assert_eq!(sent[0].1, *others);
}

#[test]
fn a_wave_by_land_does_not_care_for_a_wall_along_the_beach() {
    let (mut w, (x, z)) = along_the_coast();
    let walls = walled_in(&mut w);
    let is_dry = |(x, z): (f32, f32)| w.t.map.is_land(x, z);
    let on_the_beach = |at: (f32, f32)| {
        let beside = [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)];
        beside.iter().any(|d| !is_dry((at.0 + d.0, at.1 + d.1)))
    };
    let inland = walls.iter().filter(|(_, at)| !on_the_beach(*at));
    let inland: Vec<EntityId> = inland.map(|(wall, _)| *wall).collect();
    assert!(inland.len() + 5 < walls.len());
    w.t.view.buildings.retain(|b| !inland.contains(&b.id));
    w.put((x + 30., z), true);
    assert_eq!(sent_at(&w.orders(420), w.city), w.who);
}
