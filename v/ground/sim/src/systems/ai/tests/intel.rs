//! What an opponent knows of the others, from what it has had in sight.
use super::super::intel::OLD_NEWS;
use super::*;

const RIVAL: PlayerId = PlayerId(1);
const SECOND: u64 = 20;
const MINUTE: u64 = 60 * SECOND;

/// A world with everyone in it, and one opponent taking it in.
struct Watch {
    world: Table,
    explored: Exploration,
    intel: Intel,
}

impl Watch {
    /// Its own town stands in the middle, a rival's 45 tiles to the east.
    fn new() -> Self {
        let mut world = Table::new();
        let town = world.building(BuildingType::TownCenter, (45., 0.), false);
        world.view.buildings.last_mut().unwrap().owner = RIVAL;
        world.territory = Territory::compute(
            world.map.half(),
            &[
                Claim::new(1, ME, 0., 0.),
                Claim::new(town.0, RIVAL, 45., 0.),
            ],
        );
        Self {
            explored: Exploration::new(world.map.half()),
            world,
            intel: Intel::default(),
        }
    }

    fn theirs(&mut self, unit: UnitType, at: (f32, f32)) -> EntityId {
        let id = self.world.unit(unit, None);
        let view = self.world.view.units.last_mut().unwrap();
        (view.owner, view.x, view.z) = (RIVAL, at.0, at.1);
        id
    }

    fn mine(&mut self, unit: UnitType, at: (f32, f32)) -> EntityId {
        let id = self.world.unit(unit, None);
        let view = self.world.view.units.last_mut().unwrap();
        (view.x, view.z) = at;
        id
    }

    fn builds(&mut self, kind: BuildingType, at: (f32, f32), owner: PlayerId) -> EntityId {
        let id = self.world.building(kind, at, false);
        self.world.view.buildings.last_mut().unwrap().owner = owner;
        id
    }

    fn put(&mut self, unit: EntityId, at: (f32, f32)) {
        let view = self.world.view.units.iter_mut().find(|u| u.id == unit);
        let view = view.expect("somebody");
        (view.x, view.z) = at;
    }

    /// What it knows at tick `now`, having looked around, after the sim has
    /// marked all it sees explored.
    fn looks(&mut self, now: u64) -> WorldView {
        let data = &self.world.data;
        self.explored.see_territory(&self.world.territory);
        for u in self.world.view.units.iter().filter(|u| u.owner == ME) {
            let sight = data.unit_defs.for_type(u.unit_type).unwrap().sight;
            self.explored.see(ME, u.x, u.z, sight);
        }
        for b in self.world.view.buildings.iter().filter(|b| b.owner == ME) {
            let sight = data.building_defs.for_type(b.building_type).unwrap().sight;
            self.explored.see(ME, b.x, b.z, sight);
        }
        let rules = Rules {
            data,
            map: &self.world.map,
            territory: &self.world.territory,
            regions: None,
            waters: None,
            victory: self.world.victory,
            requirements: true,
            market: shared::MarketPrices::default(),
            explored: self.explored.of(ME),
        };
        let sight = Sight::of(ME, &self.world.view, &rules, &Modifiers::default());
        self.intel
            .look_around(ME, &self.world.view, &sight, &rules, now);
        self.intel.view(ME, &self.world.view, &sight)
    }
}

fn units(view: &WorldView) -> Vec<EntityId> {
    view.units.iter().map(|u| u.id).collect()
}

fn buildings(view: &WorldView) -> Vec<EntityId> {
    view.buildings.iter().map(|b| b.id).collect()
}

#[test]
fn what_it_has_in_sight_is_what_the_sim_marks_explored() {
    // The two follow one rule, each in its own way: every tile within a
    // sight radius of its viewer, on the map's edge too.
    let mut dice = Dice(5);
    let mut roll = |span: u64| dice.below(span * 8) as f32 / 8. - span as f32 / 2.;
    for _ in 0..40 {
        let mut table = Table::new();
        table.view.buildings.clear();
        for kind in [UnitType::Scout, UnitType::Infantry, UnitType::Citizen] {
            table.unit(kind, None);
            let unit = table.view.units.last_mut().unwrap();
            (unit.x, unit.z) = (roll(128), roll(128));
        }
        let mut explored = Exploration::new(table.map.half());
        for u in &table.view.units {
            let sight = table.data.unit_defs.for_type(u.unit_type).unwrap().sight;
            explored.see(ME, u.x, u.z, sight);
        }
        let regions = table.map.land_regions();
        let rules = table.rules(Some(&regions));
        let sight = Sight::of(ME, &table.view, &rules, &Modifiers::default());
        for z in -64..=64 {
            for x in -64..=64 {
                let at = (x as f32, z as f32);
                assert_eq!(sight.has(at), explored.has_seen(ME, at.0, at.1), "{at:?}");
            }
        }
        assert!(!sight.has((65., 0.)) && !sight.has((0., -65.)));
    }
}

#[test]
fn rivals_are_seen_only_near_its_own_and_soldiers_remembered_for_a_while() {
    let mut w = Watch::new();
    let soldier = w.theirs(UnitType::Cavalry, (30., 0.));
    let citizen = w.theirs(UnitType::Citizen, (31., 0.));
    let view = w.looks(20);
    assert!(units(&view).is_empty() && view.remembered.is_empty());

    // A scout rides up: everyone about there is seen.
    let scout = w.mine(UnitType::Scout, (22., 0.));
    let view = w.looks(40);
    assert_eq!(units(&view), vec![soldier, citizen, scout]);
    assert!(view.remembered.is_empty(), "in sight, not remembered");

    // It leaves. The soldier is remembered where it stood, the citizen not
    // at all; nobody can know that the soldier has gone elsewhere since.
    w.put(scout, (0., 0.));
    w.put(soldier, (45., 9.));
    let view = w.looks(60);
    assert_eq!(units(&view), vec![scout]);
    let [last] = view.remembered[..] else {
        panic!("{:?}", view.remembered);
    };
    assert_eq!((last.owner, last.unit_type), (RIVAL, UnitType::Cavalry));
    assert_eq!(last.point(), (30., 0.));
    assert!(last.there);

    // Someone looks there again: gone, but still about somewhere.
    w.put(scout, (22., 0.));
    let view = w.looks(80);
    assert_eq!(view.remembered.len(), 1);
    assert!(!view.remembered[0].there);
    w.put(scout, (0., 0.));
    assert!(!w.looks(100).remembered[0].there);

    // Five minutes after it was last seen it is forgotten.
    assert_eq!(w.looks(40 + 5 * MINUTE - 1).remembered.len(), 1);
    assert!(w.looks(40 + 5 * MINUTE).remembered.is_empty());
}

#[test]
fn the_dead_are_not_remembered() {
    let mut w = Watch::new();
    let soldier = w.theirs(UnitType::Archer, (30., 0.));
    let scout = w.mine(UnitType::Scout, (22., 0.));
    w.looks(20);
    w.put(scout, (0., 0.));
    assert_eq!(w.looks(40).remembered.len(), 1);
    w.world.view.units.retain(|u| u.id != soldier);
    assert!(w.looks(60).remembered.is_empty());
}

#[test]
fn nobody_can_tell_who_is_inside_a_castle() {
    let mut w = Watch::new();
    let castle = w.builds(BuildingType::Castle, (30., 0.), RIVAL);
    let inside = w.theirs(UnitType::Archer, (30., 0.));
    let about = w.theirs(UnitType::Archer, (30., 4.));
    w.world.view.units[0].inside = Some(castle);
    let scout = w.mine(UnitType::Scout, (22., 0.));
    let view = w.looks(20);
    assert_eq!(units(&view), vec![about, scout]);
    w.put(scout, (0., 0.));
    assert_eq!(w.looks(40).remembered.len(), 1);
    // One it saw go in is somewhere else as far as it can tell.
    w.world.view.units[1].inside = Some(castle);
    w.put(scout, (22., 0.));
    let view = w.looks(60);
    assert_eq!(units(&view), vec![scout]);
    assert!(!view.remembered[0].there);
    assert!(!units(&view).contains(&inside));
}

#[test]
fn a_city_is_known_by_its_borders_and_other_buildings_by_sight() {
    let mut w = Watch::new();
    let own = w.world.view.buildings[0].id;
    let city = w.world.view.buildings[1].id;
    let castle = w.builds(BuildingType::Castle, (45., 6.), RIVAL);
    assert_eq!(buildings(&w.looks(20)), vec![own]);

    // Its land begins 23 tiles off, and a scout there sees the border.
    let scout = w.mine(UnitType::Scout, (13., 0.));
    let view = w.looks(40);
    assert_eq!(buildings(&view), vec![own, city]);
    assert_eq!(view.news[&city], u64::MAX, "nobody has seen it yet");

    // The town center and the castle, once someone has seen them, for good.
    w.put(scout, (38., 0.));
    let view = w.looks(60);
    assert_eq!(buildings(&view), vec![own, city, castle]);
    assert_eq!(view.news[&city], 0);
    w.put(scout, (0., 0.));
    let view = w.looks(60 + MINUTE);
    assert_eq!(buildings(&view), vec![own, city, castle]);
    assert_eq!(view.news[&city], MINUTE);

    // What goes up there afterwards it knows nothing of...
    let temple = w.builds(BuildingType::Temple, (45., -6.), RIVAL);
    assert!(!buildings(&w.looks(80 + MINUTE)).contains(&temple));
    // ...and what falls is no longer there.
    w.world.view.buildings.retain(|b| b.id != castle);
    assert_eq!(buildings(&w.looks(100 + MINUTE)), vec![own, city]);
}

#[test]
fn it_knows_its_own_buildings_in_other_hands() {
    let mut w = Watch::new();
    let barracks = w.builds(BuildingType::Barracks, (18., 0.), ME);
    w.looks(20);
    w.world.view.buildings.last_mut().unwrap().owner = RIVAL;
    assert!(buildings(&w.looks(40)).contains(&barracks));
}

#[test]
fn everyone_knows_a_finished_wonder() {
    let mut w = Watch::new();
    let gardens = w.builds(BuildingType::HangingGardens, (50., 40.), RIVAL);
    w.world
        .view
        .buildings
        .last_mut()
        .unwrap()
        .under_construction = true;
    assert!(!buildings(&w.looks(20)).contains(&gardens));
    w.world
        .view
        .buildings
        .last_mut()
        .unwrap()
        .under_construction = false;
    assert!(buildings(&w.looks(40)).contains(&gardens));
}

#[test]
fn a_match_saved_before_it_kept_track_knows_what_it_had_explored() {
    let mut w = Watch::new();
    let castle = w.builds(BuildingType::Castle, (45., 6.), RIVAL);
    w.explored.see(ME, 45., 6., 3.);
    assert!(buildings(&w.looks(40)).contains(&castle));
    // Only on taking over: a castle that goes up later has to be seen.
    let later = w.builds(BuildingType::Castle, (45., 5.), RIVAL);
    assert!(!buildings(&w.looks(60)).contains(&later));
}

#[test]
fn it_looks_around_on_the_same_ticks_as_everyone_else() {
    let mut w = Watch::new();
    assert_eq!(w.intel.looks_next(), 20);
    for (now, next) in [(20, 40), (33, 40), (39, 40), (40, 60)] {
        w.looks(now);
        assert_eq!(w.intel.looks_next(), next);
    }
}

/// `saved` with one of its numbers one higher, or one of its flags the other
/// way, for each of them.
pub(super) fn with_one_change(saved: &str) -> Vec<String> {
    let with =
        |start: usize, end: usize, new: &str| format!("{}{new}{}", &saved[..start], &saved[end..]);
    let mut changed = Vec::new();
    let mut end = 0;
    while let Some(first) = saved[end..].find(|c: char| c.is_ascii_digit()) {
        let start = end + first;
        let digits = saved[start..].find(|c: char| !c.is_ascii_digit());
        end = digits.map_or(saved.len(), |digits| start + digits);
        let number: u64 = saved[start..end].parse().unwrap();
        changed.push(with(start, end, &(number + 1).to_string()));
    }
    for (flag, other) in [("true", "false"), ("false", "true")] {
        let flags = saved.match_indices(flag);
        changed.extend(flags.map(|(start, _)| with(start, start + flag.len(), other)));
    }
    changed
}

#[test]
fn all_it_knows_counts_in_the_state_hash_and_is_saved() {
    let mut w = Watch::new();
    let scout = w.mine(UnitType::Scout, (0., 0.));
    let soldier = w.theirs(UnitType::Archer, (40., 0.));
    let mut hashes = BTreeSet::from([w.intel.fingerprint()]);
    let mut differs = |intel: &Intel| {
        assert!(hashes.insert(intel.fingerprint()), "{intel:?}");
        // Saved, read back and sealed it stands for the same.
        let text = ron::to_string(intel).unwrap();
        let mut back: Intel = ron::from_str(&text).unwrap();
        assert_ne!(back.fingerprint(), intel.fingerprint());
        back.seal();
        assert_eq!(&back, intel);
    };
    w.looks(20);
    differs(&w.intel);
    // The city, and the soldier.
    w.put(scout, (34., 0.));
    w.looks(20);
    differs(&w.intel);
    // The same soldier somewhere else, then gone from there.
    w.put(soldier, (41., 0.));
    w.looks(20);
    differs(&w.intel);
    w.put(soldier, (62., 0.));
    w.looks(20);
    differs(&w.intel);
    // A second later.
    w.looks(40);
    differs(&w.intel);
    // Whatever changes in it.
    let text = ron::to_string(&w.intel).unwrap();
    for changed in with_one_change(&text) {
        let mut other: Intel = ron::from_str(&changed).unwrap();
        other.seal();
        let (its, mine) = (other.fingerprint(), w.intel.fingerprint());
        assert_ne!(its, mine, "{changed} for {text}");
    }
    // As part of the opponent, in both.
    let players = |intel: &Intel| {
        let mut players = AiPlayers::default();
        players.add(ME, AiDifficulty::Hard, 1);
        let mind = &mut players.controllers.get_mut(&ME.0).unwrap().mind;
        mind.intel = intel.clone();
        players
    };
    let informed = players(&w.intel);
    let mut others = players(&Intel::default());
    assert!(!informed.fingerprint().eq(others.fingerprint()));
    let text = ron::to_string(&informed.saved()).unwrap();
    let saved: Vec<SavedOpponent> = ron::from_str(&text).unwrap();
    assert!(others.restore(&saved));
    assert!(informed.fingerprint().eq(others.fingerprint()));
    assert_eq!(others.controllers[&ME.0].mind.intel, w.intel);
}

/// An army of nine beside its town, and a rival's city 30 tiles off, held by
/// `there` soldiers it has seen and with `news` of it that old.
fn before_a_city(there: usize, news: u64) -> (Table, AiProfile) {
    let mut t = Table::new();
    let city = t.building(BuildingType::TownCenter, (30., 0.), false);
    t.view.buildings.last_mut().unwrap().owner = RIVAL;
    for _ in 0..9 {
        t.unit(UnitType::Infantry, None);
    }
    for _ in 0..there {
        t.unit(UnitType::Infantry, None);
        let unit = t.view.units.last_mut().unwrap();
        (unit.owner, unit.x) = (RIVAL, 30.);
    }
    t.view.news.insert(city, news);
    let profile = AiProfile {
        strategy: Strategy::Warmonger,
        first_attack: 100,
        soldiers: 9,
        ..AiProfile::for_difficulty(AiDifficulty::Hard)
    };
    (t, profile)
}

fn sets_out(t: &Table, profile: &AiProfile) -> bool {
    let orders = t.decide_as(profile, 100, &mut fresh());
    orders
        .iter()
        .any(|c| matches!(c, GameCommand::AttackMove { .. }))
}

#[test]
fn it_counts_on_a_guard_where_nobody_has_looked_for_long() {
    // Nobody there, as it saw a moment ago: off it goes. Seen that long
    // ago, or never, it reckons with half as many as it has itself.
    for (there, news, goes) in [
        (0, 0, true),
        (0, OLD_NEWS, true),
        (0, OLD_NEWS + 1, true),
        (7, 0, false),
        (7, OLD_NEWS + 1, false),
    ] {
        let (t, profile) = before_a_city(there, news);
        assert_eq!(sets_out(&t, &profile), goes, "{there} seen, {news} ago");
    }
    // Eight can beat the four it counts on, and not those and a barracks.
    let (mut t, profile) = before_a_city(0, u64::MAX);
    assert!(sets_out(&t, &profile));
    t.building(BuildingType::Barracks, (33., 0.), false);
    t.view.buildings.last_mut().unwrap().owner = RIVAL;
    assert!(!sets_out(&t, &profile));
    t.view.news.clear();
    assert!(sets_out(&t, &profile), "the same city, seen just now");
}

#[test]
fn soldiers_it_remembers_hold_a_city_as_those_in_sight_do() {
    let (mut t, profile) = before_a_city(7, 0);
    assert!(!sets_out(&t, &profile));
    // Out of sight, but there a moment ago.
    let guards = t.view.units.split_off(9);
    assert!(sets_out(&t, &profile), "gone for all it knows");
    t.view.remembered = guards.iter().map(|u| Sighting::of(u, 60)).collect();
    assert!(!sets_out(&t, &profile));
    // Of those who have left it since, a quarter may be back in time.
    for guard in &mut t.view.remembered {
        guard.there = false;
    }
    assert!(sets_out(&t, &profile));
}
