//! Idle citizens going to work by themselves.

use super::economy::{find_site, finish_at_nearest_site, rich_runtime, snapshot, step, ME};
use super::{spawn_finished, spawn_site};
use crate::*;
use shared::*;

/// Ticks a citizen stands idle before it looks for work: 15 seconds at 20
/// ticks a second.
const PATIENCE: u32 = systems::FIND_WORK_AFTER_SECONDS * 20;

fn citizen(runtime: &SimRuntime, id: EntityId) -> CitizenState {
    snapshot(runtime)
        .entities
        .iter()
        .find(|e| e.id == id)
        .and_then(|e| e.citizen.clone())
        .expect("a citizen")
}

/// The building a citizen is going to or working at.
fn job(runtime: &SimRuntime, id: EntityId) -> Option<EntityId> {
    citizen(runtime, id).building
}

fn jobs(runtime: &SimRuntime, layout: &SkirmishLayout) -> Vec<Option<EntityId>> {
    layout.citizens.iter().map(|&c| job(runtime, c)).collect()
}

fn count(jobs: &[Option<EntityId>], building: Option<EntityId>) -> usize {
    jobs.iter().filter(|&&job| job == building).count()
}

#[test]
fn idle_citizens_go_to_work_after_fifteen_seconds() {
    let (mut runtime, layout) = rich_runtime(12345);
    assert_eq!(layout.citizens.len(), 3);
    let (_, farm) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);

    step(&mut runtime, PATIENCE - 1);
    assert_eq!(jobs(&runtime, &layout), [None, None, None]);

    // The farm has two places; the third citizen has nowhere to go.
    step(&mut runtime, 1);
    let now = jobs(&runtime, &layout);
    assert_eq!(count(&now, Some(farm)), 2, "{now:?}");
    assert_eq!(count(&now, None), 1, "{now:?}");

    // They walk there and farm.
    step(&mut runtime, 400);
    let farmers = layout
        .citizens
        .iter()
        .map(|&c| citizen(&runtime, c))
        .filter(|c| c.building == Some(farm) && c.activity == CitizenActivity::Working)
        .count();
    assert_eq!(farmers, 2);
}

#[test]
fn each_goes_to_the_nearest_building_that_can_use_it() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, farm) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);
    // A library being built well away from the start: further than the farm
    // for everyone.
    let (sx, sz) = (layout.start.0 as i32, layout.start.1 as i32);
    let far = find_site(&runtime, &layout, BuildingType::Library, |x, z| {
        (x - sx).pow(2) + (z - sz).pow(2) >= 7 * 7
    });
    let def = runtime.building_def(BuildingType::Library).unwrap().clone();
    let site = spawn_site(&mut runtime, &def, ME, (far.0 as f32, far.1 as f32));
    runtime.capture_snapshot();

    // The first two take the farm's places; the third, finding it full,
    // goes to build the library.
    step(&mut runtime, PATIENCE);
    let now = jobs(&runtime, &layout);
    assert_eq!(count(&now, Some(farm)), 2, "{now:?}");
    assert_eq!(count(&now, Some(site)), 1, "{now:?}");

    // And builds it.
    step(&mut runtime, 600);
    let library = snapshot(&runtime)
        .entities
        .iter()
        .find(|e| e.id == site)
        .expect("the library");
    assert_eq!(library.construction, None, "finished");
}

#[test]
fn walking_is_not_standing_idle_and_they_look_again_every_second() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, farm) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);

    // One citizen takes a short walk just before the others have stood
    // idle long enough; its wait starts again when it arrives.
    step(&mut runtime, 200);
    let walker = layout.citizens[0];
    let [x, _, z] = snapshot(&runtime)
        .entities
        .iter()
        .find(|e| e.id == walker)
        .unwrap()
        .position;
    let target = [(3.0, 0.0), (-3.0, 0.0), (0.0, 3.0), (0.0, -3.0)]
        .into_iter()
        .map(|(dx, dz)| (x + dx, z + dz))
        .find(|&(tx, tz)| runtime.map().is_land(tx, tz))
        .expect("land beside the walker");
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![StampedCommand::new(
        tick + 1,
        ME,
        0,
        GameCommand::Move {
            entities: vec![walker],
            target_x: target.0,
            target_z: target.1,
            facing: None,
        },
    )]);
    step(&mut runtime, PATIENCE - 200);
    let now = jobs(&runtime, &layout);
    assert_eq!(now[0], None, "the walker isn't due yet");
    assert_eq!(count(&now, Some(farm)), 2, "{now:?}");

    // Due a while later, with nowhere free: it waits, looking again every
    // second, and takes a new farm's place as soon as there is one.
    step(&mut runtime, PATIENCE);
    assert_eq!(job(&runtime, walker), None);
    let (_, second) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);
    step(&mut runtime, 21);
    assert_eq!(job(&runtime, walker), Some(second));
}

#[test]
fn without_a_dockyard_they_only_look_on_their_own_land() {
    let (mut runtime, layout) = rich_runtime(12345);
    let regions = runtime.map().land_regions();
    let home = regions
        .at(layout.start.0, layout.start.1)
        .expect("the start is on land");
    // A farm of ours on the other player's island.
    let (ox, oz) = runtime
        .map()
        .starts()
        .iter()
        .copied()
        .find(|&(x, z)| regions.at(x, z) != Some(home))
        .expect("another island");
    let away = [(6.0, 0.0), (0.0, 6.0), (-6.0, 0.0), (0.0, -6.0)]
        .into_iter()
        .map(|(dx, dz)| (ox + dx, oz + dz))
        .find(|&(x, z)| regions.at(x, z).is_some_and(|r| r != home))
        .expect("land on the other island");
    let def = runtime.building_def(BuildingType::Farm).unwrap().clone();
    let farm = spawn_finished(&mut runtime, &def, ME, away);
    runtime.capture_snapshot();

    step(&mut runtime, PATIENCE + 40);
    assert_eq!(jobs(&runtime, &layout), [None, None, None]);

    // Once they can row, it is within reach.
    finish_at_nearest_site(&mut runtime, &layout, BuildingType::Dockyard);
    step(&mut runtime, 21);
    let now = jobs(&runtime, &layout);
    assert_eq!(count(&now, Some(farm)), 2, "{now:?}");
}
