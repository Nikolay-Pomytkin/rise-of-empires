//! Oil: seeps on the map, and oil wells built right on them from the
//! Industrial Age.

use super::economy::{build, command, find_site, me, rich_runtime, snapshot, step, ME};
use super::spawn_finished;
use crate::*;
use shared::*;

#[test]
fn every_start_has_oil_within_its_borders_and_more_lies_out_on_the_map() {
    for kind in [MapKind::Open, MapKind::Islands, MapKind::EastWest] {
        let setup = SkirmishSetup {
            map: kind,
            ..SkirmishSetup::against_ai(3, AiDifficulty::Medium)
        };
        let (mut runtime, _) = SimRuntime::start_skirmish(20, 4242, &setup);
        runtime.capture_snapshot();
        let seeps: Vec<(f32, f32)> = runtime
            .nodes()
            .iter()
            .filter(|node| node.resource == ResourceType::Oil)
            .map(|node| (node.position[0], node.position[2]))
            .collect();
        // Seat n starts at the map's nth start.
        let starts = runtime.map().starts().to_vec();
        for (seat, &(sx, sz)) in starts.iter().enumerate() {
            let player = PlayerId(seat as u8 + 1);
            let near = seeps
                .iter()
                .filter(|&&(x, z)| runtime.territory().owner_at(x, z) == Some(player))
                .filter(|&&(x, z)| shared::distance(x, z, sx, sz) > shared::CITY_RADIUS)
                .count();
            assert!(near >= 2, "{kind:?}: player {} has {near} seeps", player.0);
        }
        assert!(
            seeps.len() > starts.len() * 2,
            "{kind:?}: {} seeps",
            seeps.len()
        );
        // And every one on dry land.
        assert!(seeps.iter().all(|&(x, z)| runtime.map().is_land(x, z)));
    }
}

#[test]
fn an_oil_well_waits_for_the_industrial_age_and_pumps_oil_into_storage() {
    let (mut runtime, layout) = rich_runtime(12345);
    let site = find_site(&runtime, &layout, BuildingType::OilWell, |_, _| true);
    // The only sites are seeps' middles: the well covers its seep.
    assert!(
        runtime
            .nodes()
            .iter()
            .any(|node| node.resource == ResourceType::Oil
                && (node.position[0], node.position[2]) == (site.0 as f32, site.1 as f32)),
        "{site:?} is no seep"
    );
    let wells = |runtime: &SimRuntime| {
        snapshot(runtime)
            .entities
            .iter()
            .filter(|e| e.entity_type == EntityType::Building(BuildingType::OilWell))
            .count()
    };
    // In the Ancient Age: refused.
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        0,
        build(&layout.citizens[..1], BuildingType::OilWell, site),
    )]);
    step(&mut runtime, 2);
    assert_eq!(wells(&runtime), 0);

    // In the Industrial Age: a finished well, worked by every citizen.
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .current_age = AgeId::new("industrial_age");
    let def = runtime.building_def(BuildingType::OilWell).unwrap().clone();
    let well = spawn_finished(&mut runtime, &def, ME, (site.0 as f32, site.1 as f32));
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        1,
        GameCommand::Work {
            entities: layout.citizens.clone(),
            building: well,
        },
    )]);
    step(&mut runtime, 20 * 60);
    let state = me(&runtime).clone();
    assert!(state.income.oil > 0, "income {:?}", state.income);
    assert!(state.resources.oil > 0);
    // The town center and the well store it, and the ages before add to it.
    assert!(state.storage.oil >= 300 + def.storage.oil);
    assert!(state.resources.oil <= state.storage.oil);
}

#[test]
fn a_full_oil_crew_reaches_five_distinct_stations_facing_the_gear() {
    use super::economy::spawn_citizen;

    let (mut runtime, layout) = rich_runtime(12345);
    let site = find_site(&runtime, &layout, BuildingType::OilWell, |_, _| true);
    let (bx, bz) = (site.0 as f32, site.1 as f32);
    let def = runtime.building_def(BuildingType::OilWell).unwrap().clone();
    let well = spawn_finished(&mut runtime, &def, ME, (bx, bz));
    let (sx, sz) = layout.start;
    let mut crew = layout.citizens;
    for dx in [-1.0, 1.0] {
        crew.push(spawn_citizen(&mut runtime, ME, (sx + dx, sz + 4.0)));
    }
    runtime.enqueue_commands(vec![command(
        1,
        0,
        GameCommand::Work {
            entities: crew,
            building: well,
        },
    )]);
    step(&mut runtime, 20 * 30);

    let mut across = Vec::new();
    for worker in &snapshot(&runtime).entities {
        let Some(citizen) = worker.citizen.as_ref().filter(|c| c.building == Some(well)) else {
            continue;
        };
        assert_eq!(citizen.activity, CitizenActivity::Working);
        let [x, _, z] = worker.position;
        let [fx, fz] = citizen.facing.unwrap();
        assert!(distance(fx, fz, bx, bz) < distance(x, z, bx, bz));
        assert!(x + z < bx + bz, "worker hidden behind the derrick");
        across.push(x - z);
    }
    assert_eq!(across.len(), 5);
    across.sort_by(f32::total_cmp);
    assert!(across.windows(2).all(|p| p[1] - p[0] > 0.35), "{across:?}");
}

#[test]
fn a_refinery_boosts_the_wells_on_its_citys_lands_beyond_the_city() {
    use super::economy::{finish_at_nearest_site, researched};
    let (mut runtime, layout) = rich_runtime(12345);
    let start = layout.start;
    // The seeps by the start lie past the city's edge, on its lands.
    let seeps: Vec<(f32, f32)> = runtime
        .nodes()
        .iter()
        .filter(|node| node.resource == ResourceType::Oil)
        .map(|node| (node.position[0], node.position[2]))
        .filter(|&(x, z)| runtime.territory().claim_holding(ME, x, z).is_some())
        .collect();
    assert!(!seeps.is_empty());
    for &(x, z) in &seeps {
        assert!(
            runtime.territory().city_at(ME, x, z).is_none(),
            "a seep at {:?} in the city ({start:?})",
            (x, z)
        );
    }
    let well = runtime.building_def(BuildingType::OilWell).unwrap().clone();
    for &site in &seeps {
        spawn_finished(&mut runtime, &well, ME, site);
    }
    runtime.capture_snapshot();
    let boost_at = |runtime: &SimRuntime, (x, z): (f32, f32)| {
        snapshot(runtime)
            .entities
            .iter()
            .find(|e| e.position[0] == x && e.position[2] == z && e.workplace.is_some())
            .and_then(|e| e.workplace.as_ref())
            .map(|w| w.city_boost)
            .expect("a well there")
    };
    step(&mut runtime, 1);
    assert_eq!(boost_at(&runtime, seeps[0]), 0);

    finish_at_nearest_site(&mut runtime, &layout, BuildingType::Refinery);
    step(&mut runtime, 1);
    for &site in &seeps {
        assert_eq!(boost_at(&runtime, site), 25);
    }
    // Thermal Cracking: 25% more.
    researched(&mut runtime, "refinery_1");
    step(&mut runtime, 2);
    assert_eq!(boost_at(&runtime, seeps[0]), 50);
}
