//! The tutorial's rival, who never sets out.

use super::combat::{at, entity, order, RIVAL};
use super::economy::{snapshot, step, ME};
use super::{spawn_unit_at, with_usual_rivals};
use crate::*;
use shared::*;

/// Its guard answers a raid, but doesn't follow the raiders home: the
/// tutorial calls them back with the guard still at their heels, and nobody
/// is left to defend the town they run to.
#[test]
fn its_guard_turns_back_when_a_raider_runs() {
    let setup = SkirmishSetup {
        map: MapKind::Open,
        ..SkirmishSetup::against_ai(1, AiDifficulty::Peaceful)
    };
    let (mut runtime, bases) = SimRuntime::start_match(20, 7, &with_usual_rivals(setup));
    let (home, town) = (bases[0].start, bases[1].start);
    let far = distance(home.0, home.1, town.0, town.1);
    assert!(far > 100.0, "the towns are {far} tiles apart");
    // Towards the raider's own town from the rival's.
    let toward = |d: f32| {
        (
            town.0 + (home.0 - town.0) / far * d,
            town.1 + (home.1 - town.1) / far * d,
        )
    };
    let guard: Vec<EntityId> = [UnitType::Infantry, UnitType::Archer]
        .map(|unit| spawn_unit_at(&mut runtime, unit, RIVAL, toward(6.0)))
        .to_vec();
    // Where the guard sees them coming.
    let raider = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, toward(13.0));
    let after = |runtime: &SimRuntime, id: EntityId| {
        entity(runtime, id).and_then(|e| e.combat).map(|c| c.target) == Some(raider)
    };
    let mut met = false;
    for _ in 0..400 {
        step(&mut runtime, 1);
        met |= guard.iter().any(|id| after(&runtime, *id));
        if met {
            break;
        }
    }
    assert!(met, "nobody met the raider");

    order(
        &mut runtime,
        ME,
        GameCommand::Move {
            entities: vec![raider],
            target_x: home.0,
            target_z: home.1,
            facing: None,
        },
    );
    // As long as it takes to walk home.
    let mut furthest: f32 = 0.0;
    for _ in 0..(far / 2.6) as u32 {
        step(&mut runtime, 20);
        for id in &guard {
            let (x, z) = at(&runtime, *id);
            furthest = furthest.max(distance(x, z, town.0, town.1));
        }
    }
    assert!(furthest < far * 0.6, "followed for {furthest} tiles");
    assert!(entity(&runtime, raider).is_some(), "the raider got away");
    for id in &guard {
        let (x, z) = at(&runtime, *id);
        assert!(distance(x, z, town.0, town.1) <= BORDER_RADIUS);
    }
    let citizens = snapshot(&runtime)
        .entities
        .iter()
        .filter(|e| e.owner == Some(ME) && e.entity_type == EntityType::Unit(UnitType::Citizen))
        .count();
    assert_eq!(citizens, bases[0].citizens.len());
}
