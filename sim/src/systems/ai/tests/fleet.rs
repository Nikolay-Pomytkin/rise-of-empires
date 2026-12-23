//! Its warships: how many it keeps, whom they meet or leave alone, what they
//! go for, and what its boats and its army do meanwhile.
use super::super::fleet::*;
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
        t.map = GameMap::generate_for_players(MapKind::Islands, 7, 64, 2);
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
        self.t.decide_as(profile, self.now, &mut self.mind)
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
