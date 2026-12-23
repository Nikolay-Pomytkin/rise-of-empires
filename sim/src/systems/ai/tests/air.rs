//! Aircraft: what an opponent bombs and with how many, what it guards and
//! with how much, when it buys any, and that nobody plays any differently
//! without them.
use super::super::air::{look_up, AiSquadrons, GunView, SquadronView};
use super::*;
use crate::tests::air as match_with;
use crate::SimRuntime;

const RIVAL: PlayerId = PlayerId(1);
const OTHER: PlayerId = PlayerId(3);
const INDUSTRIAL: usize = 6;
const MODERN: usize = 7;
const LAST: usize = 8;
/// Where the rival's city stands.
const THERE: (f32, f32) = (50.0, 0.0);

/// No longer in its opening, and with nothing it buys for its style's sake.
fn plain(level: AiDifficulty) -> AiProfile {
    AiProfile {
        first_attack: 1_000,
        strategy: match level {
            AiDifficulty::Easy | AiDifficulty::Peaceful => Strategy::Balanced,
            _ => Strategy::Warmonger,
        },
        ..AiProfile::for_difficulty(level)
    }
}

fn hard() -> AiProfile {
    plain(AiDifficulty::Hard)
}

/// `owner`'s finished `kind` at `at`, with all its hit points.
fn standing(table: &mut Table, owner: PlayerId, kind: BuildingType, at: (f32, f32)) -> EntityId {
    let hp = table.data.building_defs.for_type(kind).unwrap().hp;
    let id = table.building(kind, at, false);
    let building = table.view.buildings.last_mut().unwrap();
    building.owner = owner;
    (building.hit_points, building.most_hit_points) = (hp, hp);
    id
}

fn building_mut(table: &mut Table, id: EntityId) -> &mut BuildingView {
    let mut buildings = table.view.buildings.iter_mut();
    buildings.find(|b| b.id == id).unwrap()
}

/// `count` units of `owner`'s at `at`, of `tier`.
fn units(
    table: &mut Table,
    owner: PlayerId,
    (kind, tier): (UnitType, u8),
    at: (f32, f32),
    count: usize,
) -> Vec<EntityId> {
    let hp = table.data.unit_defs.for_tier(kind, tier).unwrap().hp;
    (0..count)
        .map(|_| {
            let id = table.unit(kind, None);
            let unit = table.view.units.last_mut().unwrap();
            (unit.owner, unit.x, unit.z) = (owner, at.0, at.1);
            (unit.hit_points, unit.tier) = (hp, tier);
            if owner != ME {
                table.state.population -= 1;
            }
            id
        })
        .collect()
}

/// An airfield of `owner`'s at `at`, with `count` squadrons of `tier` at home.
fn airfield(
    table: &mut Table,
    owner: PlayerId,
    at: (f32, f32),
    (count, tier): (usize, u8),
) -> EntityId {
    let base = standing(table, owner, BuildingType::Airfield, at);
    for _ in 0..count {
        let id = table.id();
        table.view.sky.squadrons.push(SquadronView {
            id,
            owner,
            at,
            tier,
            base: Some(base),
            flying: false,
            ready: true,
            comes_for: None,
            raids: 0,
        });
        if owner == ME {
            table.state.population += 3;
        }
    }
    base
}

/// Anti-air guns of `owner`'s at `at`, as the Industrial Age has them.
fn guns(table: &mut Table, owner: PlayerId, at: (f32, f32), count: usize) {
    let kind = BuildingType::AntiAirGun;
    let def = table.data.building_defs.for_type(kind).unwrap();
    let (gun, half) = (def.anti_air[0].clone(), def.footprint as f32 / 2.0);
    for _ in 0..count {
        let building = standing(table, owner, kind, at);
        table.view.sky.guns.push(GunView {
            building,
            owner,
            at,
            range: gun.range + half,
            attack: gun.attack,
            every: gun.cooldown_ticks,
        });
    }
}

/// A table in the `order`th age with a rival's city [`THERE`], borders drawn
/// around both, everyone at work, oil coming in and plenty in store.
fn front(order: usize) -> Table {
    let mut table = Table::new();
    let age = table.data.tech_tree.ages[order - 1].id.clone();
    in_age(&mut table, &age);
    table.state.population_cap = 150;
    table.state.resources = ResourceBundle::splat(2_000);
    table.state.storage = ResourceBundle::splat(5_000);
    table.state.income.oil = 60;
    let hp = table
        .data
        .building_defs
        .for_type(BuildingType::TownCenter)
        .unwrap()
        .hp;
    let home = &mut table.view.buildings[0];
    (home.hit_points, home.most_hit_points) = (hp, hp);
    standing(&mut table, RIVAL, BuildingType::TownCenter, THERE);
    // A few on every farm: none of those is worth a bomb.
    for farm in 0..4 {
        let at = (-16.0 + 4.0 * farm as f32, -16.0);
        let farm = standing(&mut table, ME, BuildingType::Farm, at);
        for slot in 0..3 {
            table.worker(farm, slot);
        }
    }
    draw_borders(&mut table);
    table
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

/// What `profile` does with its squadrons at `table`.
fn flown_as(table: &Table, profile: &AiProfile) -> Vec<GameCommand> {
    turn_orders_as(table, profile, |turn| turn.send_raids(&Campaign::default()))
}

/// A campaign of its against `city`, in `phase`.
fn campaign(city: EntityId, phase: &str) -> Campaign {
    let sortie = format!("city:({}),enemy:(1),started:0,main:[],wing:[]", city.0);
    ron::from_str(&format!(
        "(retry_at:0,sortie:Some(({sortie},phase:{phase})))"
    ))
    .unwrap()
}

/// `commands`, to compare with others.
fn said(commands: &[GameCommand]) -> String {
    format!("{commands:?}")
}

/// Whether Hard does just this with its squadrons at `table`.
fn assert_flown(table: &Table, expected: &[GameCommand]) {
    assert_eq!(said(&flown_as(table, &hard())), said(expected));
}

/// The raids Hard sends at `table`: where to, and how many squadrons.
fn raids(table: &Table) -> Vec<((f32, f32), u32)> {
    raids_in(&flown_as(table, &hard()))
}

fn raids_in(commands: &[GameCommand]) -> Vec<((f32, f32), u32)> {
    commands
        .iter()
        .filter_map(|command| match command {
            GameCommand::Raid {
                target_x,
                target_z,
                squadrons,
                ..
            } => Some(((*target_x, *target_z), squadrons.unwrap())),
            _ => None,
        })
        .collect()
}

/// Where Hard lays its next anti-air gun at `table`, if it wants one.
fn next_gun(table: &Table, profile: &AiProfile) -> Option<(f32, f32)> {
    let orders = turn_orders_as(table, profile, |turn| {
        turn.guard_the_sky();
    });
    laid_guns(&orders).first().copied()
}

fn laid_guns(commands: &[GameCommand]) -> Vec<(f32, f32)> {
    commands
        .iter()
        .filter_map(|command| match command {
            GameCommand::Build {
                building_type: BuildingType::AntiAirGun,
                grid_x,
                grid_z,
                ..
            } => Some(grid_position(*grid_x, *grid_z)),
            _ => None,
        })
        .collect()
}

/// Whether there is a free tile all round a gun at `gun` and a building
/// `side` tiles wide at `at`.
fn room_between(gun: (f32, f32), at: (f32, f32), side: u32) -> bool {
    !shared::squares_overlap(gun.0, gun.1, 2, at.0, at.1, side + 2)
}

/// Has Hard lay guns at `table` until it wants no more (they stand at once).
fn all_guns(table: &mut Table) -> Vec<(f32, f32)> {
    let mut laid = Vec::new();
    while let Some(at) = next_gun(table, &hard()) {
        standing(table, ME, BuildingType::AntiAirGun, at);
        laid.push(at);
        assert!(laid.len() < 40, "it never has enough: {laid:?}");
    }
    laid
}

fn apart(a: (f32, f32), b: (f32, f32)) -> f32 {
    shared::distance(a.0, a.1, b.0, b.1)
}

/// Put `count` of `owner`'s scholars into the university `school`.
fn scholars(table: &mut Table, owner: PlayerId, school: EntityId, count: usize) {
    let at = building_mut(table, school);
    let at = (at.x, at.z);
    for id in units(table, owner, (UnitType::Scholar, 1), at, count) {
        let mut units = table.view.units.iter_mut();
        units.find(|u| u.id == id).unwrap().inside = Some(school);
    }
}

#[test]
fn a_raid_takes_as_many_squadrons_as_bring_down_what_it_is_after() {
    let well = (56.0, 6.0);
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (2, 1));
    let id = standing(&mut table, RIVAL, BuildingType::OilWell, well);
    // It takes three loads of bombs: two would only dent it.
    assert_eq!(raids(&table), []);
    building_mut(&mut table, id).hit_points = 500;
    assert_eq!(raids(&table), [(well, 2)]);
    building_mut(&mut table, id).hit_points = 900;
    airfield(&mut table, ME, (8.0, -8.0), (3, 1));
    assert_eq!(raids(&table), [(well, 3)]);
    // From either base, the nearer first, and not one more than it takes.
    let both = flown_as(&table, &hard());
    let GameCommand::Raid { bases, .. } = &both[0] else {
        panic!("{both:?}");
    };
    assert_eq!(bases.len(), 1, "the nearer has three: {bases:?}");
}

#[test]
fn scholars_make_a_university_worth_more_than_a_well() {
    let (well, school) = ((56.0, 6.0), (44.0, -8.0));
    let mut table = front(MODERN);
    // Fighter-Bombers: three bring down a university, two a well.
    table.state.researched_techs.push("squadron_2".to_owned());
    airfield(&mut table, ME, (-8.0, 8.0), (3, 2));
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    let university = standing(&mut table, RIVAL, BuildingType::University, school);
    assert_eq!(raids(&table), [(well, 2)], "an empty one is worth less");
    scholars(&mut table, RIVAL, university, 4);
    assert_eq!(raids(&table), [(school, 3)]);
}

#[test]
fn whoever_works_there_makes_a_camp_worth_bombs() {
    let camp = (50.0, 12.0);
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    let building = standing(&mut table, RIVAL, BuildingType::LumberCamp, camp);
    assert_eq!(raids(&table), []);
    let crew = units(&mut table, RIVAL, (UnitType::Citizen, 1), camp, 9);
    for (slot, id) in crew.into_iter().enumerate() {
        let slot = slot as u32;
        let mut units = table.view.units.iter_mut();
        let citizen = units.find(|u| u.id == id).unwrap();
        citizen.task = Some(Task::Work { building, slot });
    }
    assert_eq!(raids(&table), [(camp, 2)]);
}

#[test]
fn guns_make_it_send_more_or_stay_at_home() {
    let school = (44.0, -8.0);
    let sent = |gunners: usize, inside: usize| {
        let mut table = front(INDUSTRIAL);
        for at in [(-8.0, 8.0), (8.0, -8.0)] {
            airfield(&mut table, ME, at, (3, 1));
        }
        let university = standing(&mut table, RIVAL, BuildingType::University, school);
        scholars(&mut table, RIVAL, university, inside);
        guns(&mut table, RIVAL, school, gunners);
        raids(&table)
    };
    assert_eq!(sent(0, 0), [(school, 5)]);
    // Two guns bring one down on the way in, so one more goes along.
    assert_eq!(sent(2, 4), [(school, 6)]);
    // They are worth more than they cost with nobody inside, but not by much.
    assert_eq!(sent(2, 0), []);
    // Guns they only pass on the way shoot at them as well.
    let well = (56.0, 8.0);
    for (aside, expected) in [(20.0, vec![(well, 3)]), (0.0, vec![])] {
        let mut table = front(INDUSTRIAL);
        airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
        standing(&mut table, RIVAL, BuildingType::OilWell, well);
        guns(&mut table, RIVAL, (24.0, 8.0 + aside), 6);
        assert_eq!(raids(&table), expected, "{aside} tiles from their way");
    }
}

#[test]
fn soldiers_who_shoot_at_aircraft_count_as_long_as_they_have_nobody_to_fight() {
    let well = (56.0, 6.0);
    let mut table = front(MODERN);
    table.state.researched_techs.push("squadron_2".to_owned());
    airfield(&mut table, ME, (-8.0, 8.0), (3, 2));
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    units(&mut table, RIVAL, (UnitType::Infantry, 4), well, 40);
    assert_eq!(raids(&table), [(well, 2)], "these can't");
    units(&mut table, RIVAL, (UnitType::Archer, 4), well, 40);
    assert_eq!(raids(&table), []);
    for soldier in table.view.units.iter_mut().filter(|u| u.owner == RIVAL) {
        soldier.in_range = true;
    }
    assert_eq!(raids(&table), [(well, 2)]);
}

#[test]
fn bombs_are_for_ships_and_engines_and_of_two_alike_the_one_that_takes_fewer() {
    let (sound, damaged) = ((40.0, 20.0), (40.0, -20.0));
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    airfield(&mut table, ME, (8.0, -8.0), (3, 1));
    units(&mut table, RIVAL, (UnitType::Cavalry, 4), (30.0, 0.0), 1);
    assert_eq!(raids(&table), [], "a tank is dear, but hard to hit");
    units(&mut table, RIVAL, (UnitType::Warship, 3), sound, 1);
    units(&mut table, RIVAL, (UnitType::Warship, 3), damaged, 1);
    table.view.units.last_mut().unwrap().hit_points = 200;
    // Each has a raid of its own.
    assert_eq!(raids(&table), [(damaged, 1), (sound, 2)]);
    for squadron in &mut table.view.sky.squadrons[2..] {
        squadron.ready = false;
    }
    assert_eq!(raids(&table), [(damaged, 1)]);
}

#[test]
fn engines_and_ships_it_saw_standing_somewhere_may_still_be_there() {
    let mut table = front(MODERN);
    airfield(&mut table, ME, (-8.0, 8.0), (1, 1));
    let place = (56.0, 20.0);
    let line = (UnitType::Trebuchet, 1);
    let engine = units(&mut table, RIVAL, line, place, 1)[0];
    assert_eq!(raids(&table), [(place, 1)]);
    let parked = table.view.units.pop().unwrap();
    assert_eq!(parked.id, engine);
    // Out of sight for `seconds`, and how it was when it was last seen.
    let after = |seconds: u64, change: &dyn Fn(&mut Sighting)| {
        let mut table = front(MODERN);
        airfield(&mut table, ME, (-8.0, 8.0), (1, 1));
        let mut last = Sighting::of(&parked, 0);
        change(&mut last);
        table.view.remembered.push(last);
        let orders = turn_orders_as(&table, &hard(), |turn| {
            turn.now = seconds * 20;
            turn.send_raids(&Campaign::default());
        });
        raids_in(&orders)
    };
    // At 420 it is worth a raid for two minutes.
    assert_eq!(after(1, &|_| ()), [(place, 1)]);
    assert_eq!(after(120, &|_| ()), [(place, 1)]);
    assert_eq!(after(125, &|_| ()), []);
    // Somebody has looked since, or it was on the move.
    assert_eq!(after(1, &|last| last.there = false), []);
    assert_eq!(after(1, &|last| last.halted = false), []);
    // Infantry aren't worth bombs, seen or remembered.
    let infantry = |last: &mut Sighting| last.unit_type = UnitType::Infantry;
    assert_eq!(after(1, &infantry), []);
}

#[test]
fn siege_engines_on_their_way_to_it_come_first() {
    let (well, engine) = ((56.0, 6.0), (24.0, 10.0));
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    units(&mut table, RIVAL, (UnitType::Catapult, 1), (56.0, -6.0), 1);
    // Parked at home it is worth less than the well.
    assert_eq!(raids(&table), [(well, 3)]);
    let marching = table.view.units.last_mut().unwrap();
    (marching.x, marching.z) = engine;
    // One squadron stops it, and two more can't take the well.
    assert_eq!(raids(&table), [(engine, 1)]);
    // Its own guns don't shoot at them there.
    guns(&mut table, ME, engine, 4);
    assert_eq!(raids(&table), [(engine, 1)]);
}

#[test]
fn it_bombs_nothing_that_costs_it_more_than_it_is_worth() {
    let well = (56.0, 6.0);
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    // A farm isn't worth the oil.
    standing(&mut table, RIVAL, BuildingType::Farm, (44.0, 6.0));
    assert_eq!(raids(&table), []);
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    assert_eq!(raids(&table), [(well, 3)]);
    // One gun does little; three bring down everyone who comes.
    guns(&mut table, RIVAL, (58.0, 8.0), 1);
    assert_eq!(raids(&table), [(well, 3)]);
    guns(&mut table, RIVAL, (58.0, 8.0), 2);
    assert_eq!(raids(&table), []);
    // It goes somewhere else instead, where they don't reach.
    let refinery = (40.0, -10.0);
    airfield(&mut table, ME, (8.0, -8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::Refinery, refinery);
    assert_eq!(raids(&table), [(refinery, 5)]);
}

#[test]
fn squadrons_that_live_by_what_it_is_after_count_as_guns_do() {
    let well = (56.0, 6.0);
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    airfield(&mut table, RIVAL, (52.0, 12.0), (3, 1));
    assert_eq!(raids(&table), []);
    // While those are out or being armed, there is nobody to meet it.
    for squadron in &mut table.view.sky.squadrons {
        squadron.ready = squadron.owner == ME;
    }
    assert_eq!(raids(&table), [(well, 3)]);
}

#[test]
fn it_goes_only_as_far_as_its_squadrons_fly_and_only_ready_ones() {
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::OilWell, (145.0, 8.0));
    assert_eq!(raids(&table), [], "that is farther than they get and back");
    let near = table.view.buildings.last_mut().unwrap();
    near.x = 130.0;
    assert_eq!(raids(&table), [((130.0, 8.0), 3)]);
    table.view.sky.squadrons[0].ready = false;
    assert_eq!(raids(&table), [], "one of them is still being armed");
}

#[test]
fn its_squadrons_stay_to_meet_a_raid_on_what_they_guard() {
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::OilWell, (56.0, 6.0));
    let (near, far) = ((-10.0, -6.0), (-55.0, -20.0));
    airfield(&mut table, RIVAL, (110.0, 0.0), (1, 1));
    let raider = table.view.sky.squadrons.len() - 1;
    for (comes_for, sent) in [
        (None, 1),
        (Some((ME, far)), 1),
        (Some((OTHER, near)), 1),
        (Some((ME, near)), 0),
    ] {
        let raider = &mut table.view.sky.squadrons[raider];
        (raider.flying, raider.ready) = (true, false);
        raider.comes_for = comes_for;
        assert_eq!(raids(&table).len(), sent, "{comes_for:?}");
    }
}

#[test]
fn it_keeps_the_oil_its_next_age_needs() {
    let well = (56.0, 6.0);
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    let tree = &table.data.tech_tree;
    let next = tree.ages[MODERN - 1].cost;
    assert!(next.oil > 0);
    // Everything else for it is there, and the oil just is, too.
    table.state.resources = next;
    assert_eq!(raids(&table), []);
    table.state.resources.oil = next.oil + 30;
    assert_eq!(raids(&table), [(well, 3)]);
    // What it burns is back long before it has the food.
    table.state.resources.oil = next.oil;
    table.state.resources.food = 0;
    table.state.income.food = 300;
    assert_eq!(raids(&table), [(well, 3)]);
    // In its last age there is nothing to keep it for, only to fly on.
    let mut table = front(LAST);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    table.state.resources.oil = 29;
    assert_eq!(raids(&table), []);
    table.state.resources.oil = 30;
    assert_eq!(raids(&table), [(well, 3)]);
}

/// `front` with three squadrons and `news` that old of the rival's city.
fn curious(order: usize, news: u64) -> (Table, EntityId) {
    let mut table = front(order);
    let base = airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    let city = city_at(&table, THERE);
    table.view.news.insert(city, news);
    (table, base)
}

fn city_at(table: &Table, at: (f32, f32)) -> EntityId {
    let mut buildings = table.view.buildings.iter();
    buildings.find(|b| (b.x, b.z) == at).unwrap().id
}

/// One squadron from `base` over `place`.
fn look(base: EntityId, (target_x, target_z): (f32, f32)) -> GameCommand {
    GameCommand::Raid {
        bases: vec![base],
        target_x,
        target_z,
        squadrons: Some(1),
    }
}

#[test]
fn with_nothing_worth_bombs_one_squadron_looks_at_a_city() {
    let minutes = |minutes: u64| minutes * 60 * 20;
    let (mut table, base) = curious(INDUSTRIAL, u64::MAX);
    assert_flown(&table, &[look(base, THERE)]);
    let (old, _) = curious(INDUSTRIAL, minutes(3));
    assert_eq!(raids(&old), [(THERE, 1)]);
    let (fresh, _) = curious(INDUSTRIAL, minutes(3) - 1);
    assert_eq!(raids(&fresh), []);
    // Whatever comes of it, nobody else goes there for a while: no scout
    // either.
    let twice = turn_orders_as(&table, &hard(), |turn| {
        turn.send_raids(&Campaign::default());
        turn.send_raids(&Campaign::default());
        assert!(!turn.wants_a_look(turn.enemy_cities().next().unwrap()));
    });
    assert_eq!(raids_in(&twice), [(THERE, 1)]);
    // A raid comes first, and whoever that leaves has a look.
    let well = (56.0, 20.0);
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    assert_eq!(raids(&table), [(well, 3)]);
    airfield(&mut table, ME, (-8.0, 14.0), (1, 1));
    assert_eq!(raids(&table), [(well, 3), (THERE, 1)]);
    // Neither costs its next age any oil.
    let next = table.data.tech_tree.ages[MODERN - 1].cost;
    table.state.resources = next;
    table.state.resources.oil = next.oil + 39;
    assert_eq!(raids(&table), [(well, 3)]);
    table.state.resources.oil += 1;
    assert_eq!(raids(&table).len(), 2);
}

#[test]
fn it_looks_at_the_nearest_city_its_squadrons_reach() {
    let (mut table, base) = curious(INDUSTRIAL, u64::MAX);
    let more = [(20.0, 50.0), (-4.0, -62.0)];
    for at in more {
        let city = standing(&mut table, RIVAL, BuildingType::TownCenter, at);
        table.view.news.insert(city, u64::MAX);
    }
    assert_flown(&table, &[look(base, more[0])]);
    let city = city_at(&table, more[0]);
    table.view.news.insert(city, 0);
    assert_flown(&table, &[look(base, THERE)]);
    // As far as they fly with a little to spare, and no farther: from corner
    // to corner here is just enough.
    for (x, away, looks) in [(24.0, 146.5, 1), (26.0, 147.6, 0)] {
        let (mut table, base) = curious(INDUSTRIAL, u64::MAX);
        let from = (-60.0, -60.0);
        let field = building_mut(&mut table, base);
        (field.x, field.z) = from;
        let city = city_at(&table, THERE);
        let city = building_mut(&mut table, city);
        (city.x, city.z) = (x, 60.0);
        assert!((apart(from, (x, 60.0)) - away).abs() < 0.1);
        assert_eq!(raids(&table).len(), looks, "{away} tiles away");
    }
}

#[test]
fn it_looks_from_the_nearest_place_it_has_explored() {
    // Nobody can be sent to bomb a place they have never seen.
    let (mut table, base) = curious(INDUSTRIAL, u64::MAX);
    let mut seen = Exploration::new(64);
    seen.see(ME, 0.0, 0.0, 30.0);
    table.explored = Some(seen.clone());
    let edge = turn_orders_as(&table, &hard(), |turn| {
        turn.send_raids(&Campaign::default())
    });
    let [(at, 1)] = raids_in(&edge)[..] else {
        panic!("{edge:?}")
    };
    assert!(seen.has_seen(ME, at.0, at.1), "{at:?}");
    let far = apart(at, THERE);
    for z in -64..=64 {
        for x in -64..=64 {
            let other = (x as f32, z as f32);
            assert!(!seen.has_seen(ME, other.0, other.1) || apart(other, THERE) >= far);
        }
    }
    seen.see(ME, THERE.0, THERE.1 + 6.0, 3.0);
    table.explored = Some(seen);
    let nearer = (THERE.0, THERE.1 + 3.0);
    assert_flown(&table, &[look(base, nearer)]);
    // None of it: it only knows that a city is there.
    let mut seen = Exploration::new(64);
    seen.see(ME, 0.0, 0.0, 3.0);
    table.explored = Some(seen);
    assert_flown(&table, &[]);
}

#[test]
fn nobody_is_sent_to_look_past_guns_that_would_shoot_them_down() {
    let (mut table, base) = curious(INDUSTRIAL, u64::MAX);
    let other = (20.0, 50.0);
    let city = standing(&mut table, RIVAL, BuildingType::TownCenter, other);
    table.view.news.insert(city, u64::MAX);
    assert_flown(&table, &[look(base, other)]);
    // Two guns there are a lot to a single squadron: it looks elsewhere.
    guns(&mut table, RIVAL, (20.0, 44.0), 2);
    assert_flown(&table, &[look(base, THERE)]);
    guns(&mut table, RIVAL, (THERE.0 - 6.0, THERE.1), 2);
    assert_flown(&table, &[]);
}

/// What opponents see of the sky in a match.
fn sky_of(runtime: &mut SimRuntime) -> Sky {
    fn look(
        world: Res<SimWorld>,
        data: Res<GameData>,
        squadrons: AiSquadrons,
        (units, buildings, nodes): (AiUnits, AiBuildings, AiNodes),
        rares: Res<MapRares>,
    ) -> Sky {
        let view = collect_view(&units, &buildings, &nodes, &rares);
        look_up(&squadrons, &view, &world.players, &data)
    }
    use bevy_ecs::system::RunSystemOnce;
    let world = runtime.world_mut();
    world.run_system_once(look).expect("a look at the sky")
}

#[test]
fn it_sees_what_flies_and_what_shoots_at_it() {
    let (raider, victim) = (PlayerId(1), PlayerId(2));
    let (mut runtime, _) = match_with::air_match("industrial_age");
    let (base, squadrons) = match_with::airfield(&mut runtime, raider, (60.0, 60.0), 2);
    let well = (100.0, 110.0);
    match_with::building(&mut runtime, BuildingType::OilWell, victim, well);
    let gun = BuildingType::AntiAirGun;
    let battery = match_with::building(&mut runtime, gun, victim, (60.0, 200.0));
    let seen = &mut runtime.world_mut().resource_mut::<Exploration>();
    seen.see_all(raider);

    let sky = sky_of(&mut runtime);
    assert_eq!(sky.squadrons.len(), 2);
    for (squadron, id) in sky.squadrons.iter().zip(&squadrons) {
        assert_eq!((squadron.id, squadron.owner), (*id, raider));
        assert_eq!((squadron.base, squadron.at), (Some(base), (60.0, 60.0)));
        assert_eq!((squadron.comes_for, squadron.tier), (None, 1));
        assert!(squadron.ready && !squadron.flying && squadron.raids == 0);
    }
    // Nine tiles from its walls, a burst every half second.
    let [gun] = sky.guns[..] else {
        panic!("{:?}", sky.guns)
    };
    assert_eq!((gun.owner, gun.at), (victim, (60.0, 200.0)));
    assert_eq!(gun.building, battery);
    assert_eq!((gun.range, gun.attack, gun.every), (10.0, 40, 10));
    let state = |runtime: &mut SimRuntime, player: PlayerId, age: &str| {
        let mut world = runtime.sim_world_mut();
        world.get_player_mut(player).unwrap().current_age = shared::AgeId::new(age);
    };
    state(&mut runtime, victim, "modern_age");
    let better = sky_of(&mut runtime).guns[0];
    assert_eq!((better.range, better.attack), (12.0, 70));

    // Its owner is told that they come for the well once they are sixty tiles
    // from it, until their bombs are gone.
    let tick = runtime.current_tick() + 1;
    let raid = match_with::raid(&[base], well);
    runtime.enqueue_commands(vec![StampedCommand::new(tick, raider, tick, raid)]);
    let mut stages = Vec::new();
    for _ in 0..60 * 20 {
        runtime.step();
        for s in sky_of(&mut runtime).squadrons {
            let stage = (s.flying, s.comes_for, s.ready);
            if s.id == squadrons[0] && stages.last() != Some(&stage) {
                if s.comes_for.is_some() && !stages.contains(&stage) {
                    let away = apart(s.at, well);
                    assert!((59.0..=60.0).contains(&away), "told at {away}");
                }
                stages.push(stage);
            }
        }
    }
    let told = Some((victim, well));
    let expected = [
        (true, None, false),
        (true, told, false),
        (true, None, false),
        (false, None, false),
        (false, None, true),
    ];
    assert_eq!(stages[stages.len() - 5..], expected, "{stages:?}");
}

/// `front` with its soldiers fighting at the rival's town center.
fn assault(order: usize) -> Table {
    let mut table = front(order);
    units(&mut table, ME, (UnitType::Infantry, 1), (46.0, 0.0), 5);
    for soldier in table.view.units.iter_mut().rev().take(5) {
        (soldier.engaged, soldier.in_range) = (true, true);
    }
    table
}

#[test]
fn it_bombs_the_city_its_army_is_taking_and_only_then() {
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    assert_eq!(raids(&table), [], "bombs alone take no city");
    let mut table = assault(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    // Not while it only knows its borders: nobody can bomb what they have
    // never seen.
    let mut seen = Exploration::new(64);
    seen.see(ME, 0.0, 0.0, 45.0);
    table.explored = Some(seen.clone());
    assert_eq!(raids(&table), []);
    seen.see(ME, THERE.0, THERE.1, 3.0);
    table.explored = Some(seen);
    assert_eq!(raids(&table), [(THERE, 3)]);
    // Even one squadron is a help, until there is no more bombs can do.
    for squadron in &mut table.view.sky.squadrons[1..] {
        squadron.ready = false;
    }
    assert_eq!(raids(&table), [(THERE, 1)]);
    let town = &mut table.view.buildings[1];
    town.hit_points = town.most_hit_points / 4;
    assert_eq!(raids(&table), []);
}

#[test]
fn its_squadrons_stay_for_an_army_closing_in_on_a_city() {
    let (well, engine) = ((44.0, 30.0), (24.0, 10.0));
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    let city = table.view.buildings[1].id;
    let sent = |table: &Table, phase: &str| {
        let campaign = campaign(city, phase);
        raids_in(&turn_orders_as(table, &hard(), |turn| {
            turn.send_raids(&campaign)
        }))
    };
    for phase in ["Gathering", "Crossing", "Holding"] {
        assert_eq!(sent(&table, phase), [(well, 3)], "{phase}");
    }
    let closing_in = ["Closing", "Turning", "Raid(plot:(9),until:99)", "Assault"];
    for phase in closing_in {
        assert_eq!(sent(&table, phase), [], "{phase}");
    }
    // Engines on their way to a city of its own can't wait.
    units(&mut table, RIVAL, (UnitType::Catapult, 1), engine, 1);
    assert_eq!(sent(&table, "Assault"), [(engine, 1)]);
    table.view.units.pop();
    // They are no use to an army at a city they don't get to.
    table.view.buildings[1].x = 170.0;
    assert_eq!(sent(&table, "Assault"), [(well, 3)]);
    // Nobody goes to look at a city meanwhile.
    let (table, _) = curious(INDUSTRIAL, u64::MAX);
    assert_eq!(city_at(&table, THERE), city);
    assert_eq!(sent(&table, "Gathering"), [(THERE, 1)]);
    assert_eq!(sent(&table, "Assault"), []);
}

#[test]
fn what_shoots_back_at_its_army_is_worth_twice_as_much() {
    let (castle, well) = ((58.0, 0.0), (44.0, 30.0));
    let mut table = assault(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    // Bombs can do no more to the town center itself.
    let town = &mut table.view.buildings[1];
    town.hit_points = town.most_hit_points / 4;
    standing(&mut table, RIVAL, BuildingType::Castle, castle);
    // They dent the castle only, but it is what stands in the army's way.
    assert_eq!(raids(&table), [(castle, 3)]);
    // The town center is worth what bombs still take of it: little at first,
    // then more than the castle, however many are inside that. A garrison
    // comes out alive.
    let floor = table.view.buildings[1].hit_points;
    table.view.buildings[1].hit_points = floor + 300;
    assert_eq!(raids(&table), [(castle, 3)]);
    table.view.buildings[1].hit_points = floor + 400;
    assert_eq!(raids(&table), [(THERE, 2), (castle, 1)]);
    let keep = table.view.buildings.last().unwrap().id;
    for id in units(&mut table, RIVAL, (UnitType::Infantry, 3), castle, 5) {
        let mut units = table.view.units.iter_mut();
        units.find(|u| u.id == id).unwrap().inside = Some(keep);
    }
    assert_eq!(raids(&table), [(THERE, 2), (castle, 1)]);
    table.view.buildings[1].hit_points = floor;
    // One that has nothing to do with that takes too many to bring down.
    table.view.buildings.last_mut().unwrap().x = 90.0;
    assert_eq!(raids(&table), [(well, 3)]);
}

#[test]
fn a_foundation_is_worth_bombs_only_if_a_wonder_goes_up_on_it() {
    let site = (44.0, -10.0);
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    let well = standing(&mut table, RIVAL, BuildingType::OilWell, (56.0, 6.0));
    let foundation = building_mut(&mut table, well);
    (foundation.under_construction, foundation.hit_points) = (true, 90);
    assert_eq!(raids(&table), []);
    let gardens = standing(&mut table, RIVAL, BuildingType::HangingGardens, site);
    assert_eq!(raids(&table), [], "bombs don't touch a finished one");
    let foundation = building_mut(&mut table, gardens);
    (foundation.under_construction, foundation.hit_points) = (true, 400);
    // Enough for what goes up while they are on their way as well.
    assert_eq!(raids(&table), [(site, 3)]);
}

#[test]
fn guns_go_together_where_bombs_would_hurt_most() {
    let (well, barracks) = ((-10.0, -6.0), (10.0, 10.0));
    let mut table = front(INDUSTRIAL);
    standing(&mut table, ME, BuildingType::OilWell, well);
    standing(&mut table, ME, BuildingType::Barracks, barracks);
    assert_eq!(next_gun(&table, &hard()), None, "nobody has aircraft");
    airfield(&mut table, RIVAL, (60.0, 8.0), (3, 1));
    for level in [AiDifficulty::Medium, AiDifficulty::Hard] {
        let at = next_gun(&table, &plain(level)).expect("a gun");
        assert!(apart(at, well) <= 6.0, "{level:?}: {at:?}");
    }
    // Two by the well, and that is that, for one airfield nobody has flown
    // from yet.
    let laid = all_guns(&mut table);
    assert_eq!(laid.len(), 2, "{laid:?}");
    assert!(laid.iter().all(|at| apart(*at, well) <= 6.0), "{laid:?}");
    assert!(apart(laid[0], laid[1]) <= 6.0, "{laid:?}");
    // Nobody is shut in by them.
    assert!(laid.iter().all(|at| room_between(*at, well, 3)));
    // Easy leaves the sky alone.
    let mut table = front(INDUSTRIAL);
    standing(&mut table, ME, BuildingType::OilWell, well);
    airfield(&mut table, RIVAL, (60.0, 8.0), (3, 1));
    assert_eq!(next_gun(&table, &plain(AiDifficulty::Easy)), None);
}

#[test]
fn guns_go_up_one_by_one_and_one_place_after_another() {
    let (pair, busy) = ([(-12.0, -8.0), (-12.0, -4.0)], (12.0, 8.0));
    let mut table = front(INDUSTRIAL);
    let [_, second] = pair.map(|at| standing(&mut table, ME, BuildingType::OilWell, at));
    let well = standing(&mut table, ME, BuildingType::OilWell, busy);
    for slot in 0..5 {
        table.worker(well, slot);
    }
    airfield(&mut table, RIVAL, (60.0, 8.0), (3, 1));
    // Two wells side by side are worth more than one with a full crew.
    let first = next_gun(&table, &hard()).unwrap();
    assert!(apart(first, (-12.0, -6.0)) <= 8.0, "{first:?}");
    table.building(BuildingType::AntiAirGun, first, true);
    let (progress, orders) = asked_for(&table, &hard(), |turn| turn.guard_the_sky());
    assert_eq!(progress, Progress::Underway);
    assert_eq!(said(&orders), "[]");
    // One well is worth less, but it needs only one gun more.
    table.view.buildings.last_mut().unwrap().under_construction = false;
    table.view.buildings.retain(|b| b.id != second);
    let next = next_gun(&table, &hard()).unwrap();
    assert!(apart(next, first) <= 12.0, "{next:?} after {first:?}");
    assert!(apart(next, busy) > 12.0, "{next:?}");
}

#[test]
fn guns_stand_by_what_can_be_bombed_where_there_is_room_for_them() {
    let (bombed, gardens, far) = ((-10.0, -6.0), (12.0, 10.0), (-50.0, -50.0));
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, RIVAL, (60.0, 8.0), (3, 1));
    // No bomb touches a finished wonder: rather the town center than that.
    standing(&mut table, ME, BuildingType::HangingGardens, gardens);
    let gun = next_gun(&table, &hard()).unwrap();
    assert!(apart(gun, (0.0, 0.0)) <= 6.0, "{gun:?}");
    // A well that has been bombed is going up again.
    let well = standing(&mut table, ME, BuildingType::OilWell, bombed);
    building_mut(&mut table, well).under_construction = true;
    let gun = next_gun(&table, &hard()).unwrap();
    assert!(apart(gun, bombed) <= 6.0, "{gun:?}");
    // One worth more, but off its land, where it can lay no gun.
    let well = standing(&mut table, ME, BuildingType::OilWell, far);
    for slot in 0..5 {
        table.worker(well, slot);
    }
    let gun = next_gun(&table, &hard()).unwrap();
    assert!(apart(gun, bombed) <= 6.0, "{gun:?}");
    // In a crowded city they go wherever they fit.
    for (i, j) in (-2..=2).flat_map(|i| (-2..=2).map(move |j| (i, j))) {
        if (i, j) != (0, 0) {
            let at = (bombed.0 + 6.0 * i as f32, bombed.1 + 6.0 * j as f32);
            standing(&mut table, ME, BuildingType::Barracks, at);
        }
    }
    let gun = next_gun(&table, &hard()).unwrap();
    assert!(apart(gun, bombed) <= 6.0, "{gun:?}");
    assert!(!room_between(gun, bombed, 3), "{gun:?}");
}

#[test]
fn guns_wait_until_an_airfield_can_get_at_it() {
    let mut table = front(MODERN);
    standing(&mut table, ME, BuildingType::OilWell, (-10.0, -6.0));
    // A Biplane doesn't get that far, a Fighter-Bomber does.
    airfield(&mut table, RIVAL, (170.0, 0.0), (3, 1));
    assert_eq!(next_gun(&table, &hard()), None);
    for squadron in &mut table.view.sky.squadrons {
        squadron.tier = 2;
    }
    assert!(next_gun(&table, &hard()).is_some());
    // An airfield still going up is nothing to answer yet, and one that is up
    // is, with nobody on it.
    table.view.sky.squadrons.clear();
    let field = table.view.buildings.last_mut().unwrap();
    (field.x, field.under_construction) = (60.0, true);
    assert_eq!(next_gun(&table, &hard()), None);
    table.view.buildings.last_mut().unwrap().under_construction = false;
    assert!(next_gun(&table, &hard()).is_some());
}

#[test]
fn it_guards_more_places_the_more_airfields_raid_it_but_never_many() {
    let wells = [(-12.0, -6.0), (12.0, 10.0), (-4.0, 16.0), (10.0, -14.0)];
    let more = [(-17.0, 6.0), (17.0, -2.0)];
    let count = |fields: usize, tier: u8, raids: u32| {
        let mut table = front(INDUSTRIAL);
        for well in wells.into_iter().chain(more) {
            standing(&mut table, ME, BuildingType::OilWell, well);
        }
        for field in 0..fields {
            let at = (60.0, 12.0 * field as f32);
            airfield(&mut table, RIVAL, at, (3, tier));
        }
        for squadron in &mut table.view.sky.squadrons {
            squadron.raids = raids;
        }
        all_guns(&mut table).len()
    };
    // At one place until bombs fall: two against three squadrons, another
    // against three more, and another where they are of the better kind.
    let one_place = [(1, 1), (2, 1), (1, 2), (2, 2), (4, 2)];
    let guns = one_place.map(|(fields, tier)| count(fields, tier, 0));
    assert_eq!(guns, [2, 3, 3, 4, 4]);
    // Then at one more for each raid they come home from, up to four.
    let guns = [1, 2, 3, 9].map(|raids| count(1, 1, raids));
    assert_eq!(guns, [4, 6, 8, 8]);
    // Two airfields have two raids to one, and four places again are all.
    assert_eq!([count(2, 1, 1), count(6, 2, 9)], [9, 16]);
}

#[test]
fn its_guns_leave_room_for_a_well_on_a_free_seep() {
    let well = (-10.0, -6.0);
    let mut table = front(INDUSTRIAL);
    standing(&mut table, ME, BuildingType::OilWell, well);
    airfield(&mut table, RIVAL, (60.0, 8.0), (3, 1));
    let at = next_gun(&table, &hard()).unwrap();
    // One a little farther out: a well fits there beside that gun, but with
    // no free tile between them.
    let seep = (at.0 + (at.0 - well.0) * 0.75, at.1 + (at.1 - well.1) * 0.75);
    assert!(!shared::squares_overlap(at.0, at.1, 2, seep.0, seep.1, 3));
    assert!(!room_between(at, seep, 3));
    table.node(ResourceType::Oil, seep.0, seep.1);
    let other = next_gun(&table, &hard()).unwrap();
    assert!(room_between(other, seep, 3), "{other:?} and {seep:?}");
}

#[test]
fn raiders_overhead_move_none_of_its_soldiers() {
    for level in AiDifficulty::ALL {
        let mut table = front(INDUSTRIAL);
        table.state.resources = ResourceBundle::ZERO;
        table.state.income.oil = 0;
        let well = (-10.0, -6.0);
        standing(&mut table, ME, BuildingType::OilWell, well);
        units(&mut table, ME, (UnitType::Archer, 3), (2.0, 8.0), 9);
        let field = airfield(&mut table, RIVAL, (60.0, 8.0), (3, 1));
        let decide = |table: &Table| {
            let mut mind = fresh();
            let orders = table.decide_as(&plain(level), 5_000, &mut mind);
            (said(&orders), mind)
        };
        let quiet = decide(&table);
        for squadron in &mut table.view.sky.squadrons {
            assert_eq!(squadron.base, Some(field));
            (squadron.at, squadron.ready) = ((-9.0, -6.0), false);
            (squadron.flying, squadron.raids) = (true, 1);
            squadron.comes_for = Some((ME, well));
        }
        assert_eq!(quiet, decide(&table), "{level:?}");
    }
}

/// `front` with an oil well and room for the rest of a town, and rivals' wells
/// `away` tiles to the east: enough to be worth an airfield.
fn oil_town(order: usize, away: f32) -> Table {
    let mut table = front(order);
    standing(&mut table, ME, BuildingType::OilWell, (-10.0, -6.0));
    for z in [-6.0, -2.0, 2.0, 6.0] {
        standing(&mut table, RIVAL, BuildingType::OilWell, (away, z));
    }
    table
}

/// What `profile` lays or orders at `table` when asked `for_it`.
fn asked_for(
    table: &Table,
    profile: &AiProfile,
    for_it: impl FnOnce(&mut Turn) -> Progress,
) -> (Progress, Vec<GameCommand>) {
    let mut progress = Progress::OutOfReach;
    let orders = turn_orders_as(table, profile, |turn| progress = for_it(turn));
    (progress, orders)
}

fn laid(commands: &[GameCommand], kind: BuildingType) -> Vec<(f32, f32)> {
    let sites = commands.iter().filter_map(|command| match command {
        GameCommand::Build {
            building_type,
            grid_x,
            grid_z,
            ..
        } if *building_type == kind => Some(grid_position(*grid_x, *grid_z)),
        _ => None,
    });
    sites.collect()
}

fn researched(commands: &[GameCommand]) -> Vec<String> {
    let techs = commands.iter().filter_map(|command| match command {
        GameCommand::ResearchTech { tech_id, .. } => Some(tech_id.0.clone()),
        _ => None,
    });
    techs.collect()
}

#[test]
fn an_airfield_comes_as_soon_as_its_squadrons_have_work() {
    let near = oil_town(INDUSTRIAL, 60.0);
    for level in [AiDifficulty::Medium, AiDifficulty::Hard] {
        let (progress, orders) = asked_for(&near, &plain(level), |turn| turn.scramble());
        assert_eq!(progress, Progress::Ordered, "{level:?}");
        let fields = laid(&orders, BuildingType::Airfield);
        assert_eq!(fields.len(), 1, "{level:?}");
    }
    let nothing = |table: &Table, profile: &AiProfile, why: &str| {
        let (progress, orders) = asked_for(table, profile, |turn| turn.scramble());
        assert_eq!(progress, Progress::OutOfReach, "{why}");
        assert_eq!(said(&orders), "[]", "{why}");
    };
    nothing(&near, &plain(AiDifficulty::Easy), "Easy has no aircraft");
    let mut dry = oil_town(INDUSTRIAL, 60.0);
    dry.state.income.oil = 0;
    nothing(&dry, &hard(), "no oil comes in");
    nothing(&oil_town(INDUSTRIAL - 1, 60.0), &hard(), "not in its age");
    nothing(&oil_town(INDUSTRIAL, 170.0), &hard(), "too far away");
    let mut poor = oil_town(INDUSTRIAL, 170.0);
    poor.state.resources.gold = 50;
    poor.state.income.gold = 60;
    nothing(&poor, &hard(), "too far away to save up for");
    let mut idle = oil_town(INDUSTRIAL, 170.0);
    airfield(&mut idle, ME, (-8.0, 8.0), (1, 1));
    nothing(&idle, &hard(), "nothing for more squadrons to do");
    nothing(&front(INDUSTRIAL), &hard(), "nothing there to bomb");
    // Engines on their way to it are work as well, wherever they come from.
    let mut attacked = oil_town(INDUSTRIAL, 170.0);
    units(
        &mut attacked,
        RIVAL,
        (UnitType::Trebuchet, 3),
        (30.0, 9.0),
        1,
    );
    let (progress, _) = asked_for(&attacked, &hard(), |turn| turn.scramble());
    assert_eq!(progress, Progress::Ordered);
}

#[test]
fn an_airfield_stands_where_its_squadrons_reach_most() {
    let field = |table: &Table| {
        let (_, orders) = asked_for(table, &hard(), |turn| turn.scramble());
        let sites = laid(&orders, BuildingType::Airfield);
        *sites.first().expect("an airfield")
    };
    // With everything near, by its town center.
    let (x, z) = field(&oil_town(INDUSTRIAL, 60.0));
    assert!(apart((x, z), (0.0, 0.0)) <= 12.0, "({x}, {z})");
    // With their wells just out of reach from there, on the side toward them.
    let table = oil_town(INDUSTRIAL, 158.0);
    let (x, z) = field(&table);
    assert!(apart((x, z), (158.0, 0.0)) <= 150.0, "({x}, {z})");
    // Those near it are in reach from anywhere, so the far ones decide.
    let mut table = oil_town(INDUSTRIAL, 158.0);
    for z in [-6.0, -2.0, 2.0, 6.0] {
        standing(&mut table, RIVAL, BuildingType::OilWell, (60.0, z));
    }
    let (x, z) = field(&table);
    assert!(apart((x, z), (158.0, 0.0)) <= 148.0, "({x}, {z})");
    // And in the city that is nearer to them, if there is one.
    let mut table = oil_town(INDUSTRIAL, 158.0);
    standing(&mut table, ME, BuildingType::TownCenter, (20.0, 34.0));
    draw_borders(&mut table);
    let (x, z) = field(&table);
    assert!(apart((x, z), (20.0, 34.0)) <= 22.0, "({x}, {z})");
}

#[test]
fn it_trains_as_many_squadrons_as_its_level_keeps_besides_its_army() {
    for (level, squadrons) in [(AiDifficulty::Medium, 2), (AiDifficulty::Hard, 3)] {
        let mut table = oil_town(INDUSTRIAL, 60.0);
        let base = airfield(&mut table, ME, (-8.0, 8.0), (0, 1));
        let ordered = |table: &Table| {
            let (_, orders) = asked_for(table, &plain(level), |turn| turn.scramble());
            trains(&orders, UnitType::Squadron)
        };
        let army = |table: &Table| {
            let mut army = (0, 0);
            turn_orders_as(table, &plain(level), |turn| {
                army = (turn.army_wanted(), turn.army_size());
            });
            army
        };
        let before = army(&table);
        for has in 0..squadrons {
            assert!(ordered(&table), "{level:?} with {has}");
            let id = table.id();
            table.view.sky.squadrons.push(SquadronView {
                id,
                owner: ME,
                at: (-8.0, 8.0),
                tier: 1,
                base: Some(base),
                // Out over someone's land, it still has its berth.
                flying: true,
                ready: false,
                comes_for: None,
                raids: 1,
            });
        }
        assert!(!ordered(&table), "{level:?} has all it wants");
        assert_eq!(army(&table), before, "none of them stands in for soldiers");
        // They count toward its people like anyone, though.
        table.view.sky.squadrons.pop();
        table.state.population = table.state.population_cap - 2;
        assert!(!ordered(&table), "there is no room for its crews");
        table.state.population -= 1;
        assert!(ordered(&table));
    }
}

#[test]
fn a_squadron_goes_where_there_is_a_berth_and_only_if_one_more_is_wanted() {
    let mut table = oil_town(LAST, 60.0);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    let second = airfield(&mut table, ME, (8.0, 10.0), (2, 1));
    let orders = |table: &Table, level| {
        let (_, orders) = asked_for(table, &plain(level), |turn| turn.scramble());
        said(&orders)
    };
    let one_there = said(&[GameCommand::QueueUnit {
        building: second,
        unit_type: UnitType::Squadron,
    }]);
    assert_eq!(orders(&table, AiDifficulty::Hard), one_there);
    // Medium keeps two, whatever airfields it has captured, and one that it
    // is training is one of them.
    assert_eq!(orders(&table, AiDifficulty::Medium), "[]");
    let mut table = oil_town(LAST, 60.0);
    let first = airfield(&mut table, ME, (-8.0, 8.0), (1, 1));
    let second = airfield(&mut table, ME, (8.0, 10.0), (0, 1));
    let training = (QueueKind::Unit(UnitType::Squadron), 0);
    building_mut(&mut table, first).queue.push(training);
    assert_eq!(orders(&table, AiDifficulty::Medium), "[]");
    building_mut(&mut table, first).queue.clear();
    assert_ne!(orders(&table, AiDifficulty::Medium), "[]");
    building_mut(&mut table, first).queue_full = true;
    assert!(orders(&table, AiDifficulty::Medium).contains(&second.0.to_string()));
}

#[test]
fn its_fighter_bombers_and_a_second_airfield_wait_for_the_rest() {
    let research = |table: &Table| {
        let (progress, orders) = asked_for(table, &hard(), |turn| turn.raise_an_air_arm());
        (progress, researched(&orders))
    };
    let better = (Progress::Ordered, vec!["squadron_2".to_owned()]);
    let mut table = oil_town(MODERN, 60.0);
    airfield(&mut table, ME, (-8.0, 8.0), (2, 1));
    // Another squadron first, then better ones of all of them.
    let (_, orders) = asked_for(&table, &hard(), |turn| turn.raise_an_air_arm());
    assert!(trains(&orders, UnitType::Squadron) && researched(&orders).is_empty());
    let cap = table.state.population_cap;
    table.state.population_cap = table.state.population + 2;
    assert_eq!(research(&table), better, "with no room for another");
    table.state.population_cap = cap;
    let third = SquadronView {
        id: table.id(),
        ..table.view.sky.squadrons[0]
    };
    table.view.sky.squadrons.push(third);
    assert_eq!(research(&table), better);
    // An age too early there is nothing to learn.
    let mut early = oil_town(INDUSTRIAL, 60.0);
    airfield(&mut early, ME, (-8.0, 8.0), (3, 1));
    assert_eq!(research(&early).1, [""; 0]);

    // Another airfield, in a city without one, once it is in its last age and
    // has its whole army.
    let second = |table: &Table, profile: &AiProfile| {
        let (_, orders) = asked_for(table, profile, |turn| turn.raise_an_air_arm());
        laid(&orders, BuildingType::Airfield)
    };
    let two_cities = |order: usize, whole_army: bool| {
        let mut table = oil_town(order, 60.0);
        table.state.researched_techs.push("squadron_2".to_owned());
        airfield(&mut table, ME, (-8.0, 8.0), (3, 2));
        standing(&mut table, ME, BuildingType::TownCenter, (-10.0, 40.0));
        draw_borders(&mut table);
        let mut army = 0;
        turn_orders_as(&table, &hard(), |turn| army = turn.army_wanted());
        if whole_army {
            let line = (UnitType::Infantry, 4);
            units(&mut table, ME, line, (2.0, 8.0), army as usize);
        }
        table
    };
    assert_eq!(second(&two_cities(LAST, false), &hard()), []);
    assert_eq!(second(&two_cities(MODERN, true), &hard()), []);
    let mut table = two_cities(LAST, true);
    let sites = second(&table, &hard());
    assert_eq!(sites.len(), 1);
    assert!(apart(sites[0], (-10.0, 40.0)) <= 22.0, "{sites:?}");
    // Medium keeps to the one.
    assert_eq!(second(&table, &plain(AiDifficulty::Medium)), []);
    // A third, captured with a city, doesn't make it want more squadrons.
    airfield(&mut table, ME, (-20.0, 30.0), (3, 2));
    airfield(&mut table, ME, (0.0, 48.0), (0, 2));
    let (_, orders) = asked_for(&table, &hard(), |turn| turn.raise_an_air_arm());
    assert_eq!(said(&orders), "[]");
}

/// Hard, without most of what it does besides soldiers and aircraft.
fn single_minded() -> AiProfile {
    AiProfile {
        rides: false,
        improves: false,
        expands: false,
        wonders: 0,
        fortifies: false,
        besieges: false,
        scouts: 0,
        ..hard()
    }
}

/// A plain realm in its last age with nothing left to learn but the
/// Fighter-Bomber, wells of its rivals' in reach, and `soldiers`.
fn realm(soldiers: u32) -> Table {
    let mut table = oil_town(LAST, 60.0);
    for (kind, at) in [
        (BuildingType::Barracks, (10.0, 10.0)),
        (BuildingType::Stable, (10.0, -10.0)),
        (BuildingType::Library, (10.0, 0.0)),
        (BuildingType::Temple, (0.0, -10.0)),
        (BuildingType::Market, (-4.0, 12.0)),
    ] {
        standing(&mut table, ME, kind, at);
    }
    let university = standing(&mut table, ME, BuildingType::University, (4.0, 12.0));
    scholars(&mut table, ME, university, 6);
    let farm = table
        .view
        .buildings
        .iter()
        .find(|b| b.owner == ME && b.building_type == BuildingType::Farm);
    let farm = farm.unwrap().id;
    for slot in 0..70 {
        table.worker(farm, slot);
    }
    let techs = &table.data.tech_tree.techs;
    table.state.researched_techs = techs
        .iter()
        .map(|tech| tech.id.clone())
        .filter(|id| id != "squadron_2")
        .collect();
    let line = (UnitType::Infantry, 4);
    units(&mut table, ME, line, (2.0, 8.0), soldiers as usize);
    table.state.population_cap = 250;
    table
}

/// What it orders at `table` with `gold` and plenty of everything else.
fn spent(table: &mut Table, gold: u32) -> Vec<GameCommand> {
    table.state.resources.gold = gold;
    turn_orders_as(table, &single_minded(), |turn| {
        turn.spend_some();
    })
}

#[test]
fn aircraft_wait_for_the_soldiers_that_keep_it_alive() {
    let (mut floor, mut most, mut gold) = (0, 0, 0);
    turn_orders_as(&realm(0), &single_minded(), |turn| {
        (floor, most) = (turn.army_floor(), turn.most_of_the_army());
        let discount = turn.modifiers().research_discount();
        let tree = &turn.rules.data.tech_tree;
        gold = tree.research_price("squadron_2", discount).unwrap().0.gold;
    });
    assert!(floor < most);
    // With the gold for either, half its army makes it want more soldiers, and
    // most of it better squadrons.
    for (soldiers, learns) in [(floor, false), (most - 1, false), (most, true)] {
        let mut table = realm(soldiers);
        airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
        let orders = spent(&mut table, gold);
        let expected: &[&str] = if learns { &["squadron_2"] } else { &[] };
        assert_eq!(researched(&orders), expected, "{soldiers} of {most}");
        assert_eq!(trains_army(&orders), !learns, "{soldiers} of {most}");
    }
    // The research for its soldiers, which comes earlier, leaves them out.
    let mut table = realm(most);
    let base = airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    for id in units(&mut table, ME, (UnitType::Squadron, 1), (-8.0, 8.0), 3) {
        let mut units = table.view.units.iter_mut();
        units.find(|u| u.id == id).unwrap().inside = Some(base);
    }
    let (progress, orders) = asked_for(&table, &hard(), |turn| turn.upgrade_its_soldiers());
    assert_eq!(
        (progress, said(&orders)),
        (Progress::OutOfReach, "[]".into())
    );
    // An airfield its squadrons have work at comes with half of it.
    let defs = GameData::default().building_defs;
    let gold = defs.for_type(BuildingType::Airfield).unwrap().cost.gold;
    for (soldiers, lays) in [(floor - 1, 0), (floor, 1)] {
        let orders = spent(&mut realm(soldiers), gold);
        let fields = laid(&orders, BuildingType::Airfield);
        assert_eq!(fields.len(), lays, "{soldiers} of {floor}");
    }
}

#[test]
fn guns_wait_for_a_guard_of_soldiers() {
    let mut guard = 0;
    turn_orders_as(&realm(0), &single_minded(), |turn| guard = turn.guard());
    assert!(guard > 1);
    for (soldiers, guns) in [(0, 0), (guard, 1)] {
        let mut table = realm(soldiers);
        airfield(&mut table, RIVAL, (60.0, 12.0), (3, 1));
        let orders = spent(&mut table, 2_000);
        assert_eq!(laid_guns(&orders).len(), guns, "with {soldiers}");
    }
}

#[test]
fn it_settles_nearer_to_rivals_none_of_its_cities_gets_at() {
    // From its capital the best aircraft don't get to them, from a city by its
    // border they would.
    let site = |order: usize, away: f32| {
        let mut table = oil_town(order, away);
        table
            .view
            .buildings
            .retain(|b| b.owner == ME || b.building_type != BuildingType::TownCenter);
        table.state.researched_techs.push("civic_1".to_owned());
        let (_, orders) = asked_for(&table, &hard(), |turn| turn.raise_an_air_arm());
        laid(&orders, BuildingType::TownCenter)
    };
    let near = site(MODERN, 252.0);
    assert_eq!(near.len(), 1);
    assert!(near[0].0 >= 15.0, "toward them: {near:?}");
    // An age before those aircraft it bides its time, and where not even that
    // would help it founds nothing.
    assert_eq!(site(INDUSTRIAL, 252.0), []);
    assert_eq!(site(INDUSTRIAL, 172.0), []);
    assert_eq!(site(MODERN, 300.0), []);
    // With them in reach an airfield will do.
    assert_eq!(site(MODERN, 200.0), []);
}

#[test]
fn nobody_plays_any_differently_until_there_are_aircraft() {
    // Every level in every age, with and without what a flier reads: before
    // the age that has them, whatever stands about; and in it, as long as it
    // has no oil and no rival has an airfield.
    for level in AiDifficulty::ALL {
        for order in 1..=LAST {
            let mut table = oil_town(order, 60.0);
            units(&mut table, RIVAL, (UnitType::Catapult, 1), (24.0, 9.0), 4);
            units(&mut table, ME, (UnitType::Infantry, 1), (2.0, 8.0), 9);
            standing(&mut table, ME, BuildingType::Barracks, (10.0, 10.0));
            if order < INDUSTRIAL {
                airfield(&mut table, RIVAL, (60.0, 12.0), (3, 1));
            } else {
                table.state.income.oil = 0;
            }
            let decide = |profile: AiProfile| {
                let mut mind = fresh();
                let orders = table.decide_as(&profile, 5_000, &mut mind);
                (said(&orders), mind)
            };
            let grounded = AiProfile {
                squadrons: 0,
                airfields: 0,
                ..plain(level)
            };
            assert_eq!(decide(plain(level)), decide(grounded), "{level:?} {order}");
        }
    }
}
