//! Walls: laid along a player's border with gates in them, built a piece
//! after another, and shut to everyone but their owner.

use super::combat::{entity, hp, order, until, RIVAL};
use super::economy::{me, rich_runtime, spawn_citizen, step, ME};
use crate::systems::{cell_centre, cell_free, cell_of, Cell, Obstacles, Walker};
use crate::*;
use shared::*;

/// Every piece of wall and gate in the latest snapshot, by owner.
fn pieces(runtime: &SimRuntime, owner: PlayerId) -> Vec<EntitySnapshot> {
    runtime
        .get_snapshot()
        .unwrap()
        .entities
        .iter()
        .filter(|e| e.owner == Some(owner))
        .filter(|e| matches!(e.entity_type, EntityType::Building(b) if b.is_wall()))
        .cloned()
        .collect()
}

fn tile_of(entity: &EntitySnapshot) -> (i32, i32) {
    (
        entity.position[0].round() as i32,
        entity.position[2].round() as i32,
    )
}

/// A rich player 1 in the Classical Age, and their citizens.
fn walled_town() -> (SimRuntime, Vec<EntityId>) {
    let (mut runtime, layout) = rich_runtime(12345);
    order(
        &mut runtime,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    (runtime, layout.citizens)
}

/// Two ends a quarter of the way round player 1's border, as tiles.
fn quarter_round(runtime: &SimRuntime) -> ([i32; 2], [i32; 2]) {
    let (sx, sz) = runtime.map().starts()[0];
    let reach = BORDER_RADIUS;
    let end = |dx: f32, dz: f32| {
        let (x, z) = (sx + dx * reach, sz + dz * reach);
        let tile = walls::snap_to_border(runtime.map(), runtime.territory(), ME, x, z)
            .expect("the border there");
        [tile.0, tile.1]
    };
    (end(0.0, 1.0), end(1.0, 0.0))
}

#[test]
fn a_wall_follows_the_border_with_gates_and_is_built_piece_by_piece() {
    let (mut runtime, citizens) = walled_town();
    let (from, to) = quarter_round(&runtime);
    let stone_before = super::economy::me(&runtime).resources.stone;
    order(
        &mut runtime,
        ME,
        GameCommand::BuildWall {
            builders: citizens.clone(),
            from,
            to,
        },
    );
    step(&mut runtime, 1);
    let laid = pieces(&runtime, ME);
    assert!(laid.len() > 10, "{}", laid.len());
    // Every piece on the border, paid for.
    for piece in &laid {
        let (x, z) = tile_of(piece);
        assert!(walls::on_border(
            runtime.map(),
            runtime.territory(),
            ME,
            x,
            z
        ));
        assert!(piece.construction.is_some());
    }
    let paid = stone_before - super::economy::me(&runtime).resources.stone;
    assert_eq!(paid, 6 * laid.len() as u32);
    // Gates among them, by themselves.
    let gates = laid
        .iter()
        .filter(|e| e.entity_type == EntityType::Building(BuildingType::Gate))
        .count();
    assert!(
        gates >= 1 && gates < laid.len() / 3,
        "{gates} of {}",
        laid.len()
    );

    // The builders go from one piece to the next.
    step(&mut runtime, 20 * 90);
    let built = pieces(&runtime, ME)
        .iter()
        .filter(|e| e.construction.is_none())
        .count();
    assert!(built >= 4, "{built}");
}

#[test]
fn a_long_beach_wall_gets_regular_gates_without_a_road() {
    // The starting island's south beach, with water on one side all the way.
    let (mut runtime, _) = rich_runtime(9_001_337);
    order(
        &mut runtime,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    order(
        &mut runtime,
        ME,
        GameCommand::BuildWall {
            builders: Vec::new(),
            from: [-20, -153],
            to: [-54, -142],
        },
    );
    let laid = pieces(&runtime, ME);
    let gates: Vec<_> = laid
        .iter()
        .filter(|piece| piece.entity_type == EntityType::Building(BuildingType::Gate))
        .map(tile_of)
        .collect();
    assert!(laid.len() >= 30);
    assert!(gates.len() >= 3, "coastal gates: {gates:?}");
    let map = runtime.map().clone();
    let obstacles = runtime.world_mut().resource::<Obstacles>();
    for (x, z) in gates {
        assert_eq!(map.terrain(x, z), Terrain::Land);
        assert!((-1..=1).any(|dx| (-1..=1).any(|dz| map.terrain(x + dx, z + dz) == Terrain::Water)));
        let centre = cell_of(x as f32, z as f32);
        assert!(cell_free(
            &map,
            obstacles,
            &Walker::default().of(ME),
            centre
        ));
        assert!(!cell_free(
            &map,
            obstacles,
            &Walker::default().of(RIVAL),
            centre
        ));
    }
}

/// The ends of a wall order are whatever the client sent. One far off the
/// map lays nothing, and the match goes on.
#[test]
fn a_wall_order_with_an_end_far_off_the_map_lays_nothing() {
    let (mut runtime, citizens) = walled_town();
    let (from, _) = quarter_round(&runtime);
    for far in [i32::MIN, i32::MIN + 1, i32::MAX] {
        for (from, to) in [
            ([far, 0], from),
            (from, [far, 0]),
            ([0, far], from),
            ([far, far], [far, far]),
        ] {
            order(
                &mut runtime,
                ME,
                GameCommand::BuildWall {
                    builders: citizens.clone(),
                    from,
                    to,
                },
            );
            step(&mut runtime, 1);
            assert!(pieces(&runtime, ME).is_empty(), "{from:?} {to:?}");
        }
    }
}

#[test]
fn walls_are_laid_only_by_the_wall_order_and_not_too_soon() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (from, to) = quarter_round(&runtime);
    // Not in the first age.
    order(
        &mut runtime,
        ME,
        GameCommand::BuildWall {
            builders: layout.citizens.clone(),
            from,
            to,
        },
    );
    step(&mut runtime, 1);
    assert!(pieces(&runtime, ME).is_empty());
    // Nor one piece at a time.
    order(
        &mut runtime,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    order(
        &mut runtime,
        ME,
        GameCommand::Build {
            builders: layout.citizens.clone(),
            building_type: BuildingType::Gate,
            grid_x: tile_grid_step(from[0]),
            grid_z: tile_grid_step(from[1]),
        },
    );
    step(&mut runtime, 1);
    assert!(pieces(&runtime, ME).is_empty());
    // Nor along someone else's border.
    order(
        &mut runtime,
        RIVAL,
        GameCommand::BuildWall {
            builders: Vec::new(),
            from,
            to,
        },
    );
    step(&mut runtime, 1);
    assert!(pieces(&runtime, RIVAL).is_empty());
}

/// A field across player 1's border is something people walk over: the
/// wall goes round its far side, a little past the border, so the field is
/// inside it, and those pieces change hands with their city.
#[test]
fn a_wall_goes_round_a_field_on_the_border_past_it_and_goes_with_its_city() {
    let (mut runtime, layout) = rich_runtime(12345);
    order(
        &mut runtime,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    // The new age's borders.
    step(&mut runtime, 2);
    let (sx, sz) = layout.start;
    let snap = |runtime: &SimRuntime, dz: f32| {
        walls::snap_to_border(
            runtime.map(),
            runtime.territory(),
            ME,
            sx + BORDER_RADIUS,
            sz + dz,
        )
        .expect("the border there")
    };
    let (from, to) = (snap(&runtime, -8.0), snap(&runtime, 8.0));
    // On the middle of the line the wall would take over open ground.
    let line = walls::wall_plan(
        runtime.map(),
        runtime.territory(),
        ME,
        from,
        to,
        &walls::TileGround::default(),
        |_, _| false,
    )
    .unwrap();
    let field = line[line.len() / 2].tile;
    let farm = runtime.building_def(BuildingType::Farm).unwrap().clone();
    super::spawn_finished(&mut runtime, &farm, ME, (field.0 as f32, field.1 as f32));
    order(
        &mut runtime,
        ME,
        GameCommand::BuildWall {
            builders: layout.citizens.clone(),
            from: [from.0, from.1],
            to: [to.0, to.1],
        },
    );
    step(&mut runtime, 1);
    let laid = pieces(&runtime, ME);
    let past: Vec<EntityId> = laid
        .iter()
        .filter(|piece| {
            let (x, z) = tile_of(piece);
            runtime.territory().owner(x, z).is_none()
        })
        .map(|piece| piece.id)
        .collect();
    assert!(
        !past.is_empty(),
        "field {field:?}: {:?}",
        laid.iter().map(tile_of).collect::<Vec<_>>()
    );
    // None on the field, and none beyond what a wall may reach.
    for piece in &laid {
        let (x, z) = tile_of(piece);
        assert!(
            (x - field.0).abs() > 1 || (z - field.1).abs() > 1,
            "({x}, {z})"
        );
        assert!(walls::may_stand(runtime.territory(), ME, x, z));
    }

    super::combat::take_the_capital(&mut runtime, std::slice::from_ref(&layout));
    step(&mut runtime, 1);
    for id in past {
        let piece = super::combat::entity(&runtime, id).expect("still standing");
        assert_eq!(piece.owner, Some(RIVAL));
    }
}

/// The last of player 1's land along each of `ways` ways out from `start`,
/// as tiles, if every one of them is on their border.
fn border_round(
    runtime: &SimRuntime,
    (sx, sz): (f32, f32),
    ways: usize,
) -> Option<Vec<(i32, i32)>> {
    (0..ways)
        .map(|k| {
            let angle = k as f32 * std::f32::consts::TAU / ways as f32;
            let (dx, dz) = (angle.cos(), angle.sin());
            let last = (0..60)
                .map(|step| {
                    let (x, z) = (sx + dx * step as f32, sz + dz * step as f32);
                    (x.round() as i32, z.round() as i32)
                })
                .filter(|&(x, z)| runtime.territory().owner(x, z) == Some(ME))
                .last()?;
            walls::on_border(runtime.map(), runtime.territory(), ME, last.0, last.1).then_some(last)
        })
        .collect()
}

/// Player 1's capital on an open map, with woods, a mountain and an oil
/// seep laid across its border (a different lot for each `seed`), then
/// walled all round: a wall from each of some twenty places round the
/// border to the next, each on open ground.
fn walled_all_round(seed: u64) -> (SimRuntime, (f32, f32)) {
    let mut runtime = SimRuntime::init_with_map(20, 1, MapKind::Open);
    let layout = runtime.bootstrap_skirmish();
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .expect("player 1")
        .resources = ResourceBundle::new(5000, 5000, 5000);
    order(
        &mut runtime,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    step(&mut runtime, 2);
    let around = border_round(&runtime, layout.start, 64).expect("land all round");
    let lots = [
        (ResourceType::Wood, 10 + seed as usize % 9),
        (ResourceType::Wood, 6 + seed as usize % 5),
        (ResourceType::Wood, 14),
        (ResourceType::Stone, 3 + seed as usize % 3),
        (ResourceType::Oil, 1),
    ];
    for (i, (resource, count)) in lots.into_iter().enumerate() {
        let (x, z) = around[(seed as usize * 7 + i * 13) % around.len()];
        // Straddling the border, a little to one side or the other.
        let nudge = (seed as usize + i) % 3;
        let centre = (x as f32 + nudge as f32 - 1.0, z as f32 + 0.5);
        crate::scenario::spawn_cluster(
            runtime.world_mut(),
            resource,
            centre,
            count,
            seed * 31 + i as u64,
        );
    }
    // Each wall's ends on open ground: one that starts on something people
    // walk over can't go round it.
    let occupants: Vec<placement::Occupant> = runtime
        .nodes()
        .iter()
        .map(|n| placement::Occupant {
            x: n.position[0],
            z: n.position[2],
            size: n.resource.footprint(),
            kind: placement::OccupantKind::Resource(n.resource),
            owner: None,
            claimed: false,
        })
        .chain(runtime.rares().iter().map(|site| placement::Occupant {
            x: site.position[0],
            z: site.position[2],
            size: SITE_SIZE,
            kind: placement::OccupantKind::Rare,
            owner: None,
            claimed: false,
        }))
        .collect();
    let ground = walls::TileGround::new(&occupants);
    let around = border_round(&runtime, layout.start, 64).expect("land all round");
    let mut ends: Vec<(i32, i32)> = around
        .into_iter()
        .filter(|&(x, z)| ground.at(x, z) == walls::WallGround::Open)
        .step_by(3)
        .collect();
    ends.dedup();
    for (k, &from) in ends.iter().enumerate() {
        let to = ends[(k + 1) % ends.len()];
        order(
            &mut runtime,
            ME,
            GameCommand::BuildWall {
                builders: Vec::new(),
                from: [from.0, from.1],
                to: [to.0, to.1],
            },
        );
    }
    step(&mut runtime, 2);
    (runtime, layout.start)
}

/// A way a rival's soldier could walk on the movement grid from inside
/// player 1's walls to well outside them (past where a wall may stand),
/// as cells, if there is one.
fn way_out(runtime: &mut SimRuntime, (sx, sz): (f32, f32)) -> Option<Vec<Cell>> {
    let map = runtime.map().clone();
    let territory = runtime.territory().clone();
    let obstacles = runtime.world_mut().resource::<Obstacles>();
    let rival = Walker::default().of(RIVAL);
    let free = |cell: Cell| cell_free(&map, obstacles, &rival, cell);
    let start = (8..40)
        .map(|d| cell_of(sx + d as f32 * 0.5, sz))
        .find(|&cell| free(cell))?;
    let outside = |cell: Cell| {
        let (x, z) = cell_centre(cell);
        let (x, z) = (x.round() as i32, z.round() as i32);
        let reach = walls::PAST_BORDER + 2;
        !(-reach..=reach)
            .any(|dz| (-reach..=reach).any(|dx| territory.owner(x + dx, z + dz) == Some(ME)))
    };
    let mut came: std::collections::HashMap<Cell, Cell> = std::collections::HashMap::new();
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
        // A diagonal step needs both cells beside it free (as a planned
        // path's does), so four ways reach as far.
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

/// Round `at`: walls (`#`), gates (`G`), trees (`T`), peaks (`M`), other
/// nodes (`o`), the way out (`*`), player 1's land (`.`), no one's (` `).
fn picture(runtime: &SimRuntime, at: (i32, i32), way: &[Cell]) -> String {
    let walls: Vec<((i32, i32), bool)> = pieces(runtime, ME)
        .iter()
        .map(|p| {
            (
                tile_of(p),
                p.entity_type == EntityType::Building(BuildingType::Gate),
            )
        })
        .collect();
    let way: Vec<(i32, i32)> = way
        .iter()
        .map(|&c| {
            let (x, z) = cell_centre(c);
            (x.round() as i32, z.round() as i32)
        })
        .collect();
    let mut lines = Vec::new();
    for z in (at.1 - 8..=at.1 + 8).rev() {
        let line: String = (at.0 - 14..=at.0 + 14)
            .map(|x| {
                if let Some((_, gate)) = walls.iter().find(|(t, _)| *t == (x, z)) {
                    return if *gate { 'G' } else { '#' };
                }
                let node = runtime.nodes().iter().find(|n| {
                    (n.position[0].round() as i32, n.position[2].round() as i32) == (x, z)
                });
                match node.map(|n| n.resource) {
                    Some(ResourceType::Wood) => 'T',
                    Some(ResourceType::Stone) => 'M',
                    Some(_) => 'o',
                    None if way.contains(&(x, z)) => '*',
                    None if runtime.territory().owner(x, z) == Some(ME) => '.',
                    None => ' ',
                }
            })
            .collect();
        lines.push(format!("|{line}|"));
    }
    lines.join("\n")
}

/// Trees stop a walker only round their trunks: a wall across a wood goes
/// between them, and on one where two stand far enough apart to walk
/// between. Round a mountain and an oil seep too, it leaves no way in.
#[test]
fn a_city_walled_all_round_lets_no_rival_in_through_woods_or_mountains() {
    for seed in 1..=12 {
        let (mut runtime, start) = walled_all_round(seed);
        let Some(way) = way_out(&mut runtime, start) else {
            continue;
        };
        // Where it crosses the border.
        let crossing = way
            .iter()
            .map(|&c| {
                let (x, z) = cell_centre(c);
                (x.round() as i32, z.round() as i32)
            })
            .find(|&(x, z)| walls::on_border(runtime.map(), runtime.territory(), ME, x, z))
            .unwrap_or((0, 0));
        panic!(
            "seed {seed}: a way out at {crossing:?}\n{}",
            picture(&runtime, crossing, &way)
        );
    }
}

/// A finished gate of player 1's at `at`, laid directly.
fn finished_gate(runtime: &mut SimRuntime, at: (f32, f32)) -> EntityId {
    let def = runtime.building_def(BuildingType::Gate).unwrap().clone();
    super::spawn_finished(runtime, &def, ME, at)
}

/// The fittings a snapshot shows on `id`.
fn fittings(runtime: &SimRuntime, id: EntityId) -> Vec<GateUpgrade> {
    entity(runtime, id).expect("standing").gate_upgrades.clone()
}

/// Buy `upgrade` for `player` through `gate`.
fn fit(runtime: &mut SimRuntime, player: PlayerId, gate: EntityId, upgrade: GateUpgrade) {
    order(runtime, player, GameCommand::UpgradeGate { gate, upgrade });
}

#[test]
fn a_gate_fitted_with_arrow_slits_shoots_at_enemies_in_reach() {
    let (mut runtime, _citizens) = walled_town();
    let (sx, sz) = runtime.map().starts()[0];
    let at = (sx + 6.0, sz + 6.0);
    let gate = finished_gate(&mut runtime, at);
    step(&mut runtime, 1);
    let fitting = runtime
        .building_def(BuildingType::Gate)
        .unwrap()
        .gate_upgrade(GateUpgrade::Arrows)
        .unwrap()
        .clone();
    assert!(fittings(&runtime, gate).is_empty());

    // An enemy citizen in reach: an unfitted gate does not shoot at it
    // (three seconds on player 1's land may cost it a point or three to
    // attrition, but no arrow).
    let near = spawn_citizen(&mut runtime, RIVAL, (at.0 - 4.0, at.1));
    step(&mut runtime, 60);
    assert!(entity(&runtime, gate).unwrap().combat.is_none());
    assert!((22..=25).contains(&hp(&runtime, near).unwrap()));

    // Fitted, for its price: it shoots at once, an arrow of attack 6.
    let (wood, stone) = (me(&runtime).resources.wood, me(&runtime).resources.stone);
    fit(&mut runtime, ME, gate, GateUpgrade::Arrows);
    step(&mut runtime, 1);
    assert_eq!(fittings(&runtime, gate), vec![GateUpgrade::Arrows]);
    assert_eq!(me(&runtime).resources.wood, wood - fitting.cost.wood);
    assert_eq!(me(&runtime).resources.stone, stone - fitting.cost.stone);
    until(&mut runtime, 5, |r| {
        entity(r, gate).and_then(|e| e.combat).map(|c| c.target) == Some(near)
    });
    let combat = entity(&runtime, gate).unwrap().combat.unwrap();
    assert!(combat.in_range);
    assert_eq!(combat.strikes, fitting.attack.arrows);
    // Its hit points less one arrow's blow (and perhaps a point or three
    // of attrition while it stood there unfired-upon).
    let left = hp(&runtime, near).unwrap();
    assert!((16..=19).contains(&left), "{left}");

    // It shoots until the citizen falls, then has nothing in reach: one
    // beyond its range is left alone.
    until(&mut runtime, 20 * 30, |r| entity(r, near).is_none());
    let far_at = (at.0 - fitting.attack.range - 4.0, at.1);
    assert!(
        runtime.map().is_land(far_at.0, far_at.1),
        "water at {far_at:?}"
    );
    let far = spawn_citizen(&mut runtime, RIVAL, far_at);
    step(&mut runtime, 60);
    assert!(entity(&runtime, gate).unwrap().combat.is_none());
    // A volley would have taken 6 more than attrition's three seconds.
    assert!((22..=25).contains(&hp(&runtime, far).unwrap()));
}

#[test]
fn a_gate_upgrade_is_paid_once_per_empire_through_any_owned_finished_gate() {
    let (mut runtime, _citizens) = walled_town();
    let (sx, sz) = runtime.map().starts()[0];
    let gate = finished_gate(&mut runtime, (sx + 6.0, sz + 6.0));
    let wall_def = runtime.building_def(BuildingType::Wall).unwrap().clone();
    let wall = super::spawn_finished(&mut runtime, &wall_def, ME, (sx + 9.0, sz + 6.0));
    let site_def = runtime.building_def(BuildingType::Gate).unwrap().clone();
    let site = super::spawn_site(&mut runtime, &site_def, ME, (sx + 12.0, sz + 6.0));
    step(&mut runtime, 1);

    // Not a rival's order, not on a wall piece, and not while it is still
    // going up: nothing fitted, nothing paid.
    fit(&mut runtime, RIVAL, gate, GateUpgrade::Arrows);
    fit(&mut runtime, ME, wall, GateUpgrade::Arrows);
    fit(&mut runtime, ME, site, GateUpgrade::Arrows);
    step(&mut runtime, 2);
    assert!(fittings(&runtime, gate).is_empty());
    assert!(fittings(&runtime, wall).is_empty());
    assert!(fittings(&runtime, site).is_empty());

    // Not without the price.
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .resources = ResourceBundle::ZERO;
    fit(&mut runtime, ME, gate, GateUpgrade::Arrows);
    step(&mut runtime, 1);
    assert!(fittings(&runtime, gate).is_empty());

    // Even orders through two gates on the same tick only charge once.
    let other = finished_gate(&mut runtime, (sx - 6.0, sz + 6.0));
    let rival = super::spawn_finished(&mut runtime, &site_def, RIVAL, (sx - 10.0, sz + 6.0));
    let fitting = runtime
        .building_def(BuildingType::Gate)
        .unwrap()
        .gate_upgrade(GateUpgrade::Arrows)
        .unwrap()
        .clone();
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .resources = ResourceBundle::new(0, 100, 100);
    let tick = runtime.current_tick() + 1;
    let buy = |gate, sequence| {
        super::economy::command(
            tick,
            sequence,
            GameCommand::UpgradeGate {
                gate,
                upgrade: GateUpgrade::Arrows,
            },
        )
    };
    runtime.enqueue_commands(vec![buy(gate, 1), buy(other, 2)]);
    step(&mut runtime, 1);
    assert_eq!(fittings(&runtime, gate), vec![GateUpgrade::Arrows]);
    let paid = me(&runtime).resources;
    assert_eq!(fittings(&runtime, other), vec![GateUpgrade::Arrows]);
    assert!(fittings(&runtime, rival).is_empty());
    assert!(fittings(&runtime, site).is_empty());
    assert!(fittings(&runtime, wall).is_empty());
    fit(&mut runtime, ME, other, GateUpgrade::Arrows);
    let foundation = runtime.sim_world_mut().get_bevy_entity(site).unwrap();
    runtime
        .world_mut()
        .entity_mut(foundation)
        .remove::<crate::components::UnderConstruction>();
    let later = finished_gate(&mut runtime, (sx, sz + 6.0));
    step(&mut runtime, 1);
    assert_eq!(fittings(&runtime, gate), vec![GateUpgrade::Arrows]);
    assert_eq!(fittings(&runtime, later), vec![GateUpgrade::Arrows]);
    assert_eq!(fittings(&runtime, site), vec![GateUpgrade::Arrows]);
    assert_eq!(me(&runtime).resources, paid);
    assert_eq!(paid.wood, 100 - fitting.cost.wood);
    assert_eq!(paid.stone, 100 - fitting.cost.stone);
}

#[test]
fn a_fitted_gate_is_saved_and_carried_on() {
    // A match started the way saves need one (see tests/save.rs), a gate
    // fitted in it, saved and restored: the fitting is still there and
    // the restored match runs on tick for tick with the saved one.
    let setup = SkirmishSetup {
        map: MapKind::Open,
        ai_opponents: 0,
        difficulty: AiDifficulty::Easy,
        ..SkirmishSetup::default()
    };
    let (mut runtime, _bases) = SimRuntime::start_match(20, 7, &setup);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .expect("player 1")
        .resources = ResourceBundle::new(5000, 5000, 5000);
    let (sx, sz) = runtime.map().starts()[0];
    let gate = finished_gate(&mut runtime, (sx + 6.0, sz + 6.0));
    fit(&mut runtime, ME, gate, GateUpgrade::Arrows);
    step(&mut runtime, 2);
    assert_eq!(fittings(&runtime, gate), vec![GateUpgrade::Arrows]);

    let saved = runtime.save().expect("a started match");
    assert!(saved.entities.iter().all(|e| e.gate_upgrades.is_none()));
    let mut restored = SimRuntime::restore(&saved).expect("carried on");
    assert_eq!(fittings(&restored, gate), vec![GateUpgrade::Arrows]);
    step(&mut runtime, 3);
    step(&mut restored, 3);
    assert_eq!(
        restored.get_snapshot().unwrap().compute_hash(),
        runtime.get_snapshot().unwrap().compute_hash()
    );

    // Losing the last gate must not lose the upgrade, even across a save.
    let world = runtime.world_mut();
    let gone = world.resource::<SimWorld>().get_bevy_entity(gate).unwrap();
    world.resource_mut::<SimWorld>().unregister_entity(gate);
    world.despawn(gone);
    step(&mut runtime, 1);
    let saved = runtime.save().unwrap();
    let text = ron::to_string(&saved).unwrap();
    let mut rebuilt = SimRuntime::restore(&ron::from_str(&text).unwrap()).unwrap();
    let mut bare = saved;
    bare.players
        .iter_mut()
        .find(|p| p.id == ME)
        .unwrap()
        .gate_upgrades
        .clear();
    let unarmed = SimRuntime::restore(&bare).unwrap();
    assert_ne!(
        rebuilt.get_snapshot().unwrap().compute_hash(),
        unarmed.get_snapshot().unwrap().compute_hash()
    );
    let replacement = finished_gate(&mut rebuilt, (sx + 6.0, sz + 6.0));
    step(&mut rebuilt, 1);
    assert_eq!(fittings(&rebuilt, replacement), [GateUpgrade::Arrows]);
}

/// What is in the way is kept up to date, not worked out again each tick: a
/// building laid, lost or taken over has to tell at once.
#[test]
fn the_way_is_shut_and_open_again_in_the_tick_a_building_comes_goes_or_is_taken() {
    let (mut runtime, layout) = rich_runtime(12345);
    let (sx, sz) = layout.start;
    let map = runtime.map().clone();
    let open = |runtime: &mut SimRuntime, (x, z): (f32, f32), who: PlayerId| {
        let obstacles = runtime.world_mut().resource::<Obstacles>();
        cell_free(&map, obstacles, &Walker::default().of(who), cell_of(x, z))
    };
    let lose = |runtime: &mut SimRuntime, id: EntityId| {
        let world = runtime.world_mut();
        let gone = world.resource::<SimWorld>().get_bevy_entity(id).unwrap();
        world.resource_mut::<SimWorld>().unregister_entity(id);
        world.despawn(gone);
    };
    step(&mut runtime, 1);
    // Trees and peaks are in the way from the first tick, fish are not.
    let nodes = runtime.nodes().to_vec();
    for node in &nodes {
        let [x, _, z] = node.position;
        let solid = node.resource != ResourceType::Food;
        let obstacles = runtime.world_mut().resource::<Obstacles>();
        let blocks = obstacles.building_at(cell_of(x, z)).is_some();
        assert_eq!(blocks, solid, "{node:?}");
    }
    let mut free = (8..40)
        .flat_map(|d| [(sx + d as f32, sz), (sx, sz + d as f32)])
        .filter(|&at| open(&mut runtime, at, ME));
    let (here, there) = (free.next().unwrap(), free.next_back().unwrap());
    let gate = finished_gate(&mut runtime, here);
    step(&mut runtime, 1);
    assert!(open(&mut runtime, here, ME) && !open(&mut runtime, here, RIVAL));
    let entity = runtime.sim_world_mut().get_bevy_entity(gate).unwrap();
    let mut taken = runtime.world_mut().entity_mut(entity);
    taken.get_mut::<Owner>().unwrap().player_id = RIVAL;
    step(&mut runtime, 1);
    assert!(!open(&mut runtime, here, ME) && open(&mut runtime, here, RIVAL));
    // One goes as another comes, so there are as many as before.
    lose(&mut runtime, gate);
    let wall = runtime.building_def(BuildingType::Wall).unwrap().clone();
    let wall = super::spawn_finished(&mut runtime, &wall, ME, there);
    step(&mut runtime, 1);
    assert!(open(&mut runtime, here, ME) && open(&mut runtime, here, RIVAL));
    assert!(!open(&mut runtime, there, ME) && !open(&mut runtime, there, RIVAL));
    lose(&mut runtime, wall);
    step(&mut runtime, 1);
    assert!(open(&mut runtime, there, ME) && open(&mut runtime, there, RIVAL));
}

#[test]
fn legacy_per_gate_upgrades_become_the_owners_best_tier() {
    let setup = SkirmishSetup {
        map: MapKind::Open,
        ai_opponents: 0,
        ..Default::default()
    };
    let (mut runtime, _) = SimRuntime::start_match(20, 7, &setup);
    let (x, z) = runtime.map().starts()[0];
    let first = finished_gate(&mut runtime, (x + 6.0, z));
    let second = finished_gate(&mut runtime, (x + 8.0, z));
    let gate = runtime.building_def(BuildingType::Gate).unwrap().clone();
    let rival = super::spawn_finished(&mut runtime, &gate, RIVAL, (x - 6.0, z));
    step(&mut runtime, 1);
    let mut saved = runtime.save().unwrap();
    let best = vec![GateUpgrade::Arrows, GateUpgrade::Crossbows];
    for e in &mut saved.entities {
        if e.id == first.0 || e.id == second.0 {
            e.gate_upgrades = Some(crate::save::GateUpgrades(if e.id == first.0 {
                best.clone()
            } else {
                vec![GateUpgrade::Arrows]
            }));
        }
    }
    // Before empire upgrades there was no corresponding PlayerState field.
    let old = ron::to_string(&saved)
        .unwrap()
        .replace("gate_upgrades:[],", "");
    let restored = SimRuntime::restore(&ron::from_str(&old).unwrap()).unwrap();
    assert_eq!(fittings(&restored, first), best);
    assert_eq!(fittings(&restored, second), best);
    assert!(fittings(&restored, rival).is_empty());
    assert_eq!(me(&runtime).resources, me(&restored).resources);
}

#[test]
fn a_gate_from_a_save_made_before_gates_could_be_fitted_can_be_fitted() {
    // The save as the release before gate fittings wrote it: the gate in
    // it has no `Tower`. Restore must add one so it can shoot.
    let setup = SkirmishSetup {
        map: MapKind::Open,
        ai_opponents: 0,
        difficulty: AiDifficulty::Easy,
        ..SkirmishSetup::default()
    };
    let (mut runtime, _bases) = SimRuntime::start_match(20, 7, &setup);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .expect("player 1")
        .resources = ResourceBundle::new(5000, 5000, 5000);
    let (sx, sz) = runtime.map().starts()[0];
    let at = (sx + 6.0, sz + 6.0);
    let gate = finished_gate(&mut runtime, at);
    let enemy = spawn_citizen(&mut runtime, RIVAL, (at.0 - 4.0, at.1));
    step(&mut runtime, 2);
    assert!(fittings(&runtime, gate).is_empty());

    let mut saved = runtime.save().expect("a started match");
    for entity in saved.entities.iter_mut().filter(|e| e.id == gate.0) {
        entity.tower = None;
        entity.gate_upgrades = None;
    }
    let mut restored = SimRuntime::restore(&saved).expect("carried on");
    assert!(fittings(&restored, gate).is_empty());
    assert!(entity(&restored, gate).unwrap().combat.is_none());

    let (wood, stone) = (me(&restored).resources.wood, me(&restored).resources.stone);
    fit(&mut restored, ME, gate, GateUpgrade::Arrows);
    step(&mut restored, 1);
    assert_eq!(fittings(&restored, gate), vec![GateUpgrade::Arrows]);
    assert_eq!(me(&restored).resources.wood, wood - 15);
    assert_eq!(me(&restored).resources.stone, stone - 45);
    until(&mut restored, 5, |r| {
        entity(r, gate).and_then(|e| e.combat).map(|c| c.target) == Some(enemy)
    });
}

#[test]
fn an_assimilating_gate_cannot_be_fitted() {
    let (mut runtime, _citizens) = walled_town();
    let (sx, sz) = runtime.map().starts()[0];
    let gate = finished_gate(&mut runtime, (sx + 6.0, sz + 6.0));
    // As a gate looks the moment its city has been taken from under it.
    let bevy = runtime
        .sim_world_mut()
        .get_bevy_entity(gate)
        .expect("the gate");
    runtime
        .world_mut()
        .entity_mut(bevy)
        .insert(crate::components::Assimilating {
            ticks_left: 20 * 60,
            from: RIVAL,
        });
    step(&mut runtime, 1);
    let before = me(&runtime).resources;
    fit(&mut runtime, ME, gate, GateUpgrade::Arrows);
    step(&mut runtime, 2);
    assert!(fittings(&runtime, gate).is_empty());
    assert_eq!(me(&runtime).resources, before);
}

#[test]
fn a_captured_gate_uses_its_new_owners_upgrades() {
    let (mut runtime, layout) = rich_runtime(12345);
    order(
        &mut runtime,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    step(&mut runtime, 2);
    let (sx, sz) = layout.start;
    let at = (sx + 6.0, sz + 6.0);
    let gate = finished_gate(&mut runtime, at);
    fit(&mut runtime, ME, gate, GateUpgrade::Arrows);
    step(&mut runtime, 2);
    assert_eq!(fittings(&runtime, gate), vec![GateUpgrade::Arrows]);

    // Capturing a city does not grant its former owner's upgrades.
    super::combat::take_the_capital(&mut runtime, std::slice::from_ref(&layout));
    step(&mut runtime, 1);
    let taken = entity(&runtime, gate).expect("still standing");
    assert_eq!(taken.owner, Some(RIVAL));
    assert!(taken.gate_upgrades.is_empty());
    until(&mut runtime, 20 * 70, |r| {
        entity(r, gate).is_some_and(|e| e.assimilating.is_none())
    });
    let enemy = spawn_citizen(&mut runtime, ME, (at.0 - 4.0, at.1));
    step(&mut runtime, 2);
    assert!(entity(&runtime, gate).unwrap().combat.is_none());
    runtime
        .sim_world_mut()
        .get_player_mut(RIVAL)
        .unwrap()
        .resources = ResourceBundle::new(0, 100, 100);
    fit(&mut runtime, RIVAL, gate, GateUpgrade::Arrows);
    until(&mut runtime, 20 * 10, |r| {
        entity(r, gate).and_then(|e| e.combat).map(|c| c.target) == Some(enemy)
    });
}

#[test]
fn a_gate_fitting_needs_the_age_and_the_previous_rung() {
    let (mut runtime, _citizens) = walled_town();
    let (sx, sz) = runtime.map().starts()[0];
    let gate = finished_gate(&mut runtime, (sx + 6.0, sz + 6.0));
    step(&mut runtime, 1);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .resources = ResourceBundle::new(500, 500, 500).with_gold(500);
    let crossbows = runtime
        .building_def(BuildingType::Gate)
        .unwrap()
        .gate_upgrade(GateUpgrade::Crossbows)
        .unwrap()
        .clone();

    // Classical, with no arrow slits: crossbow posts are refused.
    fit(&mut runtime, ME, gate, GateUpgrade::Crossbows);
    step(&mut runtime, 1);
    assert!(fittings(&runtime, gate).is_empty());

    fit(&mut runtime, ME, gate, GateUpgrade::Arrows);
    step(&mut runtime, 1);
    assert_eq!(fittings(&runtime, gate), vec![GateUpgrade::Arrows]);

    fit(&mut runtime, ME, gate, GateUpgrade::Crossbows);
    step(&mut runtime, 1);
    assert_eq!(fittings(&runtime, gate), vec![GateUpgrade::Arrows]);

    // Medieval: crossbow posts are bought once when arrow slits are fitted.
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .current_age = AgeId::new("medieval_age");
    let (wood, stone) = (me(&runtime).resources.wood, me(&runtime).resources.stone);
    fit(&mut runtime, ME, gate, GateUpgrade::Crossbows);
    step(&mut runtime, 1);
    assert_eq!(
        fittings(&runtime, gate),
        vec![GateUpgrade::Arrows, GateUpgrade::Crossbows]
    );
    assert_eq!(me(&runtime).resources.wood, wood - crossbows.cost.wood);
    assert_eq!(me(&runtime).resources.stone, stone - crossbows.cost.stone);
}

#[test]
fn a_gate_with_two_fittings_shoots_with_the_higher_rungs_numbers() {
    let (mut runtime, _citizens) = walled_town();
    let (sx, sz) = runtime.map().starts()[0];
    let at = (sx + 6.0, sz + 6.0);
    let gate = finished_gate(&mut runtime, at);
    let other = finished_gate(&mut runtime, (sx - 12.0, sz - 6.0));
    step(&mut runtime, 1);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .resources = ResourceBundle::new(500, 500, 500);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .current_age = AgeId::new("medieval_age");
    fit(&mut runtime, ME, gate, GateUpgrade::Arrows);
    fit(&mut runtime, ME, other, GateUpgrade::Crossbows);
    step(&mut runtime, 1);
    assert_eq!(
        fittings(&runtime, gate),
        [GateUpgrade::Arrows, GateUpgrade::Crossbows]
    );
    let crossbows = runtime
        .building_def(BuildingType::Gate)
        .unwrap()
        .gate_upgrade(GateUpgrade::Crossbows)
        .unwrap()
        .attack;
    let near = spawn_citizen(&mut runtime, RIVAL, (at.0 - 4.0, at.1));
    until(&mut runtime, 20 * 5, |r| {
        entity(r, gate).and_then(|e| e.combat).map(|c| c.target) == Some(near)
    });
    let combat = entity(&runtime, gate).unwrap().combat.unwrap();
    assert_eq!(combat.strikes, crossbows.arrows);
    let left = hp(&runtime, near).unwrap();
    assert!((14..=17).contains(&left), "{left}");
}

/// A rival unit ordered straight across (or pushed by a crowd against) the
/// corner between two diagonal wall pieces that touch only at their shared
/// corner cannot slip through to the other side.
#[test]
fn units_cannot_slip_diagonally_between_corner_touching_wall_pieces() {
    let (mut runtime, _citizens) = walled_town();
    let (sx, sz) = runtime.map().starts()[0];
    let bx = sx.round() as i32 + 10;
    let bz = sz.round() as i32;
    let wall = runtime.building_def(BuildingType::Wall).unwrap().clone();
    // Build a diamond enclosure (radius 16, > CLOSED_SPACE_CELLS = 1024 cells
    // inside so `hemmed_in` escape never triggers) whose four sides are pure
    // diagonal corner-touching wall pieces (zero shared edges).
    let r = 16i32;
    for k in 0..r {
        for (tx, tz) in [
            (bx + k, bz - r + k),
            (bx + r - k, bz + k),
            (bx - k, bz + r - k),
            (bx - r + k, bz - k),
        ] {
            super::spawn_finished(&mut runtime, &wall, ME, (tx as f32, tz as f32));
        }
    }
    // Spawn rival units inside near the diagonal corners and outside near the
    // diagonal corners, and order them straight through each corner.
    let mut inside_rivals = Vec::new();
    for (ox, oz) in [(5.5, 5.5), (-5.5, 5.5), (5.5, -5.5), (-5.5, -5.5)] {
        inside_rivals.push(spawn_citizen(
            &mut runtime,
            RIVAL,
            (bx as f32 + ox, bz as f32 + oz),
        ));
    }
    let mut outside_rivals = Vec::new();
    for (ox, oz) in [(9.5, 9.5), (-9.5, 9.5), (9.5, -9.5), (-9.5, -9.5)] {
        outside_rivals.push(spawn_citizen(
            &mut runtime,
            RIVAL,
            (bx as f32 + ox, bz as f32 + oz),
        ));
    }
    step(&mut runtime, 2);
    for (i, &id) in inside_rivals.iter().enumerate() {
        let (dx, dz) = [(18.0, 18.0), (-18.0, 18.0), (18.0, -18.0), (-18.0, -18.0)][i];
        order(
            &mut runtime,
            RIVAL,
            GameCommand::Move {
                entities: vec![id],
                target_x: bx as f32 + dx,
                target_z: bz as f32 + dz,
                facing: None,
            },
        );
    }
    for &id in &outside_rivals {
        order(
            &mut runtime,
            RIVAL,
            GameCommand::Move {
                entities: vec![id],
                target_x: bx as f32,
                target_z: bz as f32,
                facing: None,
            },
        );
    }
    step(&mut runtime, 20 * 15);
    for id in inside_rivals {
        let e = entity(&runtime, id).expect("inside rival alive");
        let dist_l1 = (e.position[0] - bx as f32).abs() + (e.position[2] - bz as f32).abs();
        assert!(
            dist_l1 < r as f32,
            "inside rival slipped out through diagonal wall corner to ({:.2}, {:.2}), L1={dist_l1:.2}",
            e.position[0],
            e.position[2]
        );
    }
    for id in outside_rivals {
        let e = entity(&runtime, id).expect("outside rival alive");
        let dist_l1 = (e.position[0] - bx as f32).abs() + (e.position[2] - bz as f32).abs();
        assert!(
            dist_l1 > r as f32,
            "outside rival slipped in through diagonal wall corner to ({:.2}, {:.2}), L1={dist_l1:.2}",
            e.position[0],
            e.position[2]
        );
    }
}

/// The smoothed wall closes every land approach and gates the trade road.
#[test]
fn smoothed_wall_seals_the_border_with_a_road_gate() {
    let mut setup = SkirmishSetup::against_ai(1, AiDifficulty::Peaceful);
    setup.map = MapKind::Open;
    let (mut runtime, layout) = SimRuntime::start_skirmish(20, 12345, &setup);
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .expect("player 1")
        .resources = ResourceBundle::new(8000, 8000, 8000);
    order(
        &mut runtime,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    step(&mut runtime, 2);

    // Open a real trade road from player 1's capital to player 2's capital
    // across player 1's land border so `road_system` lays a road across it.
    let (my_tc, rival_tc) = {
        let snap = runtime.get_snapshot().unwrap();
        let my_tc = snap
            .entities
            .iter()
            .find(|e| {
                e.owner == Some(ME)
                    && e.entity_type == EntityType::Building(BuildingType::TownCenter)
            })
            .unwrap()
            .id;
        let rival_tc = snap
            .entities
            .iter()
            .find(|e| {
                e.owner == Some(RIVAL)
                    && e.entity_type == EntityType::Building(BuildingType::TownCenter)
            })
            .unwrap()
            .id;
        (my_tc, rival_tc)
    };
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .trade_roads
        .insert((my_tc, rival_tc));
    step(&mut runtime, 2);

    let (sx, sz) = layout.start;
    let map = runtime.map().clone();
    let territory = runtime.territory().clone();
    let half = map.half();
    let mut border_tiles: Vec<(i32, i32)> = Vec::new();
    let reach = BORDER_RADIUS as i32 + 6;
    for z in (sz.round() as i32 - reach)..=(sz.round() as i32 + reach) {
        for x in (sx.round() as i32 - reach)..=(sx.round() as i32 + reach) {
            if x.abs() <= half.abs()
                && z.abs() <= half.abs()
                && walls::on_border(&map, &territory, ME, x, z)
            {
                border_tiles.push((x, z));
            }
        }
    }
    let road_crossings: Vec<(i32, i32)> = {
        let roads = runtime.world_mut().resource::<crate::systems::Roads>();
        border_tiles
            .iter()
            .copied()
            .filter(|&(x, z)| roads.network().is_road(x, z))
            .collect()
    };
    assert!(
        !road_crossings.is_empty(),
        "expected trade road to cross player 1's land border"
    );

    // Wall the whole border around player 1's capital using `BuildWall`.
    let around = border_round(&runtime, layout.start, 64).expect("land all round");
    let mut ends: Vec<(i32, i32)> = around.into_iter().step_by(3).collect();
    ends.dedup();
    for (k, &from) in ends.iter().enumerate() {
        let to = ends[(k + 1) % ends.len()];
        order(
            &mut runtime,
            ME,
            GameCommand::BuildWall {
                builders: Vec::new(),
                from: [from.0, from.1],
                to: [to.0, to.1],
            },
        );
    }
    step(&mut runtime, 2);

    assert!(
        way_out(&mut runtime, layout.start).is_none(),
        "rival escaped past smoothed wall with trade road"
    );
    let laid = pieces(&runtime, ME);
    let has_road_gate = road_crossings.iter().any(|&rt| {
        laid.iter()
            .any(|p| p.entity_type == EntityType::Building(BuildingType::Gate) && tile_of(p) == rt)
    });
    assert!(
        has_road_gate,
        "expected a gate on a road crossing {road_crossings:?}"
    );
}

#[test]
fn smoothed_wall_follows_an_owned_beach_and_seals_the_coastal_border() {
    let mut coast = SimRuntime::init_with_map(12345, 2, MapKind::default());
    let coast_layout = coast.bootstrap_skirmish();
    coast
        .sim_world_mut()
        .get_player_mut(ME)
        .expect("player 1")
        .resources = ResourceBundle::new(8000, 8000, 8000);
    order(
        &mut coast,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    step(&mut coast, 2);
    let (csx, csz) = coast_layout.start;
    let cmap = coast.map().clone();
    let cterr = coast.territory().clone();
    let chalf = cmap.half();
    let c_occ: Vec<placement::Occupant> = coast
        .nodes()
        .iter()
        .map(|n| placement::Occupant {
            x: n.position[0],
            z: n.position[2],
            size: n.resource.footprint(),
            kind: placement::OccupantKind::Resource(n.resource),
            owner: None,
            claimed: false,
        })
        .chain(coast.rares().iter().map(|site| placement::Occupant {
            x: site.position[0],
            z: site.position[2],
            size: SITE_SIZE,
            kind: placement::OccupantKind::Rare,
            owner: None,
            claimed: false,
        }))
        .collect();
    let cground = walls::TileGround::new(&c_occ);
    let mut cborder: Vec<(i32, i32)> = Vec::new();
    let reach = BORDER_RADIUS as i32 + 6;
    for z in (csz.round() as i32 - reach)..=(csz.round() as i32 + reach) {
        for x in (csx.round() as i32 - reach)..=(csx.round() as i32 + reach) {
            if x.abs() <= chalf.abs()
                && z.abs() <= chalf.abs()
                && walls::on_border(&cmap, &cterr, ME, x, z)
            {
                cborder.push((x, z));
            }
        }
    }
    // A beach inside our territory, not just the tip where the political
    // boundary meets water. The preview and the sim must agree.
    let open_beach = |x, z| {
        cmap.terrain(x, z) == Terrain::Land
            && cground.at(x, z) == walls::WallGround::Open
            && (-1..=1).all(|dz| (-1..=1).all(|dx| cterr.owner(x + dx, z + dz) == Some(ME)))
            && (-1..=1).any(|dz| (-1..=1).any(|dx| cmap.terrain(x + dx, z + dz) == Terrain::Water))
    };
    let (from, to) = cborder
        .iter()
        .copied()
        .filter(|&(x, z)| open_beach(x, z))
        .find_map(|(x, z)| {
            [(x + 1, z), (x, z + 1)]
                .into_iter()
                .find(|&(nx, nz)| open_beach(nx, nz))
                .map(|end| ((x, z), end))
        })
        .expect("two adjacent unoccupied beach tiles inside the starting territory");
    assert!(!walls::on_border(&cmap, &cterr, RIVAL, from.0, from.1));
    let water = (-1..=1)
        .flat_map(|dz| (-1..=1).map(move |dx| (from.0 + dx, from.1 + dz)))
        .find(|&(x, z)| cmap.terrain(x, z) == Terrain::Water)
        .unwrap();
    assert!(!walls::on_border(&cmap, &cterr, ME, water.0, water.1));
    let (x, z) = walls::snap_to_border(&cmap, &cterr, ME, water.0 as f32, water.1 as f32).unwrap();
    assert_eq!(cmap.terrain(x, z), Terrain::Land);
    assert_eq!(cterr.owner(x, z), Some(ME));
    let preview = walls::wall_plan(&cmap, &cterr, ME, from, to, &cground, |_, _| false).unwrap();
    assert_eq!(
        preview.iter().map(|p| p.tile).collect::<Vec<_>>(),
        [from, to]
    );
    order(
        &mut coast,
        ME,
        GameCommand::BuildWall {
            builders: Vec::new(),
            from: [from.0, from.1],
            to: [to.0, to.1],
        },
    );
    step(&mut coast, 1);
    let beach = pieces(&coast, ME);
    assert_eq!(beach.iter().map(tile_of).collect::<Vec<_>>(), [from, to]);
    // Walk all 128 rays around the capital; contiguous land-border arcs are
    // separated by coastal water gaps. Order `BuildWall` along each open arc
    // from one coast end to the other.
    let mut ray_tiles: Vec<Option<(i32, i32)>> = (0..128)
        .map(|k| {
            let ang = k as f32 * std::f32::consts::TAU / 128.0;
            let (dx, dz) = (ang.cos(), ang.sin());
            let last = (0..60)
                .map(|s| {
                    (
                        (csx + dx * s as f32).round() as i32,
                        (csz + dz * s as f32).round() as i32,
                    )
                })
                .filter(|&(x, z)| cterr.owner(x, z) == Some(ME))
                .last()?;
            walls::on_border(&cmap, &cterr, ME, last.0, last.1).then_some(last)
        })
        .collect();
    assert!(
        ray_tiles.iter().any(|r| r.is_none()),
        "expected coastal water gap on default map"
    );
    // Rotate so index 0 is a water gap (no wrap-around split).
    let gap = ray_tiles.iter().position(|r| r.is_none()).unwrap();
    ray_tiles.rotate_left(gap);
    let mut i = 0;
    while i < ray_tiles.len() {
        while i < ray_tiles.len() && ray_tiles[i].is_none() {
            i += 1;
        }
        let mut arc = Vec::new();
        while i < ray_tiles.len() {
            let Some(t) = ray_tiles[i] else { break };
            if cground.at(t.0, t.1) == walls::WallGround::Open && arc.last() != Some(&t) {
                arc.push(t);
            }
            i += 1;
        }
        // Extend to the exact first/last open border tile at both coast ends.
        let mut idx = 0;
        while idx + 1 < arc.len() {
            let next = (idx + 6).min(arc.len() - 1);
            order(
                &mut coast,
                ME,
                GameCommand::BuildWall {
                    builders: Vec::new(),
                    from: [arc[idx].0, arc[idx].1],
                    to: [arc[next].0, arc[next].1],
                },
            );
            idx = next;
        }
    }
    // Seal the shoreline between the ends of the land arcs too.
    for &(x, z) in &cborder {
        let touches_water = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|&(dx, dz)| cmap.terrain(x + dx, z + dz) != Terrain::Land);
        if touches_water && cground.at(x, z) == walls::WallGround::Open {
            order(
                &mut coast,
                ME,
                GameCommand::BuildWall {
                    builders: Vec::new(),
                    from: [x, z],
                    to: [x, z],
                },
            );
        }
    }
    step(&mut coast, 2);
    if let Some(way) = way_out(&mut coast, coast_layout.start) {
        let mid = cell_centre(way[way.len() / 2]);
        panic!(
            "rival escaped past coastal smoothed wall:\n{}",
            picture(&coast, (mid.0.round() as i32, mid.1.round() as i32), &way)
        );
    }
}

/// The Classical border on this map clips the corner of a reachable cache
/// at (13, 24). Two stretches meet on that very corner, at (12, 23).
fn town_by_ruins() -> (SimRuntime, SkirmishLayout, Ruin) {
    let mut game = SimRuntime::init_with_map(20, 1, MapKind::Open);
    let base = game.bootstrap_skirmish();
    game.sim_world_mut().get_player_mut(ME).unwrap().resources = ResourceBundle::splat(5000);
    order(
        &mut game,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new("classical_age"),
        },
    );
    step(&mut game, 2);
    let ruin = game.get_snapshot().unwrap().ruins[0];
    assert_eq!(ruin.tile, (13, 24));
    assert!(!game.has_seen(ME, 13, 24));
    assert!(walls::on_border(game.map(), game.territory(), ME, 12, 23));
    (game, base, ruin)
}

#[test]
fn a_wall_joint_at_discovered_ruins_seals_the_town_and_leaves_the_cache_reachable() {
    let (mut game, base, site) = town_by_ruins();
    let (x, z) = site.at();
    game.world_mut()
        .resource_mut::<systems::Exploration>()
        .see(ME, x, z, 1.);
    let joints = [[26, 0], [12, 23], [0, 26], [-26, 0], [0, -26]];
    for (i, &from) in joints.iter().enumerate() {
        order(
            &mut game,
            ME,
            GameCommand::BuildWall {
                builders: vec![],
                from,
                to: joints[(i + 1) % joints.len()],
            },
        );
    }
    assert!(way_out(&mut game, base.start).is_none());
    let laid = pieces(&game, ME);
    assert!(laid.iter().all(|p| !squares_overlap(
        x,
        z,
        SITE_SIZE,
        p.position[0],
        p.position[2],
        1
    )));
    assert!(
        laid.iter().any(|p| {
            let (a, b) = tile_of(p);
            (a - 13).abs().max((b - 24).abs()) == 2
                && !walls::on_border(game.map(), game.territory(), ME, a, b)
        }),
        "the wall goes round the ruins without reserving a merchant ring"
    );
    assert_eq!(game.get_snapshot().unwrap().ruins[0].pickup, None);
    order(
        &mut game,
        ME,
        GameCommand::Move {
            entities: vec![base.citizens[0]],
            target_x: x,
            target_z: z,
            facing: None,
        },
    );
    until(&mut game, 600, |g| {
        g.get_snapshot().unwrap().ruins[0].pickup.is_some()
    });
    assert_eq!(
        game.get_snapshot().unwrap().ruins[0].pickup.unwrap().player,
        ME
    );
}

#[test]
fn an_unseen_cache_does_not_bend_a_wall_or_pay_for_a_foundation() {
    let wall = GameCommand::BuildWall {
        builders: vec![],
        from: [26, 0],
        to: [12, 23],
    };
    let (mut game, _, _) = town_by_ruins();
    let (mut bare, _, _) = town_by_ruins();
    bare.world_mut().resource_mut::<Ruins>().0.clear();
    order(&mut bare, ME, wall.clone());
    order(&mut game, ME, wall);
    assert_eq!(pieces(&game, ME), pieces(&bare, ME));
    assert!(pieces(&game, ME).iter().any(|p| tile_of(p) == (12, 23)));
    assert_eq!(me(&game).resources, me(&bare).resources);
    let site = game.get_snapshot().unwrap().ruins[0];
    assert!(site.known_empty(ME));
    assert!(!site.known_empty(RIVAL));
    assert_eq!(site.collected_since(ME, 0), None);
    assert_eq!(site.ground(ME), None);
    assert!(site.ground(RIVAL).is_some());
}
