//! Corner-touching wall rings: rivals stay out; owners use their gates.

use super::combat::{entity, order, RIVAL};
use super::economy::{rich_runtime, spawn_citizen, step, ME};
use super::spawn_unit_at;
use crate::systems::{cell_centre, cell_free, cell_of, find_path, Cell, Obstacles, Roads, Walker};
use crate::*;
use shared::*;

const RING_RADIUS: i32 = 6;

fn snapshot_tile(entity: &EntitySnapshot) -> (i32, i32) {
    (
        entity.position[0].round() as i32,
        entity.position[2].round() as i32,
    )
}

fn manhattan(cx: i32, cz: i32, x: i32, z: i32) -> u32 {
    (x - cx).unsigned_abs() + (z - cz).unsigned_abs()
}

fn tile_is_inside(cx: i32, cz: i32, x: i32, z: i32, radius: i32) -> bool {
    manhattan(cx, cz, x, z) < radius as u32
}

fn cell_is_inside(cell: Cell, cx: i32, cz: i32, radius: i32) -> bool {
    let (x, z) = cell_centre(cell);
    tile_is_inside(cx, cz, x.round() as i32, z.round() as i32, radius)
}

fn position_is_inside(cx: i32, cz: i32, x: f32, z: f32, radius: i32) -> bool {
    tile_is_inside(cx, cz, x.round() as i32, z.round() as i32, radius)
}

fn diamond_band(cx: i32, cz: i32, arm: i32, sum: i32) -> Vec<(i32, i32)> {
    let mut tiles = Vec::new();
    for dx in -arm..=arm {
        let leg = sum - dx.abs();
        if leg < 0 {
            continue;
        }
        tiles.push((cx + dx, cz + leg));
        if leg != 0 {
            tiles.push((cx + dx, cz - leg));
        }
    }
    tiles.sort_unstable();
    tiles.dedup();
    tiles
}

fn corner_touch_tiles(cx: i32, cz: i32, radius: i32) -> Vec<(i32, i32)> {
    diamond_band(cx, cz, radius, radius)
}

fn stair_step_tiles(cx: i32, cz: i32, radius: i32) -> Vec<(i32, i32)> {
    let mut out = diamond_band(cx, cz, radius, radius);
    out.extend(diamond_band(cx, cz, radius - 1, radius - 1));
    out.sort_unstable();
    out.dedup();
    out
}

fn node_on_tile(runtime: &SimRuntime, x: i32, z: i32) -> bool {
    runtime.nodes().iter().any(|node| {
        (
            node.position[0].round() as i32,
            node.position[2].round() as i32,
        ) == (x, z)
    })
}

fn clear_ring_site(runtime: &SimRuntime, cx: i32, cz: i32, radius: i32) -> Result<(), String> {
    let reach = radius + 10;
    for x in (cx - reach)..=(cx + reach) {
        for z in (cz - reach)..=(cz + reach) {
            let m = manhattan(cx, cz, x, z);
            if m > reach as u32 {
                continue;
            }
            if !runtime.map().is_land(x as f32, z as f32) {
                return Err(format!("water at ({x},{z})"));
            }
            if m <= (radius + 10) as u32 && node_on_tile(runtime, x, z) {
                return Err(format!("node at ({x},{z})"));
            }
        }
    }
    for entity in &runtime.get_snapshot().unwrap().entities {
        let (tx, tz) = snapshot_tile(entity);
        if manhattan(cx, cz, tx, tz) <= (radius + 10) as u32 {
            return Err(format!("building at ({tx},{tz})"));
        }
    }
    Ok(())
}

fn pick_clear_ring_site(runtime: &SimRuntime, radius: i32) -> (i32, i32) {
    let half = runtime.map().half() - radius - 15;
    for cx in (-half..=half).step_by(7) {
        for cz in (-half..=half).step_by(7) {
            if clear_ring_site(runtime, cx, cz, radius).is_ok() {
                return (cx, cz);
            }
        }
    }
    panic!("no clear ring site on this map");
}

fn lay_ring(
    runtime: &mut SimRuntime,
    tiles: &[(i32, i32)],
    gate_tile: Option<(i32, i32)>,
) -> Vec<EntityId> {
    let wall_def = runtime
        .building_def(BuildingType::Wall)
        .expect("walls")
        .clone();
    let gate_def = runtime
        .building_def(BuildingType::Gate)
        .expect("gates")
        .clone();
    let mut ids = Vec::new();
    for &(x, z) in tiles {
        let def = if gate_tile == Some((x, z)) {
            &gate_def
        } else {
            &wall_def
        };
        ids.push(super::spawn_finished(
            runtime,
            def,
            ME,
            (x as f32, z as f32),
        ));
    }
    step(runtime, 1);
    ids
}

fn ring_site_runtime() -> (SimRuntime, i32, i32) {
    let (runtime, _) = rich_runtime(12_345);
    let (cx, cz) = pick_clear_ring_site(&runtime, RING_RADIUS);
    clear_ring_site(&runtime, cx, cz, RING_RADIUS).expect("chosen site");
    (runtime, cx, cz)
}

fn in_cell(cx: i32, cz: i32) -> Cell {
    cell_of(cx as f32, cz as f32)
}

fn out_cell(cx: i32, cz: i32, radius: i32) -> Cell {
    cell_of((cx + radius + 8) as f32, cz as f32)
}

fn way_out_of_diamond(
    map: &GameMap,
    obstacles: &Obstacles,
    cx: i32,
    cz: i32,
    radius: i32,
) -> Option<Vec<Cell>> {
    let walker = Walker::default().of(RIVAL);
    let free = |cell: Cell| cell_free(map, obstacles, &walker, cell);
    let start = (0..40)
        .map(|d| cell_of(cx as f32 + d as f32 * 0.05, cz as f32 + d as f32 * 0.03))
        .find(|&cell| {
            let (x, z) = cell_centre(cell);
            free(cell) && tile_is_inside(cx, cz, x.round() as i32, z.round() as i32, radius)
        })?;
    let outside = |cell: Cell| {
        let (x, z) = cell_centre(cell);
        manhattan(cx, cz, x.round() as i32, z.round() as i32) > (radius + 4) as u32
    };
    let mut came = std::collections::HashMap::new();
    let mut queue = std::collections::VecDeque::from([start]);
    came.insert(start, start);
    while let Some(cell) = queue.pop_front() {
        if outside(cell) {
            let mut way = vec![cell];
            while way.last() != Some(&start) {
                way.push(came[way.last().unwrap()]);
            }
            way.reverse();
            return Some(way);
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let next = (cell.0 + dx, cell.1 + dz);
            if !came.contains_key(&next) && free(next) {
                came.insert(next, cell);
                queue.push_back(next);
            }
        }
    }
    None
}

fn path_cells(path: &[Cell]) -> String {
    path.iter()
        .map(|c| {
            let (x, z) = cell_centre(*c);
            format!("({:.1},{:.1})", x, z)
        })
        .collect::<Vec<_>>()
        .join(" -> ")
}

fn assert_rival_path_stays_out(
    map: &GameMap,
    obstacles: &Obstacles,
    roads: &Roads,
    cx: i32,
    cz: i32,
    radius: i32,
    label: &str,
) {
    let rival = Walker::default().of(RIVAL);
    let start = out_cell(cx, cz, radius);
    let goal = in_cell(cx, cz);
    let path = find_path(map, obstacles, roads, &rival, start, goal)
        .unwrap_or_else(|| panic!("{label}: no path toward centre"));
    assert_ne!(
        path.last(),
        Some(&goal),
        "{label}: path reached IN: {}",
        path_cells(&path)
    );
    assert!(
        path.iter().all(|c| !cell_is_inside(*c, cx, cz, radius)),
        "{label}: path entered the ring: {}",
        path_cells(&path)
    );
}

fn assert_owner_path_reaches_in(
    map: &GameMap,
    obstacles: &Obstacles,
    roads: &Roads,
    cx: i32,
    cz: i32,
    radius: i32,
) {
    let owner = Walker::default().of(ME);
    let start = out_cell(cx, cz, radius);
    let goal = in_cell(cx, cz);
    let path = find_path(map, obstacles, roads, &owner, start, goal)
        .unwrap_or_else(|| panic!("owner: no path toward centre"));
    assert_eq!(
        path.last(),
        Some(&goal),
        "owner path stopped short: {}",
        path_cells(&path)
    );
}

fn assert_ring_intact(runtime: &SimRuntime, ids: &[EntityId]) {
    for id in ids {
        let e = entity(runtime, *id).unwrap_or_else(|| panic!("piece {id:?} gone"));
        let Some((hp, max)) = e.health else {
            panic!("piece {id:?} has no health");
        };
        assert_eq!(hp, max, "piece {:?} damaged ({hp}/{max})", e.entity_type);
    }
}

#[test]
fn a_corner_touching_ring_keeps_a_rival_out() {
    let (mut runtime, cx, cz) = ring_site_runtime();
    let corner = corner_touch_tiles(cx, cz, RING_RADIUS);
    lay_ring(&mut runtime, &corner, None);
    let map = runtime.map().clone();
    let world = runtime.world_mut();
    let obstacles = world.resource::<Obstacles>();
    assert!(
        way_out_of_diamond(&map, obstacles, cx, cz, RING_RADIUS).is_none(),
        "corner: grid flood from centre escaped"
    );
    let roads = world.resource::<Roads>();
    assert_rival_path_stays_out(&map, obstacles, roads, cx, cz, RING_RADIUS, "corner ring");

    let (mut runtime2, cx2, cz2) = ring_site_runtime();
    let stair = stair_step_tiles(cx2, cz2, RING_RADIUS);
    lay_ring(&mut runtime2, &stair, None);
    let map2 = runtime2.map().clone();
    let world2 = runtime2.world_mut();
    let obstacles2 = world2.resource::<Obstacles>();
    assert!(
        way_out_of_diamond(&map2, obstacles2, cx2, cz2, RING_RADIUS).is_none(),
        "stair: centre flood escaped"
    );
    let roads2 = world2.resource::<Roads>();
    assert_rival_path_stays_out(
        &map2,
        obstacles2,
        roads2,
        cx2,
        cz2,
        RING_RADIUS,
        "stair-step control",
    );
}

#[test]
fn only_its_owner_gets_through_a_gate_on_a_diagonal() {
    let (mut runtime, cx, cz) = ring_site_runtime();
    let tiles = corner_touch_tiles(cx, cz, RING_RADIUS);
    let gate = (cx + 3, cz + 3);
    assert!(tiles.contains(&gate), "gate not on corner ring");
    lay_ring(&mut runtime, &tiles, Some(gate));
    let map = runtime.map().clone();
    let world = runtime.world_mut();
    let obstacles = world.resource::<Obstacles>();
    let roads = world.resource::<Roads>();
    assert_owner_path_reaches_in(&map, obstacles, roads, cx, cz, RING_RADIUS);
    assert_rival_path_stays_out(
        &map,
        obstacles,
        roads,
        cx,
        cz,
        RING_RADIUS,
        "gate on diagonal",
    );
}

#[test]
fn a_rival_ordered_through_a_corner_stays_out() {
    let (mut runtime, cx, cz) = ring_site_runtime();
    let tiles = corner_touch_tiles(cx, cz, RING_RADIUS);
    let piece_ids = lay_ring(&mut runtime, &tiles, None);
    let rival = spawn_citizen(&mut runtime, RIVAL, (cx as f32 + 6.5, cz as f32 + 5.5));
    assert!(!position_is_inside(
        cx,
        cz,
        cx as f32 + 6.5,
        cz as f32 + 5.5,
        RING_RADIUS
    ));
    step(&mut runtime, 1);
    let target = (cx as f32 + 1.5, cz as f32 + 0.5);
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Move {
            entities: vec![rival],
            target_x: target.0,
            target_z: target.1,
            facing: None,
        },
    );
    step(&mut runtime, 20 * 180);
    let [x, _, z] = entity(&runtime, rival).expect("rival alive").position;
    assert!(
        !position_is_inside(cx, cz, x, z, RING_RADIUS),
        "rival slipped in at ({x},{z})"
    );
    let dx = target.0 - x;
    let dz = target.1 - z;
    let dist = (dx * dx + dz * dz).sqrt();
    assert!(
        dist < 5.0,
        "rival did not walk up to the wall (dist {dist:.2} to target)"
    );
    assert_ring_intact(&runtime, &piece_ids);
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Move {
            entities: vec![rival],
            target_x: cx as f32,
            target_z: cz as f32,
            facing: None,
        },
    );
    step(&mut runtime, 20 * 180);
    let [x, _, z] = entity(&runtime, rival).expect("rival alive").position;
    assert!(
        !position_is_inside(cx, cz, x, z, RING_RADIUS),
        "rival reached centre at ({x},{z})"
    );
    assert_ring_intact(&runtime, &piece_ids);
}

#[test]
fn an_owner_with_a_gate_on_a_diagonal_reaches_the_centre() {
    let (mut runtime, cx, cz) = ring_site_runtime();
    let tiles = corner_touch_tiles(cx, cz, RING_RADIUS);
    let gate = (cx + 3, cz + 3);
    lay_ring(&mut runtime, &tiles, Some(gate));
    let friend = spawn_unit_at(
        &mut runtime,
        UnitType::Infantry,
        ME,
        (cx as f32 + 6.5, cz as f32 + 5.5),
    );
    step(&mut runtime, 1);
    order(
        &mut runtime,
        ME,
        GameCommand::Move {
            entities: vec![friend],
            target_x: cx as f32,
            target_z: cz as f32,
            facing: None,
        },
    );
    step(&mut runtime, 20 * 180);
    let [x, _, z] = entity(&runtime, friend).expect("friendly alive").position;
    assert!(
        position_is_inside(cx, cz, x, z, RING_RADIUS),
        "owner's unit stuck outside at ({x},{z})"
    );
}

fn runtime_occupants(runtime: &SimRuntime) -> Vec<Occupant> {
    let mut occupants: Vec<Occupant> = runtime
        .get_snapshot()
        .map(|snap| {
            snap.entities
                .iter()
                .filter_map(|e| {
                    let EntityType::Building(b) = e.entity_type else {
                        return None;
                    };
                    let size = runtime.building_def(b)?.footprint;
                    Some(Occupant {
                        x: e.position[0],
                        z: e.position[2],
                        size,
                        kind: OccupantKind::Building(b),
                        owner: e.owner,
                        claimed: false,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    for n in runtime.nodes() {
        occupants.push(Occupant {
            x: n.position[0],
            z: n.position[2],
            size: n.resource.footprint(),
            kind: OccupantKind::Resource(n.resource),
            owner: None,
            claimed: false,
        });
    }
    for site in runtime.rares() {
        occupants.push(Occupant {
            x: site.position[0],
            z: site.position[2],
            size: SITE_SIZE,
            kind: OccupantKind::Rare,
            owner: None,
            claimed: false,
        });
    }
    occupants
}

/// Wall a real starting territory's entire border in stretches within
/// `MAX_WALL_TILES`, later stretches seeing earlier pieces as solid ground.
/// Handles both closed inland borders and coast-broken borders.
fn plan_territory_border(
    runtime: &SimRuntime,
    player: PlayerId,
    tc: (f32, f32),
    smooth: bool,
) -> (Vec<walls::WallPiece>, Vec<(i32, i32)>) {
    let map = runtime.map();
    let territory = runtime.territory();
    let base_occupants = runtime_occupants(runtime);
    let initial_ground = walls::TileGround::new(&base_occupants);
    let reach = BORDER_RADIUS as i32 + 6;
    let (cx, cz) = (tc.0.round() as i32, tc.1.round() as i32);
    let mut border_tiles = std::collections::BTreeSet::new();
    for z in (cz - reach)..=(cz + reach) {
        for x in (cx - reach)..=(cx + reach) {
            if walls::on_border(map, territory, player, x, z) {
                border_tiles.insert((x, z));
            }
        }
    }

    // Group border tiles into 4-connected components (closed ring or coast-to-coast arcs).
    let mut unvisited = border_tiles.clone();
    let mut stretches: Vec<((i32, i32), (i32, i32))> = Vec::new();
    while let Some(&seed) = unvisited.iter().next() {
        let mut comp = Vec::new();
        let mut queue = std::collections::VecDeque::from([seed]);
        unvisited.remove(&seed);
        while let Some(t) = queue.pop_front() {
            comp.push(t);
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let n = (t.0 + dx, t.1 + dz);
                if unvisited.remove(&n) {
                    queue.push_back(n);
                }
            }
        }
        if comp.len() < 4 {
            continue;
        }
        let angle = |t: (i32, i32)| (t.1 as f32 - tc.1).atan2(t.0 as f32 - tc.0);
        comp.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
        // Largest angular gap between consecutive border tiles.
        let m = comp.len();
        let (gap_idx, max_gap) = (0..m)
            .map(|i| {
                let a = angle(comp[i]);
                let b = angle(comp[(i + 1) % m]);
                let mut d = b - a;
                if d < 0.0 {
                    d += std::f32::consts::TAU;
                }
                (i, d)
            })
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .unwrap();
        let is_open_arc = max_gap > 0.25;
        let ordered: Vec<(i32, i32)> = if is_open_arc {
            ((gap_idx + 1)..m)
                .chain(0..=gap_idx)
                .map(|i| comp[i])
                .filter(|&(x, z)| initial_ground.at(x, z) == walls::WallGround::Open)
                .collect()
        } else {
            comp.into_iter()
                .filter(|&(x, z)| initial_ground.at(x, z) == walls::WallGround::Open)
                .collect()
        };
        if ordered.len() < 2 {
            continue;
        }
        if is_open_arc {
            let parts = (ordered.len() / 50).max(1);
            for p in 0..parts {
                let a = ordered[p * (ordered.len() - 1) / parts];
                let b = ordered[(p + 1) * (ordered.len() - 1) / parts];
                if a != b {
                    stretches.push((a, b));
                }
            }
        } else {
            let parts = 4;
            let anchors: Vec<(i32, i32)> = (0..parts)
                .map(|p| ordered[(p * ordered.len() / parts) % ordered.len()])
                .collect();
            for p in 0..parts {
                stretches.push((anchors[p], anchors[(p + 1) % parts]));
            }
        }
    }

    let mut plain_occupants = base_occupants.clone();
    let mut plain_gates = std::collections::HashSet::new();
    for &(from, to) in &stretches {
        let g = walls::TileGround::new(&plain_occupants);
        if let Some(plan) = walls::wall_plan(map, territory, player, from, to, &g, |_, _| false) {
            for p in plan {
                if p.gate {
                    plain_gates.insert(p.tile);
                }
                plain_occupants.push(Occupant {
                    x: p.tile.0 as f32,
                    z: p.tile.1 as f32,
                    size: 1,
                    kind: OccupantKind::Building(if p.gate {
                        BuildingType::Gate
                    } else {
                        BuildingType::Wall
                    }),
                    owner: Some(player),
                    claimed: false,
                });
            }
        }
    }

    let mut occupants = base_occupants;
    let mut pieces = Vec::new();
    for &(from, to) in &stretches {
        let g = walls::TileGround::new(&occupants);
        let plan = if smooth {
            walls::wall_plan_smoothed(map, territory, player, from, to, &g, |_, _| false)
        } else {
            walls::wall_plan(map, territory, player, from, to, &g, |_, _| false)
        };
        if let Some(plan) = plan {
            for p in plan {
                occupants.push(Occupant {
                    x: p.tile.0 as f32,
                    z: p.tile.1 as f32,
                    size: 1,
                    kind: OccupantKind::Building(if p.gate {
                        BuildingType::Gate
                    } else {
                        BuildingType::Wall
                    }),
                    owner: Some(player),
                    claimed: false,
                });
                pieces.push(p);
            }
        }
    }

    let added_diag_gates = pieces
        .iter()
        .filter(|p| p.gate && !plain_gates.contains(&p.tile))
        .map(|p| p.tile)
        .collect();
    (pieces, added_diag_gates)
}

#[test]
fn smoothed_real_start_border_blocks_rival_and_lets_owner_out() {
    // Real single-player Open skirmish start (real trees, peaks, resources, TC).
    let mut setup = SkirmishSetup::against_ai(1, AiDifficulty::Peaceful);
    setup.map = MapKind::Open;
    let (mut runtime, layout) = SimRuntime::start_skirmish(20, 12_345, &setup);
    step(&mut runtime, 1);
    let tc = layout.start;

    let (plain, _) = plan_territory_border(&runtime, ME, tc, false);
    let (pieces, added_gates) = plan_territory_border(&runtime, ME, tc, true);
    eprintln!(
        "real start (Open, seed=12345): tc={tc:?}, plain={} ({} gates), smoothed={} ({} gates, {} added diag gates)",
        plain.len(),
        plain.iter().filter(|p| p.gate).count(),
        pieces.len(),
        pieces.iter().filter(|p| p.gate).count(),
        added_gates.len(),
    );
    assert!(pieces.len() < plain.len());

    // Lay every planned piece as a finished wall or gate.
    let wall_def = runtime.building_def(BuildingType::Wall).unwrap().clone();
    let gate_def = runtime.building_def(BuildingType::Gate).unwrap().clone();
    let mut ids = Vec::with_capacity(pieces.len());
    for piece in &pieces {
        let def = if piece.gate { &gate_def } else { &wall_def };
        ids.push(super::spawn_finished(
            &mut runtime,
            def,
            ME,
            (piece.tile.0 as f32, piece.tile.1 as f32),
        ));
    }
    step(&mut runtime, 1);

    // Pick a gate on the smoothed border (preferring an added diagonal gate if present).
    let chosen_gate = added_gates.first().copied().unwrap_or_else(|| {
        pieces
            .iter()
            .find(|p| p.gate)
            .expect("at least one gate")
            .tile
    });
    let dir_x = (chosen_gate.0 as f32 - tc.0).signum();
    let dir_z = (chosen_gate.1 as f32 - tc.1).signum();
    let outside = (4..14)
        .map(|d| {
            (
                chosen_gate.0 as f32 + dir_x * d as f32,
                chosen_gate.1 as f32 + dir_z * d as f32,
            )
        })
        .find(|&(ox, oz)| {
            let map = runtime.map();
            let terr = runtime.territory();
            terr.owner(ox.round() as i32, oz.round() as i32) != Some(ME)
                && map.is_land(ox, oz)
                && !node_on_tile(&runtime, ox.round() as i32, oz.round() as i32)
        })
        .expect("clear outside tile");

    // Rival ordered from outside to the town centre stays out and damages nothing.
    let rival = spawn_citizen(&mut runtime, RIVAL, outside);
    step(&mut runtime, 1);
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Move {
            entities: vec![rival],
            target_x: tc.0,
            target_z: tc.1,
            facing: None,
        },
    );
    step(&mut runtime, 20 * 180);
    let [rx, _, rz] = entity(&runtime, rival).expect("rival alive").position;
    assert_ne!(
        runtime
            .territory()
            .owner(rx.round() as i32, rz.round() as i32),
        Some(ME),
        "rival entered player 1 territory at ({rx:.1}, {rz:.1})"
    );
    assert_ring_intact(&runtime, &ids);

    // Owner walks out of the walled real start through the gate.
    let inside = (2..8)
        .map(|d| {
            (
                chosen_gate.0 as f32 - dir_x * d as f32,
                chosen_gate.1 as f32 - dir_z * d as f32,
            )
        })
        .find(|&(ix, iz)| {
            runtime
                .territory()
                .owner(ix.round() as i32, iz.round() as i32)
                == Some(ME)
                && runtime.map().is_land(ix, iz)
                && !node_on_tile(&runtime, ix.round() as i32, iz.round() as i32)
        })
        .expect("clear inside tile");
    let owner_unit = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, inside);
    step(&mut runtime, 1);
    order(
        &mut runtime,
        ME,
        GameCommand::Move {
            entities: vec![owner_unit],
            target_x: outside.0,
            target_z: outside.1,
            facing: None,
        },
    );
    step(&mut runtime, 20 * 120);
    let [ux, _, uz] = entity(&runtime, owner_unit).expect("owner alive").position;
    assert_ne!(
        runtime
            .territory()
            .owner(ux.round() as i32, uz.round() as i32),
        Some(ME),
        "owner unit did not exit territory (at ({ux:.1}, {uz:.1}))"
    );
}

#[test]
fn owner_walks_out_through_an_added_face_on_diagonal_gate_on_real_ground() {
    // On a real start map with a rival Town Center across a NE diagonal seam,
    // the Voronoi border is a long face-on (+x, -z) diagonal where
    // wall_plan_smoothed adds a face-on diagonal gate via B1..B4.
    let mut setup = SkirmishSetup::against_ai(1, AiDifficulty::Peaceful);
    setup.map = MapKind::Open;
    let (mut runtime, layout) = SimRuntime::start_skirmish(20, 12_345, &setup);
    step(&mut runtime, 1);
    let tc = layout.start;
    let tc_def = runtime
        .building_def(BuildingType::TownCenter)
        .unwrap()
        .clone();
    super::spawn_finished(&mut runtime, &tc_def, RIVAL, (tc.0 + 26.0, tc.1 + 26.0));
    step(&mut runtime, 2);

    let (pieces, added_gates) = plan_territory_border(&runtime, ME, tc, true);
    assert!(
        !added_gates.is_empty(),
        "expected an added face-on diagonal gate along the rival border seam"
    );
    let diag_gate = added_gates[0];
    eprintln!(
        "real start + rival seam: pieces={}, total_gates={}, added_diag_gates={added_gates:?}",
        pieces.len(),
        pieces.iter().filter(|p| p.gate).count()
    );

    let wall_def = runtime.building_def(BuildingType::Wall).unwrap().clone();
    let gate_def = runtime.building_def(BuildingType::Gate).unwrap().clone();
    let mut ids = Vec::with_capacity(pieces.len());
    for piece in &pieces {
        let def = if piece.gate { &gate_def } else { &wall_def };
        ids.push(super::spawn_finished(
            &mut runtime,
            def,
            ME,
            (piece.tile.0 as f32, piece.tile.1 as f32),
        ));
    }
    step(&mut runtime, 1);

    let outside = (diag_gate.0 as f32 + 2.5, diag_gate.1 as f32 + 2.5);
    let inside = (diag_gate.0 as f32 - 3.0, diag_gate.1 as f32 - 3.0);

    // Rival ordered from outside to the town centre stays out and damages nothing.
    let rival = spawn_citizen(&mut runtime, RIVAL, outside);
    step(&mut runtime, 1);
    order(
        &mut runtime,
        RIVAL,
        GameCommand::Move {
            entities: vec![rival],
            target_x: tc.0,
            target_z: tc.1,
            facing: None,
        },
    );
    step(&mut runtime, 20 * 180);
    let [rx, _, rz] = entity(&runtime, rival).expect("rival alive").position;
    assert_ne!(
        runtime
            .territory()
            .owner(rx.round() as i32, rz.round() as i32),
        Some(ME),
        "rival entered player 1 territory at ({rx:.1}, {rz:.1})"
    );
    assert_ring_intact(&runtime, &ids);

    // Owner walks out directly through the added face-on diagonal gate.
    let owner_unit = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, inside);
    step(&mut runtime, 1);
    order(
        &mut runtime,
        ME,
        GameCommand::Move {
            entities: vec![owner_unit],
            target_x: outside.0,
            target_z: outside.1,
            facing: None,
        },
    );
    let mut crossed_diag_gate = false;
    let mut exited = false;
    for _ in 0..(20 * 120) {
        step(&mut runtime, 1);
        let [ux, _, uz] = entity(&runtime, owner_unit).expect("owner alive").position;
        if (ux - diag_gate.0 as f32).abs() < 1.3 && (uz - diag_gate.1 as f32).abs() < 1.3 {
            crossed_diag_gate = true;
        }
        if crossed_diag_gate
            && runtime
                .territory()
                .owner(ux.round() as i32, uz.round() as i32)
                != Some(ME)
        {
            exited = true;
            break;
        }
    }
    assert!(
        crossed_diag_gate && exited,
        "owner unit did not exit through added diagonal gate {diag_gate:?} (crossed={crossed_diag_gate}, exited={exited})"
    );
}
