//! Its warships: how many it keeps, whom they meet or leave alone, what they
//! go for, and what its boats and its army do meanwhile.
use super::super::fleet::*;
use super::intel::with_one_change;
use super::*;

const RIVAL: PlayerId = PlayerId(1);
const SECOND: u64 = 20;
const MINUTE: u64 = 60 * SECOND;

type Point = (f32, f32);

fn apart(a: Point, b: Point) -> f32 {
    shared::distance(a.0, a.1, b.0, b.1)
}

fn hard() -> AiProfile {
    AiProfile {
        strategy: Strategy::Merchant,
        ..AiProfile::for_difficulty(AiDifficulty::Hard)
    }
}

/// Its town and its dockyard on one island, a rival's town on the other.
struct Strait {
    t: Table,
    home: Point,
    there: Point,
    mind: Mind,
    now: u64,
}

impl Strait {
    fn new() -> Self {
        let mut t = Table::new();
        t.map = GameMap::generate_for_players(MapKind::Islands, 7, 128, 2);
        let (home, there) = (t.map.starts()[1], t.map.starts()[0]);
        t.territory = Territory::compute(
            t.map.half(),
            &[
                Claim::new(1, ME, home.0, home.1),
                Claim::new(2, RIVAL, there.0, there.1),
            ],
        );
        t.view.nodes.clear();
        (t.view.buildings[0].x, t.view.buildings[0].z) = home;
        t.state.population_cap = 200;
        let mut strait = Self {
            t,
            home,
            there,
            mind: fresh(),
            now: MINUTE,
        };
        strait.builds(BuildingType::TownCenter, there, RIVAL);
        strait.builds(BuildingType::Barracks, home, ME);
        strait.dockyard(home, ME);
        strait
    }

    fn builds(&mut self, kind: BuildingType, at: Point, owner: PlayerId) -> EntityId {
        let id = self.t.building(kind, at, false);
        self.t.view.buildings.last_mut().unwrap().owner = owner;
        id
    }

    /// A dockyard on the shore of the island `on` is on, facing the other.
    fn dockyard(&mut self, on: Point, owner: PlayerId) -> EntityId {
        let site = self.toward_the_other(on, |map, p| {
            shared::coast_side(map, 3, p.0, p.1).is_some() && map.is_land(p.0, p.1)
        });
        self.builds(BuildingType::Dockyard, site, owner)
    }

    /// The first place on the straight way from `on` to the other town that
    /// is as asked.
    fn toward_the_other(&self, on: Point, asked: impl Fn(&GameMap, Point) -> bool) -> Point {
        let to = if on == self.home {
            self.there
        } else {
            self.home
        };
        let far = apart(on, to);
        (0..far as i32)
            .map(|step| step as f32 / far)
            .map(|f| (on.0 + (to.0 - on.0) * f, on.1 + (to.1 - on.1) * f))
            .map(|p| (p.0.round(), p.1.round()))
            .find(|&p| asked(&self.t.map, p))
            .expect("such a place")
    }

    /// `out` tiles out on the water from the shore of `on`.
    fn off(&self, on: Point, out: f32) -> Point {
        let shore = self.toward_the_other(on, |map, p| !map.is_land(p.0, p.1));
        let to = if on == self.home {
            self.there
        } else {
            self.home
        };
        let far = apart(shore, to);
        (
            (shore.0 + (to.0 - shore.0) * out / far).round(),
            (shore.1 + (to.1 - shore.1) * out / far).round(),
        )
    }

    fn unit(&mut self, kind: UnitType, owner: PlayerId, at: Point) -> EntityId {
        let id = self.t.unit(kind, None);
        let hp = self.t.data.unit_defs.for_type(kind).unwrap().hp;
        let unit = self.t.view.units.last_mut().unwrap();
        (unit.owner, unit.x, unit.z, unit.hit_points) = (owner, at.0, at.1, hp);
        id
    }

    fn ships(&mut self, count: usize, owner: PlayerId, at: Point) -> Vec<EntityId> {
        (0..count)
            .map(|_| self.unit(UnitType::Warship, owner, at))
            .collect()
    }

    /// A farm with everyone at work there who can be sent to build.
    fn farmed(&mut self) {
        let home = self.home;
        let farm = self.builds(BuildingType::Farm, (home.0 - 6., home.1), ME);
        for slot in 0..3 {
            self.t.worker(farm, slot);
        }
    }

    fn army(&mut self, count: usize) -> Vec<EntityId> {
        let home = self.home;
        (0..count)
            .map(|_| self.unit(UnitType::Infantry, ME, home))
            .collect()
    }

    fn unit_mut(&mut self, id: EntityId) -> &mut UnitView {
        let mut units = self.t.view.units.iter_mut();
        units.find(|u| u.id == id).expect("somebody")
    }

    fn put(&mut self, ids: &[EntityId], at: Point) {
        for &id in ids {
            let unit = self.unit_mut(id);
            (unit.x, unit.z) = at;
        }
    }

    /// Out of sight, but it knows where they were just now.
    fn lose_sight_of(&mut self, ids: &[EntityId]) {
        let now = self.now;
        let units = std::mem::take(&mut self.t.view.units);
        let (gone, seen): (Vec<_>, Vec<_>) = units.into_iter().partition(|u| ids.contains(&u.id));
        self.t.view.units = seen;
        let remembered = gone.iter().map(|u| Sighting::of(u, now));
        self.t.view.remembered.extend(remembered);
    }

    /// Its decision, a second after the last.
    fn decides(&mut self) -> Vec<GameCommand> {
        self.decides_as(&hard())
    }

    fn decides_as(&mut self, profile: &AiProfile) -> Vec<GameCommand> {
        self.now += SECOND;
        let cmds = self.t.decide_as(profile, self.now, &mut self.mind);
        // Nobody tells a ship two things at once.
        for ship in self.t.view.units.iter().filter(|u| is_ship(u.unit_type)) {
            let orders = cmds.iter().filter(|cmd| match cmd {
                GameCommand::Move { entities, .. } | GameCommand::Attack { entities, .. } => {
                    entities.contains(&ship.id)
                }
                _ => false,
            });
            assert!(orders.count() <= 1, "{:?} in {cmds:?}", ship.id);
        }
        cmds
    }

    /// The warships it orders one after another, as it can pay for any
    /// number, until it has enough.
    fn builds_up(&mut self, profile: &AiProfile) -> Vec<UnitType> {
        // Nothing that costs food, so ships are all it can have.
        self.t.state.resources = ResourceBundle::new(0, 9_000, 0);
        self.t.state.resources.set(ResourceType::Gold, 9_000);
        let port = self.off(self.home, 3.);
        let mut built = vec![];
        while built.len() < 40 {
            let cmds = self.t.decide_as(profile, self.now, &mut fresh());
            let ships = [UnitType::Warship, UnitType::HeavyWarship];
            let Some(ship) = ships.into_iter().find(|&unit| trains(&cmds, unit)) else {
                break;
            };
            self.unit(ship, ME, port);
            built.push(ship);
        }
        built
    }
}

/// Where `who` is told to go without a fight.
fn sent(cmds: &[GameCommand], who: EntityId) -> Option<Point> {
    cmds.iter().rev().find_map(|cmd| match cmd {
        GameCommand::Move {
            entities,
            target_x,
            target_z,
            ..
        } if entities.contains(&who) => Some((*target_x, *target_z)),
        _ => None,
    })
}

/// What `who` is told to strike.
fn strikes(cmds: &[GameCommand], who: EntityId) -> Option<EntityId> {
    cmds.iter().rev().find_map(|cmd| match cmd {
        GameCommand::Attack { entities, target } if entities.contains(&who) => Some(*target),
        _ => None,
    })
}

/// Whether anybody of `who` is told to go somewhere or to strike.
fn told(cmds: &[GameCommand], who: &[EntityId]) -> bool {
    let told = |id: &EntityId| sent(cmds, *id).is_some() || strikes(cmds, *id).is_some();
    who.iter().any(told)
}

#[test]
fn it_keeps_a_share_of_its_army_at_sea_while_its_rivals_are_over_it() {
    let mut s = Strait::new();
    s.army(34);
    // 15 of a hundred places at sea to 85 ashore: six, for 34 soldiers.
    assert_eq!(s.builds_up(&hard()), [UnitType::Warship; 3]);
    // An admiral has more.
    let mut s = Strait::new();
    s.army(34);
    s.t.state.ruler = Some(shared::Ruler {
        empire: shared::EmpireId("koreans".into()),
        leader: shared::LeaderId("yi_sun_sin".into()),
    });
    assert!(s.builds_up(&hard()).len() > 4);
    // Whoever keeps none builds none beyond the old escort.
    let mut s = Strait::new();
    s.army(34);
    let none = AiProfile {
        warships: 0,
        ..hard()
    };
    assert!(s.builds_up(&none).len() <= 1);
}

#[test]
fn it_outbuilds_a_fleet_it_has_seen_if_it_can_have_that_many() {
    // Of 34 soldiers' places it may put 22 more at sea: eleven warships,
    // which beat nine. Against ten they could only hide.
    for (theirs, wants) in [(3, 4), (6, 7), (9, 11), (10, 0), (20, 0)] {
        let mut s = Strait::new();
        s.army(34);
        let at = s.off(s.there, 2.);
        let seen = s.ships(theirs, RIVAL, at);
        assert_eq!(s.builds_up(&hard()), vec![UnitType::Warship; wants]);
        // It still knows of them once they are out of sight.
        let mut s = Strait::new();
        s.army(34);
        s.ships(theirs, RIVAL, at);
        s.lose_sight_of(&seen);
        assert_eq!(s.builds_up(&hard()).len(), wants);
    }
    // It tells a better ship from a plain one, and remembers which it was.
    for sees in [true, false] {
        let mut s = Strait::new();
        s.army(34);
        let at = s.off(s.there, 2.);
        let seen = s.ships(3, RIVAL, at);
        let better = s.t.data.unit_defs.for_tier(UnitType::Warship, 3).unwrap();
        let hp = better.hp;
        for &ship in &seen {
            let unit = s.unit_mut(ship);
            (unit.tier, unit.hit_points) = (3, hp);
        }
        if !sees {
            s.lose_sight_of(&seen);
        }
        assert!(s.builds_up(&hard()).len() > 4, "{sees}");
    }
}

#[test]
fn where_nobody_lives_over_the_sea_it_builds_ships_only_against_a_rivals() {
    let mut s = Strait::new();
    s.army(34);
    let home = s.home;
    s.t.view.buildings[1].x = home.0 + 12.;
    s.t.view.buildings[1].z = home.1;
    assert!(s.builds_up(&hard()).is_empty());
    let at = s.off(home, 12.);
    s.ships(1, RIVAL, at);
    assert_eq!(s.builds_up(&hard()).len(), 2);
}

#[test]
fn a_heavy_one_joins_them_once_it_knows_a_rivals_dockyard() {
    let mut s = Strait::new();
    s.army(34);
    s.dockyard(s.there, RIVAL);
    let built = s.builds_up(&hard());
    assert_eq!(built, [UnitType::Warship, UnitType::HeavyWarship]);
    // A few to a large fleet: the second once there are more than ten places
    // at sea.
    let mut s = Strait::new();
    s.army(100);
    s.dockyard(s.there, RIVAL);
    let built = s.builds_up(&hard());
    let heavy = |unit: &UnitType| *unit == UnitType::HeavyWarship;
    let heavies: Vec<bool> = built.iter().map(heavy).collect();
    assert_eq!(heavies, [false, true, false, false, false, true, false]);
    // But not while there is a fleet to beat.
    let mut s = Strait::new();
    s.army(34);
    s.dockyard(s.there, RIVAL);
    let at = s.off(s.there, 2.);
    s.ships(3, RIVAL, at);
    assert_eq!(s.builds_up(&hard()), [UnitType::Warship; 4]);
}

#[test]
fn with_a_fleet_off_its_dockyard_it_saves_up_for_enough_to_beat_it() {
    let mut s = Strait::new();
    s.army(34);
    let port = s.off(s.home, 3.);
    s.ships(3, RIVAL, port);
    s.t.state.storage = ResourceBundle::splat(2_000);
    let price = s.t.data.unit_defs.for_type(UnitType::Warship).unwrap().cost;
    // One after another, three would be sunk as they came out.
    for _ in 0..3 {
        s.t.state.resources.add(&price);
        let cmds = s.t.decide_as(&hard(), s.now, &mut s.mind);
        assert!(!trains(&cmds, UnitType::Warship));
    }
    assert_eq!(s.mind.saving.gold, 4 * price.gold);
    s.t.state.resources.add(&price);
    let cmds = s.t.decide_as(&hard(), s.now, &mut s.mind);
    assert!(trains(&cmds, UnitType::Warship));
}

#[test]
fn with_no_gold_coming_in_it_sees_to_that_before_it_saves_for_ships() {
    let outbuilt = || {
        let mut s = Strait::new();
        s.army(34);
        let port = s.off(s.home, 3.);
        s.ships(3, RIVAL, port);
        in_age(&mut s.t, "classical_age");
        s.t.state.storage = ResourceBundle::splat(2_000);
        s
    };
    // The wood for its ships would be spoken for, and they cost gold too: a
    // market first.
    let mut s = outbuilt();
    s.farmed();
    s.t.resources(0, 220, 120);
    let cmds = s.decides();
    let market = |cmd: &GameCommand| {
        matches!(
            cmd,
            GameCommand::Build {
                building_type: BuildingType::Market,
                ..
            }
        )
    };
    assert!(cmds.iter().any(market), "{cmds:?}");
    // With one, it sells down to its last lot for them, and saves the wood.
    let mut s = outbuilt();
    let home = s.home;
    s.builds(BuildingType::Market, (home.0 + 6., home.1), ME);
    s.t.resources(0, 220, 150);
    let sells = |cmds: &[GameCommand]| -> Vec<ResourceType> {
        let sold = cmds.iter().filter_map(|cmd| match cmd {
            GameCommand::Exchange {
                resource,
                deal: shared::Deal::Sell,
                ..
            } => Some(*resource),
            _ => None,
        });
        sold.collect()
    };
    let price = s.t.data.unit_defs.for_type(UnitType::Warship).unwrap().cost;
    s.decides();
    assert!(s.mind.saving.wood >= 4 * price.wood);
    assert_eq!(sells(&s.decides()), [ResourceType::Stone]);
    // Not once it has the gold for them, even if it could do with more for
    // its soldiers.
    s.t.state.resources.set(ResourceType::Gold, 4 * price.gold);
    assert!(sells(&s.decides()).is_empty());
    in_age(&mut s.t, "gunpowder_age");
    assert!(sells(&s.decides()).is_empty());
}

#[test]
fn it_wants_gold_for_the_ships_it_lacks() {
    // Its boats bring that in, before anything else it buys costs any.
    let fishes = |warships: u32| {
        let mut s = Strait::new();
        s.army(34);
        let fish = s.off(s.home, 6.);
        s.t.node(ResourceType::Food, fish.0, fish.1);
        s.t.resources(0, 60, 0);
        let profile = AiProfile { warships, ..hard() };
        trains(&s.decides_as(&profile), UnitType::FishingBoat)
    };
    assert!(fishes(12));
    assert!(!fishes(0));
}

#[test]
fn a_ship_counts_for_the_places_it_takes_when_it_picks_an_upgrade() {
    // Every first upgrade costs the same: one for six soldiers, or for four
    // ships that take eight places.
    for (warships, upgrade) in [(12, "galley_2"), (0, "infantry_2")] {
        let mut s = Strait::new();
        s.army(6);
        let port = port(&s);
        s.ships(4, ME, port);
        in_age(&mut s.t, "medieval_age");
        s.t.state.resources = ResourceBundle::splat(1000);
        s.t.state.storage = ResourceBundle::splat(1000);
        let profile = AiProfile { warships, ..hard() };
        let commands = turn_orders_as(&s.t, &profile, |turn| {
            turn.upgrade_its_soldiers();
        });
        assert_eq!(researches(&commands), [upgrade]);
    }
}

/// Its harbour, off the dockyard.
fn port(s: &Strait) -> Point {
    s.off(s.home, 3.)
}

/// A stretch of open water in the strait's sea `from` as far away as asked.
fn water(s: &Strait, asked: impl Fn(Point) -> bool) -> Point {
    let waters = Waters::of(&s.t.map);
    let half = s.t.map.half() - 2;
    (-half..=half)
        .flat_map(|z| (-half..=half).map(move |x| (x as f32, z as f32)))
        .filter(|&p| waters.join(port(s), p))
        .find(|&p| asked(p))
        .expect("such water")
}

#[test]
fn boats_make_for_home_when_a_rivals_ship_comes_near() {
    let mut s = Strait::new();
    let home = port(&s);
    let foe_at = water(&s, |p| (26. ..30.).contains(&apart(p, home)));
    let fish_at = water(&s, |p| {
        (6. ..9.).contains(&apart(p, foe_at)) && apart(p, home) > 18.
    });
    let boat = s.unit(UnitType::FishingBoat, ME, fish_at);
    s.unit_mut(boat).fishing = true;
    assert!(!told(&s.decides(), &[boat]));
    let foes = s.ships(1, RIVAL, foe_at);
    let cmds = s.decides();
    assert!(apart(sent(&cmds, boat).expect("called in"), home) < 8.);
    // Once is enough.
    let unit = s.unit_mut(boat);
    (unit.fishing, unit.moving) = (false, true);
    assert!(!told(&s.decides(), &[boat]));
    // The one it was told of is as good as there for a minute more.
    let unit = s.unit_mut(boat);
    (unit.fishing, unit.moving) = (true, false);
    s.lose_sight_of(&foes);
    assert!(told(&s.decides(), &[boat]));
    s.now += MINUTE;
    assert!(!told(&s.decides(), &[boat]));
}

#[test]
fn boats_flee_the_other_way_from_ships_off_their_own_dockyard() {
    let mut s = Strait::new();
    let home = port(&s);
    let boat_at = water(&s, |p| (6. ..9.).contains(&apart(p, home)));
    let boat = s.unit(UnitType::FishingBoat, ME, boat_at);
    s.unit_mut(boat).fishing = true;
    s.ships(1, RIVAL, home);
    let to = sent(&s.decides(), boat).expect("sent off");
    assert!(apart(to, home) > apart(boat_at, home) + 4.);
    // With enough of its own ships by, it fishes on.
    s.ships(2, ME, home);
    assert!(!told(&s.decides(), &[boat]));
}

#[test]
fn no_boat_goes_where_a_rivals_ships_were_a_minute_ago() {
    let mut s = Strait::new();
    let home = port(&s);
    let fish = s.off(s.home, 6.);
    s.t.node(ResourceType::Food, fish.0, fish.1);
    let boat = s.unit(UnitType::FishingBoat, ME, home);
    let sails = |s: &mut Strait| {
        let cmds = s.decides();
        cmds.iter()
            .any(|cmd| matches!(cmd, GameCommand::Fish { boats, .. } if boats == &[boat]))
    };
    assert!(sails(&mut s));
    let foe_at = water(&s, |p| (12. ..15.).contains(&apart(p, fish)));
    let foes = s.ships(1, RIVAL, foe_at);
    s.lose_sight_of(&foes);
    assert!(!sails(&mut s));
    s.now += MINUTE;
    assert!(sails(&mut s));
}

#[test]
fn no_boat_is_built_or_sent_out_with_a_rivals_ships_off_the_port() {
    let fishes = |foe: bool| {
        let mut s = Strait::new();
        s.army(34);
        let home = port(&s);
        let foe_at = water(&s, |p| (9. ..11.).contains(&apart(p, home)));
        let town = s.home;
        let fish = water(&s, |p| apart(p, foe_at) > 18. && apart(p, town) < 28.);
        s.t.node(ResourceType::Food, fish.0, fish.1);
        if foe {
            s.ships(3, RIVAL, foe_at);
        }
        s.t.resources(0, 60, 0);
        let builds = trains(&s.decides(), UnitType::FishingBoat);
        let boat = s.unit(UnitType::FishingBoat, ME, home);
        let cmds = s.decides();
        let sails =
            |cmd: &GameCommand| matches!(cmd, GameCommand::Fish { boats, .. } if boats == &[boat]);
        (builds, cmds.iter().any(sails))
    };
    assert_eq!(fishes(false), (true, true));
    assert_eq!(fishes(true), (false, false));
}

#[test]
fn no_dockyard_goes_up_under_the_guns_of_a_rivals_ships() {
    let lays = |foe: bool| {
        let mut s = Strait::new();
        s.army(12);
        s.t.view
            .buildings
            .retain(|b| b.building_type != BuildingType::Dockyard);
        let home = s.home;
        s.now = 7 * MINUTE;
        s.farmed();
        s.t.resources(0, 400, 200);
        if foe {
            let at = s.off(home, 4.);
            s.ships(1, RIVAL, at);
        }
        let cmds = s.decides();
        cmds.iter().find_map(|cmd| match cmd {
            GameCommand::Build {
                building_type: BuildingType::Dockyard,
                grid_x,
                grid_z,
                ..
            } => Some(grid_position(*grid_x, *grid_z)),
            _ => None,
        })
    };
    let site = lays(false).expect("a dockyard");
    let other = lays(true);
    let s = Strait::new();
    let foe = s.off(s.home, 4.);
    assert!(apart(site, foe) <= 16. || other == Some(site));
    assert!(other.is_none_or(|site| apart(site, foe) > 16.));
}

/// Its ships and a rival's, who are at one of its boats `far` from port.
fn raided(ours: usize, theirs: usize) -> (Strait, Vec<EntityId>, Vec<EntityId>) {
    let mut s = Strait::new();
    let home = port(&s);
    let at = water(&s, |p| (22. ..26.).contains(&apart(p, home)));
    s.unit(UnitType::FishingBoat, ME, at);
    let own = s.ships(ours, ME, home);
    let foes = s.ships(theirs, RIVAL, at);
    (s, own, foes)
}

#[test]
fn enough_ships_meet_a_raid_and_all_strike_the_same_one() {
    let (mut s, own, foes) = raided(4, 3);
    let cmds = s.decides();
    let at = strikes(&cmds, own[0]).expect("to battle");
    assert!(foes.contains(&at));
    assert!(own.iter().all(|&ship| strikes(&cmds, ship) == Some(at)));
    // Those who are at it are left to it, and the others stay with it even
    // with another one nearer.
    let battle = s.t.view.units.iter().find(|u| u.id == at).unwrap().point();
    s.put(&own, battle);
    let aside = water(&s, |p| (3. ..6.).contains(&apart(p, battle)));
    s.put(&[at], aside);
    for &ship in &own[1..] {
        s.unit_mut(ship).attacking = Some(at);
    }
    let cmds = s.decides();
    assert_eq!(strikes(&cmds, own[0]), Some(at));
    assert!(!told(&cmds, &own[1..]));
}

#[test]
fn too_few_ships_leave_a_raid_alone_and_wait_for_more() {
    let (mut s, own, _) = raided(3, 3);
    let cmds = s.decides();
    assert!(own.iter().all(|&ship| strikes(&cmds, ship).is_none()));
    // Nor do they pick a fight of their own.
    assert!(!cmds.iter().any(|cmd| matches!(
        cmd,
        GameCommand::SetStance {
            stance: shared::Stance::Aggressive,
            ..
        }
    )));
    let home = port(&s);
    let more = s.ships(1, ME, home);
    let cmds = s.decides();
    assert!(strikes(&cmds, own[0]).is_some());
    assert!(strikes(&cmds, more[0]).is_some());
}

#[test]
fn they_come_for_a_boat_a_dockyard_a_town_and_whoever_rows() {
    let comes = |what: &str| {
        let mut s = Strait::new();
        let home = port(&s);
        let own = s.ships(4, ME, home);
        let raid = water(&s, |p| (45. ..50.).contains(&apart(p, home)));
        let land = s.home;
        match what {
            "a boat" => drop(s.unit(UnitType::FishingBoat, ME, raid)),
            "a soldier rowing" => drop(s.unit(UnitType::Infantry, ME, raid)),
            "a dockyard" => drop(s.builds(BuildingType::Dockyard, raid, ME)),
            "a town" => drop(s.builds(BuildingType::TownCenter, raid, ME)),
            "a farm" => drop(s.builds(BuildingType::Farm, raid, ME)),
            _ => drop(s.unit(UnitType::Infantry, ME, land)),
        }
        // Theirs is a stronger fleet out of sight, so they go for nothing
        // else.
        let foe = s.ships(1, RIVAL, raid);
        let away = water(&s, |p| apart(p, home) > 60. && apart(p, raid) > 40.);
        let rest = s.ships(4, RIVAL, away);
        s.lose_sight_of(&rest);
        strikes(&s.decides(), own[0]) == Some(foe[0])
    };
    for what in ["a boat", "a soldier rowing", "a dockyard", "a town"] {
        assert!(comes(what), "{what}");
    }
    for what in ["a farm", "a soldier at home"] {
        assert!(!comes(what), "{what}");
    }
}

#[test]
fn they_do_not_come_back_from_far_away_for_a_raid() {
    // The first with 110 tiles to sail, the second with 180.
    for (far, meets) in [(100. ..120., true), (170. ..190., false)] {
        let mut s = Strait::new();
        let waters = Waters::of(&s.t.map);
        let at = water(&s, |p| apart(p, port(&s)) > 60.);
        let voyage = waters.voyage(at);
        let raid = water(&s, |p| voyage.to(p).is_some_and(|to| far.contains(&to)));
        // Enough to beat them, not to go after them wherever they are.
        let own = s.ships(6, ME, at);
        s.unit(UnitType::FishingBoat, ME, raid);
        s.ships(5, RIVAL, raid);
        assert_eq!(strikes(&s.decides(), own[0]).is_some(), meets, "{far:?}");
    }
}

#[test]
fn they_gather_before_they_meet_a_raid() {
    let (mut s, own, foes) = raided(4, 3);
    let home = port(&s);
    let raid =
        s.t.view
            .units
            .iter()
            .find(|u| u.id == foes[0])
            .unwrap()
            .point();
    let away = water(&s, |p| apart(p, home) > 30. && apart(p, raid) > 30.);
    s.put(&own[2..], away);
    let cmds = s.decides();
    assert!(own.iter().all(|&ship| strikes(&cmds, ship).is_none()));
}

#[test]
fn a_fight_that_turns_is_broken_off() {
    let (mut s, own, foes) = raided(4, 3);
    s.decides();
    let battle =
        s.t.view
            .units
            .iter()
            .find(|u| u.id == foes[0])
            .unwrap()
            .point();
    s.put(&own, battle);
    for &ship in &own {
        let unit = s.unit_mut(ship);
        (unit.in_range, unit.engaged, unit.attacking) = (true, true, Some(foes[0]));
    }
    // Two go down: two against three is worth less than half.
    s.t.view.units.retain(|u| !own[2..].contains(&u.id));
    let cmds = s.decides();
    let home = port(&s);
    for &ship in &own[..2] {
        assert!(apart(sent(&cmds, ship).expect("called off"), home) < 8.);
    }
}

/// The hit points to give each of its ships so that together they are worth
/// `times` as much as as many whole ones.
fn wear(s: &mut Strait, ships: &[EntityId], times: f32) {
    for &ship in ships {
        let unit = s.unit_mut(ship);
        unit.hit_points = (300. * times).round() as u32;
    }
}

#[test]
fn once_made_up_its_mind_it_does_not_change_it_over_a_trifle() {
    // Four against three are worth 1.8 times as much while they are whole.
    let odds = |times: f32| times * 9. / 16.;
    let home = port(&Strait::new());
    let meet = |s: &mut Strait, own: &[EntityId]| -> Option<bool> {
        let cmds = s.decides();
        let runs = sent(&cmds, own[0]).is_some_and(|to| apart(to, home) < 8.);
        let fights = strikes(&cmds, own[0]).is_some();
        (runs || fights).then_some(fights)
    };
    let out = |s: &Strait| water(s, |p| (30. ..34.).contains(&apart(p, home)));
    let near = |s: &Strait, at: Point| {
        water(s, |p| {
            (11. ..13.).contains(&apart(p, at)) && apart(p, home) > 30.
        })
    };
    let at_sea = |times: f32| {
        let mut s = Strait::new();
        let at = out(&s);
        let own = s.ships(4, ME, at);
        wear(&mut s, &own, odds(times));
        let foe_at = near(&s, at);
        s.ships(3, RIVAL, foe_at);
        (s, own)
    };
    // At first it takes a clear edge.
    let (mut s, own) = at_sea(1.1);
    assert_eq!(meet(&mut s, &own), Some(false));
    let (mut s, own) = at_sea(1.3);
    assert_eq!(meet(&mut s, &own), Some(true));
    // On the way there less will do, though not less than theirs.
    wear(&mut s, &own, odds(1.05));
    assert_eq!(meet(&mut s, &own), Some(true));
    wear(&mut s, &own, odds(0.9));
    assert_eq!(meet(&mut s, &own), Some(false));
    // On the way home a clear edge won't do any more.
    wear(&mut s, &own, odds(1.5));
    assert_ne!(meet(&mut s, &own), Some(true));
    wear(&mut s, &own, odds(1.75));
    assert_eq!(meet(&mut s, &own), Some(true));
}

#[test]
fn whoever_runs_from_a_fleet_runs_until_it_is_home() {
    let mut s = Strait::new();
    let home = port(&s);
    let at = water(&s, |p| (40. ..44.).contains(&apart(p, home)));
    let own = s.ships(2, ME, at);
    let foe_at = water(&s, |p| {
        (11. ..13.).contains(&apart(p, at)) && apart(p, home) > 44.
    });
    let foes = s.ships(3, RIVAL, foe_at);
    let cmds = s.decides();
    assert!(apart(sent(&cmds, own[0]).expect("home"), home) < 8.);
    // Out of their sight, with a boat to be had on the way.
    s.lose_sight_of(&foes);
    let half_way = water(&s, |p| {
        (20. ..22.).contains(&apart(p, home)) && apart(p, foe_at) > 20.
    });
    s.put(&own, half_way);
    for &ship in &own {
        s.unit_mut(ship).moving = true;
    }
    s.unit(UnitType::FishingBoat, RIVAL, half_way);
    assert!(!told(&s.decides(), &own));
    // Once there they may go out again for it.
    s.put(&own, home);
    for &ship in &own {
        s.unit_mut(ship).moving = false;
    }
    assert!(strikes(&s.decides(), own[0]).is_some());
}

#[test]
fn a_new_ship_waits_in_port_for_others_before_it_follows_the_fleet_far() {
    let follows = |waiting: usize, foes: usize, far: std::ops::Range<f32>| {
        let mut s = Strait::new();
        let home = port(&s);
        let at = water(&s, |p| far.contains(&apart(p, home)));
        s.ships(6, ME, at);
        let new = s.ships(waiting, ME, home);
        let away = water(&s, |p| apart(p, home) > 60. && apart(p, at) > 40.);
        let foes = s.ships(foes, RIVAL, away);
        s.lose_sight_of(&foes);
        let cmds = s.decides();
        let to = sent(&cmds, new[0]);
        to.is_some_and(|to| apart(to, at) <= apart(home, at) / 2.)
    };
    assert!(!follows(1, 2, 40. ..44.));
    assert!(follows(3, 2, 40. ..44.));
    // A short way, or with nobody about, it goes at once.
    assert!(follows(1, 2, 20. ..24.));
    assert!(follows(1, 0, 40. ..44.));
}

#[test]
fn a_ship_that_follows_the_fleet_goes_where_that_is_going() {
    let mut s = Strait::new();
    let home = port(&s);
    // Nothing to be seen anywhere, so they set out for a look at a rival's
    // shore.
    let own = s.ships(3, ME, home);
    let to = sent(&s.decides(), own[0]).expect("off to look");
    let under_way = water(&s, |p| (40. ..44.).contains(&apart(p, home)));
    s.put(&own, under_way);
    for &ship in &own {
        s.unit_mut(ship).moving = true;
    }
    let new = s.ships(1, ME, home);
    assert_eq!(sent(&s.decides(), new[0]), Some(to));
}

#[test]
fn ships_on_their_own_meet_what_they_can_and_run_from_the_rest() {
    let alone = |own: usize, theirs: usize| {
        let mut s = Strait::new();
        let home = port(&s);
        let away = water(&s, |p| apart(p, home) > 50.);
        s.ships(6, ME, away);
        let own = s.ships(own, ME, home);
        let foe_at = water(&s, |p| (9. ..11.).contains(&apart(p, home)));
        s.ships(theirs, RIVAL, foe_at);
        let cmds = s.decides();
        let runs = sent(&cmds, own[0]).is_some_and(|to| apart(to, foe_at) > 16.);
        (runs, strikes(&cmds, own[0]).is_some())
    };
    assert_eq!(alone(1, 3), (true, false));
    assert_eq!(alone(2, 1), (false, true));
}

#[test]
fn a_ship_shot_to_pieces_goes_home_to_mend_and_comes_back_whole() {
    let mut s = Strait::new();
    let home = port(&s);
    let out = water(&s, |p| (24. ..28.).contains(&apart(p, home)));
    let own = s.ships(3, ME, out);
    let boat = s.unit(UnitType::FishingBoat, RIVAL, out);
    // It mends once it has less than a third of its health left, until it
    // has nearly all of it back.
    for (health, mends) in [(35, false), (30, true), (60, true), (84, true), (85, false)] {
        let unit = s.unit_mut(own[0]);
        (unit.health, unit.hit_points) = (health, 3 * health);
        let cmds = s.decides();
        assert_eq!(strikes(&cmds, own[1]), Some(boat), "{health}");
        assert_eq!(strikes(&cmds, own[0]).is_none(), mends, "{health}");
        let goes = sent(&cmds, own[0]).is_some_and(|to| apart(to, home) < 8.);
        assert_eq!(goes, mends, "{health}");
    }
}

#[test]
fn with_a_rivals_ships_off_its_port_the_hurt_ones_fight_on() {
    for (foe, fights) in [(false, false), (true, true)] {
        let mut s = Strait::new();
        let home = port(&s);
        let out = water(&s, |p| (40. ..44.).contains(&apart(p, home)));
        let own = s.ships(4, ME, out);
        let unit = s.unit_mut(own[0]);
        (unit.health, unit.hit_points) = (25, 75);
        let at = if foe { home } else { out };
        s.ships(1, RIVAL, at);
        assert_eq!(strikes(&s.decides(), own[0]).is_some(), fights);
    }
}

/// Past its first attack, with an army that may set out: 14 soldiers, of
/// whom one stays.
fn mustered() -> (Strait, Vec<EntityId>) {
    let mut s = Strait::new();
    s.now = 7 * MINUTE;
    let army = s.army(14);
    (s, army)
}

/// Where a wave is sent over the water to, if one is.
fn lands(s: &Strait, cmds: &[GameCommand], army: &[EntityId]) -> Option<Point> {
    let regions = s.t.map.land_regions();
    let over = |&(x, z): &Point| regions.at(x, z) == regions.at(s.there.0, s.there.1);
    let to: Vec<Point> = army.iter().filter_map(|&id| sent(cmds, id)).collect();
    let across: Vec<Point> = to.into_iter().filter(over).collect();
    across
        .first()
        .inspect(|_| assert_eq!(across.len(), 13))
        .copied()
}

#[test]
fn a_wave_lands_where_all_of_it_has_dry_land_to_stand_on() {
    let waters = Waters::of(&Strait::new().t.map);
    let inland = |warships: u32| {
        let (mut s, army) = mustered();
        let cmds = s.decides_as(&AiProfile { warships, ..hard() });
        waters.inland(lands(&s, &cmds, &army).expect("they go"))
    };
    assert!(inland(12) >= 3., "{}", inland(12));
    // At the water's edge a third of them would be left on the water.
    assert!(inland(0) < 1.);
}

#[test]
fn an_army_rows_past_a_few_ships_and_its_own_go_along() {
    // They sink one at most of a wave that lands inland.
    for foes in [0, 3] {
        let (mut s, army) = mustered();
        let home = port(&s);
        let own = s.ships(4, ME, home);
        let shore = s.off(s.there, 2.);
        s.ships(foes, RIVAL, shore);
        let cmds = s.decides();
        assert!(lands(&s, &cmds, &army).is_some(), "{foes}");
        let post = sent(&cmds, own[0]).expect("they too");
        assert!(apart(post, shore) < 8., "{post:?} is off {shore:?}");
    }
}

#[test]
fn off_a_landing_they_strike_who_stands_by_the_shore() {
    for (inland, struck) in [(3., true), (14., false)] {
        let (mut s, army) = mustered();
        let waters = Waters::of(&s.t.map);
        let shore = s.off(s.there, 0.);
        let own = s.ships(4, ME, shore);
        let stands = s.toward_the_other(s.there, |_, p| waters.inland(p) < inland);
        let foe = s.unit(UnitType::Archer, RIVAL, stands);
        let cmds = s.decides();
        assert!(lands(&s, &cmds, &army).is_some());
        assert_eq!(strikes(&cmds, own[0]), struck.then_some(foe), "{inland}");
    }
}

#[test]
fn they_lie_off_a_landing_until_everyone_is_across() {
    let (mut s, army) = mustered();
    let shore = s.off(s.there, 2.);
    let own = s.ships(4, ME, shore);
    let cmds = s.decides();
    let land = lands(&s, &cmds, &army).expect("they go");
    let (half_way, home) = (s.off(s.there, 20.), s.home);
    s.put(&army, half_way);
    s.put(&army[..1], home);
    let boat_at = water(&s, |p| (24. ..28.).contains(&apart(p, shore)));
    s.unit(UnitType::FishingBoat, RIVAL, boat_at);
    for &soldier in &army[1..] {
        s.unit_mut(soldier).moving = true;
    }
    for _ in 0..30 {
        assert!(!told(&s.decides(), &own));
    }
    // Now they go for what else there is.
    s.put(&army[1..], land);
    let told: Vec<bool> = (0..15).map(|_| told(&s.decides(), &own)).collect();
    assert!(told.contains(&true));
}

#[test]
fn ships_too_far_off_do_not_go_along() {
    // The soldiers would long be ashore.
    for (far, goes) in [(80. ..90., true), (120. ..140., false)] {
        let (mut s, army) = mustered();
        let shore = s.off(s.there, 2.);
        let waters = Waters::of(&s.t.map);
        let voyage = waters.voyage(shore);
        let at = water(&s, |p| voyage.to(p).is_some_and(|to| far.contains(&to)));
        let own = s.ships(4, ME, at);
        let cmds = s.decides();
        assert!(lands(&s, &cmds, &army).is_some());
        let to = sent(&cmds, own[0]).expect("they look for something else");
        assert_eq!(apart(to, shore) < 8., goes, "{far:?}: to {to:?}");
    }
}

#[test]
fn ships_do_not_go_along_into_a_fleet_that_would_sink_them() {
    let (mut s, army) = mustered();
    let home = port(&s);
    let own = s.ships(3, ME, home);
    let shore = s.off(s.there, 2.);
    s.ships(4, RIVAL, shore);
    let cmds = s.decides();
    // The soldiers are across before four ships have sunk two of them.
    assert!(lands(&s, &cmds, &army).is_some());
    assert!(!told(&cmds, &own));
}

#[test]
fn an_army_waits_while_its_ships_clear_the_way() {
    // Twenty off its own shore would sink a third of it wherever it goes, but
    // they are no match for its ships.
    let (mut s, army) = mustered();
    let home = port(&s);
    let own = s.ships(26, ME, home);
    let foes_at = water(&s, |p| (9. ..11.).contains(&apart(p, home)));
    let foes = s.ships(20, RIVAL, foes_at);
    let cmds = s.decides();
    assert_eq!(lands(&s, &cmds, &army), None);
    let shore = s.off(s.there, 2.);
    let goes = sent(&cmds, own[0]).is_some_and(|to| apart(to, shore) < 8.);
    let fights = strikes(&cmds, own[0]).is_some_and(|foe| foes.contains(&foe));
    assert!(goes || fights);
    // With them out of the way it goes.
    s.t.view.units.retain(|u| !foes.contains(&u.id));
    let cmds = s.decides();
    assert!(lands(&s, &cmds, &army).is_some());
}

#[test]
fn with_every_beach_held_its_ships_go_ahead_to_the_nearest() {
    // Twenty more off whichever beach it picks, until there is none left.
    let mut held: Vec<Point> = vec![];
    let to = loop {
        let (mut s, army) = mustered();
        let home = port(&s);
        // Enough to beat them all, but not to go looking for prey.
        let own = s.ships(115, ME, home);
        for &at in &held {
            s.ships(20, RIVAL, at);
        }
        let cmds = s.decides();
        let Some(beach) = lands(&s, &cmds, &army) else {
            break sent(&cmds, own[0]);
        };
        assert!(held.len() < 6, "{held:?}");
        let at =
            s.t.map
                .nearest_for(shared::Domain::Sea, beach.0, beach.1, 12);
        held.push(at.expect("water off it"));
    };
    assert!(held.len() > 1);
    let to = to.expect("its ships are under way");
    assert!(apart(to, held[0]) < 8., "{to:?} is off {:?}", held[0]);
}

#[test]
fn an_army_lands_elsewhere_or_stays_rather_than_row_into_a_fleet() {
    let straight = {
        let (mut s, army) = mustered();
        let cmds = s.decides();
        lands(&s, &cmds, &army).expect("they go")
    };
    // Twenty off the beach: another beach.
    let (mut s, army) = mustered();
    let shore = s.off(s.there, 1.);
    s.ships(20, RIVAL, shore);
    let cmds = s.decides();
    let other = lands(&s, &cmds, &army).expect("they still go");
    assert!(apart(other, straight) > 10., "{other:?} for {straight:?}");
    // Twenty off its own shore: nobody goes, until they have been out of
    // sight a while.
    let (mut s, army) = mustered();
    let home = port(&s);
    let foes = s.ships(20, RIVAL, home);
    let cmds = s.decides();
    assert_eq!(lands(&s, &cmds, &army), None);
    s.lose_sight_of(&foes);
    let cmds = s.decides();
    assert_eq!(lands(&s, &cmds, &army), None);
    s.now += MINUTE;
    let cmds = s.decides();
    assert!(lands(&s, &cmds, &army).is_some());
}

#[test]
fn easy_lands_inland_too_once_it_has_seen_a_rivals_ship() {
    let easy = AiProfile {
        first_attack: 0,
        ..AiProfile::for_difficulty(AiDifficulty::Easy)
    };
    let mut s = Strait::new();
    let army = s.army(14);
    let marches = |cmds: &[GameCommand]| -> Vec<(EntityId, Point)> {
        let to = cmds.iter().filter_map(|cmd| match cmd {
            GameCommand::AttackMove {
                entities,
                target_x,
                target_z,
            } => Some(entities.iter().map(|&id| (id, (*target_x, *target_z)))),
            _ => None,
        });
        to.flatten().collect()
    };
    // As ever, straight at the city...
    let there = s.there;
    let cmds = s.decides_as(&easy);
    assert_eq!(
        marches(&cmds),
        army.iter().map(|&id| (id, there)).collect::<Vec<_>>()
    );
    // ...but a soldier who fights on his way over stops for a ship he can't
    // hurt, and drowns.
    let shore = s.off(there, 3.);
    s.ships(1, RIVAL, shore);
    let cmds = s.decides_as(&easy);
    assert!(marches(&cmds).is_empty());
    let land = sent(&cmds, army[0]).expect("they row");
    assert!(Waters::of(&s.t.map).inland(land) >= 3.);
    // Those who are there attack. Nobody follows them alone: the others wait
    // until there are as many of them as it sets out with.
    s.put(&army[..13], land);
    let cmds = s.decides_as(&easy);
    assert_eq!(
        marches(&cmds),
        army[..13].iter().map(|&id| (id, there)).collect::<Vec<_>>()
    );
    assert_eq!(sent(&cmds, army[13]), None);
    let home = s.home;
    s.put(&army[8..13], home);
    let cmds = s.decides_as(&easy);
    assert!(army[8..].iter().all(|&id| sent(&cmds, id) == Some(land)));
}

#[test]
fn with_the_sea_to_themselves_they_go_for_boats_and_then_for_a_dockyard() {
    let mut s = Strait::new();
    let home = port(&s);
    let own = s.ships(3, ME, home);
    let yard = s.dockyard(s.there, RIVAL);
    let yard_at = s.t.view.buildings.last().unwrap().point();
    let fishes = water(&s, |p| apart(p, home) < 40. && apart(p, yard_at) < 14.);
    let boat = s.unit(UnitType::FishingBoat, RIVAL, fishes);
    let cmds = s.decides();
    assert!(own.iter().all(|&ship| strikes(&cmds, ship) == Some(boat)));
    s.t.view.units.retain(|u| u.id != boat);
    // To the nearest water they can strike the dockyard from.
    let cmds = s.decides();
    let spot = sent(&cmds, own[0]).expect("to the dockyard");
    assert!(!s.t.map.is_land(spot.0, spot.1));
    assert!(apart(spot, yard_at) <= 5. + 1.5);
    s.put(&own, spot);
    assert_eq!(strikes(&s.decides(), own[0]), Some(yard));
    // Not with a fleet at sea they couldn't be sure to beat.
    let mut s = Strait::new();
    let own = s.ships(3, ME, home);
    s.dockyard(s.there, RIVAL);
    let away = water(&s, |p| apart(p, home) > 45. && apart(p, yard_at) > 20.);
    s.ships(3, RIVAL, away);
    assert!(!told(&s.decides(), &own));
}

#[test]
fn with_a_clear_edge_they_go_after_a_rivals_warship_wherever_it_is() {
    // Two of three hulls against one are worth four times as much, two
    // against two no more than that.
    for (theirs, goes) in [(1, true), (2, false)] {
        let mut s = Strait::new();
        let home = port(&s);
        let own = s.ships(2, ME, home);
        let away = water(&s, |p| apart(p, home) > 60.);
        let foes = s.ships(theirs, RIVAL, away);
        let cmds = s.decides();
        assert_eq!(strikes(&cmds, own[0]), goes.then_some(foes[0]));
        // Once it is out of sight they don't look for it there.
        s.lose_sight_of(&foes);
        assert_eq!(strikes(&s.decides(), own[0]), None);
    }
}

#[test]
fn two_of_them_leave_a_dockyard_under_a_castle_alone_and_ten_do_not() {
    let goes_for_it = |ships: usize, castle: bool| {
        let mut s = Strait::new();
        let home = port(&s);
        let own = s.ships(ships, ME, home);
        s.dockyard(s.there, RIVAL);
        let yard = s.t.view.buildings.last().unwrap().point();
        if castle {
            let by = (yard.0 - 3., yard.1);
            s.builds(BuildingType::Castle, by, RIVAL);
        }
        let to = sent(&s.decides(), own[0]).expect("they go somewhere");
        apart(to, yard) <= 5. + 1.5
    };
    assert!(goes_for_it(2, false));
    assert!(!goes_for_it(2, true));
    assert!(goes_for_it(10, true));
}

#[test]
fn they_stay_with_what_they_are_at_unless_something_much_better_turns_up() {
    let mut s = Strait::new();
    let home = port(&s);
    let at = water(&s, |p| (18. ..22.).contains(&apart(p, home)));
    let own = s.ships(3, ME, at);
    let near = |s: &Strait, far: std::ops::Range<f32>| {
        water(s, |p| far.contains(&apart(p, at)) && apart(p, home) > 18.)
    };
    let (first, nearer) = (near(&s, 9. ..10.), near(&s, 5. ..6.));
    let boat = s.unit(UnitType::FishingBoat, RIVAL, first);
    assert_eq!(strikes(&s.decides(), own[0]), Some(boat));
    for &ship in &own {
        s.unit_mut(ship).attacking = Some(boat);
    }
    let other = s.unit(UnitType::FishingBoat, RIVAL, nearer);
    assert!(!told(&s.decides(), &own));
    // All but sunk already, it is worth turning to.
    s.unit_mut(other).hit_points = 1;
    s.put(&[other], at);
    assert_eq!(strikes(&s.decides(), own[0]), Some(other));
}

#[test]
fn what_lies_out_of_their_reach_they_leave_alone() {
    // A rival's town stands too far inland, so they look for something off
    // its shore instead: from one side of it to the next, and then home.
    let mut s = Strait::new();
    let home = port(&s);
    let own = s.ships(3, ME, home);
    let waters = Waters::of(&s.t.map);
    assert!(waters.inland(s.there) > 8.);
    // One they don't get to they leave out after ten minutes.
    let first = sent(&s.decides(), own[0]).expect("off to look");
    s.now += 9 * MINUTE;
    let to = sent(&s.decides(), own[0]);
    assert!(to.is_none_or(|to| to == first), "{to:?}");
    s.now += MINUTE;
    assert_ne!(sent(&s.decides(), own[0]).expect("on"), first);
    s.mind = fresh();
    let mut been: Vec<Point> = vec![];
    for _ in 0..12 {
        let cmds = s.decides();
        assert_eq!(strikes(&cmds, own[0]), None);
        let Some(to) = sent(&cmds, own[0]) else {
            break;
        };
        s.put(&own, to);
        been.push(to);
        if apart(to, home) < 8. {
            break;
        }
    }
    assert!(been.len() > 3, "{been:?}");
    assert!(apart(*been.last().unwrap(), home) < 8., "{been:?}");
    // They rest a while before they go again.
    assert!(!told(&s.decides(), &own));
    s.now += 2 * MINUTE;
    assert!(told(&s.decides(), &own));
}

#[test]
fn ruins_too_far_inland_do_not_keep_them_from_a_dockyard() {
    // One shot each would bring them down, if it got there.
    let mut s = Strait::new();
    let home = port(&s);
    let own = s.ships(3, ME, home);
    s.dockyard(s.there, RIVAL);
    let yard = s.t.view.buildings.last().unwrap().point();
    let waters = Waters::of(&s.t.map);
    let inland = s.toward_the_other(s.there, |_, p| waters.inland(p) < 9.);
    assert!(waters.inland(inland) > 7.);
    for _ in 0..20 {
        s.builds(BuildingType::TownCenter, inland, RIVAL);
        s.t.view.buildings.last_mut().unwrap().health = 1;
    }
    let spot = sent(&s.decides(), own[0]).expect("to the dockyard");
    assert!(apart(spot, yard) <= 5. + 1.5);
}

#[test]
fn waters_know_their_seas_and_how_far_inland_a_place_is() {
    let map = GameMap::generate_for_players(MapKind::InlandSea, 7, 64, 2);
    let waters = Waters::of(&map);
    let half = map.half();
    let water =
        |x: i32, z: i32| x.abs() <= half && z.abs() <= half && !map.is_land(x as f32, z as f32);
    for z in (-half..=half).step_by(5) {
        for x in (-half..=half).step_by(3) {
            let at = (x as f32, z as f32);
            // The nearest water there is, tile by tile.
            let mut nearest = f32::MAX;
            for dz in -9..=9 {
                for dx in -9..=9 {
                    if water(x + dx, z + dz) {
                        nearest = nearest.min(apart(at, (at.0 + dx as f32, at.1 + dz as f32)));
                    }
                }
            }
            assert!(waters.inland(at) <= nearest, "{at:?}");
            assert_eq!(waters.inland(at) < 1., nearest < 2., "{at:?}");
        }
    }
}

#[test]
fn a_voyage_goes_round_the_land() {
    let map = GameMap::generate_for_players(MapKind::EastWest, 7, 128, 2);
    let waters = Waters::of(&map);
    let half = map.half();
    let wet =
        |x: i32, z: i32| x.abs() <= half && z.abs() <= half && !map.is_land(x as f32, z as f32);
    let from = (0..half)
        .map(|x| (x, 0))
        .find(|&(x, z)| wet(x, z) && wet(x + 2, z))
        .expect("a strait");
    // Tile by tile, a corner for one and a half.
    let mut far: BTreeMap<(i32, i32), u32> = BTreeMap::from([(from, 0)]);
    let mut next = std::collections::VecDeque::from([from]);
    while let Some((x, z)) = next.pop_front() {
        let here = far[&(x, z)];
        for (dx, dz) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (dx, dz))) {
            let (to, step) = ((x + dx, z + dz), if dx != 0 && dz != 0 { 14 } else { 10 });
            if wet(to.0, to.1) && far.get(&to).is_none_or(|&f| here + step < f) {
                far.insert(to, here + step);
                next.push_back(to);
            }
        }
    }
    let point = |(x, z): (i32, i32)| (x as f32, z as f32);
    let voyage = waters.voyage(point(from));
    let (mut round, mut most) = (0, 0f32);
    for (&at, &tiles) in far.iter().step_by(7) {
        let tiles = tiles as f32 / 10.;
        most = most.max(tiles);
        match voyage.to(point(at)) {
            Some(sails) => {
                let off = (sails - tiles).abs();
                assert!(
                    off <= 20f32.max(tiles * 0.15),
                    "{at:?}: {sails} for {tiles}"
                );
                round += u32::from(tiles > apart(point(from), point(at)) * 1.5);
            }
            None => panic!("{at:?} is {tiles} away"),
        }
    }
    // A good part of it lies behind the land.
    assert!(round > 20, "{round}");
    assert!(most > 220., "{most}");
    assert_eq!(voyage.to(map.starts()[0]), None);
    // The way back is as long as the way there, whichever others it remembers.
    let places: Vec<Point> = far.keys().step_by(1500).map(|&at| point(at)).collect();
    assert!(places.len() > 20, "{}", places.len());
    for (&a, &b) in places.iter().zip(&places[1..]) {
        assert_eq!(waters.voyage(a).to(b), waters.voyage(b).to(a));
    }
    let again = waters.voyage(point(from));
    assert!(places.iter().all(|&at| again.to(at) == voyage.to(at)));
}

#[test]
fn what_its_ships_are_at_counts_in_the_state_hash_and_is_saved() {
    let mut s = Strait::new();
    // Without a ship there is nothing to it: a match on dry land hashes as
    // it did before there were any.
    s.decides();
    assert_eq!(s.mind.fleet.fingerprint(), None);
    let home = port(&s);
    let own = s.ships(3, ME, home);
    let mut hashes = vec![];
    s.decides();
    hashes.push(s.mind.fleet.fingerprint());
    let at = water(&s, |p| (18. ..22.).contains(&apart(p, home)));
    s.unit(UnitType::FishingBoat, RIVAL, at);
    s.decides();
    hashes.push(s.mind.fleet.fingerprint());
    s.unit_mut(own[0]).health = 20;
    s.decides();
    hashes.push(s.mind.fleet.fingerprint());
    hashes.sort_unstable();
    hashes.dedup();
    assert_eq!(hashes.len(), 3);
    // All of it does, one thing as well as another.
    let read = |text: &str| -> Fleet { ron::from_str(text).unwrap() };
    let mut hashes = BTreeSet::new();
    for errand in [
        "Lie((1,2))",
        "Flee((1,2))",
        "LookOut((1,2))",
        "Fight((1))",
        "Strike((1))",
    ] {
        let landing = "(city:(3),land:(4,5),sea:(6,7),asked:8)";
        let ships = format!("bold:[(1)],mending:[(2)],landing:Some({landing})");
        let text = format!("(errand:Some({errand}),since:7,{ships},rounds:9,rests_until:10)");
        let fleet = read(&text).fingerprint();
        assert!(hashes.insert(fleet), "{text}");
        for changed in with_one_change(&text) {
            assert_ne!(read(&changed).fingerprint(), fleet, "{changed}");
        }
    }
    let players = |fleet: &Fleet| {
        let mut players = AiPlayers::default();
        players.add(ME, AiDifficulty::Hard, 1);
        let mind = &mut players.controllers.get_mut(&ME.0).unwrap().mind;
        mind.fleet = fleet.clone();
        players
    };
    let at_sea = players(&s.mind.fleet);
    let mut others = players(&Fleet::default());
    assert!(!at_sea.fingerprint().eq(others.fingerprint()));
    let text = ron::to_string(&at_sea.saved()).unwrap();
    let saved: Vec<SavedOpponent> = ron::from_str(&text).unwrap();
    assert!(others.restore(&saved));
    assert!(at_sea.fingerprint().eq(others.fingerprint()));
    assert_eq!(others.controllers[&ME.0].mind.fleet, s.mind.fleet);
}
