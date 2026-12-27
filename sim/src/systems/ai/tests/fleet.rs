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
        let map = GameMap::generate_for_players(MapKind::Islands, 7, 128, 2);
        let (home, there) = (map.starts()[1], map.starts()[0]);
        let mut strait = Self::on(map, home, there);
        strait.dockyard(home, ME);
        strait
    }

    /// Towns at `home` and `there`, and no dockyard yet.
    fn on(map: GameMap, home: Point, there: Point) -> Self {
        let mut t = Table::new();
        t.map = map;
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

    fn led_by(&mut self, empire: &str, leader: &str) {
        self.t.state.ruler = Some(shared::Ruler {
            empire: shared::EmpireId(empire.into()),
            leader: shared::LeaderId(leader.into()),
        });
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

    /// But for nothing that costs food.
    fn can_pay_for_ships(&mut self) {
        self.t.state.resources = ResourceBundle::new(0, 9_000, 0);
        self.t.state.resources.set(ResourceType::Gold, 9_000);
    }

    /// How many warships it orders one after another, as it can pay for any
    /// number, until it has enough.
    fn builds_up(&mut self, profile: &AiProfile) -> usize {
        self.can_pay_for_ships();
        let port = self.off(self.home, 3.);
        for built in 0..40 {
            let cmds = self.t.decide_as(profile, self.now, &mut fresh());
            if !trains(&cmds, UnitType::Warship) {
                return built;
            }
            self.unit(UnitType::Warship, ME, port);
        }
        panic!("no end to it");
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
    assert_eq!(s.builds_up(&hard()), 3);
    // An admiral has more.
    let mut s = Strait::new();
    s.army(34);
    s.led_by("koreans", "yi_sun_sin");
    assert!(s.builds_up(&hard()) > 4);
    // Whoever keeps none builds none beyond the old escort.
    let mut s = Strait::new();
    s.army(34);
    let none = AiProfile {
        warships: 0,
        ..hard()
    };
    assert!(s.builds_up(&none) <= 1);
    // And that isn't built on top of a fleet: five soldiers need no ship.
    for (warships, wants) in [(12, 0), (0, 1)] {
        let mut s = Strait::new();
        in_age(&mut s.t, "classical_age");
        s.army(5);
        let small = AiProfile {
            warships,
            soldiers: 10,
            ..hard()
        };
        assert_eq!(s.builds_up(&small), wants);
    }
}

#[test]
fn it_outbuilds_a_fleet_it_has_seen_as_far_as_its_army_allows() {
    // Of 34 soldiers' places it may put 22 more at sea: eleven warships.
    for (theirs, wants) in [(3, 4), (6, 7), (9, 10), (20, 11)] {
        let mut s = Strait::new();
        s.army(34);
        let at = s.off(s.there, 2.);
        let seen = s.ships(theirs, RIVAL, at);
        assert_eq!(s.builds_up(&hard()), wants);
        // It still knows of them once they are out of sight.
        let mut s = Strait::new();
        s.army(34);
        s.ships(theirs, RIVAL, at);
        s.lose_sight_of(&seen);
        assert_eq!(s.builds_up(&hard()), wants);
    }
    // Two rivals with three each have no fleet of six.
    let mut s = Strait::new();
    s.army(34);
    let at = s.off(s.there, 2.);
    s.ships(3, RIVAL, at);
    s.ships(3, PlayerId(3), at);
    assert_eq!(s.builds_up(&hard()), 4);
    // Nor has it ever more than its level keeps.
    let few = AiProfile {
        warships: 2,
        ..hard()
    };
    let mut s = Strait::new();
    s.army(34);
    s.ships(9, RIVAL, at);
    assert_eq!(s.builds_up(&few), 2);
    // It tells a better ship from a plain one, and remembers which it was.
    let against_better = |sees: bool| {
        let mut s = Strait::new();
        s.army(34);
        let at = s.off(s.there, 2.);
        let seen = s.ships(2, RIVAL, at);
        let hp =
            s.t.data
                .unit_defs
                .for_tier(UnitType::Warship, 3)
                .unwrap()
                .hp;
        for &ship in &seen {
            let unit = s.unit_mut(ship);
            (unit.tier, unit.hit_points) = (3, hp);
        }
        if !sees {
            s.lose_sight_of(&seen);
        }
        s.builds_up(&hard())
    };
    let wants = against_better(true);
    assert!((4..11).contains(&wants), "{wants}");
    assert_eq!(against_better(false), wants);
}

#[test]
fn where_nobody_lives_over_the_sea_it_builds_ships_only_against_a_rivals() {
    let mut s = Strait::new();
    s.army(34);
    let home = s.home;
    s.t.view.buildings[1].x = home.0 + 12.;
    s.t.view.buildings[1].z = home.1;
    assert_eq!(s.builds_up(&hard()), 0);
    let at = s.off(home, 12.);
    s.ships(1, RIVAL, at);
    assert_eq!(s.builds_up(&hard()), 2);
}

#[test]
fn a_ship_on_order_counts() {
    // Three for 34 soldiers: two are at sea, and the other dockyard may have
    // the third in hand.
    for (on_order, builds) in [(false, true), (true, false)] {
        let mut s = Strait::new();
        s.army(34);
        let port = s.off(s.home, 3.);
        s.ships(2, ME, port);
        s.dockyard(s.home, ME);
        if on_order {
            let yard = s.t.view.buildings.last_mut().unwrap();
            yard.queue = vec![(QueueKind::Unit(UnitType::Warship), 2)];
        }
        s.can_pay_for_ships();
        assert_eq!(trains(&s.decides(), UnitType::Warship), builds);
    }
    // One at sea and one on order would beat a rival's one.
    for on_order in [false, true] {
        let mut s = Strait::new();
        s.army(10);
        let (port, away) = (s.off(s.home, 3.), s.off(s.there, 2.));
        s.ships(1, ME, port);
        s.ships(1, RIVAL, away);
        s.dockyard(s.home, ME);
        if on_order {
            let yard = s.t.view.buildings.last_mut().unwrap();
            yard.queue = vec![(QueueKind::Unit(UnitType::Warship), 2)];
        }
        s.can_pay_for_ships();
        assert_eq!(trains(&s.decides(), UnitType::Warship), !on_order);
    }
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
    // Not with the gold coming in anyway.
    let mut s = outbuilt();
    s.farmed();
    s.t.resources(0, 220, 120);
    s.t.state.income.gold = 60;
    assert!(!s.decides().iter().any(market));
    // With one, it sells down to its last lot for them, and saves the wood.
    let mut s = outbuilt();
    let home = s.home;
    s.builds(BuildingType::Market, (home.0 + 6., home.1), ME);
    s.t.resources(0, 100, 150);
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
    assert!(s.mind.saving.gold >= price.gold && s.mind.saving.wood >= price.wood);
    assert_eq!(sells(&s.decides()), [ResourceType::Stone]);
    // Not once it has the gold for them, even if it could do with more for
    // its soldiers.
    s.t.state.resources.set(ResourceType::Gold, price.gold);
    assert!(sells(&s.decides()).is_empty());
    in_age(&mut s.t, "gunpowder_age");
    assert!(sells(&s.decides()).is_empty());
    // Nor for one more of its usual number.
    let mut s = outbuilt();
    s.builds(BuildingType::Market, (home.0 + 6., home.1), ME);
    s.t.view.units.retain(|u| u.owner == ME);
    s.t.resources(0, 100, 150);
    s.decides();
    assert!(sells(&s.decides()).is_empty());
    // Nor without a dockyard to build them at.
    let mut s = outbuilt();
    s.builds(BuildingType::Market, (home.0 + 6., home.1), ME);
    let yard = |b: &BuildingView| b.building_type == BuildingType::Dockyard;
    s.t.view.buildings.retain(|b| !yard(b));
    s.t.resources(0, 100, 150);
    s.decides();
    assert!(sells(&s.decides()).is_empty());
}

#[test]
fn against_ships_it_could_not_beat_nothing_else_gets_what_one_costs() {
    let builds = |foes: usize| {
        let mut s = Strait::new();
        s.army(34);
        s.farmed();
        let home = s.home;
        s.builds(BuildingType::Market, (home.0 + 6., home.1), ME);
        let away = s.off(s.there, 2.);
        s.ships(foes, RIVAL, away);
        in_age(&mut s.t, "classical_age");
        s.t.resources(0, 200, 100);
        let cmds = s.decides();
        cmds.iter()
            .filter(|cmd| matches!(cmd, GameCommand::Build { .. }))
            .count()
    };
    assert!(builds(0) > 0);
    assert_eq!(builds(3), 0);
}

#[test]
fn it_upgrades_its_ships_once_it_has_enough_of_them() {
    // Its soldiers and its ships are upgraded at the same price, so the line
    // it has more of goes first.
    let first = |more_ships: bool| {
        let mut table = advancing(AiDifficulty::Medium);
        in_age(&mut table, "medieval_age");
        for (kind, at) in [
            (BuildingType::Library, (-6., 6.)),
            (BuildingType::University, (6., 6.)),
            (BuildingType::HangingGardens, (-14., -14.)),
            (BuildingType::Dockyard, (14., 14.)),
        ] {
            table.building(kind, at, false);
        }
        // Its temple going up, so that it lays none.
        table.building(BuildingType::Temple, (6., -6.), true);
        for _ in 0..SCHOLARS {
            table.unit(UnitType::Scholar, None);
        }
        let units = table.view.units.iter();
        let soldiers = units.filter(|u| u.unit_type == UnitType::Infantry).count();
        for _ in 0..if more_ships {
            soldiers + 1
        } else {
            soldiers - 1
        } {
            table.unit(UnitType::Warship, None);
        }
        table.state.population_cap = table.state.population;
        let profile = AiProfile {
            last_age: 3,
            ..AiProfile::for_difficulty(AiDifficulty::Medium)
        };
        researches(&table.decide_as(&profile, 0, &mut fresh()))
    };
    assert_eq!(first(true), ["galley_2"]);
    assert_eq!(first(false), ["infantry_2"]);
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

/// Its harbour, off the dockyard.
fn port(s: &Strait) -> Point {
    s.off(s.home, 3.)
}

/// A stretch of open water in the strait's sea `from` as far away as asked.
fn water(s: &Strait, asked: impl Fn(Point) -> bool) -> Point {
    let waters = s.t.map.water_regions();
    let sea = |p: Point| waters.at(p.0, p.1);
    let half = s.t.map.half() - 2;
    (-half..=half)
        .flat_map(|z| (-half..=half).map(move |x| (x as f32, z as f32)))
        .filter(|&p| sea(p).is_some() && sea(p) == sea(port(s)))
        .find(|&p| asked(p))
        .expect("such water")
}

#[test]
fn no_boat_goes_where_a_rivals_ships_were_just_now() {
    let mut s = Strait::new();
    let home = port(&s);
    let fish = s.off(s.home, 6.);
    s.t.node(ResourceType::Food, fish.0, fish.1);
    let boat = s.unit(UnitType::FishingBoat, ME, home);
    let sails_for = |s: &mut Strait, warships: u32| {
        let profile = AiProfile { warships, ..hard() };
        let cmds = s.decides_as(&profile);
        cmds.iter()
            .any(|cmd| matches!(cmd, GameCommand::Fish { boats, .. } if boats == &[boat]))
    };
    let sails = |s: &mut Strait| sails_for(s, 12);
    assert!(sails(&mut s));
    let foe_at = water(&s, |p| (12. ..15.).contains(&apart(p, fish)));
    let foes = s.ships(1, RIVAL, foe_at);
    s.lose_sight_of(&foes);
    assert!(!sails(&mut s));
    // Whoever keeps no warships takes no notice.
    assert!(sails_for(&mut s, 0));
    s.now += 20 * SECOND;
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

// These inland ponds only occur on the original split maps.
fn coast_with_ponds(seed: u64) -> GameMap {
    let setup = shared::SkirmishSetup {
        map: MapKind::EastWest,
        fair_starts: false,
        geography: shared::Geography::Original,
        ..Default::default()
    };
    GameMap::for_match(&setup, seed, 96)
}

/// A town at `home` on a map with ponds, its rival's on the other land.
fn by_a_pond(seed: u64, home: Point) -> Strait {
    let map = coast_with_ponds(seed);
    let lands = map.land_regions();
    let over = |at: &&Point| lands.at(at.0, at.1) != lands.at(home.0, home.1);
    let there = *map.starts().iter().find(over).expect("a rival's land");
    Strait::on(map, home, there)
}

#[test]
fn its_dockyard_goes_by_the_sea_if_it_can() {
    // Whether it is by the sea, and not on a pond.
    let lays = |seed: u64, home: Point, warships: u32| {
        let mut s = by_a_pond(seed, home);
        s.army(12);
        s.now = 7 * MINUTE;
        s.farmed();
        s.t.resources(0, 400, 200);
        let profile = AiProfile { warships, ..hard() };
        let cmds = s.decides_as(&profile);
        let site = cmds.iter().find_map(|cmd| match cmd {
            GameCommand::Build {
                building_type: BuildingType::Dockyard,
                grid_x,
                grid_z,
                ..
            } => Some(grid_position(*grid_x, *grid_z)),
            _ => None,
        });
        let (x, z) = site.expect("a dockyard");
        let waters = s.t.map.water_regions();
        let round = (-4..=4).flat_map(|dz| (-4..=4).map(move |dx| (dx as f32, dz as f32)));
        round
            .into_iter()
            .any(|(dx, dz)| waters.at(x + dx, z + dz).is_some())
    };
    // The pond is nearer than the sea, and near enough to whoever keeps no
    // ships: its soldiers row over from anywhere once it has a dockyard.
    assert!(lays(2, (-13., 34.), 12));
    assert!(!lays(2, (-13., 34.), 0));
    // With the sea out of reach a pond will do.
    assert!(!lays(24, (43., -39.), 12));
}

#[test]
fn it_builds_no_warships_on_a_pond() {
    for (yard, builds) in [((-9., 40.), false), ((-5., 26.), true)] {
        let mut s = by_a_pond(2, (-13., 34.));
        s.army(34);
        s.builds(BuildingType::Dockyard, yard, ME);
        s.can_pay_for_ships();
        assert_eq!(trains(&s.decides(), UnitType::Warship), builds, "{yard:?}");
    }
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

/// With fish in the water but nowhere safe to lay a dockyard it had neither
/// boats nor a market, and so no gold for its ages.
#[test]
fn with_no_site_for_a_dockyard_it_earns_its_gold_at_a_market() {
    let mut s = Strait::new();
    s.t.view
        .buildings
        .retain(|b| b.building_type != BuildingType::Dockyard);
    in_age(&mut s.t, "medieval_age");
    let fish = s.off(s.home, 3.);
    s.t.node(ResourceType::Food, fish.0, fish.1);
    s.farmed();
    s.t.state.resources = ResourceBundle::splat(1000);
    s.t.state.storage = ResourceBundle::splat(1000);
    s.t.state.resources.gold = 0;
    let lays = |nowhere: bool| {
        let commands = turn_orders_as(&s.t, &hard(), |turn| {
            if nowhere {
                turn.give_up_on(BuildingType::Dockyard, None, 100);
            }
            turn.earn_gold();
        });
        laid(&s.t, &commands)
    };
    assert_eq!(lays(false), vec![BuildingType::Dockyard]);
    assert_eq!(lays(true), vec![BuildingType::Market]);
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
    // Those who are at it are left to it.
    let battle = s.t.view.units.iter().find(|u| u.id == at).unwrap().point();
    s.put(&own, battle);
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
    let home = port(&s);
    let more = s.ships(1, ME, home);
    let cmds = s.decides();
    assert!(strikes(&cmds, own[0]).is_some());
    assert!(strikes(&cmds, more[0]).is_some());
}

#[test]
fn they_go_to_where_a_raid_was_last_seen() {
    let (mut s, own, foes) = raided(4, 3);
    let at = s.unit_mut(foes[0]).point();
    s.lose_sight_of(&foes);
    assert_eq!(sent(&s.decides(), own[0]), Some(at));
}

#[test]
fn they_leave_a_raid_alone_that_they_can_not_sail_to() {
    // The sea, and a pond.
    let map = coast_with_ponds(2);
    let waters = map.water_regions();
    let half = map.half();
    let mut wet = (-half..=half)
        .flat_map(|z| (-half..=half).map(move |x| (x as f32, z as f32)))
        .filter(|&(x, z)| !map.is_land(x, z));
    let at_sea = wet.find(|&(x, z)| waters.at(x, z).is_some()).unwrap();
    let on_a_pond = wet.find(|&(x, z)| waters.at(x, z).is_none()).unwrap();
    let (home, there) = (map.starts()[1], map.starts()[0]);
    let comes = |raid: Point| {
        let mut s = Strait::on(map.clone(), home, there);
        let own = s.ships(4, ME, at_sea);
        s.unit(UnitType::FishingBoat, ME, raid);
        let foe = s.ships(1, RIVAL, raid);
        strikes(&s.decides(), own[0]) == Some(foe[0])
    };
    assert!(comes(at_sea));
    assert!(!comes(on_a_pond));
}

#[test]
fn all_who_can_beat_a_raid_go_for_it() {
    // Two in port are enough for it, and three at sea come as well.
    let (mut s, own, foes) = raided(2, 1);
    let home = port(&s);
    let away = water(&s, |p| apart(p, home) > 50.);
    let more = s.ships(3, ME, away);
    let cmds = s.decides();
    for &ship in own.iter().chain(&more) {
        assert_eq!(strikes(&cmds, ship), Some(foes[0]));
    }
}

#[test]
fn a_raid_too_strong_for_them_is_no_reason_to_run() {
    let mut s = Strait::new();
    let home = port(&s);
    let out = water(&s, |p| apart(p, home) > 50.);
    let own = s.ships(2, ME, out);
    let near = water(&s, |p| (4. ..8.).contains(&apart(p, out)));
    let boat = s.unit(UnitType::FishingBoat, RIVAL, near);
    let raid = water(&s, |p| (20. ..24.).contains(&apart(p, home)));
    s.unit(UnitType::FishingBoat, ME, raid);
    s.ships(4, RIVAL, raid);
    assert_eq!(strikes(&s.decides(), own[0]), Some(boat));
}

#[test]
fn they_come_for_a_boat_a_dockyard_a_town_and_whoever_rows() {
    let beach = |s: &Strait, at: Point| {
        let round = (-12..=12).flat_map(|z| (-12..=12).map(move |x| (x as f32, z as f32)));
        let mut round = round.map(|(x, z)| (at.0 + x, at.1 + z));
        round.find(|&p| s.t.map.is_land(p.0, p.1) && apart(p, at) < 14.)
    };
    let comes = |what: &str| {
        let mut s = Strait::new();
        let home = port(&s);
        let own = s.ships(4, ME, home);
        let far = |p: Point| (45. ..50.).contains(&apart(p, home));
        let raid = water(&s, |p| far(p) && beach(&s, p).is_some());
        let land = beach(&s, raid).unwrap();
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
    for what in ["a farm", "a soldier on land"] {
        assert!(!comes(what), "{what}");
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
fn it_takes_a_clear_edge_to_begin_a_fight_and_none_to_go_on() {
    let home = port(&Strait::new());
    let fights_under = |ruler: Option<(&str, &str)>, times: f32, far: std::ops::Range<f32>| {
        let mut s = Strait::new();
        if let Some((empire, leader)) = ruler {
            s.led_by(empire, leader);
        }
        let at = water(&s, |p| (30. ..34.).contains(&apart(p, home)));
        let own = s.ships(4, ME, at);
        // Four against three are worth 16 to 9 while they are whole.
        for &ship in &own {
            s.unit_mut(ship).hit_points = (300. * times * 9. / 16.).round() as u32;
        }
        let foe_at = water(&s, |p| far.contains(&apart(p, at)) && apart(p, home) > 30.);
        s.ships(3, RIVAL, foe_at);
        let cmds = s.decides();
        let runs = sent(&cmds, own[0]).is_some_and(|to| apart(to, home) < 8.);
        let fights = strikes(&cmds, own[0]).is_some();
        assert_ne!(runs, fights);
        fights
    };
    let fights = |times: f32, far: std::ops::Range<f32>| fights_under(None, times, far);
    assert!(!fights(1.1, 11. ..13.));
    assert!(fights(1.3, 11. ..13.));
    // The armour that a ruler adds counts.
    let elizabeth = Some(("british", "elizabeth"));
    assert!(fights_under(elizabeth, 1.1, 11. ..13.));
    // At grips with them already, turning away would only cost them more.
    assert!(fights(0.1, 3. ..6.));
}

#[test]
fn a_new_ship_joins_the_others() {
    let mut s = Strait::new();
    let home = port(&s);
    let at = water(&s, |p| (40. ..44.).contains(&apart(p, home)));
    // The one with the lowest id doesn't lead them, but the most.
    let new = s.ships(1, ME, home);
    let fleet = s.ships(3, ME, at);
    let boat = water(&s, |p| (4. ..6.).contains(&apart(p, at)));
    s.unit(UnitType::FishingBoat, RIVAL, boat);
    let cmds = s.decides();
    assert!(strikes(&cmds, fleet[0]).is_some());
    assert_eq!(sent(&cmds, new[0]), Some(at));
    // Once is enough, until it stops on the way or they have sailed on for a
    // good part of it.
    s.unit_mut(new[0]).moving = true;
    assert!(!told(&s.decides(), &new));
    let sailed = |far: std::ops::Range<f32>| water(&s, |p| far.contains(&apart(p, at)));
    let (a_little, far) = (sailed(4. ..6.), sailed(20. ..24.));
    s.put(&fleet, a_little);
    assert!(!told(&s.decides(), &new));
    s.put(&fleet, far);
    assert_eq!(sent(&s.decides(), new[0]), Some(far));
    s.unit_mut(new[0]).moving = false;
    assert!(told(&s.decides(), &new));
    // Unless it is shooting at somebody.
    s.unit_mut(new[0]).in_range = true;
    assert!(!told(&s.decides(), &new));
}

#[test]
fn nobody_sails_out_to_ships_that_are_on_the_run() {
    let mut s = Strait::new();
    let home = port(&s);
    let at = water(&s, |p| (40. ..44.).contains(&apart(p, home)));
    let own = s.ships(3, ME, at);
    let foe_at = water(&s, |p| apart(p, home) > 48. && apart(p, at) < 14.);
    s.ships(5, RIVAL, foe_at);
    let new = s.ships(1, ME, home);
    let cmds = s.decides();
    let homeward = |ship: EntityId| sent(&cmds, ship).map(|to| apart(to, home) < 8.);
    assert_eq!(homeward(own[0]), Some(true));
    assert_ne!(homeward(new[0]), Some(false));
}

#[test]
fn whoever_runs_home_gets_there_first() {
    let mut s = Strait::new();
    let home = port(&s);
    let at = water(&s, |p| (30. ..34.).contains(&apart(p, home)));
    let foe_at = water(&s, |p| {
        (9. ..11.).contains(&apart(p, at)) && apart(p, home) > 30.
    });
    let away = water(&s, |p| apart(p, home) > 50. && apart(p, foe_at) > 30.);
    s.ships(3, ME, away);
    let boat_at = water(&s, |p| (4. ..8.).contains(&apart(p, away)));
    s.unit(UnitType::FishingBoat, RIVAL, boat_at);
    let own = s.ships(1, ME, at);
    let foes = s.ships(3, RIVAL, foe_at);
    let to = sent(&s.decides(), own[0]).expect("home");
    assert!(apart(to, home) < 8.);
    // It doesn't turn round for the others once it is out of their reach.
    s.t.view.units.retain(|u| !foes.contains(&u.id));
    s.unit_mut(own[0]).moving = true;
    assert!(!told(&s.decides(), &own));
    s.put(&own, home);
    s.unit_mut(own[0]).moving = false;
    assert_eq!(sent(&s.decides(), own[0]), Some(away));
}

#[test]
fn with_a_stronger_fleet_off_the_port_they_wait_where_they_are() {
    let mut s = Strait::new();
    let home = port(&s);
    let own = s.ships(2, ME, home);
    let away = water(&s, |p| apart(p, home) > 50.);
    let more = s.ships(3, ME, away);
    let foe_at = water(&s, |p| (9. ..12.).contains(&apart(p, home)));
    let foes = s.ships(5, RIVAL, foe_at);
    let cmds = s.decides();
    assert!(!told(&cmds, &own) && !told(&cmds, &more), "{cmds:?}");
    // Once that is gone the others come home.
    s.t.view.units.retain(|u| !foes.contains(&u.id));
    let cmds = s.decides();
    let home_at_last = |ship| sent(&cmds, ship).is_some_and(|to| apart(to, home) < 8.);
    assert!(more.into_iter().all(home_at_last), "{cmds:?}");
    // Whoever is there already stays, and doesn't sail out to meet them.
    assert!(!told(&cmds, &own), "{cmds:?}");
}

#[test]
fn ships_on_their_own_meet_what_they_can_and_run_from_the_rest() {
    let alone = |own: usize, theirs: usize| {
        let mut s = Strait::new();
        let home = port(&s);
        let at = water(&s, |p| (30. ..34.).contains(&apart(p, home)));
        let foe_at = water(&s, |p| {
            (9. ..11.).contains(&apart(p, at)) && apart(p, home) > 30.
        });
        let away = water(&s, |p| apart(p, home) > 50. && apart(p, foe_at) > 30.);
        s.ships(6, ME, away);
        let own = s.ships(own, ME, at);
        // Though they were shooting at something ashore.
        own.iter()
            .for_each(|&ship| s.unit_mut(ship).in_range = true);
        s.ships(theirs, RIVAL, foe_at);
        let cmds = s.decides();
        let runs = sent(&cmds, own[0]).is_some_and(|to| apart(to, home) < 8.);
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
    // It leaves with less than a third of its health, and goes back once it
    // has nearly all of it.
    for (health, at, goes) in [
        (30, out, None),
        (29, out, Some(home)),
        (60, home, None),
        (84, home, None),
        (85, home, Some(out)),
    ] {
        s.put(&own[..1], at);
        let unit = s.unit_mut(own[0]);
        (unit.health, unit.hit_points) = (health, 3 * health);
        let cmds = s.decides();
        assert_eq!(strikes(&cmds, own[1]), Some(boat), "{health}");
        let to = sent(&cmds, own[0]);
        assert_eq!(to.is_some(), goes.is_some(), "{health}: {to:?}");
        assert!(to.is_none_or(|to| apart(to, goes.unwrap()) < 8.), "{to:?}");
        let fights = health == 30;
        assert_eq!(strikes(&cmds, own[0]).is_some(), fights, "{health}");
    }
}

#[test]
fn nobody_joins_those_who_mend_in_port() {
    // They are as many as the others, or more, but going nowhere.
    let mut s = Strait::new();
    let home = port(&s);
    let berth = water(&s, |p| (9. ..12.).contains(&apart(p, home)));
    let hurt = s.ships(3, ME, berth);
    for &ship in &hurt {
        let unit = s.unit_mut(ship);
        (unit.health, unit.hit_points) = (60, 180);
    }
    let out = water(&s, |p| (17. ..20.).contains(&apart(p, home)));
    let own = s.ships(2, ME, out);
    let far = water(&s, |p| apart(p, home) > 50.);
    let boat = s.unit(UnitType::FishingBoat, RIVAL, far);
    let cmds = s.decides();
    assert!(own.iter().all(|&ship| strikes(&cmds, ship) == Some(boat)));
    assert!(!told(&cmds, &hurt));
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

/// Past its first attack, with an army that may set out: 14 soldiers.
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
        .inspect(|_| assert_eq!(across.len(), 14))
        .copied()
}

#[test]
fn an_army_rows_past_a_rivals_ships() {
    // They would sink one or two of it, and nobody else could clear the way.
    for own in [0, 4] {
        let (mut s, army) = mustered();
        let home = port(&s);
        let ships = s.ships(own, ME, home);
        let shore = s.off(s.there, 2.);
        s.ships(3, RIVAL, shore);
        let cmds = s.decides();
        assert!(lands(&s, &cmds, &army).is_some(), "{own}");
        // Its own have their own orders, and go along with nobody.
        let along = |cmd: &GameCommand| matches!(cmd, GameCommand::AttackMove { entities, .. } if ships.iter().any(|ship| entities.contains(ship)));
        assert!(!cmds.iter().any(along), "{cmds:?}");
    }
}

#[test]
fn easy_rows_over_as_a_whole_wave_once_it_has_seen_a_rivals_ship() {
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
    assert!(s.t.map.is_land(land.0, land.1) && apart(land, shore) < 8.);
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
fn they_shoot_at_soldiers_and_cities_near_the_shore() {
    // Not further inland, and at nobody and nothing else.
    let goes = |what: &str, inland: f32| {
        let mut s = Strait::new();
        let home = port(&s);
        let own = s.ships(3, ME, home);
        let shore = s.off(s.there, 0.);
        let at = s.toward_the_other(s.there, |_, p| apart(p, shore) < inland);
        match what {
            "a soldier" => drop(s.unit(UnitType::Archer, RIVAL, at)),
            "a citizen" => drop(s.unit(UnitType::Citizen, RIVAL, at)),
            "a town" => drop(s.builds(BuildingType::TownCenter, at, RIVAL)),
            _ => drop(s.builds(BuildingType::Farm, at, RIVAL)),
        }
        sent(&s.decides(), own[0]).is_some_and(|to| apart(to, at) < 9.)
    };
    assert!(goes("a soldier", 4.));
    assert!(!goes("a soldier", 14.));
    assert!(goes("a town", 4.));
    assert!(!goes("a town", 14.));
    assert!(!goes("a citizen", 4.));
    assert!(!goes("a farm", 4.));
}

#[test]
fn with_the_sea_to_themselves_they_go_for_boats_and_then_for_a_dockyard() {
    let mut s = Strait::new();
    let home = port(&s);
    let own = s.ships(3, ME, home);
    s.unit(UnitType::FishingBoat, ME, home);
    let yard = s.dockyard(s.there, RIVAL);
    let yard_at = s.t.view.buildings.last().unwrap().point();
    let fishes = water(&s, |p| apart(p, home) < 40. && apart(p, yard_at) < 14.);
    let further = water(&s, |p| apart(p, home) > 60.);
    let boats = [further, fishes].map(|at| s.unit(UnitType::FishingBoat, RIVAL, at));
    let cmds = s.decides();
    assert!(own
        .iter()
        .all(|&ship| strikes(&cmds, ship) == Some(boats[1])));
    s.t.view.units.retain(|u| !boats.contains(&u.id));
    // To the nearest water they can strike the dockyard from.
    let cmds = s.decides();
    let spot = sent(&cmds, own[0]).expect("to the dockyard");
    assert!(!s.t.map.is_land(spot.0, spot.1));
    assert!(apart(spot, yard_at) <= 5. + 1.5);
    // Whoever is there strikes it, whoever isn't comes.
    let short = water(&s, |p| {
        (9. ..12.).contains(&apart(p, spot)) && apart(p, yard_at) > 12.
    });
    s.put(&own, spot);
    s.put(&own[2..], short);
    let cmds = s.decides();
    assert_eq!(strikes(&cmds, own[0]), Some(yard));
    assert_eq!(sent(&cmds, own[2]), Some(spot));
    // Not with a fleet at sea they couldn't be sure to beat.
    let mut s = Strait::new();
    let own = s.ships(3, ME, home);
    s.dockyard(s.there, RIVAL);
    let away = water(&s, |p| apart(p, home) > 45. && apart(p, yard_at) > 20.);
    s.ships(3, RIVAL, away);
    assert!(!told(&s.decides(), &own));
}

#[test]
fn where_its_ships_are_going_counts_in_the_state_hash_and_is_saved() {
    let mut s = Strait::new();
    // Without a ship there is nothing to it: a match on dry land hashes as
    // it did before there were any.
    s.decides();
    assert_eq!(s.mind.fleet.fingerprint(), None);
    let away = water(&s, |p| (40. ..44.).contains(&apart(p, port(&s))));
    let own = s.ships(3, ME, away);
    assert!(told(&s.decides(), &own));
    let fleet = s.mind.fleet.clone();
    let print = fleet.fingerprint();
    assert!(print.is_some());
    // All of it counts, one thing as well as another.
    let text = ron::to_string(&fleet).unwrap();
    for changed in with_one_change(&text) {
        let other: Fleet = ron::from_str(&changed).unwrap();
        assert_ne!(other.fingerprint(), print, "{changed} for {text}");
    }
    let players = |fleet: &Fleet| {
        let mut players = AiPlayers::default();
        players.add(ME, AiDifficulty::Hard, 1);
        let mind = &mut players.controllers.get_mut(&ME.0).unwrap().mind;
        mind.fleet = fleet.clone();
        players
    };
    let at_sea = players(&fleet);
    let mut others = players(&Fleet::default());
    assert!(!at_sea.fingerprint().eq(others.fingerprint()));
    let text = ron::to_string(&at_sea.saved()).unwrap();
    let saved: Vec<SavedOpponent> = ron::from_str(&text).unwrap();
    assert!(others.restore(&saved));
    assert!(at_sea.fingerprint().eq(others.fingerprint()));
    assert_eq!(others.controllers[&ME.0].mind.fleet, fleet);
    // Nor is there anything to it once they are sunk.
    s.t.view.units.retain(|u| !own.contains(&u.id));
    s.decides();
    assert_eq!(s.mind.fleet.fingerprint(), None);
}
