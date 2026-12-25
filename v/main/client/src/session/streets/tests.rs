use super::*;
use shared::{Barrier, BuildingType::*, Claim, MapKind, PlayerId, ResourceType};

type Lot = (RoadSite, BuildingType);

fn lot(id: u64, kind: BuildingType, x: f32, z: f32) -> Lot {
    let footprint = match kind {
        TownCenter => 5,
        Wall | Gate => 1,
        _ => 3,
    };
    (
        RoadSite {
            id,
            owner: Some(PlayerId::PLAYER_1),
            town_center: kind == TownCenter,
            x,
            z,
            footprint,
            finished: true,
            barrier: Barrier::of(kind),
        },
        kind,
    )
}

fn draw(lots: &[Lot], trade: &[(u64, u64)], trees: &[Tile]) -> (RoadNetwork, Streets) {
    let map = GameMap::generate(MapKind::Open, 1, 48);
    let claims: Vec<_> = lots
        .iter()
        .map(|(site, _)| site)
        .filter(|site| site.town_center && site.finished)
        .map(|s| Claim::new(s.id, PlayerId::PLAYER_1, s.x, s.z))
        .collect();
    let territory = Territory::compute(map.half(), &claims);
    let kinds = lots.iter().map(|(site, kind)| (site.id, *kind)).collect();
    let inputs = RoadInputs::new(
        lots.iter().map(|(site, _)| *site),
        trees
            .iter()
            .map(|&(x, z)| (ResourceType::Wood, x as f32, z as f32)),
    )
    .with_trade_roads(trade.iter().copied());
    let plain = RoadNetwork::compute(&map, &territory, inputs.clone());
    let before = RoadNetwork::default();
    let (roads, finishes) = layout(&before, &map, &territory, inputs, &kinds);
    assert_eq!(roads, plain);
    assert!(finishes.keys().all(|&(x, z)| roads.is_road(x, z)));
    (roads, finishes)
}

#[test]
fn major_buildings_pave_the_whole_ring_even_without_an_approach() {
    for kind in [TownCenter, Temple, Library, University, Market, Barracks] {
        // A half-tile offset exercises the extra row and column of the footprint.
        for offset in [0., 0.5] {
            let building = lot(1, kind, offset, offset);
            let (roads, finishes) = draw(&[building], &[], &[]);
            let side = building.0.footprint as usize + usize::from(offset > 0.);
            assert_eq!(roads.tiles().count(), 4 * (side + 1));
            for tile in roads.tiles() {
                assert_eq!(
                    finishes.get(&tile),
                    Some(&Finish::Court),
                    "{kind:?} at {tile:?}"
                );
            }
        }
    }
}

#[test]
fn touching_lots_share_an_outer_road_and_separate_rings_leave_grass() {
    let lots = [
        lot(1, Temple, -6., 0.),
        lot(2, Library, 0., 0.),
        lot(3, University, 3., 0.),
    ];
    let (roads, finishes) = draw(&lots, &[], &[(0, 2)]);
    // Grass between temple and library, tree behind library, and the two
    // touching walls. No paving or extra road tiles in any of these places.
    for tile in [(-3, 0), (0, 2), (1, 0), (2, 0)] {
        assert!(!roads.is_road(tile.0, tile.1));
        assert!(!finishes.contains_key(&tile));
    }
    for x in -2..=5 {
        assert_eq!(finishes[&(x, -2)], Finish::Court);
    }
    assert!(roads
        .tiles()
        .all(|t| finishes.get(&t) == Some(&Finish::Court)));
}

#[test]
fn rural_buildings_keep_their_lane_and_worn_sides() {
    for kind in [Farm, LumberCamp, Mine, OilWell] {
        let (roads, finishes) = draw(&[lot(1, kind, 0., 0.)], &[], &[]);
        assert_eq!(finishes, Streets::from([((0, -2), Finish::Lane)]));
        assert!(roads.is_road(0, 2));
    }
}

#[test]
fn the_destination_decides_the_entire_approach() {
    let civic = [Temple, Library, Market, Stable, Granary, GreatPyramid];
    let rural = [Farm, LumberCamp, Mine, OilWell];
    for kind in civic.into_iter().chain(rural) {
        let (roads, finishes) = draw(
            &[lot(1, TownCenter, 0., 0.), lot(2, kind, 17., 0.)],
            &[],
            &[],
        );
        let expected = if civic.contains(&kind) {
            Finish::Street
        } else {
            Finish::Lane
        };
        // Between the two rings, even far from either building.
        for x in 4..15 {
            let tile = roads.tiles().find(|&(tx, _)| tx == x).unwrap();
            assert_eq!(finishes.get(&tile), Some(&expected), "{kind:?} at {tile:?}");
        }
    }
}

#[test]
fn the_paved_route_wins_on_shared_tiles_regardless_of_build_order() {
    // The two destinations share a single straight approach at z = 3.
    for (first, second) in [(Temple, Farm), (Farm, Temple)] {
        let (_, finishes) = draw(
            &[
                lot(1, TownCenter, 0., 0.),
                lot(2, first, 15., 5.),
                lot(3, second, 15., 1.),
            ],
            &[],
            &[],
        );
        for x in 3..=13 {
            assert_eq!(finishes[&(x, 3)], Finish::Street);
        }
    }
}

#[test]
fn trade_between_cities_is_a_country_lane() {
    let (roads, finishes) = draw(
        &[lot(1, TownCenter, -18., 0.), lot(2, TownCenter, 18., 0.)],
        &[(1, 2)],
        &[],
    );
    assert!(roads.tiles().any(|(x, _)| x == 0));
    for tile in roads.tiles().filter(|(x, _)| x.abs() < 15) {
        assert_eq!(finishes[&tile], Finish::Lane);
    }
}

#[test]
fn walls_and_construction_sites_have_no_frontage() {
    let mut unfinished = lot(1, Library, 9., 2.);
    unfinished.0.finished = false;
    let (roads, finishes) = draw(
        &[unfinished, lot(2, Wall, 2., 1.), lot(3, Gate, 2., 2.)],
        &[],
        &[],
    );
    assert!(roads.is_empty());
    assert!(finishes.is_empty());
}

#[test]
fn the_approach_uses_the_gate_and_avoids_a_tree_at_a_half_tile_site() {
    let mut lots = vec![
        lot(1, TownCenter, 0., 0.),
        lot(2, Library, 14.5, 0.5),
        lot(3, Temple, -14., 0.),
    ];
    for z in -6..=6 {
        lots.push(lot(
            (z + 10) as u64,
            if z == 0 { Gate } else { Wall },
            7.,
            z as f32,
        ));
    }
    let (roads, finishes) = draw(&lots, &[], &[(15, -2)]);
    assert_eq!(finishes[&(7, 0)], Finish::Street);
    assert!(!roads.is_road(15, -2));
    // Trace actual links from the gate. A court behind a blocked corner
    // must be accessible along pavement, even when its doorway moves.
    let mut stack: Vec<Tile> = vec![(7, 0)];
    let mut seen = std::collections::BTreeSet::new();
    while let Some((x, z)) = stack.pop() {
        if !seen.insert((x, z)) {
            continue;
        }
        for (a, b) in [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)] {
            if roads.joined(x.min(a), z.min(b), x != a)
                && matches!(finishes.get(&(a, b)), Some(Finish::Court | Finish::Street))
            {
                stack.push((a, b));
            }
        }
    }
    assert!(seen.iter().any(|t| t.0 <= -12));
    assert!(seen
        .iter()
        .any(|tile| tile.0 >= 12 && finishes[tile] == Finish::Court));
}

#[test]
fn finished_player_orders_repaint_the_approaches_without_changing_sim_roads() {
    use crate::session::{MatchInfo, DEFAULT_TICK_RATE};
    use shared::{tile_grid_step, Biome, GameCommand, SkirmishSetup, StampedCommand};
    let setup = SkirmishSetup {
        map: MapKind::Open,
        // Starting stone covers the library without a mine.
        rulers: vec![Some(shared::Ruler {
            empire: shared::EmpireId::new("romans"),
            leader: shared::LeaderId::new("augustus"),
        })],
        ..Default::default()
    };
    // The single-player Open starts sit in three different biomes.
    for (seed, biome) in [
        (1, Biome::Desert),
        (2, Biome::Winter),
        (3, Biome::Temperate),
    ] {
        let (mut game, base) = sim::SimRuntime::start_skirmish(DEFAULT_TICK_RATE, seed, &setup);
        let mut info = MatchInfo::new(seed, &setup, (game.nodes().to_vec(), game.rares().to_vec()));
        let (x, z) = (base.start.0.round() as i32, base.start.1.round() as i32);
        let order = |i: usize, building_type, dx| {
            StampedCommand::new(
                1,
                base.player,
                i as u64 + 1,
                GameCommand::Build {
                    builders: vec![base.citizens[i]],
                    building_type,
                    grid_x: tile_grid_step(x + dx),
                    grid_z: tile_grid_step(z),
                },
            )
        };
        game.enqueue_commands(vec![order(0, Library, 9), order(1, Farm, -9)]);
        game.step();
        info.observe(game.get_snapshot().unwrap());
        assert!(!info
            .streets
            .values()
            .any(|t| matches!(t, Finish::Street | Finish::Lane)));
        for _ in 0..800 {
            game.step();
        }
        info.observe(game.get_snapshot().unwrap());
        assert_eq!(info.map().biome_at(base.start.0, base.start.1), biome);
        assert!(
            info.streets.values().any(|t| *t == Finish::Street),
            "missing library, seed {seed}"
        );
        assert!(
            info.streets.values().any(|t| *t == Finish::Lane),
            "missing farm, seed {seed}"
        );
        // The sim consumes this snapshot's roads on the following tick.
        game.step();
        assert_eq!(info.roads(), game.roads());
    }
}
