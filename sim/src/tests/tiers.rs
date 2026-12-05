//! Unit tiers: an upgrade promotes every unit of the line its researcher
//! has, and every one they train after.

use super::economy::{command, finish_at_nearest_site, rich_runtime, snapshot, step, ME};
use super::spawn_unit_at;
use crate::*;
use shared::*;

const RIVAL: PlayerId = PlayerId::PLAYER_2;

fn health(runtime: &SimRuntime, id: EntityId) -> (u32, u32) {
    snapshot(runtime)
        .entities
        .iter()
        .find(|e| e.id == id)
        .and_then(|e| e.health)
        .expect("a unit with health")
}

/// The unit's tier and armour, as the sim holds them.
fn tier_and_armor(runtime: &mut SimRuntime, id: EntityId) -> (u8, u32) {
    let world = runtime.world_mut();
    let mut query = world.query::<(&SimEntity, &Unit, &CombatStats)>();
    query
        .iter(world)
        .find(|(sim, ..)| sim.id == id)
        .map(|(_, unit, stats)| (unit.tier, stats.armor))
        .expect("a fighting unit")
}

fn wound(runtime: &mut SimRuntime, id: EntityId, to: u32) {
    let world = runtime.world_mut();
    let mut query = world.query::<(&SimEntity, &mut Health)>();
    for (sim, mut health) in query.iter_mut(world) {
        if sim.id == id {
            health.current = to;
        }
    }
    runtime.capture_snapshot();
}

#[test]
fn an_upgrade_promotes_every_one_of_the_line_and_those_trained_after() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (sx, sz) = layout.start;
    // Out of anyone's borders, so it doesn't heal while the research runs.
    let outside = super::combat::no_mans_land(&runtime, &layout, 0.0);
    let mine = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, outside);
    let theirs = spawn_unit_at(&mut runtime, UnitType::Infantry, RIVAL, (sx - 40.0, sz));
    let first = runtime.unit_def(UnitType::Infantry).unwrap().clone();
    wound(&mut runtime, mine, first.hp / 2);

    let (_, barracks) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Barracks);
    {
        let mut sim_world = runtime.sim_world_mut();
        let state = sim_world.get_player_mut(ME).unwrap();
        state.current_age = AgeId::new("medieval_age");
        state.resources.knowledge = 500;
    }
    let research = |tick, sequence| {
        command(
            tick,
            sequence,
            GameCommand::ResearchTech {
                building: barracks,
                tech_id: TechId::new("infantry_2"),
            },
        )
    };
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![research(tick + 1, 0)]);
    step(&mut runtime, 2 + 600);

    let data = GameData::embedded();
    let second = data.unit_defs.for_tier(UnitType::Infantry, 2).unwrap();
    assert!(second.hp > first.hp && second.armor > first.armor);
    // Mine: the new most, and the same share of it.
    assert_eq!(health(&runtime, mine), (second.hp / 2, second.hp));
    assert_eq!(tier_and_armor(&mut runtime, mine), (2, second.armor));
    // Theirs: as it was.
    assert_eq!(health(&runtime, theirs), (first.hp, first.hp));
    assert_eq!(tier_and_armor(&mut runtime, theirs), (1, first.armor));

    // And the next one trained comes out at the new tier, at its price.
    let food = runtime
        .sim_world_mut()
        .get_player(ME)
        .unwrap()
        .resources
        .food;
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        1,
        GameCommand::QueueUnit {
            building: barracks,
            unit_type: UnitType::Infantry,
        },
    )]);
    step(&mut runtime, 2);
    let paid = food
        - runtime
            .sim_world_mut()
            .get_player(ME)
            .unwrap()
            .resources
            .food;
    assert_eq!(paid, second.cost.food);
    step(&mut runtime, second.train_time_ticks + 2);
    let trained = snapshot(&runtime)
        .entities
        .iter()
        .find(|e| {
            e.owner == Some(ME)
                && e.entity_type == EntityType::Unit(UnitType::Infantry)
                && e.id != mine
        })
        .map(|e| e.id)
        .expect("a new infantryman");
    assert_eq!(health(&runtime, trained), (second.hp, second.hp));
}

#[test]
fn an_upgrade_needs_its_era_and_the_tier_before() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (site, barracks) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Barracks);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .resources
        .knowledge = 5000;
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .resources
        .gold = 5000;
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![
        // Still in the Ancient Age.
        command(
            tick + 1,
            0,
            GameCommand::ResearchTech {
                building: barracks,
                tech_id: TechId::new("infantry_2"),
            },
        ),
    ]);
    step(&mut runtime, 2);
    let queued = |runtime: &SimRuntime| {
        snapshot(runtime)
            .entities
            .iter()
            .find(|e| e.id == barracks)
            .and_then(|e| e.production_queue.as_ref())
            .map_or(0, |queue| queue.items.len())
    };
    assert_eq!(queued(&runtime), 0, "at {site:?}");
    // In the Enlightenment Age the third tier still needs the second.
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .current_age = AgeId::new("enlightenment_age");
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        1,
        GameCommand::ResearchTech {
            building: barracks,
            tech_id: TechId::new("infantry_3"),
        },
    )]);
    step(&mut runtime, 2);
    assert_eq!(queued(&runtime), 0);
}
