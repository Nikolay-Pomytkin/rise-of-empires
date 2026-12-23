//! Aircraft: what an opponent bombs and with how many, what it guards and
//! with how much, when it buys any, and that nobody plays any differently
//! without them.
use super::super::air::{GunView, SquadronView};
use super::*;

const RIVAL: PlayerId = PlayerId(1);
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
            ready: true,
            bombing: None,
            struck: false,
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
        standing(table, owner, kind, at);
        table.view.sky.guns.push(GunView {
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
    for id in units(&mut table, RIVAL, (UnitType::Scholar, 1), school, 4) {
        let scholar = table.view.units.iter_mut().find(|u| u.id == id).unwrap();
        scholar.inside = Some(university);
    }
    assert_eq!(raids(&table), [(school, 3)]);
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
    let (near, far) = (
        standing(&mut table, ME, BuildingType::OilWell, (-10.0, -6.0)),
        standing(&mut table, ME, BuildingType::OilWell, (-55.0, -20.0)),
    );
    airfield(&mut table, RIVAL, (110.0, 0.0), (1, 1));
    let raider = table.view.sky.squadrons.len() - 1;
    for (bombing, sent) in [(None, 1), (Some(far), 1), (Some(near), 0)] {
        table.view.sky.squadrons[raider].ready = false;
        table.view.sky.squadrons[raider].bombing = bombing;
        assert_eq!(raids(&table).len(), sent, "{bombing:?}");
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

#[test]
fn a_squadron_has_a_look_before_a_raid_on_a_place_it_has_never_been_to() {
    let well = (56.0, 6.0);
    let mut table = front(INDUSTRIAL);
    let base = airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    let mut seen = Exploration::new(64);
    seen.see(ME, 0.0, 0.0, 30.0);
    table.seen = Some(seen.clone());
    let look = GameCommand::Cover {
        bases: vec![base],
        target_x: well.0,
        target_z: well.1,
    };
    assert_flown(&table, &[look]);
    // While it is on its way, that base sends nobody else.
    table.view.sky.covers.push((base, well));
    assert_flown(&table, &[]);
    // Once it has seen the place, everyone comes home, and then they go.
    seen.see(ME, well.0, well.1, 9.0);
    table.seen = Some(seen);
    let stop = GameCommand::Stop {
        entities: vec![base],
    };
    assert_flown(&table, &[stop]);
    table.view.sky.covers.clear();
    assert_eq!(raids(&table), [(well, 3)]);
}

#[test]
fn nobody_is_sent_to_look_past_guns_that_would_shoot_them_down() {
    let well = (56.0, 6.0);
    let mut table = front(INDUSTRIAL);
    let base = airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::Refinery, (70.0, 6.0));
    let refinery = table.view.buildings.last_mut().unwrap();
    refinery.hit_points = 600;
    // On the way there, not at the place itself.
    guns(&mut table, RIVAL, well, 4);
    let mut seen = Exploration::new(64);
    seen.see(ME, 0.0, 0.0, 30.0);
    table.seen = Some(seen);
    assert_flown(&table, &[]);
    // One already under way is called back once there are that many.
    table.view.sky.covers.push((base, (70.0, 6.0)));
    let stop = GameCommand::Stop {
        entities: vec![base],
    };
    assert_flown(&table, &[stop]);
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
    // Easy leaves the sky alone.
    let mut table = front(INDUSTRIAL);
    standing(&mut table, ME, BuildingType::OilWell, well);
    airfield(&mut table, RIVAL, (60.0, 8.0), (3, 1));
    assert_eq!(next_gun(&table, &plain(AiDifficulty::Easy)), None);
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
    let count = |fields: usize, struck: bool| {
        let mut table = front(INDUSTRIAL);
        for well in wells.into_iter().chain(more) {
            standing(&mut table, ME, BuildingType::OilWell, well);
        }
        for field in 0..fields {
            airfield(&mut table, RIVAL, (60.0, 12.0 * field as f32), (3, 1));
        }
        for squadron in &mut table.view.sky.squadrons {
            squadron.struck = struck;
        }
        all_guns(&mut table).len()
    };
    // Two or three guns a place: one until bombs fall, then one more for
    // each airfield they come from.
    assert_eq!(count(1, false), 2);
    assert_eq!(count(1, true), 4);
    let many = [count(2, true), count(3, true), count(6, true)];
    assert!(4 < many[0] && many[0] <= many[1], "{many:?}");
    assert!(many[1] <= 16 && many[2] <= 16, "{many:?}");
}

#[test]
fn its_guns_leave_room_for_a_well_on_a_free_seep() {
    let well = (-10.0, -6.0);
    let mut table = front(INDUSTRIAL);
    standing(&mut table, ME, BuildingType::OilWell, well);
    airfield(&mut table, RIVAL, (60.0, 8.0), (3, 1));
    let at = next_gun(&table, &hard()).unwrap();
    table.node(ResourceType::Oil, at.0, at.1);
    let other = next_gun(&table, &hard()).unwrap();
    assert!(apart(at, other) >= 4.0, "{at:?} and then {other:?}");
}

#[test]
fn raiders_overhead_move_none_of_its_soldiers() {
    for level in AiDifficulty::ALL {
        let mut table = front(INDUSTRIAL);
        table.state.resources = ResourceBundle::ZERO;
        table.state.income.oil = 0;
        let well = standing(&mut table, ME, BuildingType::OilWell, (-10.0, -6.0));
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
            (squadron.bombing, squadron.struck) = (Some(well), true);
        }
        assert_eq!(quiet, decide(&table), "{level:?}");
    }
}
