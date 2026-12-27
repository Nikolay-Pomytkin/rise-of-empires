//! The citizen economy: construction, workplaces, research at the library,
//! borders and attrition.

use super::spawn_finished;
use crate::components::{CitizenTask, Health};
use crate::*;
use shared::*;

pub(super) const ME: PlayerId = PlayerId::PLAYER_1;

pub(super) fn rich_runtime(seed: u64) -> (SimRuntime, SkirmishLayout) {
    let mut runtime = SimRuntime::original_islands(20, seed);
    let layout = runtime.bootstrap_skirmish();
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .expect("player 1")
        .resources = ResourceBundle::new(5000, 5000, 5000);
    runtime.capture_snapshot();
    (runtime, layout)
}

/// Set one resource's stock, so gathering is measured below the storage
/// limit (`rich_runtime` starts far over it).
pub(super) fn set_stock(runtime: &mut SimRuntime, resource: ResourceType, amount: u32) {
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .expect("player 1")
        .resources
        .set(resource, amount);
    runtime.capture_snapshot();
}

pub(super) fn command(tick: u64, sequence: u64, command: GameCommand) -> StampedCommand {
    StampedCommand::new(tick, ME, sequence, command)
}

pub(super) fn build(
    builders: &[EntityId],
    building_type: BuildingType,
    (x, z): (i32, i32),
) -> GameCommand {
    GameCommand::Build {
        builders: builders.to_vec(),
        building_type,
        grid_x: tile_grid_step(x),
        grid_z: tile_grid_step(z),
    }
}

/// [`check_site`] for a building centred on whole tile (x, z).
fn check_tile(
    map: &GameMap,
    territory: &Territory,
    player: PlayerId,
    def: &BuildingDef,
    x: i32,
    z: i32,
    occupants: &[Occupant],
) -> Result<(), SiteProblem> {
    check_site(
        map,
        territory,
        player,
        def,
        tile_grid_step(x),
        tile_grid_step(z),
        occupants,
    )
}

pub(super) fn snapshot(runtime: &SimRuntime) -> &WorldSnapshot {
    runtime.get_snapshot().expect("snapshot")
}

pub(super) fn building_at(runtime: &SimRuntime, (x, z): (i32, i32)) -> Option<&EntitySnapshot> {
    snapshot(runtime).entities.iter().find(|e| {
        matches!(e.entity_type, EntityType::Building(_))
            && e.position[0] == x as f32
            && e.position[2] == z as f32
    })
}

pub(super) fn resources(runtime: &SimRuntime) -> ResourceBundle {
    snapshot(runtime)
        .players
        .iter()
        .find(|p| p.id == ME)
        .expect("player 1")
        .resources
}

fn occupants(runtime: &SimRuntime) -> Vec<Occupant> {
    let claimed: Vec<EntityId> = snapshot(runtime)
        .entities
        .iter()
        .filter_map(|e| e.workplace.as_ref())
        .flat_map(|w| w.nodes.iter().copied())
        .collect();
    super::everything(runtime)
        .iter()
        .filter_map(|e| {
            let (size, kind) = match e.entity_type {
                EntityType::Building(b) => (
                    runtime.building_def(b).unwrap().footprint,
                    OccupantKind::Building(b),
                ),
                EntityType::ResourceNode(r) => (r.footprint(), OccupantKind::Resource(r)),
                EntityType::Unit(_) => return None,
            };
            Some(Occupant {
                x: e.position[0],
                z: e.position[2],
                size,
                kind,
                owner: e.owner,
                claimed: claimed.contains(&e.id),
            })
        })
        .chain(runtime.rares().iter().map(|site| Occupant {
            x: site.position[0],
            z: site.position[2],
            size: SITE_SIZE,
            kind: OccupantKind::Rare,
            owner: None,
            claimed: false,
        }))
        .collect()
}

/// The valid site for `building_type` nearest the start that `accept` likes.
pub(super) fn find_site(
    runtime: &SimRuntime,
    layout: &SkirmishLayout,
    building_type: BuildingType,
    accept: impl Fn(i32, i32) -> bool,
) -> (i32, i32) {
    let def = runtime.building_def(building_type).unwrap();
    let occupants = occupants(runtime);
    let (sx, sz) = (layout.start.0 as i32, layout.start.1 as i32);
    let mut sites: Vec<(i32, i32)> = (-20..=20)
        .flat_map(|dz| (-20..=20).map(move |dx| (sx + dx, sz + dz)))
        .collect();
    sites.sort_by_key(|&(x, z)| (x - sx).pow(2) + (z - sz).pow(2));
    sites
        .into_iter()
        .find(|&(x, z)| {
            accept(x, z)
                && check_tile(
                    runtime.map(),
                    runtime.territory(),
                    ME,
                    def,
                    x,
                    z,
                    &occupants,
                )
                .is_ok()
        })
        .unwrap_or_else(|| panic!("no site for {building_type:?}"))
}

pub(super) fn step(runtime: &mut SimRuntime, ticks: u32) {
    for _ in 0..ticks {
        runtime.step();
    }
}

#[test]
fn every_opening_has_room_to_work_the_starting_resources() {
    // Include the other resources, the capital and the finished border.
    // A spot that works in an isolated grove might be occupied in a match.
    for map in MapKind::CHOICES {
        for opening in [Opening::Inland, Opening::Waterside] {
            let setup = SkirmishSetup {
                map,
                opening,
                ai_opponents: 3,
                ..Default::default()
            };
            let (mut runtime, layouts) = SimRuntime::start_match(20, 7, &setup);
            runtime.capture_snapshot();
            let all = occupants(&runtime);
            for layout in layouts {
                let (sx, sz) = layout.start;
                let me = layout.player;
                let nearby: Vec<_> = all
                    .iter()
                    .copied()
                    .filter(|o| distance(sx, sz, o.x, o.z) < 30.)
                    .collect();
                let solids = solid_nodes(&nearby);
                let can_place = |def: &BuildingDef, x: i32, z: i32| {
                    check_tile(runtime.map(), runtime.territory(), me, def, x, z, &nearby).is_ok()
                };
                let sites = |r: i32| {
                    (-r..=r)
                        .flat_map(move |i| (-r..=r).map(move |j| (sx as i32 + i, sz as i32 + j)))
                };
                for (kind, ids, slots) in [
                    (BuildingType::LumberCamp, &layout.forest, 9),
                    (BuildingType::Mine, &layout.stone, 12),
                ] {
                    let def = runtime.building_def(kind).unwrap();
                    let Placement::NearResource {
                        resource, radius, ..
                    } = def.placement
                    else {
                        panic!("expected a workplace");
                    };
                    let spec = def.work.unwrap();
                    let nodes: Vec<_> = runtime
                        .nodes()
                        .iter()
                        .filter(|n| ids.contains(&n.id))
                        .map(|n| (n.id, n.position[0], n.position[2]))
                        .collect();
                    let mine = kind == BuildingType::Mine;
                    if mine {
                        assert_eq!(nodes.len(), 6);
                        // Initial territory includes only the foothill.
                        let owned = runtime
                            .nodes()
                            .iter()
                            .filter(|n| {
                                n.resource == ResourceType::Stone
                                    && runtime.territory().owner_at(n.position[0], n.position[2])
                                        == Some(me)
                            })
                            .map(|n| n.id)
                            .collect::<Vec<_>>();
                        assert_eq!(owned, [layout.stone[0]], "{map:?} {opening:?} {me:?}");
                    }
                    let works = sites(BORDER_RADIUS as i32).any(|(x, z)| {
                        let (a, b) = (x as f32, z as f32);
                        if (!mine && runtime.territory().city_at(me, a, b).is_none())
                            || nodes
                                .iter()
                                .filter(|&&(_, u, v)| distance(u, v, a, b) <= radius)
                                .count()
                                * (spec.workers_per_node as usize)
                                < slots
                            || !can_place(def, x, z)
                        {
                            return false;
                        }
                        let claims = claim_nodes(
                            runtime.map(),
                            (a, b),
                            radius,
                            spec.slots,
                            nodes.iter().copied(),
                            resource.solid_half(),
                            &solids,
                            spec.workers_per_node,
                        );
                        NodeClaim::spots(&claims).count() == slots
                    });
                    assert!(
                        works,
                        "{map:?} {opening:?} {me:?} cannot fully staff {kind:?}"
                    );
                }
                if opening == Opening::Waterside {
                    let dock = runtime.building_def(BuildingType::Dockyard).unwrap();
                    assert!(
                        sites(22).any(|(x, z)| coast_side(
                            runtime.map(),
                            dock.footprint,
                            x as f32,
                            z as f32
                        )
                        .is_some()
                            && can_place(dock, x, z)),
                        "{map:?} {me:?} cannot build a dock"
                    );
                }
            }
        }
    }
}

#[test]
fn five_tile_city_lots_are_clear_at_start_and_reserve_the_entire_site() {
    for map in [
        MapKind::Open,
        MapKind::Islands,
        MapKind::EastWest,
        MapKind::NorthSouth,
    ] {
        let (mut runtime, layouts) = SimRuntime::start_match(
            20,
            12345,
            &SkirmishSetup {
                map,
                ai_opponents: 3,
                ..Default::default()
            },
        );
        runtime.capture_snapshot();
        let city = runtime.building_def(BuildingType::TownCenter).unwrap();
        assert_eq!(city.footprint, 5);
        let lots = occupants(&runtime);
        for layout in layouts {
            let (x, z) = layout.start;
            let tiles: Vec<_> = footprint_tiles(city.footprint, x, z).collect();
            assert_eq!(tiles.len(), 25);
            assert!(tiles
                .iter()
                .all(|&(a, b)| runtime.map().terrain(a, b) == Terrain::Land));
            for lot in &lots {
                if (lot.x, lot.z) == (x, z)
                    && lot.kind == OccupantKind::Building(BuildingType::TownCenter)
                {
                    assert_eq!(lot.size, 5);
                } else {
                    assert!(
                        !squares_overlap(x, z, 5, lot.x, lot.z, lot.size),
                        "{map:?} {lot:?}"
                    );
                }
            }
            let farm = runtime.building_def(BuildingType::Farm).unwrap();
            let check = |offset| {
                check_site(
                    runtime.map(),
                    runtime.territory(),
                    layout.player,
                    farm,
                    tile_grid_step(x as i32) + offset,
                    tile_grid_step(z as i32),
                    &lots,
                )
            };
            // A three-tile farm 3½ tiles away would fit beside the old lot.
            assert_eq!(check(7), Err(SiteProblem::Occupied));
            assert!(check(8).is_ok());
        }
    }
}

#[test]
fn citizens_construct_a_farm_then_farm_it() {
    let (mut runtime, layout) = rich_runtime(12345);
    let site = find_site(&runtime, &layout, BuildingType::Farm, |_, _| true);
    let builders = &layout.citizens[..2];
    runtime.enqueue_commands(vec![command(
        1,
        0,
        build(builders, BuildingType::Farm, site),
    )]);
    step(&mut runtime, 2);

    let farm = building_at(&runtime, site).expect("foundation laid");
    assert_eq!(farm.construction, Some(0.0));
    let cost = runtime.building_def(BuildingType::Farm).unwrap().cost;
    assert_eq!(resources(&runtime).wood, 5000 - cost.wood);

    // Two builders: about half the single-builder time, plus the walk.
    step(&mut runtime, 200);
    let farm = building_at(&runtime, site).unwrap();
    assert_eq!(farm.construction, None, "farm finished");
    assert_eq!(farm.health.map(|(hp, max)| hp == max), Some(true));
    // The builders stay on as its two farmers.
    let workplace = farm.workplace.as_ref().unwrap();
    assert_eq!((workplace.workers, workplace.slots), (2, 2));

    set_stock(&mut runtime, ResourceType::Food, 0);
    let before = resources(&runtime).food;
    step(&mut runtime, 1200); // a minute
    let gained = resources(&runtime).food - before;
    // 30 food per worker per minute, two workers.
    assert!((55..=60).contains(&gained), "gained {gained} food");
}

#[test]
fn a_finished_workplace_gives_its_first_load() {
    let (mut runtime, layout) = rich_runtime(12345);
    let site = find_site(&runtime, &layout, BuildingType::Farm, |_, _| true);
    runtime.enqueue_commands(vec![command(
        1,
        0,
        build(&layout.citizens[..2], BuildingType::Farm, site),
    )]);
    step(&mut runtime, 2);
    set_stock(&mut runtime, ResourceType::Food, 0);
    let mut ticks = 0;
    while building_at(&runtime, site).unwrap().construction.is_some() && ticks < 400 {
        step(&mut runtime, 1);
        ticks += 1;
    }
    let bonus = runtime
        .building_def(BuildingType::Farm)
        .unwrap()
        .work
        .unwrap()
        .on_completion;
    assert_eq!(bonus, 30);
    // The bonus, and nothing farmed yet: the farmers have only just begun.
    let food = resources(&runtime).food;
    assert!((bonus..bonus + 3).contains(&food), "{food}");
    // Lumber camps and mines give theirs too.
    for building in [BuildingType::LumberCamp, BuildingType::Mine] {
        let work = runtime.building_def(building).unwrap().work.unwrap();
        assert_eq!(work.on_completion, 30, "{building:?}");
    }
}

#[test]
fn work_slots_are_limited() {
    let (mut runtime, layout) = rich_runtime(12345);
    let site = find_site(&runtime, &layout, BuildingType::Farm, |_, _| true);
    runtime.enqueue_commands(vec![command(
        1,
        0,
        build(&layout.citizens, BuildingType::Farm, site),
    )]);
    step(&mut runtime, 300);
    let farm = building_at(&runtime, site).unwrap();
    assert_eq!(farm.construction, None);
    // Three builders, two slots: the third goes idle.
    assert_eq!(farm.workplace.as_ref().unwrap().workers, 2);
    let idle = snapshot(&runtime)
        .entities
        .iter()
        .filter(|e| layout.citizens.contains(&e.id))
        .filter(|e| e.citizen.as_ref().unwrap().activity == CitizenActivity::Idle)
        .count();
    assert_eq!(idle, 1);
}

#[test]
fn a_farms_two_workers_stand_side_by_side() {
    let (mut runtime, layout) = rich_runtime(12345);
    let site = find_site(&runtime, &layout, BuildingType::Farm, |_, _| true);
    runtime.enqueue_commands(vec![command(
        1,
        0,
        build(&layout.citizens, BuildingType::Farm, site),
    )]);
    step(&mut runtime, 300);
    let snapshot = snapshot(&runtime);
    let workers: Vec<[f32; 3]> = snapshot
        .entities
        .iter()
        .filter(|e| {
            e.citizen
                .as_ref()
                .is_some_and(|c| c.activity == CitizenActivity::Working)
        })
        .map(|e| e.position)
        .collect();
    assert_eq!(workers.len(), 2);
    let (a, b) = (workers[0], workers[1]);
    // Screen x runs along x - z and depth along x + z: well apart across
    // the screen and at about the same depth, so neither hides the other.
    let across = ((a[0] - a[2]) - (b[0] - b[2])).abs();
    let depth = ((a[0] + a[2]) - (b[0] + b[2])).abs();
    assert!(across > 1.2, "{across}");
    assert!(depth < 0.4, "{depth}");
}

#[test]
fn lumber_camps_need_a_forest_and_cut_wood() {
    let (mut runtime, layout) = rich_runtime(12345);
    let forest: Vec<(f32, f32)> = runtime
        .nodes()
        .iter()
        .filter(|node| layout.forest.contains(&node.id))
        .map(|node| (node.position[0], node.position[2]))
        .collect();
    let near_forest = |x: i32, z: i32| {
        forest
            .iter()
            .filter(|&&(fx, fz)| distance(fx, fz, x as f32, z as f32) <= 6.0)
            .count()
            >= 3
    };
    let site = find_site(&runtime, &layout, BuildingType::LumberCamp, near_forest);
    let far = find_site(&runtime, &layout, BuildingType::Farm, |x, z| {
        // Even a single outlying tree is enough to found a camp.
        runtime.nodes().iter().all(|node| {
            node.resource != ResourceType::Wood
                || distance(node.position[0], node.position[2], x as f32, z as f32) > 6.0
        })
    });
    runtime.enqueue_commands(vec![
        command(
            1,
            0,
            build(&layout.citizens[..1], BuildingType::LumberCamp, far),
        ),
        command(
            1,
            1,
            build(&layout.citizens, BuildingType::LumberCamp, site),
        ),
    ]);
    step(&mut runtime, 2);
    assert!(building_at(&runtime, far).is_none(), "camp away from trees");

    step(&mut runtime, 400);
    let camp = building_at(&runtime, site).unwrap();
    assert_eq!(camp.construction, None);
    assert_eq!(camp.workplace.as_ref().unwrap().workers, 3);
    set_stock(&mut runtime, ResourceType::Wood, 0);
    let before = resources(&runtime).wood;
    step(&mut runtime, 1200);
    let gained = resources(&runtime).wood - before;
    assert!((66..=72).contains(&gained), "gained {gained} wood");
}

#[test]
fn a_mine_works_every_peak_with_two_quarrymen() {
    let (mut runtime, layout) = rich_runtime(12345);
    let peaks: Vec<(EntityId, f32, f32)> = runtime
        .nodes()
        .iter()
        .filter(|node| layout.stone.contains(&node.id))
        .map(|node| (node.id, node.position[0], node.position[2]))
        .collect();
    // The six peaks sit across the capital's outer border.
    assert_eq!(peaks.len(), 6);
    let reach = |x: i32, z: i32| {
        peaks
            .iter()
            .filter(|p| distance(p.1, p.2, x as f32, z as f32) <= 7.0)
            .count()
    };
    // Beside the mountain, in reach of every peak.
    let site = find_site(&runtime, &layout, BuildingType::Mine, |x, z| {
        reach(x, z) == peaks.len()
    });
    let (x, z) = (site.0 as f32, site.1 as f32);
    assert_eq!(runtime.territory().owner_at(x, z), Some(ME));
    assert!(runtime.territory().city_at(ME, x, z).is_none());
    runtime.enqueue_commands(vec![command(
        1,
        0,
        build(&layout.citizens, BuildingType::Mine, site),
    )]);
    step(&mut runtime, 2);
    let mine = building_at(&runtime, site).expect("mine laid").id;
    let workplace = workplace_of(&runtime, mine);
    // Every peak, two quarrymen to each.
    assert_eq!(workplace.nodes.len(), peaks.len());
    assert_eq!(workplace.slots as usize, 2 * peaks.len());

    // Workers can walk out to the peaks and gather beyond the border.
    step(&mut runtime, 600);
    assert_eq!(workplace_of(&runtime, mine).workers, 3);
    set_stock(&mut runtime, ResourceType::Stone, 0);
    step(&mut runtime, 100);
    assert!(resources(&runtime).stone > 0);

    // Every peak is taken: a second mine at this mountain is refused.
    let def = runtime.building_def(BuildingType::Mine).unwrap();
    let occupants = occupants(&runtime);
    let (cx, cz) = (peaks[0].1 as i32, peaks[0].2 as i32);
    let refusals: Vec<SiteProblem> = (-6..=6)
        .flat_map(|dz| (-6..=6).map(move |dx| (cx + dx, cz + dz)))
        .filter_map(|(x, z)| {
            check_tile(
                runtime.map(),
                runtime.territory(),
                ME,
                def,
                x,
                z,
                &occupants,
            )
            .err()
        })
        .collect();
    assert!(refusals.contains(&SiteProblem::NeedsResource(ResourceType::Stone)));
    assert!(!(-6..=6).any(|dz| {
        (-6..=6).any(|dx| {
            check_tile(
                runtime.map(),
                runtime.territory(),
                ME,
                def,
                cx + dx,
                cz + dz,
                &occupants,
            )
            .is_ok()
        })
    }));
}

#[test]
fn building_outside_borders_or_without_resources_is_refused() {
    let mut runtime = SimRuntime::init(20, 12345);
    let layout = runtime.bootstrap_skirmish();
    runtime.capture_snapshot();
    let (sx, sz) = (layout.start.0 as i32, layout.start.1 as i32);
    let outside = (sx + 20, sz); // beyond the 14-tile border, still on the continent
    let inside = find_site(&runtime, &layout, BuildingType::Barracks, |_, _| true);
    runtime.enqueue_commands(vec![
        // Outside the borders, even with resources to spare.
        command(1, 0, build(&layout.citizens, BuildingType::Farm, outside)),
        // The skirmish starts without the stone a barracks needs.
        command(
            1,
            1,
            build(&layout.citizens, BuildingType::Barracks, inside),
        ),
    ]);
    step(&mut runtime, 2);
    assert!(building_at(&runtime, outside).is_none());
    assert!(building_at(&runtime, inside).is_none());
    assert_eq!(resources(&runtime), ResourceBundle::new(200, 300, 0));
}

#[test]
fn overlapping_foundations_are_refused() {
    let (mut runtime, layout) = rich_runtime(12345);
    let site = find_site(&runtime, &layout, BuildingType::Farm, |_, _| true);
    runtime.enqueue_commands(vec![
        command(1, 0, build(&layout.citizens, BuildingType::Farm, site)),
        command(
            1,
            1,
            build(&layout.citizens, BuildingType::Farm, (site.0 + 1, site.1)),
        ),
    ]);
    step(&mut runtime, 2);
    assert!(building_at(&runtime, site).is_some());
    assert!(building_at(&runtime, (site.0 + 1, site.1)).is_none());
}

#[test]
fn libraries_research_techs_and_ages() {
    let (mut runtime, layout) = rich_runtime(12345);
    let site = find_site(&runtime, &layout, BuildingType::Library, |_, _| true);
    runtime.enqueue_commands(vec![command(
        1,
        0,
        build(&layout.citizens, BuildingType::Library, site),
    )]);
    step(&mut runtime, 400);
    let library = building_at(&runtime, site).unwrap();
    assert_eq!(library.construction, None, "library finished");
    let library = library.id;

    let research = |tick, sequence, id: &str| {
        command(
            tick,
            sequence,
            GameCommand::ResearchTech {
                building: library,
                tech_id: TechId::new(id),
            },
        )
    };
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![
        research(tick + 1, 0, "military_1"),
        research(tick + 1, 1, "science_1"),
        // Not yet: it needs the Classical Age.
        research_at(tick + 1, 2, layout.town_center, "masonry"),
        // Ages advance one at a time,
        research(tick + 1, 3, "medieval_age"),
        // and only once three of this age's tracks are complete.
        research(tick + 1, 4, "classical_age"),
    ]);
    step(&mut runtime, 2);
    let queue = building_at(&runtime, site)
        .unwrap()
        .production_queue
        .clone()
        .unwrap();
    let queued: Vec<QueueKind> = queue.items.into_iter().map(|item| item.kind).collect();
    assert_eq!(
        queued,
        vec![
            QueueKind::Research("military_1".into()),
            QueueKind::Research("science_1".into())
        ]
    );

    assert!(queued_research(&runtime, layout.town_center).is_empty());
    step(&mut runtime, 400 + 400);
    // Two finished and a third in the queue still don't count as three.
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![
        research(tick + 1, 0, "civic_1"),
        research(tick + 1, 1, "classical_age"),
    ]);
    step(&mut runtime, 2);
    assert_eq!(
        queued_research(&runtime, library),
        vec![research_of("civic_1")]
    );
    step(&mut runtime, 400);
    let storage_before = player_state(&runtime).storage;
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![research(tick + 1, 0, "classical_age")]);
    step(&mut runtime, 2 + 400);
    let me = player_state(&runtime);
    assert_eq!(
        me.researched_techs,
        vec![
            "military_1".to_string(),
            "science_1".to_string(),
            "civic_1".to_string()
        ]
    );
    assert_eq!(me.current_age, AgeId::new("classical_age"));
    // 30, plus 10 for Military I, plus ten more for the new age.
    assert_eq!(me.population_cap, 50);
    // And the age raises storage.
    assert_eq!(me.storage.food, storage_before.food + 100);

    // Only a city can accept these orders. They share its training queue.
    let tick = runtime.current_tick();
    let town = layout.town_center;
    runtime.enqueue_commands(vec![
        research(tick + 1, 0, "masonry"),
        research(tick + 1, 1, "tools"),
        research_at(tick + 1, 2, town, "masonry"),
        research_at(tick + 1, 3, town, "tools"),
    ]);
    step(&mut runtime, 2);
    assert!(queued_research(&runtime, library).is_empty());
    assert_eq!(
        queued_research(&runtime, town),
        vec![research_of("masonry"), research_of("tools")]
    );
    step(&mut runtime, 750);
    let researched = &player_state(&runtime).researched_techs;
    assert!(researched.contains(&"masonry".to_owned()) && researched.contains(&"tools".to_owned()));
    assert_eq!(
        runtime
            .tech_tree()
            .researched_in("classical_age", researched),
        0
    );
}

fn research_of(id: &str) -> QueueKind {
    QueueKind::Research(id.to_owned())
}

#[test]
fn two_libraries_research_two_things_at_once() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, first) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Library);
    let (_, second) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Library);
    let ticks = runtime
        .tech_tree()
        .get_tech("military_1")
        .unwrap()
        .research_time_ticks;

    // Three things ordered at the first library: each goes to the shorter
    // queue of the two, the one it was ordered at on a tie.
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![
        research_at(tick + 1, 0, first, "military_1"),
        research_at(tick + 1, 1, first, "science_1"),
        research_at(tick + 1, 2, first, "commerce_1"),
        // Nothing is researched twice, wherever it was queued.
        research_at(tick + 1, 3, second, "military_1"),
    ]);
    step(&mut runtime, 2);
    assert_eq!(
        queued_research(&runtime, first),
        vec![research_of("military_1"), research_of("commerce_1")]
    );
    assert_eq!(
        queued_research(&runtime, second),
        vec![research_of("science_1")]
    );

    // Both are under way together, and done in the time one takes.
    step(&mut runtime, ticks / 2);
    for library in [first, second] {
        let entity = snapshot(&runtime)
            .entities
            .iter()
            .find(|e| e.id == library)
            .unwrap();
        let item = &entity.production_queue.as_ref().unwrap().items[0];
        assert!(item.ticks_remaining < item.total_ticks, "{library:?} idles");
    }
    step(&mut runtime, ticks / 2 + 2);
    assert_eq!(
        me(&runtime).researched_techs,
        vec!["military_1".to_owned(), "science_1".to_owned()]
    );
    assert_eq!(
        queued_research(&runtime, first),
        vec![research_of("commerce_1")]
    );
    assert!(queued_research(&runtime, second).is_empty());
}

#[test]
fn an_idle_library_takes_research_waiting_in_another() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, first) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Library);
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![
        research_at(tick + 1, 0, first, "military_1"),
        research_at(tick + 1, 1, first, "science_1"),
        research_at(tick + 1, 2, first, "commerce_1"),
    ]);
    step(&mut runtime, 20);
    // One library: one thing at a time, the rest wait their turn.
    assert_eq!(
        queued_research(&runtime, first),
        vec![
            research_of("military_1"),
            research_of("science_1"),
            research_of("commerce_1")
        ]
    );

    // A library still going up takes nothing.
    let site = find_site(&runtime, &layout, BuildingType::Library, |_, _| true);
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        3,
        build(&layout.citizens, BuildingType::Library, site),
    )]);
    step(&mut runtime, 20);
    let foundation = building_at(&runtime, site).expect("a foundation");
    assert!(foundation.construction.is_some());
    assert_eq!(queued_research(&runtime, first).len(), 3);

    // A finished one takes the first thing waiting, at once, and works on
    // it; what was under way stays where it is.
    let (_, second) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Library);
    step(&mut runtime, 1);
    assert_eq!(
        queued_research(&runtime, first),
        vec![research_of("military_1"), research_of("commerce_1")]
    );
    assert_eq!(
        queued_research(&runtime, second),
        vec![research_of("science_1")]
    );
    step(&mut runtime, 5);
    let entity = snapshot(&runtime)
        .entities
        .iter()
        .find(|e| e.id == second)
        .unwrap();
    let item = &entity.production_queue.as_ref().unwrap().items[0];
    assert!(item.ticks_remaining < item.total_ticks);
}

#[test]
fn units_stay_in_the_queue_of_the_building_that_trains_them() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, first) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Barracks);
    let (_, second) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Barracks);
    let train = |tick, sequence| {
        command(
            tick,
            sequence,
            GameCommand::QueueUnit {
                building: first,
                unit_type: UnitType::Infantry,
            },
        )
    };
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![train(tick + 1, 0), train(tick + 1, 1)]);
    step(&mut runtime, 5);
    // Only research is shared: a soldier is trained where he was ordered.
    assert_eq!(
        queued_research(&runtime, first),
        vec![
            QueueKind::Unit(UnitType::Infantry),
            QueueKind::Unit(UnitType::Infantry)
        ]
    );
    assert!(queued_research(&runtime, second).is_empty());
}

fn player_state(runtime: &SimRuntime) -> shared::PlayerSnapshot {
    snapshot(runtime)
        .players
        .iter()
        .find(|p| p.id == ME)
        .unwrap()
        .clone()
}

#[test]
fn enemies_inside_borders_wear_down_and_die() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (sx, sz) = layout.start;
    // A player 2 citizen inside player 1's borders, and one outside them.
    let inside = spawn_citizen(&mut runtime, PlayerId::PLAYER_2, (sx + 5.0, sz + 5.0));
    let outside = spawn_citizen(
        &mut runtime,
        PlayerId::PLAYER_2,
        (sx + BORDER_RADIUS + 3.0, sz),
    );
    runtime.capture_snapshot();
    let hp = |runtime: &SimRuntime, id: EntityId| {
        snapshot(runtime)
            .entities
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.health)
            .map(|(hp, _)| hp)
    };
    let full = hp(&runtime, inside).unwrap();

    step(&mut runtime, 20 * 10);
    assert_eq!(hp(&runtime, inside), Some(full - 10), "1 HP a second");
    assert_eq!(hp(&runtime, outside), Some(full));
    // Player 1's own citizens are untouched.
    assert_eq!(hp(&runtime, layout.citizens[0]), Some(full));

    step(&mut runtime, 20 * full);
    assert_eq!(hp(&runtime, inside), None, "worn down and removed");
    let p2 = snapshot(&runtime)
        .players
        .iter()
        .find(|p| p.id == PlayerId::PLAYER_2)
        .unwrap()
        .population;
    assert_eq!(p2, 1);
}

#[test]
fn units_trained_by_the_shore_spawn_on_land() {
    let (mut runtime, layout) = rich_runtime(12345);
    let def = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .clone();
    let map = runtime.map().clone();
    let (sx, sz) = (layout.start.0 as i32, layout.start.1 as i32);
    // A town center on land whose spawn point (2.5 tiles towards +z) is water.
    // The island is large, so search well out from the start.
    let site = (-160..=160)
        .flat_map(|dx| (-160..=160).map(move |dz| (sx + dx, sz + dz)))
        .find(|&(x, z)| {
            footprint_tiles(def.footprint, x as f32, z as f32)
                .all(|(tx, tz)| map.terrain(tx, tz) == Terrain::Land)
                && !map.is_land(x as f32, z as f32 + 2.5)
        })
        .expect("a coastal site");
    let town = spawn_finished(&mut runtime, &def, ME, (site.0 as f32, site.1 as f32));
    runtime.enqueue_commands(vec![command(
        1,
        0,
        GameCommand::QueueUnit {
            building: town,
            unit_type: UnitType::Citizen,
        },
    )]);
    step(&mut runtime, 200);

    let trained: Vec<&EntitySnapshot> = snapshot(&runtime)
        .entities
        .iter()
        .filter(|e| e.entity_type == EntityType::Unit(UnitType::Citizen))
        .filter(|e| !layout.citizens.contains(&e.id))
        .collect();
    let [citizen] = trained[..] else {
        panic!("expected one trained citizen, got {trained:?}");
    };
    let [x, _, z] = citizen.position;
    assert!(
        runtime.map().is_land(x, z),
        "spawned in the water at ({x}, {z})"
    );
}

/// Spawn a citizen for `player` directly, outside the command flow.
pub(super) fn spawn_citizen(
    runtime: &mut SimRuntime,
    player: PlayerId,
    (x, z): (f32, f32),
) -> EntityId {
    if runtime.sim_world_mut().get_player(player).is_none() {
        runtime.add_player(player);
    }
    let def = runtime.unit_def(UnitType::Citizen).unwrap().clone();
    let world = runtime.world_mut();
    let id = world.resource_scope(|world, mut sim_world: Mut<SimWorld>| {
        world.resource_scope(|world, mut id_gen: Mut<EntityIdGenerator>| {
            crate::systems::spawn_unit(
                &mut world.commands(),
                &mut sim_world,
                &mut id_gen,
                &def,
                player,
                x,
                z,
            )
        })
    });
    world.flush();
    // Sanity: the new unit is a citizen with no task.
    let entity = world.resource::<SimWorld>().get_bevy_entity(id).unwrap();
    assert!(world.get::<CitizenTask>(entity).is_some());
    assert!(world.get::<Health>(entity).is_some());
    id
}

/// Finish `building_type` on the nearest valid site and refresh the snapshot.
pub(super) fn finish_at_nearest_site(
    runtime: &mut SimRuntime,
    layout: &SkirmishLayout,
    building_type: BuildingType,
) -> ((i32, i32), EntityId) {
    let site = find_site(runtime, layout, building_type, |_, _| true);
    let def = runtime.building_def(building_type).unwrap().clone();
    let id = spawn_finished(runtime, &def, ME, (site.0 as f32, site.1 as f32));
    runtime.capture_snapshot();
    (site, id)
}

#[test]
fn a_city_holds_six_farms_and_city_buildings_stay_in_the_city() {
    let (mut runtime, layout) = rich_runtime(12345);
    for _ in 0..6 {
        finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);
    }
    // A free spot in the city, as big as a farm: the farm is refused there
    // (a library, as big and as bound to the city, isn't).
    let free = find_site(&runtime, &layout, BuildingType::Library, |_, _| true);
    let farm = runtime.building_def(BuildingType::Farm).unwrap().clone();
    assert_eq!(
        check_tile(
            runtime.map(),
            runtime.territory(),
            ME,
            &farm,
            free.0,
            free.1,
            &occupants(&runtime),
        ),
        Err(SiteProblem::CityLimit {
            building: BuildingType::Farm,
            limit: 6
        })
    );
    // A library inside the borders but outside the city is refused too; a
    // barracks may stand anywhere inside them.
    let before = resources(&runtime);
    // A dry patch can still be occupied by a grove or rock. Find an
    // otherwise legal building site before checking the city restriction.
    let wilds = find_site(&runtime, &layout, BuildingType::Barracks, |x, z| {
        runtime
            .territory()
            .city_at(ME, x as f32, z as f32)
            .is_none()
    });
    let site_check = |building: BuildingType| {
        let def = runtime.building_def(building).unwrap().clone();
        check_tile(
            runtime.map(),
            runtime.territory(),
            ME,
            &def,
            wilds.0,
            wilds.1,
            &occupants(&runtime),
        )
    };
    assert_eq!(
        site_check(BuildingType::Library),
        Err(SiteProblem::OutsideCity)
    );
    assert_eq!(site_check(BuildingType::Barracks), Ok(()));
    runtime.enqueue_commands(vec![
        command(1, 0, build(&layout.citizens, BuildingType::Farm, free)),
        command(1, 1, build(&layout.citizens, BuildingType::Library, wilds)),
    ]);
    step(&mut runtime, 2);
    assert!(building_at(&runtime, free).is_none());
    assert!(building_at(&runtime, wilds).is_none());
    assert_eq!(resources(&runtime), before);
}

#[test]
fn a_granary_boosts_the_farms_in_its_city() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (site, farm) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);
    runtime.enqueue_commands(vec![command(
        1,
        0,
        GameCommand::Work {
            entities: layout.citizens[..2].to_vec(),
            building: farm,
        },
    )]);
    step(&mut runtime, 200); // walk there

    set_stock(&mut runtime, ResourceType::Food, 0);
    let before = resources(&runtime).food;
    step(&mut runtime, 1200);
    let plain = resources(&runtime).food - before;

    finish_at_nearest_site(&mut runtime, &layout, BuildingType::Granary);
    step(&mut runtime, 1);
    let workplace = building_at(&runtime, site)
        .unwrap()
        .workplace
        .clone()
        .unwrap();
    assert_eq!(workplace.city_boost, 25);
    set_stock(&mut runtime, ResourceType::Food, 0);
    let before = resources(&runtime).food;
    step(&mut runtime, 1200);
    let boosted = resources(&runtime).food - before;
    // 60 food a minute becomes 75.
    assert!((55..=60).contains(&plain), "plain {plain}");
    assert!((70..=75).contains(&boosted), "boosted {boosted}");
}

fn city_boost_at(runtime: &SimRuntime, (x, z): (i32, i32)) -> u32 {
    building_at(runtime, (x, z))
        .and_then(|b| b.workplace.as_ref())
        .map(|w| w.city_boost)
        .expect("a workplace there")
}

#[test]
fn a_lumber_mill_boosts_only_the_camps_in_its_city() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (sx, sz) = (layout.start.0 as i32, layout.start.1 as i32);
    let camp = runtime
        .building_def(BuildingType::LumberCamp)
        .unwrap()
        .clone();
    // One camp inside the city, one in the borders but outside the city.
    let (inside, outside) = ((sx - 5, sz + 3), (sx, sz + CITY_RADIUS as i32 + 2));
    assert!(runtime
        .territory()
        .city_at(ME, outside.0 as f32, outside.1 as f32)
        .is_none());
    for (x, z) in [inside, outside] {
        spawn_finished(&mut runtime, &camp, ME, (x as f32, z as f32));
    }
    runtime.capture_snapshot();
    finish_at_nearest_site(&mut runtime, &layout, BuildingType::LumberMill);
    step(&mut runtime, 1);
    assert_eq!(city_boost_at(&runtime, inside), 25);
    assert_eq!(city_boost_at(&runtime, outside), 0);
}

/// Count `tech` as researched by player 1, without the wait.
pub(super) fn researched(runtime: &mut SimRuntime, tech: &str) {
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .expect("player 1")
        .researched_techs
        .push(tech.to_owned());
}

#[test]
fn a_building_research_unlocks_is_laid_only_once_it_is_researched() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, library) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Library);
    let site = find_site(&runtime, &layout, BuildingType::Granary, |_, _| true);
    let builders = vec![layout.citizens[0]];
    runtime.enqueue_commands(vec![command(
        1,
        0,
        build(&builders, BuildingType::Granary, site),
    )]);
    step(&mut runtime, 2);
    assert!(
        building_at(&runtime, site).is_none(),
        "not before Commerce I"
    );
    assert_eq!(
        me(&runtime).resources,
        ResourceBundle::new(5000, 5000, 5000)
    );

    // Commerce I at the library unlocks it.
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        1,
        GameCommand::ResearchTech {
            building: library,
            tech_id: TechId::new("commerce_1"),
        },
    )]);
    let ticks = runtime
        .tech_tree()
        .get_tech("commerce_1")
        .unwrap()
        .research_time_ticks;
    step(&mut runtime, ticks + 3);
    assert!(me(&runtime)
        .researched_techs
        .contains(&"commerce_1".to_owned()));
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        2,
        build(&builders, BuildingType::Granary, site),
    )]);
    step(&mut runtime, 2);
    assert!(building_at(&runtime, site).is_some());
}

#[test]
fn a_granary_boosts_only_once_finished_and_one_per_city() {
    let (mut runtime, layout) = rich_runtime(12345);
    researched(&mut runtime, "commerce_1");
    let (farm_site, _) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);
    let site = find_site(&runtime, &layout, BuildingType::Granary, |_, _| true);
    let other = find_site(&runtime, &layout, BuildingType::Granary, |x, z| {
        (x - site.0).abs() > 3 || (z - site.1).abs() > 3
    });
    // Two granaries for the same city in one tick: only the first is laid.
    runtime.enqueue_commands(vec![
        command(1, 0, build(&layout.citizens, BuildingType::Granary, site)),
        command(1, 1, build(&layout.citizens, BuildingType::Granary, other)),
    ]);
    step(&mut runtime, 2);
    assert!(building_at(&runtime, site).is_some());
    assert!(building_at(&runtime, other).is_none());
    // A foundation boosts nothing.
    assert_eq!(city_boost_at(&runtime, farm_site), 0);
    step(&mut runtime, 600);
    assert_eq!(building_at(&runtime, site).unwrap().construction, None);
    assert_eq!(city_boost_at(&runtime, farm_site), 25);
}

fn queue_citizen(runtime: &mut SimRuntime, tick: u64, sequence: u64, building: EntityId) {
    runtime.enqueue_commands(vec![command(
        tick,
        sequence,
        GameCommand::QueueUnit {
            building,
            unit_type: UnitType::Citizen,
        },
    )]);
}

#[test]
fn deleting_units_makes_room_under_the_population_limit() {
    let (mut runtime, layout) = rich_runtime(12345);
    let queued = |runtime: &SimRuntime| {
        snapshot(runtime)
            .entities
            .iter()
            .find(|e| e.id == layout.town_center)
            .and_then(|e| e.production_queue.as_ref())
            .map_or(0, |q| q.items.len())
    };
    let alive =
        |runtime: &SimRuntime, id: EntityId| snapshot(runtime).entities.iter().any(|e| e.id == id);
    // At the limit: no more citizens.
    let population = me(&runtime).population;
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .population_cap = population;
    let tick = runtime.current_tick();
    queue_citizen(&mut runtime, tick + 1, 0, layout.town_center);
    step(&mut runtime, 2);
    assert_eq!(queued(&runtime), 0);

    // Two citizens deleted (one named twice), and a rival's left alone.
    let (x, z) = layout.start;
    let rival = spawn_citizen(&mut runtime, PlayerId::PLAYER_2, (x + 3.0, z + 3.0));
    let (a, b) = (layout.citizens[0], layout.citizens[1]);
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![command(
        tick + 1,
        1,
        GameCommand::Delete {
            entities: vec![a, b, a, rival],
        },
    )]);
    step(&mut runtime, 2);
    assert!(!alive(&runtime, a) && !alive(&runtime, b));
    assert!(alive(&runtime, rival));
    assert!(layout.citizens[2..].iter().all(|&c| alive(&runtime, c)));
    assert_eq!(me(&runtime).population, population - 2);

    // Room for one again.
    let tick = runtime.current_tick();
    queue_citizen(&mut runtime, tick + 1, 2, layout.town_center);
    step(&mut runtime, 2);
    assert_eq!(queued(&runtime), 1);
}

fn new_citizens<'a>(runtime: &'a SimRuntime, layout: &SkirmishLayout) -> Vec<&'a EntitySnapshot> {
    snapshot(runtime)
        .entities
        .iter()
        .filter(|e| e.entity_type == EntityType::Unit(UnitType::Citizen))
        .filter(|e| !layout.citizens.contains(&e.id))
        .collect()
}

#[test]
fn trained_citizens_appear_in_front_of_the_town_center() {
    let (mut runtime, layout) = rich_runtime(12345);
    queue_citizen(&mut runtime, 1, 0, layout.town_center);
    let mut spawned = None;
    for _ in 0..2000 {
        runtime.step();
        if let Some(citizen) = new_citizens(&runtime, &layout).first() {
            spawned = Some(citizen.position);
            break;
        }
    }
    let [x, _, z] = spawned.expect("a citizen was trained");
    let (tx, tz) = layout.start;
    // In front: toward the camera (lower x and z), clear of the footprint.
    assert!(x < tx - 2.0 && z < tz - 2.0, "spawned at ({x}, {z})");
}

#[test]
fn trained_citizens_follow_the_rally_point_to_work() {
    let (mut runtime, layout) = rich_runtime(12345);
    let site = find_site(&runtime, &layout, BuildingType::Farm, |_, _| true);
    let farm_def = runtime.building_def(BuildingType::Farm).unwrap().clone();
    let farm = spawn_finished(&mut runtime, &farm_def, ME, (site.0 as f32, site.1 as f32));
    runtime.enqueue_commands(vec![command(
        1,
        0,
        GameCommand::SetRally {
            building: layout.town_center,
            rally: Some(RallyPoint::Building(farm)),
        },
    )]);
    for sequence in 1..=3 {
        queue_citizen(&mut runtime, 1, sequence, layout.town_center);
    }
    step(&mut runtime, 2);
    let queue = building_at(&runtime, (layout.start.0 as i32, layout.start.1 as i32))
        .and_then(|tc| tc.production_queue.clone())
        .expect("town center queue");
    assert_eq!(queue.rally, Some(RallyPoint::Building(farm)));
    assert_eq!(queue.items.len(), 3);

    step(&mut runtime, 3000);
    let citizens = new_citizens(&runtime, &layout);
    assert_eq!(citizens.len(), 3);
    // Two farm slots: two farm, and the third waits by the farm.
    let farming = citizens
        .iter()
        .filter(|c| {
            let state = c.citizen.as_ref().unwrap();
            state.building == Some(farm) && state.activity == CitizenActivity::Working
        })
        .count();
    assert_eq!(farming, 2);
    let waiting = citizens
        .iter()
        .find(|c| c.citizen.as_ref().unwrap().building.is_none())
        .expect("one without a slot");
    let gap = distance(
        waiting.position[0],
        waiting.position[2],
        site.0 as f32,
        site.1 as f32,
    );
    assert!(gap < 3.5, "waits by the farm, {gap} tiles away");
}

#[test]
fn rally_points_on_the_ground_and_refused_ones() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (sx, sz) = layout.start;
    let spot = (sx - 6.0, sz - 3.0);
    // An enemy building, and a library of ours (which trains nothing).
    let barracks = runtime
        .building_def(BuildingType::Barracks)
        .unwrap()
        .clone();
    let enemy = spawn_finished(&mut runtime, &barracks, PlayerId(2), (sx + 30.0, sz));
    let library_def = runtime.building_def(BuildingType::Library).unwrap().clone();
    let library = spawn_finished(&mut runtime, &library_def, ME, (sx + 6.0, sz + 6.0));
    let ground = RallyPoint::Ground {
        x: spot.0,
        z: spot.1,
    };
    let orders = vec![
        command(
            1,
            0,
            GameCommand::SetRally {
                building: layout.town_center,
                rally: Some(ground),
            },
        ),
        // Rallying to someone else's building is refused: the old point stays.
        command(
            1,
            1,
            GameCommand::SetRally {
                building: layout.town_center,
                rally: Some(RallyPoint::Building(enemy)),
            },
        ),
        // A building that trains nothing takes no rally point.
        command(
            1,
            3,
            GameCommand::SetRally {
                building: library,
                rally: Some(ground),
            },
        ),
    ];
    runtime.enqueue_commands(orders);
    queue_citizen(&mut runtime, 1, 2, layout.town_center);
    step(&mut runtime, 2);
    let rally_of = |runtime: &SimRuntime, id: EntityId| {
        snapshot(runtime)
            .entities
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.production_queue.as_ref())
            .and_then(|queue| queue.rally)
    };
    assert_eq!(rally_of(&runtime, layout.town_center), Some(ground));
    assert_eq!(rally_of(&runtime, library), None);

    step(&mut runtime, 2000);
    let citizen = new_citizens(&runtime, &layout)[0].clone();
    let gap = distance(citizen.position[0], citizen.position[2], spot.0, spot.1);
    assert!(gap < 0.5, "{gap} tiles from the rally point");

    // Clearing it: the next citizen stays where it appears.
    let next = snapshot(&runtime).tick + 1;
    runtime.enqueue_commands(vec![command(
        next,
        0,
        GameCommand::SetRally {
            building: layout.town_center,
            rally: None,
        },
    )]);
    queue_citizen(&mut runtime, next, 1, layout.town_center);
    step(&mut runtime, 2000);
    let second = new_citizens(&runtime, &layout)
        .into_iter()
        .find(|c| c.id != citizen.id)
        .expect("second citizen");
    assert!(second.position[0] < sx - 2.0 && second.position[2] < sz - 2.0);
}

pub(super) fn me(runtime: &SimRuntime) -> &PlayerSnapshot {
    snapshot(runtime)
        .players
        .iter()
        .find(|p| p.id == ME)
        .expect("player 1")
}

#[test]
fn a_smelter_boosts_the_mines_in_its_city() {
    // Open keeps a mountain near the town, inside the smelter's radius.
    let mut runtime = SimRuntime::init_with_map(20, 12345, MapKind::Open);
    let layout = runtime.bootstrap_skirmish();
    runtime.capture_snapshot();
    let (site, mine) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Mine);
    runtime.enqueue_commands(vec![command(
        1,
        0,
        GameCommand::Work {
            entities: layout.citizens[..2].to_vec(),
            building: mine,
        },
    )]);
    step(&mut runtime, 200);
    // Two quarrymen at 18 stone a minute each.
    assert_eq!(me(&runtime).income.stone, 36);

    finish_at_nearest_site(&mut runtime, &layout, BuildingType::Smelter);
    step(&mut runtime, 1);
    assert_eq!(
        city_boost_at(&runtime, site),
        25,
        "the start's mine is in the city"
    );
    // Keep the idle third citizen from automatically joining the mine
    // during the minute measured below.
    runtime.enqueue_commands(vec![command(
        runtime.current_tick() + 1,
        1,
        GameCommand::Delete {
            entities: vec![layout.citizens[2]],
        },
    )]);
    // 45 a minute, less rounding per tick.
    assert!((44..=45).contains(&me(&runtime).income.stone));
    set_stock(&mut runtime, ResourceType::Stone, 0);
    step(&mut runtime, 1200);
    let gained = me(&runtime).resources.stone;
    assert!((42..=45).contains(&gained), "gained {gained} stone");
}

#[test]
fn storage_limits_what_is_gathered() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, farm) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);
    runtime.enqueue_commands(vec![command(
        1,
        0,
        GameCommand::Work {
            entities: layout.citizens[..2].to_vec(),
            building: farm,
        },
    )]);
    step(&mut runtime, 200);
    // The town center stores 500 each of food, wood and stone, and 300 each
    // of gold, knowledge and oil.
    assert_eq!(
        me(&runtime).storage,
        ResourceBundle::new(500, 500, 500)
            .with_oil(300)
            .with_gold(300)
            .with_knowledge(300)
    );
    assert_eq!(me(&runtime).income, ResourceBundle::new(60, 0, 0));

    // Food stops at the limit, a stock over it is kept but does not grow.
    set_stock(&mut runtime, ResourceType::Food, 480);
    step(&mut runtime, 1200);
    assert_eq!(me(&runtime).resources.food, 500);
    set_stock(&mut runtime, ResourceType::Food, 650);
    step(&mut runtime, 1200);
    assert_eq!(me(&runtime).resources.food, 650);

    // A granary holds 300 more food.
    finish_at_nearest_site(&mut runtime, &layout, BuildingType::Granary);
    step(&mut runtime, 1200);
    assert_eq!(
        me(&runtime).storage,
        ResourceBundle::new(800, 500, 500)
            .with_gold(300)
            .with_knowledge(300)
            .with_oil(300)
    );
    assert!(me(&runtime).resources.food > 650);
}

#[test]
fn refunds_are_not_limited_by_storage() {
    let (mut runtime, layout) = rich_runtime(12345);
    step(&mut runtime, 1);
    set_stock(&mut runtime, ResourceType::Food, 500);
    let tick = snapshot(&runtime).tick + 1;
    runtime.enqueue_commands(vec![command(
        tick,
        0,
        GameCommand::QueueUnit {
            building: layout.town_center,
            unit_type: UnitType::Citizen,
        },
    )]);
    step(&mut runtime, 1);
    let cost = runtime.unit_def(UnitType::Citizen).unwrap().cost.food;
    assert_eq!(me(&runtime).resources.food, 500 - cost);
    // Stock back at the limit, then the queued citizen is cancelled.
    set_stock(&mut runtime, ResourceType::Food, 500);
    runtime.enqueue_commands(vec![command(
        tick + 1,
        1,
        GameCommand::CancelProduction {
            building: layout.town_center,
            queue_index: 0,
        },
    )]);
    step(&mut runtime, 1);
    assert_eq!(me(&runtime).resources.food, 500 + cost);
}

#[test]
fn a_grant_adds_to_the_stock_of_the_player_who_asked() {
    let mut runtime = SimRuntime::init(20, 12345);
    runtime.bootstrap_skirmish();
    step(&mut runtime, 1);
    let stock = |runtime: &SimRuntime, player: PlayerId| {
        let players = &snapshot(runtime).players;
        players.iter().find(|p| p.id == player).unwrap().resources
    };
    let before = stock(&runtime, ME);
    let other = stock(&runtime, PlayerId::PLAYER_2);

    // Well past the 500 a town center stores.
    let grant = ResourceBundle::new(1000, 0, 250).with_gold(40);
    runtime.enqueue_commands(vec![command(
        2,
        0,
        GameCommand::GrantResources { resources: grant },
    )]);
    step(&mut runtime, 1);
    assert_eq!(stock(&runtime, ME), before + grant);
    assert_eq!(stock(&runtime, PlayerId::PLAYER_2), other);

    // A stock stops at the largest number it can hold.
    let everything = ResourceBundle::splat(u32::MAX);
    runtime.enqueue_commands(vec![command(
        3,
        1,
        GameCommand::GrantResources {
            resources: everything,
        },
    )]);
    step(&mut runtime, 1);
    assert_eq!(stock(&runtime, ME), everything);
}

#[test]
fn a_grant_is_ignored_in_a_match_with_several_humans() {
    let stock = |runtime: &SimRuntime, player: PlayerId| {
        let players = &snapshot(runtime).players;
        players.iter().find(|p| p.id == player).unwrap().resources
    };
    let grant = GameCommand::GrantResources {
        resources: ResourceBundle::splat(1000),
    };

    // Two humans, as a server runs it: nobody gets anything.
    let versus = SkirmishSetup {
        extra_humans: 1,
        ..SkirmishSetup::against_ai(1, AiDifficulty::Easy)
    };
    let (mut runtime, _) = SimRuntime::start_match(20, 12345, &versus);
    step(&mut runtime, 1);
    let before = [ME, PlayerId::PLAYER_2].map(|player| stock(&runtime, player));
    runtime.enqueue_commands(vec![
        command(2, 0, grant.clone()),
        StampedCommand::new(2, PlayerId::PLAYER_2, 0, grant.clone()),
    ]);
    step(&mut runtime, 1);
    let after = [ME, PlayerId::PLAYER_2].map(|player| stock(&runtime, player));
    assert_eq!(after, before);

    // One human against a computer: the grant is theirs.
    let alone = SkirmishSetup::against_ai(1, AiDifficulty::Easy);
    let (mut runtime, _) = SimRuntime::start_match(20, 12345, &alone);
    step(&mut runtime, 1);
    let before = stock(&runtime, ME);
    runtime.enqueue_commands(vec![command(2, 0, grant)]);
    step(&mut runtime, 1);
    assert_eq!(stock(&runtime, ME), before + ResourceBundle::splat(1000));
}

#[test]
fn the_age_cheat_reaches_an_age_with_its_library_research() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (site, library) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Library);
    let before = me(&runtime).resources;
    // Research the cheat makes moot, queued and paid for.
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![
        research_at(tick + 1, 0, library, "science_1"),
        research_at(tick + 1, 1, library, "military_1"),
    ]);
    step(&mut runtime, 2);
    assert_ne!(me(&runtime).resources, before);

    let reach = |runtime: &mut SimRuntime, sequence, age: &str| {
        let tick = runtime.current_tick();
        runtime.enqueue_commands(vec![command(
            tick + 1,
            sequence,
            GameCommand::ReachAge {
                age: AgeId::new(age),
            },
        )]);
        step(runtime, 1);
    };
    reach(&mut runtime, 2, "medieval_age");

    let tree = runtime.tech_tree().clone();
    let medieval = tree.get_age("medieval_age").unwrap();
    let player = me(&runtime).clone();
    assert_eq!(player.current_age, AgeId::new("medieval_age"));
    // The age's cap, and what the research it came with adds.
    let cap_of = |age: &str, researched: &[String]| {
        let bonus: u32 = researched
            .iter()
            .filter_map(|id| tree.get_tech(id))
            .flat_map(|tech| &tech.effects)
            .map(|effect| match effect {
                shared::Effect::PopulationCapBonus { amount } => *amount,
                _ => 0,
            })
            .sum();
        tree.get_age(age).unwrap().population_cap + bonus
    };
    assert_eq!(
        player.population_cap,
        cap_of("medieval_age", &player.researched_techs)
    );
    // Every Library tech of the first three ages, and nothing else.
    let mut expected: Vec<&str> = tree
        .techs
        .iter()
        .filter(|tech| tech.researched_at == BuildingType::Library)
        .filter(|tech| tree.age_of_tech(tech).order <= medieval.order)
        .map(|tech| tech.id.as_str())
        .collect();
    let mut researched: Vec<&str> = player.researched_techs.iter().map(String::as_str).collect();
    expected.sort_unstable();
    researched.sort_unstable();
    assert_eq!(researched, expected);
    assert!(researched.contains(&"science_3"));
    // The queued research was refunded and taken off.
    assert_eq!(player.resources, before);
    let queue = building_at(&runtime, site)
        .unwrap()
        .production_queue
        .clone();
    assert!(queue.unwrap().items.is_empty());

    // The next advance is open at once.
    let gunpowder = tree.get_age("gunpowder_age").unwrap();
    assert_eq!(
        tree.advance_needs("medieval_age", gunpowder, &player.researched_techs),
        None
    );

    // An age already passed changes nothing.
    reach(&mut runtime, 3, "classical_age");
    assert_eq!(me(&runtime).current_age, AgeId::new("medieval_age"));
    assert_eq!(me(&runtime).researched_techs, player.researched_techs);

    // Straight to the last age, from wherever the player is.
    let last = tree.ages.iter().max_by_key(|age| age.order).unwrap();
    reach(&mut runtime, 4, &last.id);
    assert_eq!(me(&runtime).current_age, AgeId::new(&last.id));
    assert_eq!(
        me(&runtime).population_cap,
        cap_of(&last.id, &me(&runtime).researched_techs)
    );
    let library_techs = tree
        .techs
        .iter()
        .filter(|tech| tech.researched_at == BuildingType::Library);
    for tech in library_techs {
        assert_eq!(
            me(&runtime).researched_techs.contains(&tech.id),
            tech.library_level(),
            "{}",
            tech.id
        );
    }
}

#[test]
fn the_age_cheat_is_ignored_in_a_match_with_several_humans() {
    let versus = SkirmishSetup {
        extra_humans: 1,
        ..SkirmishSetup::against_ai(1, AiDifficulty::Easy)
    };
    let (mut runtime, _) = SimRuntime::start_match(20, 12345, &versus);
    step(&mut runtime, 1);
    let first = runtime.tech_tree().first_age().id.clone();
    runtime.enqueue_commands(vec![command(
        2,
        0,
        GameCommand::ReachAge {
            age: AgeId::new("industrial_age"),
        },
    )]);
    step(&mut runtime, 1);
    assert_eq!(me(&runtime).current_age, AgeId::new(first));
    assert!(me(&runtime).researched_techs.is_empty());
}

#[test]
fn farms_go_on_half_tiles_and_may_straddle_the_city_line() {
    let (mut runtime, layout) = rich_runtime(12345);
    let farm = runtime.building_def(BuildingType::Farm).unwrap().clone();
    let occupants = occupants(&runtime);
    let (sx, sz) = layout.start;
    // A half-tile site whose centre is just inside the city, so the farm's
    // far side hangs over the line.
    let (gx, gz) = (-40..=40)
        .flat_map(|dz| (-40..=40).map(move |dx| (dx, dz)))
        .map(|(dx, dz)| {
            (
                tile_grid_step(sx as i32) + dx,
                tile_grid_step(sz as i32) + dz,
            )
        })
        .find(|&(gx, gz)| {
            let (x, z) = grid_position(gx, gz);
            let reach = distance(x, z, sx, sz);
            gx % 2 != 0
                && (8.5..=9.0).contains(&reach)
                && check_site(
                    runtime.map(),
                    runtime.territory(),
                    ME,
                    &farm,
                    gx,
                    gz,
                    &occupants,
                )
                .is_ok()
        })
        .expect("a site on the city line");
    let (x, z) = grid_position(gx, gz);
    assert!(
        footprint_tiles(farm.footprint, x, z)
            .any(|(tx, tz)| distance(tx as f32, tz as f32, sx, sz) > 9.0),
        "the farm reaches past the city line"
    );

    runtime.enqueue_commands(vec![command(
        1,
        0,
        GameCommand::Build {
            builders: layout.citizens.clone(),
            building_type: BuildingType::Farm,
            grid_x: gx,
            grid_z: gz,
        },
    )]);
    step(&mut runtime, 2);
    assert!(
        snapshot(&runtime).entities.iter().any(|e| {
            e.entity_type == EntityType::Building(BuildingType::Farm)
                && e.position[0] == x
                && e.position[2] == z
        }),
        "farm laid at ({x}, {z})"
    );
}

/// Steps `ticks`, returning `unit`'s position after each.
fn walk(runtime: &mut SimRuntime, unit: EntityId, ticks: u32) -> Vec<(f32, f32)> {
    (0..ticks)
        .map(|_| {
            runtime.step();
            let e = snapshot(runtime)
                .entities
                .iter()
                .find(|e| e.id == unit)
                .expect("unit");
            (e.position[0], e.position[2])
        })
        .collect()
}

#[test]
fn units_walk_around_buildings_but_across_farms() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (sx, sz) = layout.start;
    let citizen = layout.citizens[0];
    // Straight through the town center, from one side to the other.
    runtime.enqueue_commands(vec![command(
        1,
        0,
        GameCommand::Move {
            entities: vec![citizen],
            target_x: sx,
            target_z: sz - 6.0,
            facing: None,
        },
    )]);
    let track = walk(&mut runtime, citizen, 200);
    let footprint = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .footprint as f32;
    for &(x, z) in &track {
        let inside = (x - sx).abs() < footprint / 2.0 && (z - sz).abs() < footprint / 2.0;
        assert!(!inside, "walked into the town center at ({x}, {z})");
    }
    let (x, z) = *track.last().unwrap();
    assert!(
        distance(x, z, sx, sz - 6.0) < 0.2,
        "got round to ({x}, {z})"
    );

    // A farm is a field: walked straight across.
    let (site, _) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);
    let (fx, fz) = (site.0 as f32, site.1 as f32);
    let other = layout.citizens[1];
    // Across the farm sideways, so the town center is not in the way: first
    // to one side of it, then to the other.
    let (dx, dz) = (fx - sx, fz - sz);
    let length = (dx * dx + dz * dz).sqrt();
    let (px, pz) = (-dz / length * 3.0, dx / length * 3.0);
    let mut tick = snapshot(&runtime).tick + 1;
    for (sequence, (tx, tz)) in [(fx + px, fz + pz), (fx - px, fz - pz)]
        .into_iter()
        .enumerate()
    {
        runtime.enqueue_commands(vec![command(
            tick,
            1 + sequence as u64,
            GameCommand::Move {
                entities: vec![other],
                target_x: tx,
                target_z: tz,
                facing: None,
            },
        )]);
        if sequence == 0 {
            walk(&mut runtime, other, 300);
            tick = snapshot(&runtime).tick + 1;
        }
    }
    let track = walk(&mut runtime, other, 100);
    assert!(
        track.iter().any(|&(x, z)| distance(x, z, fx, fz) < 0.5),
        "crossed the farm"
    );
}

#[test]
fn a_unit_hemmed_in_by_trees_can_still_walk_out() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (sx, sz) = layout.start;
    // Open ground below the town center, with four trees planted round one
    // spot. Each blocks the cells beside it, so the cell in the middle is
    // free but shut in on all eight sides.
    let (x, z) = (sx + 1.0, sz + 9.0);
    for (dx, dz) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        crate::scenario::spawn_resource(runtime.world_mut(), ResourceType::Wood, x + dx, z + dz);
    }
    let citizen = spawn_citizen(&mut runtime, PlayerId::PLAYER_1, (x, z));
    step(&mut runtime, 2);

    // A citizen can get into such a spot (cutting among the trees of a
    // lumber camp, say). Ordered away, it must be able to leave.
    // (West: the base's mountain stands to the east.)
    let target = (x - 6.0, z);
    let tick = snapshot(&runtime).tick + 1;
    runtime.enqueue_commands(vec![command(
        tick,
        0,
        GameCommand::Move {
            entities: vec![citizen],
            target_x: target.0,
            target_z: target.1,
            facing: None,
        },
    )]);
    let track = walk(&mut runtime, citizen, 200);
    let end = *track.last().unwrap();
    assert!(
        shared::distance(end.0, end.1, target.0, target.1) < 0.2,
        "ended at {end:?}, wanted {target:?}"
    );
    // It stays on land the whole way and ends up outside the trees.
    for (px, pz) in &track {
        assert!(runtime.map().is_land(*px, *pz));
    }
}

fn workplace_of(runtime: &SimRuntime, id: EntityId) -> WorkplaceState {
    snapshot(runtime)
        .entities
        .iter()
        .find(|e| e.id == id)
        .and_then(|e| e.workplace.clone())
        .expect("a workplace")
}

#[test]
fn lumber_camps_claim_their_own_trees() {
    let (mut runtime, layout) = rich_runtime(12345);
    let trees: Vec<(EntityId, f32, f32)> = runtime
        .nodes()
        .iter()
        .filter(|node| layout.forest.contains(&node.id))
        .map(|node| (node.id, node.position[0], node.position[2]))
        .collect();
    let in_reach = |x: i32, z: i32| {
        trees
            .iter()
            .filter(|t| distance(t.1, t.2, x as f32, z as f32) <= 6.0)
            .count()
    };
    // In the middle of the forest: nine trees, the most a camp takes.
    let site = find_site(&runtime, &layout, BuildingType::LumberCamp, |x, z| {
        in_reach(x, z) >= 10
    });
    let def = runtime
        .building_def(BuildingType::LumberCamp)
        .unwrap()
        .clone();
    let first = spawn_finished(&mut runtime, &def, ME, (site.0 as f32, site.1 as f32));
    step(&mut runtime, 1);
    let camp = workplace_of(&runtime, first);
    assert_eq!((camp.slots, camp.nodes.len()), (9, 9));
    // The nearest trees, all in reach.
    for node in &camp.nodes {
        let tree = trees
            .iter()
            .find(|t| t.0 == *node)
            .expect("one of the forest's trees");
        assert!(distance(tree.1, tree.2, site.0 as f32, site.1 as f32) <= 6.0);
    }

    // A second camp by the same forest only gets the trees left over.
    let second_site = find_site(&runtime, &layout, BuildingType::LumberCamp, |x, z| {
        in_reach(x, z) >= 3
    });
    let second = spawn_finished(
        &mut runtime,
        &def,
        ME,
        (second_site.0 as f32, second_site.1 as f32),
    );
    step(&mut runtime, 1);
    let other = workplace_of(&runtime, second);
    assert!(other.slots >= 1 && other.slots <= 9, "{other:?}");
    assert_eq!(other.slots as usize, other.nodes.len());
    assert!(other.nodes.iter().all(|node| !camp.nodes.contains(node)));

    // Every woodcutter adds the same: 24 wood a minute each. (Citizens not
    // ordered yet go to work by themselves once they have stood idle a
    // while, so count everyone chopping.)
    let work = |runtime: &mut SimRuntime, sequence: u64, citizens: &[EntityId]| {
        let tick = snapshot(runtime).tick + 1;
        runtime.enqueue_commands(vec![command(
            tick,
            sequence,
            GameCommand::Work {
                entities: citizens.to_vec(),
                building: first,
            },
        )]);
        step(runtime, 300);
        let chopping = snapshot(runtime)
            .entities
            .iter()
            .filter(|e| e.owner == Some(ME))
            .filter_map(|e| e.citizen.as_ref())
            .filter(|c| c.activity == CitizenActivity::Working)
            .filter(|c| c.building == Some(first) || c.building == Some(second))
            .count() as u32;
        (me(runtime).income.wood, chopping)
    };
    for (sequence, ordered) in [0..1, 1..2, 2..3].into_iter().enumerate() {
        let (wood, chopping) = work(
            &mut runtime,
            sequence as u64,
            &layout.citizens[ordered.clone()],
        );
        assert!(chopping as usize >= ordered.end, "{chopping} chopping");
        assert_eq!(wood, 24 * chopping);
    }
    // Each stands by a tree of their own.
    let spots: Vec<[f32; 3]> = layout
        .citizens
        .iter()
        .map(|id| {
            snapshot(&runtime)
                .entities
                .iter()
                .find(|e| e.id == *id)
                .unwrap()
                .position
        })
        .collect();
    for (i, a) in spots.iter().enumerate() {
        for b in &spots[..i] {
            assert!(distance(a[0], a[2], b[0], b[2]) > 0.5, "{a:?} {b:?}");
        }
    }
}

#[test]
fn every_citizen_ordered_makes_the_next_one_dearer() {
    let (mut runtime, layout) = rich_runtime(12345);
    step(&mut runtime, 1);
    let food = |runtime: &SimRuntime| me(runtime).resources.food;
    let queue = |runtime: &mut SimRuntime, sequence: u64| {
        let tick = snapshot(runtime).tick + 1;
        runtime.enqueue_commands(vec![command(
            tick,
            sequence,
            GameCommand::QueueUnit {
                building: layout.town_center,
                unit_type: UnitType::Citizen,
            },
        )]);
        step(runtime, 1);
    };
    let before = food(&runtime);
    queue(&mut runtime, 0);
    queue(&mut runtime, 1);
    queue(&mut runtime, 2);
    // 50, then 51, then 52.
    assert_eq!(before - food(&runtime), 50 + 51 + 52);
    assert_eq!(me(&runtime).ordered(UnitType::Citizen), 3);

    // Cancelling the last refunds what it cost, and the price comes back.
    let tick = snapshot(&runtime).tick + 1;
    runtime.enqueue_commands(vec![command(
        tick,
        3,
        GameCommand::CancelProduction {
            building: layout.town_center,
            queue_index: 2,
        },
    )]);
    step(&mut runtime, 1);
    assert_eq!(before - food(&runtime), 50 + 51);
    queue(&mut runtime, 4);
    assert_eq!(before - food(&runtime), 50 + 51 + 52);

    // Soldiers keep their price.
    let soldier = runtime.unit_def(UnitType::Infantry).unwrap();
    assert_eq!(soldier.cost_for(10), soldier.cost_for(0));
}

#[test]
fn units_walk_around_trees_and_mountains() {
    let (mut runtime, layout) = rich_runtime(12345);
    let nodes: Vec<(f32, f32, f32)> = runtime
        .nodes()
        .iter()
        .map(|node| {
            (
                node.position[0],
                node.position[2],
                node.resource.solid_half(),
            )
        })
        .collect();
    let centre = |runtime: &SimRuntime, ids: &[EntityId]| {
        let points: Vec<[f32; 3]> = runtime
            .nodes()
            .iter()
            .filter(|node| ids.contains(&node.id))
            .map(|node| node.position)
            .collect();
        let n = points.len() as f32;
        (
            points.iter().map(|p| p[0]).sum::<f32>() / n,
            points.iter().map(|p| p[2]).sum::<f32>() / n,
        )
    };
    let citizen = layout.citizens[0];
    // Straight through the middle of the forest, then of the mountain, and
    // out the far side of each.
    for (sequence, ids) in [layout.forest.clone(), layout.stone.clone()]
        .iter()
        .enumerate()
    {
        let (cx, cz) = centre(&runtime, ids);
        let (sx, sz) = layout.start;
        let (dx, dz) = (cx - sx, cz - sz);
        let length = (dx * dx + dz * dz).sqrt();
        let target = (cx + dx / length * 6.0, cz + dz / length * 6.0);
        let tick = snapshot(&runtime).tick + 1;
        runtime.enqueue_commands(vec![command(
            tick,
            sequence as u64,
            GameCommand::Move {
                entities: vec![citizen],
                target_x: target.0,
                target_z: target.1,
                facing: None,
            },
        )]);
        let track = walk(&mut runtime, citizen, 600);
        for &(x, z) in &track {
            for &(nx, nz, half) in &nodes {
                let inside = (x - nx).abs() < half && (z - nz).abs() < half;
                assert!(!inside, "walked into a tree or peak at ({x}, {z})");
            }
        }
        let (x, z) = *track.last().unwrap();
        assert!(
            distance(x, z, target.0, target.1) < 1.0,
            "got round to ({x}, {z}), not {target:?}"
        );
    }
}

#[test]
fn a_job_across_the_sea_is_not_worked_from_the_shore() {
    let (mut runtime, layout) = rich_runtime(12345);
    // A farm of ours on the other island.
    let (ox, oz) = runtime.map().starts()[1];
    let def = runtime.building_def(BuildingType::Farm).unwrap().clone();
    let farm = spawn_finished(&mut runtime, &def, ME, (ox + 6.0, oz + 6.0));
    runtime.capture_snapshot();
    let citizen = layout.citizens[0];
    let tick = snapshot(&runtime).tick + 1;
    runtime.enqueue_commands(vec![command(
        tick,
        0,
        GameCommand::Work {
            entities: vec![citizen],
            building: farm,
        },
    )]);
    step(&mut runtime, 4000);
    let state = snapshot(&runtime)
        .entities
        .iter()
        .find(|e| e.id == citizen)
        .and_then(|e| e.citizen.clone())
        .unwrap();
    // Walked to the shore, found no way across, and gave up.
    assert_eq!(state.activity, CitizenActivity::Idle, "{state:?}");
    assert_eq!(workplace_of(&runtime, farm).workers, 0);
    assert_eq!(me(&runtime).income.food, 0);
}

fn research_at(tick: u64, sequence: u64, building: EntityId, id: &str) -> StampedCommand {
    command(
        tick,
        sequence,
        GameCommand::ResearchTech {
            building,
            tech_id: TechId::new(id),
        },
    )
}

/// What is in a building's queue, first to last.
fn queued_research(runtime: &SimRuntime, building: EntityId) -> Vec<QueueKind> {
    snapshot(runtime)
        .entities
        .iter()
        .find(|e| e.id == building)
        .and_then(|e| e.production_queue.as_ref())
        .map(|queue| queue.items.iter().map(|item| item.kind.clone()).collect())
        .unwrap_or_default()
}

#[test]
fn a_granary_researches_upgrades_that_raise_its_boost() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (farm_site, _) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Farm);
    let (_, granary) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Granary);
    let (_, library) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Library);
    step(&mut runtime, 1);
    assert_eq!(city_boost_at(&runtime, farm_site), 25);

    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![
        // Each piece of research only at its own building.
        research_at(tick + 1, 0, library, "granary_1"),
        research_at(tick + 1, 1, granary, "classical_age"),
        research_at(tick + 1, 2, granary, "military_1"),
        // The second level needs the first, and the Medieval Age.
        research_at(tick + 1, 3, granary, "granary_2"),
        research_at(tick + 1, 4, granary, "granary_1"),
    ]);
    step(&mut runtime, 2);
    assert_eq!(
        queued_research(&runtime, granary),
        [QueueKind::Research("granary_1".into())]
    );
    assert!(queued_research(&runtime, library).is_empty());

    step(&mut runtime, 300);
    assert_eq!(me(&runtime).researched_techs, ["granary_1".to_string()]);
    // 25% for the granary, and 25% more for the upgrade.
    assert_eq!(city_boost_at(&runtime, farm_site), 50);
}

#[test]
fn military_and_commerce_raise_the_population_cap_and_storage() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, library) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Library);
    step(&mut runtime, 1);
    let storage = me(&runtime).storage;
    let cap = me(&runtime).population_cap;
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![
        research_at(tick + 1, 0, library, "military_1"),
        research_at(tick + 1, 1, library, "commerce_1"),
    ]);
    step(&mut runtime, 400 + 400 + 2);
    assert_eq!(me(&runtime).population_cap, cap + 10);
    // Every resource, gold and knowledge too.
    let more = ResourceBundle::splat(200);
    let mut expected = storage;
    expected.add(&more);
    assert_eq!(me(&runtime).storage, expected);
}

#[test]
fn science_makes_later_research_cheaper_and_quicker() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, library) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Library);
    step(&mut runtime, 1);
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![research_at(tick + 1, 0, library, "science_1")]);
    step(&mut runtime, 400 + 2);
    assert_eq!(me(&runtime).researched_techs, ["science_1".to_string()]);

    let before = resources(&runtime);
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![research_at(tick + 1, 0, library, "civic_1")]);
    step(&mut runtime, 1);
    let spent = resources(&runtime);
    // Town Charters: 125 food and 50 stone over 400 ticks, less 10%.
    assert_eq!(before.food - spent.food, 112);
    assert_eq!(before.stone - spent.stone, 45);
    let total = snapshot(&runtime)
        .entities
        .iter()
        .find(|e| e.id == library)
        .and_then(|e| e.production_queue.as_ref())
        .map(|queue| queue.items[0].total_ticks);
    assert_eq!(total, Some(360));
}

#[test]
fn civic_research_widens_borders() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (_, library) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Library);
    step(&mut runtime, 1);
    let (sx, sz) = layout.start;
    // Just past the usual border, on the dry land every start has around it.
    let past = (sx + BORDER_RADIUS + 1.0, sz);
    assert_eq!(runtime.territory().owner_at(past.0, past.1), None);
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![research_at(tick + 1, 0, library, "civic_1")]);
    step(&mut runtime, 400 + 2);
    assert_eq!(runtime.territory().owner_at(past.0, past.1), Some(ME));
}

#[test]
fn a_player_founds_no_more_cities_than_the_limit() {
    let (mut runtime, layout) = rich_runtime(12345);
    let towns = |runtime: &SimRuntime| {
        snapshot(runtime)
            .entities
            .iter()
            .filter(|e| {
                e.owner == Some(ME)
                    && e.entity_type == EntityType::Building(BuildingType::TownCenter)
            })
            .count()
    };
    let found = |runtime: &mut SimRuntime, sequence: u64| {
        let site = find_site(runtime, &layout, BuildingType::TownCenter, |_, _| true);
        let tick = runtime.current_tick();
        runtime.enqueue_commands(vec![command(
            tick + 1,
            sequence,
            build(&layout.citizens[..1], BuildingType::TownCenter, site),
        )]);
        step(runtime, 2);
    };
    // The first town and foundations for more, up to the limit.
    for sequence in 0..BASE_CITY_LIMIT as u64 {
        found(&mut runtime, sequence);
    }
    assert_eq!(towns(&runtime), BASE_CITY_LIMIT as usize);

    // Civic I allows one more.
    let (_, library) = finish_at_nearest_site(&mut runtime, &layout, BuildingType::Library);
    let tick = runtime.current_tick();
    runtime.enqueue_commands(vec![research_at(tick + 1, 0, library, "civic_1")]);
    step(&mut runtime, 400 + 2);
    found(&mut runtime, 10);
    assert_eq!(towns(&runtime), BASE_CITY_LIMIT as usize + 1);
    found(&mut runtime, 11);
    assert_eq!(towns(&runtime), BASE_CITY_LIMIT as usize + 1);
}

/// A mine below a range of seven peaks (seed 3). One has peaks below it and
/// to either side, and a pocket shut in by peaks on its fourth. Its
/// quarryman used to be sent to the side facing the mine, inside the peak in
/// front, then to that pocket; he walked into the mountain and gave up, and
/// the mine was a worker short. Now each claim comes with a spot its worker
/// can walk to: that one's is at the peak's far corner, round the range.
#[test]
fn every_quarryman_gets_to_a_peak_the_mine_claimed() {
    let (mut runtime, _) = rich_runtime(3);
    let def = runtime.building_def(BuildingType::Mine).unwrap().clone();
    let site = (-47.0, -99.0);
    let peaks_in_reach = runtime
        .nodes()
        .iter()
        .filter(|node| {
            node.resource == ResourceType::Stone
                && distance(node.position[0], node.position[2], site.0, site.1) <= 7.0
        })
        .count() as u32;
    let mine = spawn_finished(&mut runtime, &def, ME, site);
    runtime.capture_snapshot();
    step(&mut runtime, 1);
    let slots = workplace_of(&runtime, mine).slots;
    assert_eq!(peaks_in_reach, 7);
    assert_eq!(workplace_of(&runtime, mine).nodes.len(), 7);
    // Two to a peak where there is room for both.
    assert_eq!(slots, 14);

    let quarrymen: Vec<EntityId> = (0..slots)
        .map(|i| {
            super::spawn_unit_at(
                &mut runtime,
                UnitType::Citizen,
                ME,
                (site.0 + 1.5, site.1 + i as f32 * 0.3),
            )
        })
        .collect();
    runtime.enqueue_commands(vec![command(
        runtime.current_tick() + 1,
        0,
        GameCommand::Work {
            entities: quarrymen.clone(),
            building: mine,
        },
    )]);
    step(&mut runtime, 600);
    let world = runtime.world_mut();
    for id in quarrymen {
        let entity = world.resource::<SimWorld>().get_bevy_entity(id).unwrap();
        let task = world.get::<CitizenTask>(entity).unwrap();
        assert!(
            task.building() == Some(mine) && task.arrived,
            "quarryman {id:?} isn't at work: {task:?}"
        );
    }
    assert_eq!(workplace_of(&runtime, mine).workers, slots);
}
