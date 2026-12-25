//! What raids do and what stops them, measured in the simulation itself, for
//! setting the aircraft's and the guns' numbers. Not run with the tests:
//!
//! `cargo test -p sim air_lab -- --ignored --nocapture`
//!
//! Every fight is staged from several sides, and the figures are averages.

use super::air::{afield, air_match, at_tier, building, def, raid, squadrons};
use super::combat::{entity, hp, order, RIVAL};
use super::economy::{snapshot, step, ME};
use super::spawn_unit_at;
use crate::*;
use shared::*;

/// Fights staged for each figure.
const SIDES: usize = 8;

/// What stands by the target.
#[derive(Clone, Copy, Debug)]
enum Guard {
    Guns(usize),
    /// Guns of a rival still in the Industrial Age, whoever raids.
    OldGuns(usize),
    /// So many of a unit at a tier, crowded round it.
    Foot(UnitType, u8, usize),
    /// Squadrons at home at an airfield beside it.
    Home(usize),
    /// Squadrons over it already, from an airfield out of the way.
    Cover(usize),
    /// Guns, and squadrons at home as well.
    Both(usize, usize),
}

/// How a raid went.
#[derive(Clone, Copy, Debug, Default)]
struct Outcome {
    damage: f32,
    lost: f32,
    /// Hit points left to those that came home, of all they set out with.
    left: f32,
    /// Of the guard's squadrons.
    guard_lost: f32,
}

/// One raid of `count` squadrons of `tier` on a castle with `guard` by it,
/// set out from the `side`th of the sides.
fn one_raid(tier: u8, count: usize, guard: Guard, side: usize) -> Outcome {
    let age = if tier > 1 {
        "modern_age"
    } else {
        "industrial_age"
    };
    let (mut runtime, bases) = air_match(age);
    for player in [ME, RIVAL] {
        at_tier(&mut runtime, player, UnitType::Squadron, tier);
    }
    let place = afield(&mut runtime, &bases, 80.0);
    let start = bases[0].start;
    // Two fields when one won't hold them.
    let mut fields = Vec::new();
    let mut raiders = Vec::new();
    for field in 0..count.div_ceil(3) {
        let at = (start.0 + 9.0 * field as f32, start.1);
        let base = building(&mut runtime, BuildingType::Airfield, ME, at);
        runtime.capture_snapshot();
        let here = (count - 3 * field).min(3);
        raiders.extend(squadrons(&mut runtime, ME, base, here));
        fields.push(base);
    }
    let castle = building(&mut runtime, BuildingType::Castle, RIVAL, place);
    let turned = |k: usize, of: usize, out: f32| {
        let angle = std::f32::consts::TAU * (k as f32 / of as f32 + side as f32 / SIDES as f32);
        (place.0 + out * angle.cos(), place.1 + out * angle.sin())
    };
    let mut theirs = Vec::new();
    match guard {
        Guard::Guns(guns) | Guard::OldGuns(guns) => {
            if matches!(guard, Guard::OldGuns(_)) {
                let mut world = runtime.sim_world_mut();
                let rival = world.get_player_mut(RIVAL).unwrap();
                rival.current_age = AgeId::new("industrial_age");
            }
            for k in 0..guns {
                let at = turned(k, guns, 3.8);
                building(&mut runtime, BuildingType::AntiAirGun, RIVAL, at);
            }
        }
        Guard::Foot(unit, tier, many) => {
            at_tier(&mut runtime, RIVAL, unit, tier);
            for k in 0..many {
                let ring = 3.0 + (k / 12) as f32;
                spawn_unit_at(&mut runtime, unit, RIVAL, turned(k % 12, 12, ring));
            }
        }
        Guard::Home(many) | Guard::Cover(many) | Guard::Both(_, many) => {
            if let Guard::Both(guns, _) = guard {
                for k in 0..guns {
                    let at = turned(k, guns, 3.8);
                    building(&mut runtime, BuildingType::AntiAirGun, RIVAL, at);
                }
            }
            let home = !matches!(guard, Guard::Cover(_));
            let at = turned(0, 1, if home { 9.0 } else { 48.0 });
            let base = building(&mut runtime, BuildingType::Airfield, RIVAL, at);
            runtime.capture_snapshot();
            theirs = squadrons(&mut runtime, RIVAL, base, many);
            if !home {
                order(
                    &mut runtime,
                    RIVAL,
                    GameCommand::Cover {
                        bases: vec![base],
                        target_x: place.0,
                        target_z: place.1,
                    },
                );
                step(&mut runtime, 20 * 6 + side as u32 * 7);
            }
        }
    }
    step(&mut runtime, 2);
    let whole = hp(&runtime, castle).unwrap();
    order(&mut runtime, ME, raid(&fields, place));
    let flying = |r: &SimRuntime, ids: &[EntityId]| {
        ids.iter()
            .any(|id| entity(r, *id).is_some_and(|e| e.airborne()))
    };
    step(&mut runtime, 20);
    let mut most = 20 * 90;
    while most > 0 && flying(&runtime, &raiders) {
        step(&mut runtime, 1);
        most -= 1;
    }
    let lost = |ids: &[EntityId]| {
        ids.iter()
            .filter(|id| entity(&runtime, **id).is_none())
            .count() as f32
    };
    let left: u32 = raiders.iter().filter_map(|id| hp(&runtime, *id)).sum();
    Outcome {
        damage: (whole - hp(&runtime, castle).unwrap()) as f32,
        lost: lost(&raiders),
        left: left as f32 / (count as u32 * def(tier).hp) as f32,
        guard_lost: lost(&theirs),
    }
}

/// The average of a raid from every side.
fn raids(tier: u8, count: usize, guard: Guard) -> Outcome {
    let mut sum = Outcome::default();
    for side in 0..SIDES {
        let one = one_raid(tier, count, guard, side);
        sum.damage += one.damage;
        sum.lost += one.lost;
        sum.left += one.left;
        sum.guard_lost += one.guard_lost;
    }
    let share = 1.0 / SIDES as f32;
    Outcome {
        damage: sum.damage * share,
        lost: sum.lost * share,
        left: sum.left * share,
        guard_lost: sum.guard_lost * share,
    }
}

/// Run `jobs` on as many threads as the tests may have (`RUST_TEST_THREADS`,
/// or four) and print what each gives, in order.
fn print_all(jobs: Vec<Box<dyn Fn() -> String + Send + Sync>>) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let lines = std::sync::Mutex::new(vec![String::new(); jobs.len()]);
    let threads = std::env::var("RUST_TEST_THREADS")
        .ok()
        .and_then(|threads| threads.parse().ok())
        .unwrap_or(4);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(job) = jobs.get(at) else {
                    return;
                };
                let line = job();
                lines.lock().unwrap()[at] = line;
            });
        }
    });
    for line in lines.into_inner().unwrap() {
        println!("{line}");
    }
}

#[test]
#[ignore = "measures raids for tuning"]
fn air_lab_guns() {
    let mut jobs: Vec<Box<dyn Fn() -> String + Send + Sync>> = Vec::new();
    for tier in [1u8, 2] {
        for count in [1usize, 2, 3, 6] {
            jobs.push(Box::new(move || {
                let row: Vec<String> = (0..=4)
                    .map(|guns| {
                        let o = raids(tier, count, Guard::Guns(guns));
                        format!("{guns}: {:4.0} dmg {:.1} lost", o.damage, o.lost)
                    })
                    .collect();
                format!("tier {tier}, {count} squadrons | guns {}", row.join(" | "))
            }));
        }
    }
    for guns in 1..=5usize {
        jobs.push(Box::new(move || {
            let o = raids(2, 3, Guard::OldGuns(guns));
            format!(
                "tier 2, 3 squadrons against {guns} Industrial guns: {:.0} dmg, {:.1} lost, {:.0}% of hit points left",
                o.damage, o.lost, o.left * 100.0
            )
        }));
    }
    print_all(jobs);
}

#[test]
#[ignore = "measures raids for tuning"]
fn air_lab_foot_and_squadrons() {
    let mut jobs: Vec<Box<dyn Fn() -> String + Send + Sync>> = Vec::new();
    for (tier, foot_tier) in [(1u8, 3u8), (2, 4)] {
        for unit in [UnitType::Archer, UnitType::MountedArcher] {
            for many in [8usize, 16, 24] {
                jobs.push(Box::new(move || {
                    let o = raids(tier, 3, Guard::Foot(unit, foot_tier, many));
                    format!(
                        "tier {tier}, 3 squadrons over {many} {unit:?} of tier {foot_tier}: {:.0} dmg, {:.1} lost, {:.0}% of hit points left",
                        o.damage, o.lost, o.left * 100.0
                    )
                }));
            }
        }
        for many in 1..=3usize {
            for guard in [
                Guard::Home(many),
                Guard::Cover(many),
                Guard::Both(1, many),
                Guard::Both(2, many),
            ] {
                jobs.push(Box::new(move || {
                    let o = raids(tier, 3, guard);
                    format!(
                        "tier {tier}, 3 squadrons against {guard:?}: {:.0} dmg, {:.1} lost, {:.1} of the guard lost",
                        o.damage, o.lost, o.guard_lost
                    )
                }));
            }
        }
    }
    print_all(jobs);
}

#[test]
#[ignore = "prints what it takes to bring each thing down"]
fn air_lab_targets() {
    let data = GameData::embedded();
    for tier in [1u8, 2] {
        let squadron = def(tier);
        let bombs = 3 * squadron.flight.unwrap().bombs;
        println!("Raids of three tier {tier} squadrons to bring down:");
        for kind in BuildingType::ALL.into_iter().filter(|b| !b.is_wonder()) {
            let target = data.building_defs.for_type(kind).unwrap();
            let blow = bombs * squadron.damage_to_building(target.armor, 0);
            let must = if kind == BuildingType::TownCenter {
                target.hp - city_floor(target.hp)
            } else {
                target.hp
            };
            println!(
                "  {:14} {:5} hp: {:.1}, or {} squadrons at once; one citizen mends it in {:.0} s",
                target.name,
                target.hp,
                must as f32 / blow as f32,
                must.div_ceil(blow / 3),
                target.build_ticks as f32 / 20.0
            );
        }
        for unit in [
            UnitType::Catapult,
            UnitType::Trebuchet,
            UnitType::Warship,
            UnitType::HeavyWarship,
            UnitType::FishingBoat,
            UnitType::Infantry,
            UnitType::Archer,
        ] {
            let target = data.unit_defs.for_tier(unit, tier + 2).unwrap();
            let blow = bombs * squadron.damage_to_unit(unit, target.armor, 0);
            println!(
                "  {:14} {:5} hp: {:.1}, or {} squadrons at once",
                target.name,
                target.hp,
                target.hp as f32 / blow as f32,
                target.hp.div_ceil(blow / 3)
            );
        }
    }
}

/// What a Destroyer shoots at aircraft with, if other than its own guns, to
/// try it: attack, range and ticks between bursts.
type Battery = Option<(u32, f32, u32)>;

/// A raid of `count` squadrons on `ships` Destroyers that lie side by side,
/// or on a Battleship they lie round: the ships of those raided that are
/// sunk, and how the raid went.
fn raid_on_ships(
    tier: u8,
    count: usize,
    (ships, escort): (usize, bool),
    battery: Battery,
    side: usize,
) -> (f32, Outcome) {
    let (mut runtime, bases) = air_match("modern_age");
    if let Some((attack, range, cooldown_ticks)) = battery {
        let mut data = runtime.world_mut().resource_mut::<GameData>();
        let defs = &mut data.unit_defs.units;
        let destroyer = defs.iter_mut().find(|def| def.id == "galley_4").unwrap();
        destroyer.flak = Some(crate::data::unit_data::FlakDef {
            attack,
            range,
            cooldown_ticks,
        });
    }
    at_tier(&mut runtime, ME, UnitType::Squadron, tier);
    at_tier(&mut runtime, RIVAL, UnitType::Warship, 4);
    let place = afield(&mut runtime, &bases, 80.0);
    let start = bases[0].start;
    let mut fields = Vec::new();
    let mut raiders = Vec::new();
    for field in 0..count.div_ceil(3) {
        let at = (start.0 + 9.0 * field as f32, start.1);
        let base = building(&mut runtime, BuildingType::Airfield, ME, at);
        runtime.capture_snapshot();
        let here = (count - 3 * field).min(3);
        raiders.extend(squadrons(&mut runtime, ME, base, here));
        fields.push(base);
    }
    let mut fleet: Vec<EntityId> = (0..ships)
        .map(|k| {
            let angle =
                std::f32::consts::TAU * (k as f32 / ships as f32 + side as f32 / SIDES as f32);
            let out = match (escort, ships) {
                (true, _) => 2.0,
                (_, 1) => 0.0,
                _ => 1.0,
            };
            let at = (place.0 + out * angle.cos(), place.1 + out * angle.sin());
            spawn_unit_at(&mut runtime, UnitType::Warship, RIVAL, at)
        })
        .collect();
    if escort {
        at_tier(&mut runtime, RIVAL, UnitType::HeavyWarship, 4);
        fleet = vec![spawn_unit_at(
            &mut runtime,
            UnitType::HeavyWarship,
            RIVAL,
            place,
        )];
    }
    // So that the raids don't all find the guns at the same moment of loading.
    step(&mut runtime, 2 + side as u32);
    let whole: u32 = fleet.iter().filter_map(|id| hp(&runtime, *id)).sum();
    order(&mut runtime, ME, raid(&fields, place));
    step(&mut runtime, 20);
    let mut most = 20 * 90;
    let up = |r: &SimRuntime| {
        raiders
            .iter()
            .any(|id| entity(r, *id).is_some_and(|e| e.airborne()))
    };
    while most > 0 && up(&runtime) {
        step(&mut runtime, 1);
        most -= 1;
    }
    let gone = |ids: &[EntityId]| {
        let gone = ids.iter().filter(|id| entity(&runtime, **id).is_none());
        gone.count() as f32
    };
    let afloat: u32 = fleet.iter().filter_map(|id| hp(&runtime, *id)).sum();
    let left: u32 = raiders.iter().filter_map(|id| hp(&runtime, *id)).sum();
    let outcome = Outcome {
        damage: (whole - afloat) as f32,
        lost: gone(&raiders),
        left: left as f32 / (count as u32 * def(tier).hp) as f32,
        guard_lost: 0.0,
    };
    (gone(&fleet), outcome)
}

/// What the Destroyer's guns are there for, among ships and aircraft of the
/// same age: a full airfield still sinks one that is alone, for a squadron of
/// its own. Two together are not worth attacking, and see such a raid on a
/// Battleship off.
#[test]
fn an_escort_of_destroyers_is_worth_having() {
    for side in [0, 3, 6] {
        let raid = |ships, escort| {
            let (sunk, raid) = raid_on_ships(2, 3, (ships, escort), None, side);
            (sunk, raid.lost)
        };
        assert_eq!(raid(1, false), (1.0, 1.0), "one alone, from side {side}");
        assert_eq!(raid(2, false), (0.0, 3.0), "two, from side {side}");
        assert_eq!(raid(0, true), (1.0, 0.0), "a Battleship, from side {side}");
        assert_eq!(raid(2, true), (0.0, 3.0), "with two, from side {side}");
    }
}

#[test]
#[ignore = "measures raids on warships"]
fn air_lab_destroyers() {
    let mut jobs: Vec<Box<dyn Fn() -> String + Send + Sync>> = Vec::new();
    let batteries: Vec<Battery> = std::env::var("BATTERIES").map_or(vec![None], |list| {
        list.split(',')
            .map(|battery| {
                let n: Vec<f32> = battery.split('/').map(|n| n.parse().unwrap()).collect();
                Some((n[0] as u32, n[1], n[2] as u32))
            })
            .collect()
    });
    let every = [(1u8, false), (2, false), (1, true), (2, true)];
    for battery in batteries {
        for (tier, escort) in every {
            for count in [1usize, 2, 3, 6] {
                jobs.push(Box::new(move || {
                    let row: Vec<String> = (usize::from(!escort)..=3)
                        .map(|ships| {
                            let mut sum = [0.0f32; 4];
                            for side in 0..SIDES {
                                let (sunk, o) =
                                    raid_on_ships(tier, count, (ships, escort), battery, side);
                                let one = [sunk, o.damage, o.lost, o.left];
                                for (all, one) in sum.iter_mut().zip(one) {
                                    *all += one / SIDES as f32;
                                }
                            }
                            let [sunk, damage, lost, left] = sum;
                            format!(
                                "{ships}: {sunk:.1} sunk ({damage:4.0}) {lost:.1} lost ({:3.0}%)",
                                left * 100.0
                            )
                        })
                        .collect();
                    let whom = if escort { "a Battleship and" } else { "" };
                    format!(
                        "{battery:?} tier {tier}, {count} squadrons on {whom} Destroyers {}",
                        row.join(" | ")
                    )
                }));
            }
        }
    }
    print_all(jobs);
}

/// What `cost` comes to, every resource alike.
fn price(cost: &ResourceBundle) -> u32 {
    ResourceType::ALL.map(|kind| cost.get(kind)).iter().sum()
}

fn price_of(kind: BuildingType) -> u32 {
    price(
        &GameData::embedded()
            .building_defs
            .for_type(kind)
            .unwrap()
            .cost,
    )
}

fn all_home(runtime: &SimRuntime, squadrons: &[EntityId]) -> bool {
    squadrons
        .iter()
        .filter_map(|id| entity(runtime, *id)?.air)
        .all(|air| air.phase == AirPhase::Ready)
}

/// A raider with `count` squadrons goes for `guns` guns that stand together,
/// one after another, and trains a new squadron for each one shot down,
/// until no gun is left: raids flown, squadrons lost and flights taken off.
fn clear_guns(tier: u8, count: usize, guns: usize, side: usize) -> [f32; 3] {
    let age = if tier > 1 {
        "modern_age"
    } else {
        "industrial_age"
    };
    let (mut runtime, bases) = air_match(age);
    at_tier(&mut runtime, ME, UnitType::Squadron, tier);
    let place = afield(&mut runtime, &bases, 80.0);
    let start = bases[0].start;
    let fields: Vec<EntityId> = (0..count.div_ceil(3))
        .map(|field| {
            let at = (start.0 + 9.0 * field as f32, start.1);
            building(&mut runtime, BuildingType::Airfield, ME, at)
        })
        .collect();
    runtime.capture_snapshot();
    let mut standing: Vec<EntityId> = (0..guns)
        .map(|k| {
            let angle =
                std::f32::consts::TAU * (k as f32 / guns as f32 + side as f32 / SIDES as f32);
            let out = if guns == 1 { 0.0 } else { 3.0 };
            let at = (place.0 + out * angle.cos(), place.1 + out * angle.sin());
            building(&mut runtime, BuildingType::AntiAirGun, RIVAL, at)
        })
        .collect();
    runtime.capture_snapshot();
    let mut mine: Vec<Vec<EntityId>> = vec![Vec::new(); fields.len()];
    let [mut raids, mut lost, mut flights] = [0.0; 3];
    while !standing.is_empty() && raids < 40.0 {
        for (index, home) in mine.iter_mut().enumerate() {
            let here = (count - 3 * index).min(3);
            home.retain(|id| entity(&runtime, *id).is_some());
            let more = here - home.len();
            if raids > 0.0 {
                lost += more as f32;
            }
            home.extend(squadrons(&mut runtime, ME, fields[index], more));
        }
        runtime.capture_snapshot();
        let flying: Vec<EntityId> = mine.iter().flatten().copied().collect();
        let mark = super::combat::at(&runtime, standing[0]);
        order(&mut runtime, ME, raid(&fields, mark));
        raids += 1.0;
        flights += count as f32;
        step(&mut runtime, 40);
        let mut most = 20 * 120;
        while most > 0 && !all_home(&runtime, &flying) {
            step(&mut runtime, 1);
            most -= 1;
        }
        standing.retain(|gun| entity(&runtime, *gun).is_some());
    }
    let left = mine.iter().flatten().copied();
    lost += left.filter(|id| entity(&runtime, *id).is_none()).count() as f32;
    [raids, lost, flights]
}

#[test]
#[ignore = "measures whether anti-air guns are worth their price"]
fn air_lab_clearing_guns() {
    let mut jobs: Vec<Box<dyn Fn() -> String + Send + Sync>> = Vec::new();
    for (tier, count) in [(1u8, 3usize), (1, 6), (2, 3), (2, 6)] {
        for guns in 1..=4usize {
            jobs.push(Box::new(move || {
                let mut sum = [0.0f32; 3];
                for side in 0..SIDES {
                    for (all, one) in sum.iter_mut().zip(clear_guns(tier, count, guns, side)) {
                        *all += one / SIDES as f32;
                    }
                }
                let [raids, lost, flights] = sum;
                let squadron = def(tier);
                let oil = squadron.flight.unwrap().oil;
                let paid = lost * price(&squadron.cost) as f32 + flights * oil as f32;
                format!(
                    "tier {tier}, {count} squadrons clear {guns} guns: {raids:.1} raids, {lost:.1} lost; \
                     {paid:.0} paid for guns worth {}",
                    guns as u32 * price_of(BuildingType::AntiAirGun)
                )
            }));
        }
    }
    print_all(jobs);
}

/// A player with `fields` full airfields and no soldiers is attacked by an
/// army worth `share` of what the airfields and squadrons cost, `riflemen` of
/// every four Riflemen and the rest Fusiliers. The squadrons bomb whoever is
/// nearest the city whenever they are ready.
fn march_on_airfields(fields: usize, share: f32, riflemen: usize, away: f32) -> String {
    let (mut runtime, bases) = air_match("industrial_age");
    let (start, city) = (bases[0].start, bases[0].town_center);
    runtime
        .world_mut()
        .resource_mut::<crate::systems::Exploration>()
        .see_all(ME);
    let mut homes = Vec::new();
    let mut mine = Vec::new();
    for field in 0..fields {
        let at = (start.0 + 6.0 * field as f32 - 6.0, start.1 - 9.0);
        let base = building(&mut runtime, BuildingType::Airfield, ME, at);
        runtime.capture_snapshot();
        mine.extend(squadrons(&mut runtime, ME, base, 3));
        homes.push(base);
    }
    let air = fields as u32 * (price_of(BuildingType::Airfield) + 3 * price(&def(1).cost));
    let data = GameData::embedded();
    let cost = |unit| price(&data.unit_defs.for_tier(unit, 3).unwrap().cost);
    let each = cost(UnitType::Infantry).max(cost(UnitType::Archer));
    let many = (air as f32 * share / each as f32) as usize;
    for unit in [UnitType::Infantry, UnitType::Archer] {
        at_tier(&mut runtime, RIVAL, unit, 3);
    }
    let from = afield(&mut runtime, &bases, away);
    let army: Vec<EntityId> = (0..many)
        .map(|k| {
            let unit = if k % 4 < riflemen {
                UnitType::Archer
            } else {
                UnitType::Infantry
            };
            let at = (from.0 + (k % 8) as f32, from.1 + (k / 8) as f32);
            spawn_unit_at(&mut runtime, unit, RIVAL, at)
        })
        .collect();
    let attack = GameCommand::Attack {
        entities: army.clone(),
        target: city,
    };
    order(&mut runtime, RIVAL, attack);
    let alive = |r: &SimRuntime, ids: &[EntityId]| {
        ids.iter().filter(|id| entity(r, **id).is_some()).count()
    };
    let mut seconds = 0;
    let mut flights = 0;
    let held = loop {
        let left: Vec<(f32, f32)> = army
            .iter()
            .filter_map(|id| entity(&runtime, *id))
            .map(|e| (e.position[0], e.position[2]))
            .collect();
        if entity(&runtime, city).is_none_or(|e| e.owner != Some(ME)) {
            break false;
        }
        if left.is_empty() || seconds >= 600 {
            break true;
        }
        let ready = mine
            .iter()
            .filter_map(|id| entity(&runtime, *id)?.air)
            .filter(|air| air.phase == AirPhase::Ready)
            .count();
        if ready > 0 {
            let away = |p: &(f32, f32)| shared::distance(p.0, p.1, start.0, start.1);
            let near = left
                .into_iter()
                .min_by(|a, b| away(a).total_cmp(&away(b)))
                .unwrap();
            order(&mut runtime, ME, raid(&homes, near));
            flights += ready;
            step(&mut runtime, 19);
        } else {
            step(&mut runtime, 20);
        }
        seconds += 1;
    };
    format!(
        "{fields} airfields ({air}) against {many} soldiers ({}), {riflemen} in 4 Riflemen: {} after {seconds} s; \
         {} of the army left, {flights} flights, {} of {} squadrons lost",
        many as u32 * each,
        if held { "the city holds" } else { "the city falls" },
        alive(&runtime, &army),
        mine.len() - alive(&runtime, &mine),
        mine.len(),
    )
}

#[test]
#[ignore = "measures what becomes of a player who builds only aircraft"]
fn air_lab_only_aircraft() {
    let mut jobs: Vec<Box<dyn Fn() -> String + Send + Sync>> = Vec::new();
    for fields in [1usize, 2, 3] {
        for share in [0.25f32, 0.5, 1.0] {
            for riflemen in [0usize, 2] {
                jobs.push(Box::new(move || {
                    march_on_airfields(fields, share, riflemen, 80.0)
                }));
            }
        }
    }
    print_all(jobs);
}

/// Processor time this thread has used, in milliseconds. The clock on the
/// wall also counts whatever else a busy computer does in the meantime.
#[cfg(unix)]
fn cpu_ms() -> f64 {
    #[repr(C)]
    struct Time {
        seconds: i64,
        nanos: i64,
    }
    extern "C" {
        fn clock_gettime(clock: i32, time: *mut Time) -> i32;
    }
    /// `CLOCK_THREAD_CPUTIME_ID`.
    const THIS_THREAD: i32 = if cfg!(target_os = "macos") { 16 } else { 3 };
    let mut time = Time {
        seconds: 0,
        nanos: 0,
    };
    // SAFETY: `time` is laid out as the call fills it in on 64-bit systems,
    // and outlives the call.
    unsafe { clock_gettime(THIS_THREAD, &mut time) };
    time.seconds as f64 * 1e3 + time.nanos as f64 / 1e6
}

#[cfg(unix)]
#[test]
#[ignore = "measures how long a tick takes with a sky full of aircraft"]
fn air_lab_tick_time() {
    // Eight humans on the default map, each with an army standing in their
    // town; then each with three airfields besides, covering and raiding
    // their neighbours without a break.
    let run = |fields: usize| {
        let setup = SkirmishSetup {
            extra_humans: 7,
            victory: VictoryCondition::Conquest,
            goals: false,
            ..SkirmishSetup::default()
        };
        let (mut runtime, bases) = SimRuntime::start_match(20, 77, &setup);
        let players: Vec<PlayerId> = (1..=8).map(PlayerId).collect();
        let mut homes: Vec<Vec<EntityId>> = Vec::new();
        for (player, base) in players.iter().zip(&bases) {
            {
                let mut world = runtime.sim_world_mut();
                let state = world.get_player_mut(*player).unwrap();
                state.current_age = AgeId::new("modern_age");
                state.population_cap = 1_000;
                state.resources = ResourceBundle::splat(1_000_000);
            }
            at_tier(&mut runtime, *player, UnitType::Archer, 4);
            for k in 0..60 {
                let spot = (
                    base.start.0 + (k % 10) as f32 - 5.0,
                    base.start.1 + 7.0 + (k / 10) as f32,
                );
                let spot = runtime.map().nearest_land(spot.0, spot.1, 8).unwrap();
                let unit = [UnitType::Archer, UnitType::Infantry][k % 2];
                spawn_unit_at(&mut runtime, unit, *player, spot);
            }
            let mut mine = Vec::new();
            for field in 0..fields {
                let at = (base.start.0 + 6.0 * field as f32 - 6.0, base.start.1 - 9.0);
                let id = building(&mut runtime, BuildingType::Airfield, *player, at);
                runtime.capture_snapshot();
                squadrons(&mut runtime, *player, id, 3);
                mine.push(id);
            }
            runtime
                .world_mut()
                .resource_mut::<crate::systems::Exploration>()
                .see_all(*player);
            homes.push(mine);
        }
        // Everyone's upgrade, so they reach further and stay up longest.
        for player in &players {
            at_tier(&mut runtime, *player, UnitType::Squadron, 2);
        }
        step(&mut runtime, 40);
        let mut up = 0usize;
        let mut times = Vec::new();
        const TICKS: u32 = 1_200;
        for tick in 0..TICKS {
            if tick % 100 == 0 {
                for (index, mine) in homes.iter().enumerate() {
                    let Some((first, rest)) = mine.split_first() else {
                        continue;
                    };
                    let here = bases[index].start;
                    let near = bases
                        .iter()
                        .enumerate()
                        .filter(|(other, _)| *other != index)
                        .map(|(_, base)| base.start)
                        .min_by(|a, b| {
                            let away = |p: &(f32, f32)| shared::distance(p.0, p.1, here.0, here.1);
                            away(a).total_cmp(&away(b))
                        })
                        .unwrap();
                    order(&mut runtime, players[index], raid(rest, near));
                    order(
                        &mut runtime,
                        players[index],
                        GameCommand::Cover {
                            bases: vec![*first],
                            target_x: here.0,
                            target_z: here.1,
                        },
                    );
                }
            }
            // The sim runs on this thread alone.
            let before = cpu_ms();
            runtime.step();
            times.push(cpu_ms() - before);
            up += snapshot(&runtime)
                .entities
                .iter()
                .filter(|e| e.airborne())
                .count();
        }
        (times, up as f64 / f64::from(TICKS))
    };
    // In turn, so whatever slows the machine down falls on all alike.
    let mut all: [Vec<f64>; 3] = Default::default();
    let mut aloft = [0.0; 3];
    for _ in 0..3 {
        for (which, fields) in [0usize, 1, 3].into_iter().enumerate() {
            let (times, up) = run(fields);
            all[which].extend(times);
            aloft[which] = up;
        }
    }
    println!("8 players, 60 soldiers each, ms a tick (median, 95th in 100, 99th):");
    for (which, times) in all.iter_mut().enumerate() {
        times.sort_by(f64::total_cmp);
        let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize];
        println!(
            "{} airfields each, {:.0} squadrons up on average: {:.3} {:.3} {:.3}",
            [0, 1, 3][which],
            aloft[which],
            at(0.5),
            at(0.95),
            at(0.99),
        );
    }
}
