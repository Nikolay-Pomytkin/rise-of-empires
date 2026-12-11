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
/// as tiles, if every one of them is on their border (not a coast).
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

/// Fit `upgrade` to `gate` for `player`.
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
fn only_a_finished_gate_of_yours_can_be_fitted_once() {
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

    // Fitted once, a second order changes nothing and pays nothing again.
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
    fit(&mut runtime, ME, gate, GateUpgrade::Arrows);
    step(&mut runtime, 1);
    assert_eq!(fittings(&runtime, gate), vec![GateUpgrade::Arrows]);
    let paid = me(&runtime).resources;
    fit(&mut runtime, ME, gate, GateUpgrade::Arrows);
    step(&mut runtime, 1);
    assert_eq!(fittings(&runtime, gate), vec![GateUpgrade::Arrows]);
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
    let mut restored = SimRuntime::restore(&saved).expect("carried on");
    assert_eq!(fittings(&restored, gate), vec![GateUpgrade::Arrows]);
    step(&mut runtime, 3);
    step(&mut restored, 3);
    assert_eq!(
        restored.get_snapshot().unwrap().compute_hash(),
        runtime.get_snapshot().unwrap().compute_hash()
    );
}

#[test]
fn a_gate_from_a_save_made_before_gates_could_be_fitted_can_be_fitted() {
    // The save as the release before gate fittings wrote it: the gate in
    // it has neither `Tower` nor `GateUpgrades`. Restored, the fitting
    // the card offers must work (the components are given back on
    // restore), and the fitted gate shoots.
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
    assert_eq!(me(&restored).resources.wood, wood - 10);
    assert_eq!(me(&restored).resources.stone, stone - 30);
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
fn a_fitted_gate_keeps_its_fitting_when_its_city_is_taken() {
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

    // The capital falls: the gate changes hands with its city, fitting and
    // all, and once settled shoots at its old owner's people.
    super::combat::take_the_capital(&mut runtime, std::slice::from_ref(&layout));
    step(&mut runtime, 1);
    let taken = entity(&runtime, gate).expect("still standing");
    assert_eq!(taken.owner, Some(RIVAL));
    assert_eq!(taken.gate_upgrades, vec![GateUpgrade::Arrows]);
    until(&mut runtime, 20 * 70, |r| {
        entity(r, gate).is_some_and(|e| e.assimilating.is_none())
    });
    let enemy = spawn_citizen(&mut runtime, ME, (at.0 - 4.0, at.1));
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
    fit(&mut runtime, ME, gate, GateUpgrade::Crossbows);
    step(&mut runtime, 1);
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
