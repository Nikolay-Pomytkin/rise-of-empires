//! Whom a wave fights, on its way and at the city it has come for.
use super::*;
use UnitType::{Archer, Cavalry, Citizen, Infantry, Scout};

pub(super) const RIVAL: PlayerId = PlayerId(1);

/// An opponent that may set out from tick 100.
pub(super) fn raider() -> AiProfile {
    AiProfile {
        strategy: Strategy::Warmonger,
        first_attack: 100,
        soldiers: 4,
        ..AiProfile::for_difficulty(AiDifficulty::Hard)
    }
}

/// A wave under way: the table, what it carries over and who went.
pub(super) struct Wave {
    pub(super) t: Table,
    mind: Mind,
    pub(super) who: Vec<EntityId>,
    pub(super) city: EntityId,
}

impl Wave {
    /// `army`, and a rival's capital `far` tiles off. They have just set out,
    /// all of them.
    pub(super) fn of(army: &[(UnitType, usize)], far: f32) -> Wave {
        let map = GameMap::generate(MapKind::Open, 1, 256);
        Wave::between(map, (0., 0.), (far, 0.), BORDER_RADIUS, army)
    }

    /// The same on `map`, from `home` to a rival's capital at `city` whose
    /// land reaches `radius` tiles.
    pub(super) fn between(
        map: GameMap,
        home: (f32, f32),
        city: (f32, f32),
        radius: f32,
        army: &[(UnitType, usize)],
    ) -> Wave {
        let mut t = Table::new();
        t.map = map;
        (t.view.buildings[0].x, t.view.buildings[0].z) = home;
        t.building(BuildingType::TownCenter, city, false);
        let theirs = t.view.buildings.last_mut().unwrap();
        theirs.owner = RIVAL;
        let city_id = theirs.id;
        let claims = [
            Claim::new(1, ME, home.0, home.1),
            Claim {
                radius,
                ..Claim::new(2, RIVAL, city.0, city.1)
            },
        ];
        t.territory = Territory::compute(t.map.half(), &claims);
        for &(unit, count) in army {
            for _ in 0..count {
                t.unit(unit, None);
                let u = t.view.units.last_mut().unwrap();
                (u.x, u.z) = (home.0, home.1 + 4.);
            }
        }
        if !t
            .map
            .is_land((home.0 + city.0) / 2., (home.1 + city.1) / 2.)
        {
            t.building(BuildingType::Dockyard, home, false);
        }
        let mut mind = fresh();
        t.decide_as(&raider(), 100, &mut mind);
        let saved = ron::to_string(&mind.campaign).unwrap();
        let went = |u: &UnitView| saved.contains(&format!("({})", u.id.0));
        let who: Vec<_> = t.view.units.iter().filter(|u| went(u)).collect();
        let who = who.iter().map(|u| u.id).collect();
        Wave {
            t,
            mind,
            who,
            city: city_id,
        }
    }

    /// `army` in the assault on a city 40 tiles off, 18 short of it.
    pub(super) fn at_the_city(army: &[(UnitType, usize)]) -> Wave {
        let mut w = Wave::of(army, 40.);
        w.put((22., 0.), false);
        w.decide(400);
        w.put((22., 0.), true);
        w
    }

    /// Those of the wave who are `unit`s.
    pub(super) fn all(&self, unit: UnitType) -> Vec<EntityId> {
        let mine = |u: &&UnitView| self.who.contains(&u.id) && u.unit_type == unit;
        self.t
            .view
            .units
            .iter()
            .filter(mine)
            .map(|u| u.id)
            .collect()
    }

    pub(super) fn decide(&mut self, now: u64) -> Vec<GameCommand> {
        self.t.decide_as(&raider(), now, &mut self.mind)
    }

    /// What it orders those who went at `now`, without going on from there.
    pub(super) fn orders(&self, now: u64) -> Vec<GameCommand> {
        let mut orders = self.t.decide_as(&raider(), now, &mut self.mind.clone());
        orders.retain(|order| match order {
            GameCommand::Move { entities, .. }
            | GameCommand::AttackMove { entities, .. }
            | GameCommand::Attack { entities, .. }
            | GameCommand::Stop { entities } => entities.iter().any(|id| self.who.contains(id)),
            _ => false,
        });
        orders
    }

    /// Put its soldiers at `at`, marching or standing.
    pub(super) fn put(&mut self, at: (f32, f32), moving: bool) {
        self.put_those(&self.who.clone(), at, moving);
    }

    pub(super) fn put_those(&mut self, who: &[EntityId], at: (f32, f32), moving: bool) {
        for u in self.t.view.units.iter_mut().filter(|u| who.contains(&u.id)) {
            (u.x, u.z, u.moving) = (at.0, at.1, moving);
            (u.engaged, u.in_range, u.target, u.attacking) = (false, false, None, None);
        }
    }

    /// Somebody of the rival's at `at`.
    pub(super) fn meet(&mut self, unit: UnitType, at: (f32, f32)) -> EntityId {
        let task = (unit == Citizen).then_some(Task::Idle);
        let id = self.t.unit(unit, task);
        let u = self.t.view.units.last_mut().unwrap();
        (u.owner, u.x, u.z) = (RIVAL, at.0, at.1);
        id
    }

    /// All of them fight `target`, or hack at it.
    pub(super) fn all_at(&mut self, target: EntityId) {
        for u in &mut self.t.view.units {
            if self.who.contains(&u.id) {
                (u.engaged, u.in_range, u.target, u.moving) = (true, true, Some(target), false);
            }
        }
    }
}

/// Whom `orders` send to attack `target`.
pub(super) fn sent_at(orders: &[GameCommand], target: EntityId) -> Vec<EntityId> {
    let one = |order: &GameCommand| match order {
        GameCommand::Attack {
            entities,
            target: at,
        } if *at == target => entities.clone(),
        _ => Vec::new(),
    };
    let mut who: Vec<_> = orders.iter().flat_map(one).collect();
    who.sort_unstable();
    who
}

/// Whom `orders` send marching past everyone to somewhere beyond `x`.
fn sent_on(orders: &[GameCommand], x: f32) -> Vec<EntityId> {
    let one = |order: &GameCommand| match order {
        GameCommand::Move {
            entities, target_x, ..
        } if *target_x > x => entities.clone(),
        _ => Vec::new(),
    };
    orders.iter().flat_map(one).collect()
}

#[test]
fn a_wave_runs_after_nobody_on_its_way_but_fights_soldiers_who_bar_it() {
    let mut w = Wave::of(&[(Infantry, 9)], 200.);
    assert_eq!(w.who.len(), 9);
    w.put((100., 0.), true);
    assert!(w.orders(1000).is_empty(), "it marches");
    // A scout close by, whom an attack-move goes for: they leave him be.
    let scout = w.meet(Scout, (106., 0.));
    w.all_at(scout);
    assert_eq!(sent_on(&w.orders(1000), 190.), w.who);
    // A horseman rides ahead of them the way they came.
    let rider = w.meet(Cavalry, (93.5, 0.));
    w.all_at(rider);
    assert_eq!(sent_on(&w.orders(1000), 190.), w.who);
    // Between them and the city they fight him, or at blows with them.
    let fight = |w: &mut Wave, foe: EntityId, x: f32| {
        let u = w.t.view.units.iter_mut().find(|u| u.id == foe).unwrap();
        (u.x, u.z) = (x, 0.);
        w.all_at(foe);
        assert!(w.orders(1000).is_empty(), "they are at it: {x}");
        w.put((100., 0.), true);
        assert_eq!(sent_at(&w.orders(1000), foe), w.who, "{x}");
    };
    for x in [108.5, 94.5] {
        fight(&mut w, rider, x);
    }
    // Whoever has stopped after a fight goes on.
    w.t.view.units.retain(|u| u.owner == ME);
    w.put((100., 0.), false);
    assert_eq!(sent_on(&w.orders(1000), 190.), w.who);
}

#[test]
fn a_wave_that_is_still_walking_is_not_late() {
    let mut w = Wave::of(&[(Infantry, 9)], 200.);
    let goes_home = |w: &Wave, now: u64| {
        let mut mind = w.mind.clone();
        w.t.decide_as(&raider(), now, &mut mind);
        !ron::to_string(&mind.campaign).unwrap().contains("city")
    };
    // Past what the way takes as the crow flies: it leads round a lake.
    w.put((90., 0.), true);
    assert!(!goes_home(&w, 4600));
    // But those who are stuck there aren't coming.
    w.put((90., 0.), false);
    assert!(goes_home(&w, 4600));
}

#[test]
fn whoever_hacks_at_a_field_leaves_it_for_the_guards_or_the_city() {
    let mut w = Wave::at_the_city(&[(Infantry, 9)]);
    let farm = w.t.building(BuildingType::Farm, (24., 0.), false);
    w.t.view.buildings.last_mut().unwrap().owner = RIVAL;
    // Nobody defends it: past the farm, for the town center.
    w.all_at(farm);
    assert_eq!(sent_at(&w.orders(420), w.city), w.who);
    // Of three guards two shoot at them, and one they can't see.
    let guards = [(27., 0.), (22., 4.), (22., 12.)].map(|at| w.meet(Archer, at));
    let orders = w.orders(420);
    let sent = guards.map(|guard| sent_at(&orders, guard));
    assert_eq!(sent.each_ref().map(Vec::len), [3, 3, 0], "{orders:?}");
    let city = sent_at(&orders, w.city);
    assert_eq!(city.len(), 3);
    // Doing as they were told they need no second order.
    let doing = [
        (&city, w.city),
        (&sent[0], guards[0]),
        (&sent[1], guards[1]),
    ];
    for (who, target) in doing {
        for u in w.t.view.units.iter_mut().filter(|u| who.contains(&u.id)) {
            (u.target, u.attacking) = (Some(target), Some(target));
        }
    }
    assert!(w.orders(420).is_empty());
}

#[test]
fn archers_fight_the_guards_and_those_on_foot_help_until_it_is_enough() {
    let mut w = Wave::at_the_city(&[(Infantry, 7), (Archer, 4)]);
    let (afoot, archers) = (w.all(Infantry), w.all(Archer));
    w.put((33., 0.), true);
    let guard = w.meet(Infantry, (36., 0.));
    // More archers than it takes: they are no good at taking a city.
    let orders = w.orders(420);
    assert!(archers.len() > 3);
    assert_eq!(sent_at(&orders, guard), archers);
    assert_eq!(sent_at(&orders, w.city), afoot);
    // Two archers, and they need one more.
    let away = |u: &UnitView| archers[2..].contains(&u.id);
    w.t.view.units.retain(|u| !away(u));
    let orders = w.orders(420);
    let fight = sent_at(&orders, guard);
    assert!(fight.len() == 3 && archers[..2].iter().all(|id| fight.contains(id)));
    assert_eq!(sent_at(&orders, w.city).len(), afoot.len() - 1);
}

#[test]
fn those_who_can_take_the_city_in_seconds_leave_its_guards_to_the_archers() {
    let mut w = Wave::at_the_city(&[(Infantry, 9), (Cavalry, 2), (Archer, 2)]);
    let (afoot, riders, archers) = (w.all(Infantry), w.all(Cavalry), w.all(Archer));
    let mut storm: Vec<_> = afoot.iter().chain(&riders).copied().collect();
    storm.sort_unstable();
    w.put((33., 0.), true);
    let guard = w.meet(Infantry, (36., 0.));
    let holds = |w: &mut Wave, health: u32| {
        let city = w.t.view.buildings.iter_mut().find(|b| b.id == w.city);
        city.unwrap().health = health;
    };
    // The town center stands for half a minute: they see to the guard first.
    let orders = w.orders(420);
    assert_eq!(sent_at(&orders, guard).len(), 4, "{orders:?}");
    // It is about to fall: only those who shoot stay with the guard.
    holds(&mut w, 25);
    let orders = w.orders(420);
    assert_eq!(sent_at(&orders, w.city), storm);
    assert_eq!(sent_at(&orders, guard), archers);
    // Whoever is at blows with him goes as well, and nobody is told twice.
    w.all_at(guard);
    assert_eq!(sent_at(&w.orders(420), w.city), storm);
    for u in w.t.view.units.iter_mut().filter(|u| storm.contains(&u.id)) {
        (u.target, u.attacking) = (Some(w.city), Some(w.city));
    }
    assert!(w.orders(420).is_empty());
    // Those who are still far off don't count: the others fight on.
    w.put_those(&afoot[3..], (10., 0.), true);
    w.put_those(&afoot[..3], (33., 0.), true);
    w.put_those(&riders, (33., 0.), true);
    assert!(!sent_at(&w.orders(420), guard).is_empty());
    assert!(afoot[..3].iter().any(|id| sent_at(&w.orders(420), guard).contains(id)));
}

#[test]
fn nobody_storms_a_city_with_a_wall_before_them() {
    let mut w = Wave::at_the_city(&[(Infantry, 9)]);
    let city = w.t.view.buildings.iter_mut().find(|b| b.id == w.city);
    city.unwrap().health = 25;
    // A wall right across the way.
    for z in -30..=30 {
        let wall = w.t.building(BuildingType::Wall, (24., z as f32), false);
        let piece = w.t.view.buildings.iter_mut().find(|b| b.id == wall);
        piece.unwrap().owner = RIVAL;
    }
    w.put((22., 0.), false);
    assert!(sent_at(&w.orders(420), w.city).is_empty());
}

#[test]
fn nobody_leaves_the_city_for_somebody_behind_them_who_cannot_reach_them() {
    let mut w = Wave::at_the_city(&[(Infantry, 9)]);
    let city = w.city;
    w.put((37., 0.), false);
    w.all_at(city);
    for u in w.t.view.units.iter_mut().filter(|u| w.who.contains(&u.id)) {
        u.attacking = Some(city);
    }
    // An archer shoots at them from as far off as he can.
    let guard = w.meet(Archer, (31.1, 0.));
    assert_eq!(sent_at(&w.orders(420), guard).len(), 3);
    w.t.view.units.last_mut().unwrap().x = 30.9;
    assert!(w.orders(420).is_empty());
}

#[test]
fn only_a_large_wave_sends_its_wounded_home() {
    let go_home = |soldiers: usize| {
        let mut w = Wave::at_the_city(&[(Infantry, soldiers)]);
        let guard = w.meet(Infantry, (25., 0.));
        w.all_at(guard);
        let hurt = w.who[0];
        let u = w.t.view.units.iter_mut().find(|u| u.id == hurt).unwrap();
        u.health = 35;
        let orders = w.orders(420);
        let home = |order: &GameCommand| match order {
            GameCommand::Move {
                entities, target_x, ..
            } => *target_x < 20. && *entities == [hurt],
            _ => false,
        };
        orders.iter().any(home)
    };
    assert_eq!([11, 13].map(go_home), [false, true]);
}

#[test]
fn whoever_has_halted_stays_and_whoever_was_left_behind_goes_on() {
    let mut w = Wave::of(&[(Infantry, 7), (Cavalry, 2)], 200.);
    let (riders, afoot) = (w.all(Cavalry), w.all(Infantry));
    // The horsemen are there first and wait.
    w.put_those(&afoot, (90., 0.), true);
    w.put_those(&riders, (166., 0.), false);
    assert!(w.orders(1000).is_empty());
    // Left behind on the way they go on.
    w.put_those(&riders, (120., 0.), false);
    assert_eq!(sent_on(&w.orders(1000), 190.), riders);
}

#[test]
fn horsemen_go_round_the_side_unless_those_on_foot_need_them() {
    // Six on foot and three horsemen, all there: the horsemen wait until
    // those on foot are at the city.
    let mut w = Wave::of(&[(Infantry, 6), (Cavalry, 3)], 200.);
    let (riders, afoot) = (w.all(Cavalry), w.all(Infantry));
    assert_eq!((riders.len(), afoot.len()), (3, 6));
    w.put((168., 0.), false);
    w.decide(2000);
    w.put_those(&afoot, (172., 0.), true);
    assert!(w.orders(2020).is_empty());
    // Two guards those on foot see to themselves. Three are too many for
    // them: everyone fights.
    let mut guards = [0., 1.].map(|z| w.meet(Archer, (175., z))).to_vec();
    assert!(w.orders(2020).is_empty());
    guards.push(w.meet(Archer, (175., 2.)));
    let orders = w.orders(2020);
    let mut fight: Vec<_> = guards.iter().flat_map(|g| sent_at(&orders, *g)).collect();
    fight.extend(sent_at(&orders, w.city));
    fight.sort_unstable();
    assert_eq!(fight, w.who, "{orders:?}");
    assert!(riders
        .iter()
        .all(|id| !sent_at(&orders, w.city).contains(id)));
}

#[test]
fn the_horsemen_come_at_once_to_a_city_that_is_about_to_fall() {
    let mut w = Wave::of(&[(Infantry, 6), (Cavalry, 3)], 200.);
    let afoot = w.all(Infantry);
    w.put((168., 0.), false);
    w.decide(2000);
    // Those on foot are nearly there, and the horsemen still wait.
    w.put_those(&afoot, (184., 0.), true);
    assert!(w.orders(2020).is_empty());
    let city = w.t.view.buildings.iter_mut().find(|b| b.id == w.city);
    city.unwrap().health = 20;
    assert_eq!(sent_at(&w.orders(2020), w.city), w.who);
}

#[test]
fn horsemen_hunt_citizens_but_not_a_soldier_who_rides_off() {
    let mut w = Wave::at_the_city(&[(Cavalry, 6)]);
    w.put((36., 0.), false);
    let citizen = w.meet(Citizen, (30., 6.));
    w.all_at(citizen);
    assert!(w.orders(440).is_empty());
    let rider = w.meet(Cavalry, (29., 0.));
    w.all_at(rider);
    assert_eq!(sent_at(&w.orders(440), w.city), w.who);
}

/// A map with a strait that a soldier sees across: two spots on either side
/// of it, on different lands.
fn strait() -> (GameMap, (f32, f32), (f32, f32)) {
    for seed in 1..40 {
        let map = GameMap::generate_for_players(MapKind::Islands, seed, 64, 2);
        let (regions, half) = (map.land_regions(), map.half());
        for x in -half..half - 8 {
            for z in -half..half {
                let at = |dx: i32| ((x + dx) as f32, z as f32);
                let (here, there) = (regions.at(at(0).0, at(0).1), regions.at(at(8).0, at(8).1));
                if here.is_some() && there.is_some() && here != there {
                    return (map, at(0), at(8));
                }
            }
        }
    }
    panic!("no two islands near each other");
}

#[test]
fn nobody_goes_for_a_guard_across_the_water() {
    let mut w = Wave::at_the_city(&[(Infantry, 9)]);
    let (map, here, there) = strait();
    w.t.map = map;
    // Their city is over there, and the wave on the shore on this side, with
    // a port to cross from.
    w.t.building(BuildingType::Dockyard, here, false);
    let city = w.t.view.buildings.iter_mut().find(|b| b.id == w.city);
    let city = city.unwrap();
    (city.x, city.z) = there;
    w.put(here, true);
    let guard = w.meet(Archer, there);
    let orders = w.orders(420);
    assert!(sent_at(&orders, guard).is_empty(), "{orders:?}");
}
