//! Aircraft: what an opponent bombs and with how many, what it guards and
//! with how much, when it buys any, and that nobody plays any differently
//! without them.
use super::super::air::{look_up, AiSquadrons, GunView, SquadronView};
use super::*;
use crate::tests::air as match_with;
use crate::SimRuntime;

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
    building.hit_points = hp;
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
    turn_orders_as(table, profile, |turn| turn.send_raids())
}

/// `commands`, to compare with others.
fn said(commands: &[GameCommand]) -> String {
    format!("{commands:?}")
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
fn guns_make_it_send_more_or_stay_at_home() {
    let place = (44.0, -8.0);
    let sent = |target: BuildingType, gunners: usize| {
        let mut table = front(INDUSTRIAL);
        for at in [(-8.0, 8.0), (8.0, -8.0)] {
            airfield(&mut table, ME, at, (3, 1));
        }
        standing(&mut table, RIVAL, target, place);
        guns(&mut table, RIVAL, place, gunners);
        raids(&table)
    };
    let (refinery, school) = (BuildingType::Refinery, BuildingType::University);
    assert_eq!(sent(refinery, 0), [(place, 5)]);
    // Two guns bring one down on the way in, so one more goes along.
    assert_eq!(sent(refinery, 2), [(place, 6)]);
    assert_eq!(sent(refinery, 3), []);
    // A university takes as many bombs, but is worth less.
    assert_eq!(sent(school, 0), [(place, 5)]);
    assert_eq!(sent(school, 2), []);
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
fn it_bombs_nothing_where_it_has_never_been() {
    let well = (56.0, 6.0);
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    let mut seen = Exploration::new(table.map.half());
    seen.see(ME, 0.0, 0.0, 45.0);
    table.explored = Some(seen.clone());
    assert_eq!(raids(&table), []);
    seen.see(ME, well.0, well.1, 3.0);
    table.explored = Some(seen);
    assert_eq!(raids(&table), [(well, 3)]);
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
    // One gun does little; three bring down everyone who comes. Its own don't
    // shoot at it.
    guns(&mut table, ME, (58.0, 8.0), 3);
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
fn a_ship_with_guns_for_it_counts_as_guns_do() {
    let (well, off_it) = ((56.0, 6.0), (56.0, 12.0));
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    // An Ironclad can't do anything about aircraft, a Destroyer can.
    units(&mut table, RIVAL, (UnitType::Warship, 3), off_it, 1);
    assert_eq!(raids(&table), [(well, 3)]);
    table.view.units.last_mut().unwrap().tier = 4;
    assert_eq!(raids(&table), []);
    // Out of its sight it may be there still, until somebody has looked.
    let ship = table.view.units.pop().unwrap();
    table.view.remembered.push(Sighting::of(&ship, 0));
    assert_eq!(raids(&table), []);
    table.view.remembered[0].there = false;
    assert_eq!(raids(&table), [(well, 3)]);
    // Its own don't shoot at it.
    units(&mut table, ME, (UnitType::Warship, 4), off_it, 2);
    assert_eq!(raids(&table), [(well, 3)]);
}

/// How far squadrons of `tier` fly.
fn reach_of(tier: u8) -> f32 {
    let data = GameData::embedded();
    let def = data.unit_defs.for_tier(UnitType::Squadron, tier).unwrap();
    def.flight.unwrap().reach
}

#[test]
fn it_goes_only_as_far_as_its_squadrons_fly_and_only_ready_ones() {
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    let far = reach_of(1) - 8.0;
    standing(&mut table, RIVAL, BuildingType::OilWell, (far - 1.0, 8.0));
    assert_eq!(raids(&table), [], "it may be a little farther by then");
    let near = table.view.buildings.last_mut().unwrap();
    near.x = far - 5.0;
    assert_eq!(raids(&table), [((far - 5.0, 8.0), 3)]);
    table.view.sky.squadrons[0].ready = false;
    assert_eq!(raids(&table), [], "one of them is still being armed");
}

#[test]
fn it_sends_no_more_than_it_has_oil_for() {
    let well = (56.0, 6.0);
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    standing(&mut table, RIVAL, BuildingType::OilWell, well);
    table.state.resources.oil = 29;
    assert_eq!(raids(&table), []);
    table.state.resources.oil = 30;
    assert_eq!(raids(&table), [(well, 3)]);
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
        assert!(squadron.ready && !squadron.flying);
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

#[test]
fn it_bombs_no_town_center_no_wonder_and_no_foundation() {
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, ME, (-8.0, 8.0), (3, 1));
    assert_eq!(raids(&table), [], "bombs alone take no city");
    let well = standing(&mut table, RIVAL, BuildingType::OilWell, (56.0, 6.0));
    let foundation = building_mut(&mut table, well);
    (foundation.under_construction, foundation.hit_points) = (true, 90);
    assert_eq!(raids(&table), [], "it is up before they are there");
    let wonder = BuildingType::HangingGardens;
    let gardens = standing(&mut table, RIVAL, wonder, (44.0, -10.0));
    building_mut(&mut table, gardens).hit_points = 300;
    assert_eq!(raids(&table), [], "bombs don't touch it");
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
    // Three by the well, and that is that: the barracks aren't worth it.
    let laid = all_guns(&mut table);
    assert_eq!(laid.len(), 3, "{laid:?}");
    assert!(laid.iter().all(|at| apart(*at, well) <= 6.0), "{laid:?}");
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
    let (well, school) = ((-12.0, -8.0), (12.0, 8.0));
    let mut table = front(INDUSTRIAL);
    standing(&mut table, ME, BuildingType::University, school);
    standing(&mut table, ME, BuildingType::OilWell, well);
    airfield(&mut table, RIVAL, (60.0, 8.0), (3, 1));
    // The well is worth more.
    let first = next_gun(&table, &hard()).unwrap();
    assert!(apart(first, well) <= 6.0, "{first:?}");
    table.building(BuildingType::AntiAirGun, first, true);
    let (progress, orders) = asked_for(&table, &hard(), |turn| turn.guard_the_sky());
    assert_eq!(progress, Progress::Underway);
    assert_eq!(said(&orders), "[]");
    table.view.buildings.last_mut().unwrap().under_construction = false;
    // A refinery is worth more than either, but first the well gets the rest.
    let refinery = (-10.0, 14.0);
    standing(&mut table, ME, BuildingType::Refinery, refinery);
    let by = |gun: &(f32, f32)| {
        let places = [("well", well), ("refinery", refinery), ("school", school)];
        let near = places.iter().filter(|(_, at)| apart(*gun, *at) <= 6.0);
        near.map(|(name, _)| *name)
            .collect::<Vec<_>>()
            .join(" and ")
    };
    let laid: Vec<String> = all_guns(&mut table).iter().map(by).collect();
    assert_eq!(laid[..2], ["well"; 2], "{laid:?}");
    assert_eq!(laid[2..5], ["refinery"; 3], "{laid:?}");
    assert_eq!(laid[5..], ["school"; 3], "{laid:?}");
}

#[test]
fn guns_go_to_whoever_would_go_down_with_a_building_but_not_to_a_castle() {
    let (well, school, keep) = ((-12.0, -8.0), (12.0, 8.0), (-10.0, 14.0));
    let mut table = front(INDUSTRIAL);
    standing(&mut table, ME, BuildingType::OilWell, well);
    let university = standing(&mut table, ME, BuildingType::University, school);
    airfield(&mut table, RIVAL, (60.0, 8.0), (3, 1));
    let by = |table: &Table, at| apart(next_gun(table, &hard()).unwrap(), at) <= 6.0;
    assert!(by(&table, well), "an empty school is worth less");
    scholars(&mut table, ME, university, 2);
    assert!(by(&table, school));
    // It stands more bombs than anyone sends.
    standing(&mut table, ME, BuildingType::Castle, keep);
    assert!(by(&table, school));
}

#[test]
fn guns_stand_by_what_can_be_bombed_where_there_is_room_for_them() {
    let (bombed, gardens, far) = ((-10.0, -6.0), (12.0, 10.0), (-50.0, -50.0));
    let mut table = front(INDUSTRIAL);
    airfield(&mut table, RIVAL, (60.0, 8.0), (3, 1));
    // Bombs take no town center, and don't touch a finished wonder.
    standing(&mut table, ME, BuildingType::HangingGardens, gardens);
    assert_eq!(next_gun(&table, &hard()), None);
    // A well that has been bombed is going up again.
    let well = standing(&mut table, ME, BuildingType::OilWell, bombed);
    building_mut(&mut table, well).under_construction = true;
    let gun = next_gun(&table, &hard()).unwrap();
    assert!(apart(gun, bombed) <= 6.0, "{gun:?}");
    // One in a city it has just taken isn't its own yet.
    building_mut(&mut table, well).assimilating = true;
    assert_eq!(next_gun(&table, &hard()), None);
    building_mut(&mut table, well).assimilating = false;
    // One worth more, but off its land, where it can lay no gun.
    standing(&mut table, ME, BuildingType::Refinery, far);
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
    // Nor farther off than they guard it from, if that is all the room there
    // is.
    for (dx, dz) in (-1..=1).flat_map(|i| (-1..=1).map(move |j| (i, j))) {
        let at = (bombed.0 + 3.0 * dx as f32, bombed.1 + 3.0 * dz as f32);
        standing(&mut table, ME, BuildingType::Barracks, at);
    }
    assert_eq!(next_gun(&table, &hard()), None);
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
fn it_guards_four_places_at_most() {
    let wells = [(-12.0, -6.0), (12.0, 10.0), (-4.0, 16.0), (10.0, -14.0)];
    let more = [(-17.0, 6.0), (17.0, -2.0)];
    let mut table = front(INDUSTRIAL);
    for well in wells.into_iter().chain(more) {
        standing(&mut table, ME, BuildingType::OilWell, well);
    }
    airfield(&mut table, RIVAL, (60.0, 0.0), (3, 1));
    assert_eq!(all_guns(&mut table).len(), 12);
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
            squadron.flying = true;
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
    // Three wells in reach are worth an airfield, two aren't, whatever guns
    // stand by them.
    let mut wells = oil_town(INDUSTRIAL, 60.0);
    let last = wells.view.buildings.len() - 1;
    wells.view.buildings.truncate(last);
    let (progress, _) = asked_for(&wells, &hard(), |turn| turn.scramble());
    assert_eq!(progress, Progress::Ordered);
    wells.view.buildings.truncate(last - 1);
    guns(&mut wells, RIVAL, (60.0, 20.0), 3);
    nothing(&wells, &hard(), "two wells and guns");
    // Engines at its gates are work as well, wherever they come from.
    let mut attacked = oil_town(INDUSTRIAL, 170.0);
    let engines = (UnitType::Trebuchet, 3);
    units(&mut attacked, RIVAL, engines, (30.0, 9.0), 2);
    let (progress, _) = asked_for(&attacked, &hard(), |turn| turn.scramble());
    assert_eq!(progress, Progress::Ordered);
}

#[test]
fn an_airfield_goes_to_the_city_nearest_to_a_rival_with_enough_in_reach() {
    let (capital, nearer) = ((0.0, 0.0), (20.0, 34.0));
    let field = |away: f32, settled: bool| {
        let mut table = oil_town(INDUSTRIAL, away);
        standing(&mut table, ME, BuildingType::TownCenter, nearer);
        table.view.buildings.last_mut().unwrap().assimilating = !settled;
        draw_borders(&mut table);
        let (_, orders) = asked_for(&table, &hard(), |turn| turn.scramble());
        let sites = laid(&orders, BuildingType::Airfield);
        let at = *sites.first().expect("an airfield");
        [capital, nearer].map(|city| apart(at, city) <= 12.0)
    };
    assert_eq!(field(60.0, true), [false, true]);
    assert_eq!(field(60.0, false), [true, false], "a city just taken");
    // Their wells are far to the west: only the capital gets at those.
    assert_eq!(field(-80.0, true), [true, false]);
}

#[test]
fn an_airfield_squeezes_into_a_full_city() {
    let mut table = oil_town(INDUSTRIAL, 60.0);
    // Trees all over it, six tiles apart: nowhere on its tidy grid is it clear
    // of them, but between two rows of them there is just room for one.
    for (i, j) in (-4..=4).flat_map(|i| (-4..=4).map(move |j| (i, j))) {
        let (x, z) = ((6 * i + 1) as f32, (6 * j + 1) as f32);
        if (x, z) != (1.0, 1.0) {
            table.node(ResourceType::Wood, x, z);
        }
    }
    let (_, orders) = asked_for(&table, &hard(), |turn| turn.scramble());
    assert_eq!(laid(&orders, BuildingType::Airfield), [(-2.0, -6.0)]);
}

#[test]
fn an_airfield_may_wait_for_the_better_aircraft_of_its_age() {
    let lays = |order: usize, away: f32| {
        let table = oil_town(order, away);
        let (_, orders) = asked_for(&table, &hard(), |turn| turn.raise_an_air_arm());
        !laid(&orders, BuildingType::Airfield).is_empty()
    };
    // A Biplane doesn't get that far, a Fighter-Bomber does.
    assert!(!lays(INDUSTRIAL, 200.0) && lays(MODERN, 200.0));
    assert!(!lays(MODERN, 250.0));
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
            });
        }
        assert!(!ordered(&table), "{level:?} has all it wants");
        assert_eq!(army(&table), before, "none of them stands in for soldiers");
        // They count toward its people like anyone, though (none of its
        // places are kept for scholars or a scout here).
        table.view.sky.squadrons.pop();
        for unit in [UnitType::Scholar; 3].into_iter().chain([UnitType::Scout]) {
            table.unit(unit, None);
        }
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
fn it_saves_up_for_no_squadron_that_it_has_no_room_for() {
    let mut table = oil_town(INDUSTRIAL, 60.0);
    airfield(&mut table, ME, (-8.0, 8.0), (1, 1));
    table.state.resources.gold = 20;
    let progress = |table: &Table| asked_for(table, &hard(), |turn| turn.scramble()).0;
    assert_eq!(progress(&table), Progress::Saving);
    // Its crews take three places.
    table.state.population_cap = table.state.population + 3;
    assert_eq!(progress(&table), Progress::Saving);
    table.state.population_cap -= 1;
    assert_eq!(progress(&table), Progress::OutOfReach);
}

#[test]
fn squadrons_that_flew_from_an_airfield_it_has_taken_keep_no_berths_there() {
    // It took a rival's airfield while they were out, and remembers them.
    let mut table = oil_town(INDUSTRIAL, 60.0);
    let taken = airfield(&mut table, RIVAL, (-8.0, 8.0), (3, 1));
    building_mut(&mut table, taken).owner = ME;
    let (_, orders) = asked_for(&table, &hard(), |turn| turn.scramble());
    assert!(trains(&orders, UnitType::Squadron), "{}", said(&orders));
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
