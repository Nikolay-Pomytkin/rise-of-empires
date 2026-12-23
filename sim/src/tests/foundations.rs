//! Taking back a foundation: what is paid back, what is left alone, and
//! what becomes of its builders.

use super::combat::{entity, order, take_the_capital, two_player_match, until, RIVAL};
use super::economy::{
    build, building_at, command, find_site, me, resources, rich_runtime, set_stock, snapshot, step,
    ME,
};
use super::{spawn_finished, spawn_site, spawn_unit_at};
use crate::components::{Health, Task, UnderConstruction};
use crate::*;
use shared::*;

fn cancel(sites: &[EntityId]) -> GameCommand {
    GameCommand::CancelFoundation {
        sites: sites.to_vec(),
    }
}

/// Player 1 with 400 of everything, which their stores have room for.
fn stocked() -> (SimRuntime, SkirmishLayout) {
    let (mut runtime, layout) = rich_runtime(12345);
    super::without_goals(&mut runtime);
    // What the stores hold is worked out in the first tick.
    step(&mut runtime, 1);
    for resource in ResourceType::ALL {
        let room = me(&runtime).storage.get(resource);
        set_stock(&mut runtime, resource, room.min(400));
    }
    (runtime, layout)
}

/// Lay a foundation at the nearest place for it, and who it is.
fn lay(
    runtime: &mut SimRuntime,
    layout: &SkirmishLayout,
    kind: BuildingType,
    builders: &[EntityId],
) -> EntityId {
    let at = find_site(runtime, layout, kind, |_, _| true);
    order(runtime, ME, build(builders, kind, at));
    building_at(runtime, at).expect("the foundation").id
}

/// The component `T` of the entity called `id`.
fn change<T: bevy_ecs::component::Component<Mutability = bevy_ecs::component::Mutable>>(
    runtime: &mut SimRuntime,
    id: EntityId,
    how: impl FnOnce(&mut T),
) {
    let entity = runtime.sim_world_mut().get_bevy_entity(id).unwrap();
    how(&mut runtime.world_mut().get_mut::<T>(entity).unwrap());
    runtime.capture_snapshot();
}

fn position(runtime: &SimRuntime, id: EntityId) -> [f32; 3] {
    entity(runtime, id).expect("still there").position
}

fn task(runtime: &mut SimRuntime, citizen: EntityId) -> Task {
    let entity = runtime.sim_world_mut().get_bevy_entity(citizen).unwrap();
    runtime
        .world_mut()
        .get::<crate::components::CitizenTask>(entity)
        .unwrap()
        .task
}

#[test]
fn a_foundation_laid_by_mistake_costs_nothing_and_its_builders_stop() {
    let (mut runtime, layout) = stocked();
    let before = resources(&runtime);
    let site = lay(
        &mut runtime,
        &layout,
        BuildingType::Barracks,
        &layout.citizens,
    );
    let price = runtime.building_def(BuildingType::Barracks).unwrap().cost;
    assert_eq!(resources(&runtime).wood, before.wood - price.wood);

    // Given twice, it is paid back once.
    order(&mut runtime, ME, cancel(&[site, site]));
    assert!(entity(&runtime, site).is_none());
    assert_eq!(resources(&runtime), before);

    // Nobody walks on to where it was.
    step(&mut runtime, 1);
    let stood: Vec<_> = layout
        .citizens
        .iter()
        .map(|&citizen| position(&runtime, citizen))
        .collect();
    step(&mut runtime, 40);
    for (&citizen, stood) in layout.citizens.iter().zip(stood) {
        assert_eq!(position(&runtime, citizen), stood);
        let state = entity(&runtime, citizen).unwrap().citizen.clone().unwrap();
        assert_eq!(state.activity, CitizenActivity::Idle);
    }
}

#[test]
fn the_place_is_free_again_at_once() {
    // A camp claims its trees: taken back, they are there for the next one
    // laid in the very same tick.
    let (mut runtime, layout) = stocked();
    let camp = lay(&mut runtime, &layout, BuildingType::LumberCamp, &[]);
    step(&mut runtime, 1);
    let at = position(&runtime, camp);
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![
        command(tick, 1, cancel(&[camp])),
        command(
            tick,
            2,
            build(&[], BuildingType::LumberCamp, (at[0] as i32, at[2] as i32)),
        ),
    ]);
    step(&mut runtime, 1);
    let again = building_at(&runtime, (at[0] as i32, at[2] as i32)).expect("laid again");
    assert_ne!(again.id, camp);
}

#[test]
fn only_what_is_not_built_is_paid_back_less_the_damage() {
    let (mut runtime, layout) = stocked();
    let price = runtime.building_def(BuildingType::Barracks).unwrap().cost;
    let mut back = |progress: f32, health: f32| {
        let site = lay(&mut runtime, &layout, BuildingType::Barracks, &[]);
        let mut whole = 0;
        change::<UnderConstruction>(&mut runtime, site, |site| {
            site.progress = (site.total as f32 * progress) as u32;
            whole = foundation_health(1500, (site.progress, site.total));
        });
        change::<Health>(&mut runtime, site, |hp| {
            hp.current = (whole as f32 * health) as u32;
        });
        let before = resources(&runtime);
        order(&mut runtime, ME, cancel(&[site]));
        let after = resources(&runtime);
        (after.wood - before.wood, after.stone - before.stone)
    };
    assert_eq!(back(0.0, 1.0), (price.wood, price.stone));
    assert_eq!(back(0.5, 1.0), (price.wood / 2, price.stone / 2));
    assert_eq!(back(0.0, 0.5), (price.wood / 2, price.stone / 2));
    // About to fall: next to nothing, so there is no saving its price.
    let (wood, stone) = back(0.9, 0.05);
    assert_eq!((wood, stone), (0, 0));
}

#[test]
fn a_finished_building_stays_however_little_is_left_of_it() {
    let (mut runtime, layout) = stocked();
    let def = runtime
        .building_def(BuildingType::Barracks)
        .unwrap()
        .clone();
    let at = find_site(&runtime, &layout, BuildingType::Barracks, |_, _| true);
    let at = (at.0 as f32, at.1 as f32);
    let barracks = spawn_finished(&mut runtime, &def, ME, at);
    change::<Health>(&mut runtime, barracks, |hp| hp.current = 1);
    // Nor a town center, a unit, or a rival's foundation.
    let theirs = spawn_site(&mut runtime, &def, RIVAL, (at.0 + 40.0, at.1));
    let before = resources(&runtime);
    let all = [
        barracks,
        layout.town_center,
        layout.citizens[0],
        theirs,
        EntityId::new(999_999),
    ];
    order(&mut runtime, ME, cancel(&all));
    for id in &all[..4] {
        assert!(entity(&runtime, *id).is_some(), "{id:?} is gone");
    }
    assert_eq!(resources(&runtime), before);
}

#[test]
fn the_tick_it_is_finished_it_is_too_late() {
    let (mut runtime, layout) = stocked();
    let site = lay(&mut runtime, &layout, BuildingType::Farm, &layout.citizens);
    until(&mut runtime, 600, |r| {
        entity(r, site).is_some_and(|e| e.construction.is_some_and(|built| built > 0.5))
    });
    // An order made while the player still saw a foundation, which lands
    // after the last stone.
    change::<UnderConstruction>(&mut runtime, site, |site| site.progress = site.total - 1);
    step(&mut runtime, 1);
    order(&mut runtime, ME, cancel(&[site]));
    let farm = entity(&runtime, site).expect("the farm stands");
    assert_eq!(farm.construction, None);
}

#[test]
fn nothing_is_paid_back_past_the_storage_limit() {
    let (mut runtime, layout) = stocked();
    let site = lay(&mut runtime, &layout, BuildingType::Barracks, &[]);
    let (wood, stone) = (me(&runtime).storage.wood, me(&runtime).storage.stone);
    set_stock(&mut runtime, ResourceType::Wood, wood - 30);
    set_stock(&mut runtime, ResourceType::Stone, stone + 70);
    order(&mut runtime, ME, cancel(&[site]));
    assert!(entity(&runtime, site).is_none());
    // Wood up to the limit; stone, already past it, as it was.
    assert_eq!(resources(&runtime).wood, wood);
    assert_eq!(resources(&runtime).stone, stone + 70);
}

/// Player 1 in the Classical Age with a stretch of wall laid, and its pieces
/// in the order they were laid.
fn walled(builders: &[EntityId], runtime: &mut SimRuntime) -> Vec<EntityId> {
    order(
        runtime,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    set_stock(runtime, ResourceType::Stone, 300);
    let (sx, sz) = runtime.map().starts()[0];
    let end = |dx: f32, dz: f32| {
        let (x, z) = (sx + dx * BORDER_RADIUS, sz + dz * BORDER_RADIUS);
        let tile = walls::snap_to_border(runtime.map(), runtime.territory(), ME, x, z).unwrap();
        [tile.0, tile.1]
    };
    let (from, to) = (end(0.0, 1.0), end(1.0, 0.0));
    order(
        runtime,
        ME,
        GameCommand::BuildWall {
            builders: builders.to_vec(),
            from,
            to,
        },
    );
    snapshot(runtime)
        .entities
        .iter()
        .filter(|e| matches!(e.entity_type, EntityType::Building(kind) if kind.is_wall()))
        .map(|e| e.id)
        .collect()
}

#[test]
fn builders_of_a_piece_of_wall_go_on_to_the_next() {
    let (mut runtime, layout) = stocked();
    let builder = layout.citizens[0];
    let pieces = walled(&[builder], &mut runtime);
    assert!(pieces.len() > 10, "{}", pieces.len());
    let Task::Build(first) = task(&mut runtime, builder) else {
        panic!("sent to build");
    };
    let stone = resources(&runtime).stone;
    order(&mut runtime, ME, cancel(&[first]));
    assert_eq!(resources(&runtime).stone, stone + 6);
    let Task::Build(next) = task(&mut runtime, builder) else {
        panic!("it goes on");
    };
    assert_ne!(next, first);
    let ([ax, _, az], [bx, _, bz]) = (
        position(&runtime, next),
        // Where the first one stood is right beside it.
        pieces
            .iter()
            .filter(|&&piece| piece != first && piece != next)
            .map(|&piece| position(&runtime, piece))
            .min_by(|a, b| {
                let next = position(&runtime, next);
                let away = |p: &[f32; 3]| distance(p[0], p[2], next[0], next[2]);
                away(a).total_cmp(&away(b))
            })
            .unwrap(),
    );
    assert!(distance(ax, az, bx, bz) < 3.0);

    // The rest of the wall in one order: everything back, nobody at work.
    let left: Vec<EntityId> = pieces.iter().copied().filter(|&p| p != first).collect();
    order(&mut runtime, ME, cancel(&left));
    assert_eq!(resources(&runtime).stone, 300);
    assert_eq!(task(&mut runtime, builder), Task::Idle);
    assert!(left.iter().all(|&piece| entity(&runtime, piece).is_none()));
}

#[test]
fn a_wonder_can_be_taken_back_until_a_rival_finishes_it() {
    let (mut runtime, layout) = stocked();
    runtime.world_mut().insert_resource(Requirements(false));
    let gardens = BuildingType::HangingGardens;
    let def = runtime.building_def(gardens).unwrap().clone();
    let afford = |runtime: &mut SimRuntime| {
        let mut world = runtime.sim_world_mut();
        let state = world.get_player_mut(ME).unwrap();
        state.current_age = AgeId::new("classical_age");
        state.resources = def.cost;
        runtime.capture_snapshot();
    };
    afford(&mut runtime);
    let first = lay(&mut runtime, &layout, gardens, &[]);
    assert_eq!(resources(&runtime), ResourceBundle::ZERO);

    // Nobody may have two foundations of a wonder. With the first taken
    // back, the next can be laid in the very same tick.
    afford(&mut runtime);
    let [x, _, z] = position(&runtime, first);
    let here = (x as i32, z as i32);
    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![
        command(tick, 1, cancel(&[first])),
        command(tick, 2, build(&[], gardens, here)),
    ]);
    step(&mut runtime, 1);
    let second = building_at(&runtime, here).expect("laid again").id;
    assert_ne!(second, first);
    let before = resources(&runtime).stone;
    order(&mut runtime, ME, cancel(&[second]));
    let after = (before + def.cost.stone).min(me(&runtime).storage.stone);
    assert!(before < after);
    assert_eq!(resources(&runtime).stone, after);

    // Once a rival has finished theirs there is nothing left to take back.
    afford(&mut runtime);
    let third = lay(&mut runtime, &layout, gardens, &[]);
    spawn_finished(&mut runtime, &def, RIVAL, (x + 40.0, z));
    step(&mut runtime, 1);
    order(&mut runtime, ME, cancel(&[third]));
    assert!(entity(&runtime, third).is_none());
    assert_eq!(resources(&runtime), ResourceBundle::ZERO);
}

#[test]
fn a_captured_foundation_waits_until_the_city_has_settled_in() {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    super::without_goals(&mut runtime);
    let def = runtime
        .building_def(BuildingType::Barracks)
        .unwrap()
        .clone();
    let at = find_site(&runtime, &bases[0], BuildingType::Barracks, |_, _| true);
    let site = spawn_site(&mut runtime, &def, ME, (at.0 as f32, at.1 as f32));
    runtime.capture_snapshot();
    take_the_capital(&mut runtime, &bases);
    let taken = entity(&runtime, site).expect("it went with the city");
    assert_eq!(taken.owner, Some(RIVAL));
    assert!(taken.assimilating.is_some());

    let stock = |runtime: &SimRuntime| {
        let players = &snapshot(runtime).players;
        players.iter().find(|p| p.id == RIVAL).unwrap().resources
    };
    let empty = |runtime: &mut SimRuntime| {
        let mut world = runtime.sim_world_mut();
        let rival = world.get_player_mut(RIVAL).unwrap();
        rival.resources = ResourceBundle::ZERO;
        runtime.capture_snapshot();
    };
    // Neither its old owner nor, yet, its new one.
    order(&mut runtime, ME, cancel(&[site]));
    order(&mut runtime, RIVAL, cancel(&[site]));
    assert!(entity(&runtime, site).is_some());
    until(&mut runtime, 20 * 120, |r| {
        entity(r, site).is_some_and(|e| e.assimilating.is_none())
    });
    empty(&mut runtime);
    order(&mut runtime, RIVAL, cancel(&[site]));
    assert!(entity(&runtime, site).is_none());
    assert_eq!(stock(&runtime).wood, def.cost.wood);
}

#[test]
fn a_builder_in_a_fight_fights_on() {
    let (mut runtime, layout) = stocked();
    let builder = layout.citizens[0];
    let site = lay(&mut runtime, &layout, BuildingType::Barracks, &[builder]);
    // At work: a citizen on its way somewhere doesn't stop to strike back.
    until(&mut runtime, 20 * 30, |r| {
        let state = entity(r, builder).and_then(|e| e.citizen.as_ref());
        state.is_some_and(|state| state.activity == CitizenActivity::Building)
    });
    let [x, _, z] = position(&runtime, builder);
    let raider = spawn_unit_at(&mut runtime, UnitType::Infantry, RIVAL, (x + 2.0, z));
    until(&mut runtime, 200, |r| {
        entity(r, builder).is_some_and(|e| e.combat.is_some())
    });
    order(&mut runtime, ME, cancel(&[site]));
    let fighting = entity(&runtime, builder).unwrap().combat;
    assert_eq!(fighting.map(|c| c.target), Some(raider));
}
