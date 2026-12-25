//! Everything that can happen to aircraft, at random and at once: raids, cover
//! and calls home, sensible and senseless, while cities change hands, airfields
//! fall, oil runs out and players give up. After every tick a copy of the match
//! that is saved and loaded again now and then has to hold the same world, and
//! nothing may be where it can't be.

use std::collections::BTreeMap;

use super::air::{airfield, at_tier, building};
use super::economy::{snapshot, step};
use super::spawn_unit_at;
use crate::components::{Health, LastHit};
use crate::systems::Exploration;
use crate::*;
use shared::*;

struct Dice(SimRng);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        (self.0.next_u64() % n.max(1) as u64) as usize
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn within(&mut self, reach: f32) -> f32 {
        self.0.range_f32(-reach, reach)
    }

    fn pick<T: Copy>(&mut self, all: &[T]) -> Option<T> {
        (!all.is_empty()).then(|| all[self.below(all.len())])
    }
}

/// What came up, to see that a storm had something of everything in it.
#[derive(Debug, Default)]
struct Tally {
    phases: BTreeMap<String, u32>,
    saves: u32,
    captured: u32,
    fields_lost: u32,
    homeless: u32,
    resigned: u32,
}

impl Tally {
    fn add(&mut self, other: Self) {
        for (phase, times) in other.phases {
            *self.phases.entry(phase).or_default() += times;
        }
        self.saves += other.saves;
        self.captured += other.captured;
        self.fields_lost += other.fields_lost;
        self.homeless += other.homeless;
        self.resigned += other.resigned;
    }
}

const MAPS: [MapKind; 7] = [
    MapKind::Open,
    MapKind::Riverlands,
    MapKind::Islands,
    MapKind::InlandSea,
    MapKind::TwinBays,
    MapKind::EastWest,
    MapKind::NorthSouth,
];

/// Three people and one or two Hard opponents, each with two cities, an
/// airfield in both and something to shoot at aircraft with.
fn front(seed: u64) -> SimRuntime {
    let mut dice = Dice(SimRng::new(seed));
    let setup = SkirmishSetup {
        map: MAPS[seed as usize % MAPS.len()],
        extra_humans: 2,
        victory: VictoryCondition::ALL[seed as usize % VictoryCondition::ALL.len()],
        goals: false,
        requirements: false,
        ..SkirmishSetup::against_ai(1 + (seed % 2) as u8, AiDifficulty::Hard)
    };
    let (mut runtime, bases) = SimRuntime::start_match(20, seed, &setup);
    for (index, base) in bases.iter().enumerate() {
        let player = PlayerId(index as u8 + 1);
        let age = if dice.one_in(3) {
            "industrial_age"
        } else {
            "modern_age"
        };
        {
            let mut world = runtime.sim_world_mut();
            let state = world.get_player_mut(player).expect("a player");
            state.current_age = AgeId::new(age);
            state.population_cap = 300;
            state.resources = ResourceBundle::splat(5000);
        }
        if dice.one_in(2) {
            at_tier(&mut runtime, player, UnitType::Squadron, 2);
        }
        at_tier(&mut runtime, player, UnitType::Archer, 4);
        at_tier(&mut runtime, player, UnitType::Warship, 4);
        runtime.capture_snapshot();
        let (x, z) = base.start;
        airfield(&mut runtime, player, (x + 14.0, z), 3);
        // Another city nearer to the middle.
        let out = ((x * 0.55).round(), (z * 0.55).round());
        building(&mut runtime, BuildingType::TownCenter, player, out);
        airfield(&mut runtime, player, (out.0 + 9.0, out.1), 3);
        for (kind, dx, dz) in [
            (BuildingType::AntiAirGun, -7.0, 0.0),
            (BuildingType::University, 0.0, 9.0),
            (BuildingType::Castle, 0.0, -9.0),
            (BuildingType::OilWell, -9.0, -9.0),
        ] {
            building(&mut runtime, kind, player, (out.0 + dx, out.1 + dz));
        }
        for (unit, count) in [
            (UnitType::Archer, 6),
            (UnitType::Catapult, 2),
            (UnitType::Warship, 2),
        ] {
            for i in 0..count {
                let at = (out.0 - 4.0 + i as f32, out.1 + 5.0);
                spawn_unit_at(&mut runtime, unit, player, at);
            }
        }
    }
    let mut seen = runtime.world_mut().resource_mut::<Exploration>();
    for index in 0..bases.len() {
        seen.see_all(PlayerId(index as u8 + 1));
    }
    runtime.capture_snapshot();
    runtime
}

fn playing(world: &WorldSnapshot) -> Vec<PlayerId> {
    let standing = |p: &&PlayerSnapshot| p.status == PlayerStatus::Playing;
    world
        .players
        .iter()
        .filter(standing)
        .map(|p| p.id)
        .collect()
}

/// What `player` orders next.
fn order_of(world: &WorldSnapshot, dice: &mut Dice, player: PlayerId) -> GameCommand {
    let fields = |mine: bool| -> Vec<EntityId> {
        let all = world.entities.iter().filter(|e| e.air_base.is_some());
        let some = all.filter(|e| (e.owner == Some(player)) == mine);
        some.map(|e| e.id).collect()
    };
    let (own, others) = (fields(true), fields(false));
    let mut bases = Vec::new();
    for _ in 0..1 + dice.below(4) {
        let base = match dice.below(12) {
            0 => dice.pick(&others),
            1 => Some(EntityId(dice.0.next_u64() % 4000)),
            _ => dice.pick(&own),
        };
        bases.extend(base);
    }
    let field = dice.pick(&own).unwrap_or(EntityId(7));
    let things: Vec<[f32; 3]> = world
        .entities
        .iter()
        .filter(|e| e.owner != Some(player))
        .map(|e| e.position)
        .collect();
    let (target_x, target_z) = match dice.below(14) {
        0 => (f32::NAN, 0.0),
        1 => (1.0e9, -1.0e9),
        2 => (dice.within(250.0), dice.within(250.0)),
        _ => {
            let [x, _, z] = dice.pick(&things).unwrap_or_default();
            (x + dice.within(4.0), z + dice.within(4.0))
        }
    };
    match dice.below(12) {
        0..=5 => GameCommand::Raid {
            bases,
            target_x,
            target_z,
            squadrons: dice
                .pick(&[None, None, Some(0), Some(1), Some(2), Some(u32::MAX)])
                .flatten(),
        },
        6..=7 => GameCommand::Cover {
            bases,
            target_x,
            target_z,
        },
        8 => GameCommand::Stop { entities: bases },
        9..=10 => GameCommand::QueueUnit {
            building: field,
            unit_type: UnitType::Squadron,
        },
        _ if dice.one_in(2) => GameCommand::CancelProduction {
            building: field,
            queue_index: dice.below(3),
        },
        _ => GameCommand::ResearchTech {
            building: field,
            tech_id: TechId::new("squadron_2"),
        },
    }
}

/// Something nobody ordered.
#[derive(Clone, Copy, Debug)]
enum Blow {
    /// It is struck down by them.
    Down(EntityId, PlayerId),
    /// They have so much oil now.
    Oil(PlayerId, u32),
    /// They get another airfield there.
    Field(PlayerId, (f32, f32)),
}

fn blow_of(world: &WorldSnapshot, dice: &mut Dice, tally: &mut Tally) -> Option<Blow> {
    let standing = playing(world);
    let by = dice.pick(&standing)?;
    match dice.below(700) {
        0..=5 => {
            let theirs = world
                .entities
                .iter()
                .filter(|e| e.owner.is_some_and(|owner| owner != by) && e.construction.is_none());
            let wanted: &[BuildingType] = match dice.below(5) {
                0 => &[BuildingType::TownCenter],
                1..=3 => &[BuildingType::Airfield],
                _ => &[BuildingType::OilWell, BuildingType::Castle],
            };
            let hit: Vec<(EntityId, BuildingType)> = theirs
                .filter_map(|e| match e.entity_type {
                    EntityType::Building(kind) if wanted.contains(&kind) => Some((e.id, kind)),
                    _ => None,
                })
                .collect();
            let (id, kind) = dice.pick(&hit)?;
            match kind {
                BuildingType::TownCenter => tally.captured += 1,
                BuildingType::Airfield => tally.fields_lost += 1,
                _ => {}
            }
            Some(Blow::Down(id, by))
        }
        6..=10 => {
            let aloft = world.entities.iter().filter(|e| e.airborne());
            let aloft: Vec<EntityId> = aloft.map(|e| e.id).collect();
            Some(Blow::Down(dice.pick(&aloft)?, by))
        }
        11..=16 => Some(Blow::Oil(by, dice.pick(&[0, 9, 10, 35, 5000, 5000])?)),
        17..=20 => {
            let town = |e: &&EntitySnapshot| {
                e.owner == Some(by)
                    && e.entity_type == EntityType::Building(BuildingType::TownCenter)
            };
            let towns: Vec<[f32; 3]> = world
                .entities
                .iter()
                .filter(town)
                .map(|e| e.position)
                .collect();
            let [x, _, z] = dice.pick(&towns)?;
            let at = (x + dice.within(20.0), z + dice.within(20.0));
            Some(Blow::Field(by, (at.0.round(), at.1.round())))
        }
        _ => None,
    }
}

fn strike(runtime: &mut SimRuntime, blow: Blow) {
    match blow {
        Blow::Down(id, by) => {
            let entity = runtime.sim_world_mut().get_bevy_entity(id).unwrap();
            let mut target = runtime.world_mut().entity_mut(entity);
            target.get_mut::<Health>().unwrap().current = 0;
            target.insert(LastHit(by));
        }
        Blow::Oil(player, oil) => {
            let mut world = runtime.sim_world_mut();
            world.get_player_mut(player).unwrap().resources.oil = oil;
        }
        Blow::Field(player, at) => {
            airfield(runtime, player, at, 2);
        }
    }
}

/// What can't be. `since` is how long each squadron has been doing what it does
/// in the air.
fn impossible(
    runtime: &SimRuntime,
    since: &mut BTreeMap<EntityId, (AirPhase, u32)>,
) -> Option<String> {
    let world = snapshot(runtime);
    let half = runtime.map().half() as f32;
    let find = |id: EntityId| {
        let index = world.entities.binary_search_by_key(&id, |e| e.id).ok()?;
        Some(&world.entities[index])
    };
    let mut housed: BTreeMap<EntityId, u32> = BTreeMap::new();
    let mut people: BTreeMap<PlayerId, u32> = BTreeMap::new();
    let mut flies = BTreeMap::new();
    for e in &world.entities {
        if let (EntityType::Unit(unit), Some(owner)) = (e.entity_type, e.owner) {
            let def = runtime.unit_def(unit)?;
            *people.entry(owner).or_default() += def.population;
        }
        let Some(air) = e.air else { continue };
        let wrong = |what: &str| Some(format!("{what}: {e:?}"));
        let on_the_map = |at: f32| at.is_finite() && at.abs() <= half;
        if !on_the_map(e.position[0]) || !on_the_map(e.position[2]) {
            return wrong("off the map");
        }
        let [hx, hz] = air.heading;
        if ((hx * hx + hz * hz).sqrt() - 1.0).abs() > 1.0e-3 {
            return wrong("heads nowhere");
        }
        if e.inside.is_some() == air.phase.airborne() {
            return wrong("inside and in the air, or neither");
        }
        if let Some(base) = e.inside {
            let Some(field) = find(base) else {
                return wrong("at a base that is gone");
            };
            if air.base != Some(base) || field.owner != e.owner || field.air_base.is_none() {
                return wrong("at a base that isn't its own");
            }
            if field.position[0] != e.position[0] || field.position[2] != e.position[2] {
                return wrong("beside its base");
            }
        }
        if let Some(base) = air.base.and_then(find).filter(|b| b.owner == e.owner) {
            *housed.entry(base.id).or_default() += 1;
        }
        if air.phase.airborne() {
            let (phase, ticks) = since.get(&e.id).copied().unwrap_or((air.phase, 0));
            let ticks = if phase == air.phase { ticks + 1 } else { 0 };
            // The farthest flight there is takes 20 seconds, there or back.
            if ticks > 20 * 60 && air.phase != AirPhase::Covering {
                return wrong("a minute at it");
            }
            flies.insert(e.id, (air.phase, ticks));
        }
    }
    *since = flies;
    if let Some((base, count)) = housed.iter().find(|(_, count)| **count > 3) {
        return Some(format!("{count} squadrons at {base:?}"));
    }
    for player in &world.players {
        let units = people.get(&player.id).copied().unwrap_or(0);
        if player.population != units {
            return Some(format!(
                "{:?}: population {} and units for {units}",
                player.id, player.population
            ));
        }
    }
    None
}

fn storm(seed: u64, ticks: u32) -> Result<Tally, String> {
    let mut dice = Dice(SimRng::new(seed ^ 0x5eed));
    let (mut one, mut two) = (front(seed), front(seed));
    let mut tally = Tally::default();
    let mut since = BTreeMap::new();
    let hash = |r: &SimRuntime| snapshot(r).compute_hash();
    for tick in 1..=ticks {
        let wrong = |what: String| format!("seed {seed}, tick {tick}: {what}");
        let world = snapshot(&one).clone();
        let standing = playing(&world);
        let mut given = Vec::new();
        for &player in &standing {
            if dice.one_in(12) {
                given.push((player, order_of(&world, &mut dice, player)));
            }
        }
        if standing.len() > 2 && dice.one_in(ticks as usize) {
            tally.resigned += 1;
            given.push((standing[0], GameCommand::Resign));
        }
        let at = one.current_tick() + 1;
        for (index, (player, command)) in given.into_iter().enumerate() {
            let stamped = StampedCommand::new(at, player, index as u64, command);
            one.enqueue_commands(vec![stamped.clone()]);
            two.enqueue_commands(vec![stamped]);
        }
        if let Some(blow) = blow_of(&world, &mut dice, &mut tally) {
            strike(&mut one, blow);
            strike(&mut two, blow);
        }
        step(&mut one, 1);
        step(&mut two, 1);
        if hash(&one) != hash(&two) {
            return Err(wrong("the one loaded from a save differs".to_owned()));
        }
        if let Some(what) = impossible(&one, &mut since) {
            return Err(wrong(what));
        }
        for e in &snapshot(&one).entities {
            if let Some(air) = e.air {
                *tally.phases.entry(format!("{:?}", air.phase)).or_default() += 1;
                tally.homeless += u32::from(air.base.is_none());
            }
        }
        if dice.one_in(90) {
            let saved = two.save().expect("a match that was set up");
            let text = ron::ser::to_string(&saved).expect("written");
            let saved: SavedMatch = ron::from_str(&text).expect("read back");
            two = SimRuntime::restore(&saved).expect("restores");
            tally.saves += 1;
        }
    }
    Ok(tally)
}

#[test]
fn a_storm_of_raids_breaks_nothing() {
    let seeds: Vec<u64> = std::env::var("STORMS").map_or(vec![1, 2, 3, 4], |many| {
        let many: u64 = many.parse().expect("a number");
        (1..=many).collect()
    });
    let (mut failed, mut all) = (Vec::new(), Tally::default());
    for some in seeds.chunks(4) {
        std::thread::scope(|threads| {
            let storms: Vec<_> = some
                .iter()
                .map(|&seed| (seed, threads.spawn(move || storm(seed, 2_400))))
                .collect();
            for (seed, played) in storms {
                match played.join() {
                    Ok(Ok(tally)) => {
                        println!("seed {seed}: {tally:?}");
                        all.add(tally);
                    }
                    Ok(Err(what)) => failed.push(what),
                    Err(_) => failed.push(format!("seed {seed}: a panic")),
                }
            }
        });
    }
    assert!(failed.is_empty(), "{failed:#?}");
    // Something of everything came up.
    assert_eq!(all.phases.len(), 6, "{all:?}");
    let rare = [all.captured, all.fields_lost, all.homeless, all.resigned];
    assert!(all.saves > 40 && rare.iter().all(|n| *n > 0), "{all:?}");
}
