//! Small repeatable scenes for reviewing sprites in their actual lighting.
//! No native window or simulation step.
use super::{scene_piece, scene_player};
use shared::{EntityId, EntityType, MapNode, PlayerId, ResourceType, UnitType::*, WorldSnapshot};

pub(super) fn origin(scene: &str) -> Option<(f32, f32)> {
    Some(match scene {
        "regiments" | "march" | "losses" | "armour" | "signature_blades" | "signature_ranks" => {
            (0., 0.)
        }
        "groves" => match std::env::var("ROE_BIOME").as_deref() {
            Ok("winter") => (192., -192.),
            Ok("desert") => (0., 192.),
            _ => (0., 0.),
        },
        "signature_modern" | "signature_armour" => (0., 0.),
        "fleet" | "signature_fleet" | "signature_navy" => (41., 30.),
        _ => return None,
    })
}

/// Stage real rulers and upgrades so a bad owner or tier lookup is visible.
pub(super) fn signatures(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "signature_blades" => &["romans", "greeks", "japanese", "spanish"],
        "signature_ranks" => &["british", "chinese", "russians", "french"],
        "signature_fleet" => &["koreans", "koreans"],
        "signature_modern" => &["romans", "greeks", "french"],
        "signature_armour" => &["british", "russians", "chinese", "koreans"],
        "signature_navy" => &["spanish", "japanese"],
        _ => return None,
    })
}

fn signature_scene(scene: &str, names: &[&str], x: f32, z: f32) -> WorldSnapshot {
    let modern = matches!(
        scene,
        "signature_modern" | "signature_armour" | "signature_navy"
    );
    let empires = sim::load_empire_data();
    let mut world = WorldSnapshot::new(100);
    for (i, name) in names.iter().enumerate() {
        let empire = empires.get_empire(&shared::EmpireId::new(*name)).unwrap();
        let spec = &empire.unique_units[usize::from(modern)];
        let owner = PlayerId(i as u8 + 1);
        let age = [
            "classical_age",
            "medieval_age",
            "industrial_age",
            "modern_age",
        ][spec.tier as usize - 1];
        let mut player = scene_player(owner, age);
        player.ruler = Some(shared::Ruler {
            empire: empire.id.clone(),
            leader: empire.leaders[0].id.clone(),
        });
        let line = match spec.replaces {
            Warship => "galley",
            HeavyWarship => "heavy_warship",
            Catapult => "catapult",
            Trebuchet => "trebuchet",
            Cavalry => "cavalry",
            Archer => "archer",
            Infantry => "infantry",
            _ => unreachable!(),
        };
        for k in 2..=spec.tier {
            player.researched_techs.push(format!("{line}_{k}"));
        }
        world.players.push(player);
        let ship = matches!(spec.replaces, Warship | HeavyWarship);
        let spacing = match scene {
            "signature_armour" => 2.8,
            "signature_navy" => 4.25,
            _ if ship => 3.8,
            _ => 2.08,
        };
        let col = (i as f32 - (names.len() - 1) as f32 * 0.5) * spacing;
        let rows: &[f32] = if ship { &[-0.64] } else { &[0.54, -2.54] };
        for (j, &row) in rows.iter().enumerate() {
            let mut unit = scene_piece(
                EntityId(1 + world.entities.len() as u64),
                owner,
                EntityType::Unit(spec.replaces),
                x + row + col,
                z + row - col,
            );
            unit.facing = Some(match (ship, i % 2, j) {
                (true, 1, _) => [-1., 0.],
                (_, _, 1) => [-1., -1.],
                _ => [0., -1.],
            });
            world.entities.push(unit);
        }
    }
    world
}

pub(super) fn scene(name: &str) -> Option<WorldSnapshot> {
    let (x, z) = origin(name)?;
    if let Some(names) = signatures(name) {
        return Some(signature_scene(name, names, x, z));
    }
    let mut world = WorldSnapshot::new(100);
    let tier = match std::env::var("ROE_ERA").as_deref() {
        Ok("antiquity") => 1,
        Ok("industrial") => 3,
        Ok("modern") => 4,
        _ => 2,
    };
    for id in 1..=3 {
        let level = match name {
            "losses" if id == 3 => 4,
            "fleet" if id == 1 => 4,
            "armour" => 4,
            _ => tier,
        };
        let mut player = scene_player(
            PlayerId(id),
            [
                "classical_age",
                "medieval_age",
                "industrial_age",
                "modern_age",
            ][level - 1],
        );
        for k in 2..=level {
            for tech in [
                "infantry",
                "archer",
                "cavalry",
                "mounted_archer",
                "galley",
                "heavy_warship",
            ] {
                player.researched_techs.push(format!("{tech}_{k}"));
            }
        }
        world.players.push(player);
    }
    let mut place = |owner, kind, col: f32, row: f32| {
        let mut unit = scene_piece(
            EntityId(1 + world.entities.len() as u64),
            PlayerId(owner),
            EntityType::Unit(kind),
            x + row + col,
            z + row - col,
        );
        unit.facing = Some([-0.24, -1.]);
        world.entities.push(unit);
    };
    match name {
        "groves" => {
            use ResourceType::*;
            for col in [-1.75, -1.1, -0.45] {
                place(2, Citizen, col, -3.55);
            }
            let mut node = |id, resource, col: f32, row: f32| {
                world.entities.push(
                    MapNode {
                        id: EntityId(id),
                        resource,
                        position: [x + row + col, 0., z + row - col],
                    }
                    .entity(),
                );
            };
            for i in 0..6 {
                node(120 + i, Wood, (i as f32 - 2.5) * 2.62, -4.);
            }
            for i in 0..3 {
                node(132 + i, Stone, (i as f32 - 1.) * 2.8 - 1.8, 0.75);
            }
            node(140, Oil, 5., 1.);
        }
        "fleet" => {
            place(1, Warship, -2.35, -0.4);
            place(2, HeavyWarship, 1.85, -1.);
        }
        "march" => {
            for i in 0..8 {
                place(2, Cavalry, (i as f32 - 3.5) * 1.42, 0.9);
            }
            for i in 0..12 {
                place(1, Infantry, (i as f32 - 5.5) * 0.92, -3.);
            }
        }
        "armour" => {
            for i in 0..4 {
                place(1, Cavalry, (i as f32 - 1.5) * 2.25, 0.65);
                place(2, Cavalry, (i as f32 - 1.5) * 2.25, -2.6);
            }
            world.entities[0].health = Some((280, 500));
        }
        _ => {
            for i in 0..3 {
                let kinds = if name == "losses" {
                    [[Infantry; 4], [Cavalry; 4], [Cavalry; 4]][i]
                } else {
                    [Infantry, Archer, Cavalry, MountedArcher]
                };
                for (j, kind) in kinds.into_iter().enumerate() {
                    place(
                        i as u8 + 1,
                        kind,
                        (j as f32 - 1.5) * 2.15,
                        2.12 - i as f32 * 3.05,
                    );
                }
            }
        }
    }
    // Centre the filmed path, leaving both ends of the formation in view.
    if matches!(name, "march" | "fleet") && std::env::var_os("ROE_CAPTURE_SEQUENCE").is_some() {
        for unit in &mut world.entities {
            unit.position[0] -= 1.92;
            unit.position[2] += 1.92;
        }
    }
    Some(world)
}

/// Feed the review scenes through the normal snapshot delta and animation systems.
pub(super) fn advance(
    name: &str,
    left: u32,
    sequence: bool,
    session: &mut crate::session::SimSession,
) {
    if sequence && signatures(name).is_some() && left <= 40 {
        let mut now = session.current.clone().unwrap();
        now.tick += 1;
        let rows = if matches!(name, "signature_fleet" | "signature_navy") {
            1
        } else {
            2
        };
        let count = now.entities.len();
        for (i, unit) in now.entities.iter_mut().enumerate() {
            if rows == 2 && i % 2 == 0 {
                continue;
            }
            if left > 24 {
                // Leave room to see the drawn bows, muzzle flash and lance.
                let travel = match unit.entity_type {
                    EntityType::Unit(Archer) => 0.014,
                    EntityType::Unit(Cavalry) => 0.032,
                    EntityType::Unit(Infantry) => 0.04,
                    _ => 0.026,
                };
                let step = if i / rows % 2 == 0 && i + rows < count {
                    travel
                } else {
                    -travel
                };
                unit.position[0] += step;
                unit.position[2] -= step;
            } else {
                // An odd last column fires back at its nearer neighbour.
                let other = if (i ^ rows) < count {
                    i ^ rows
                } else {
                    i - rows
                };
                unit.combat = Some(shared::CombatState {
                    target: EntityId(1 + other as u64),
                    strikes: 1,
                    in_range: true,
                });
            }
        }
        session.show(now, false);
    } else if sequence && name == "armour" && left == 32 {
        // Replace every ID in one frame, just like a fresh spawn.
        let mut now = session.current.clone().unwrap();
        for e in &mut now.entities {
            e.id.0 += 100;
        }
        session.show(now, true);
    } else if sequence && name == "armour" && left == 26 {
        let mut now = session.current.clone().unwrap();
        now.tick += 1;
        for pair in now.entities.chunks_exact_mut(2) {
            pair[0].combat = Some(shared::CombatState {
                target: pair[1].id,
                strikes: 1,
                in_range: true,
            });
        }
        session.show(now, false);
    } else if name == "losses" && left == if sequence { 34 } else { 18 } {
        let mut now = session.current.clone().unwrap();
        now.tick += 1;
        now.entities.retain(|e| e.id.0 % 4 == 1);
        session.show(now, false);
    } else if matches!(name, "march" | "fleet") && left <= 40 {
        let mut now = session.current.clone().unwrap();
        now.tick += 1;
        if sequence && name == "fleet" && left == 35 {
            now.entities.retain(|e| e.owner == Some(PlayerId(2)));
        }
        for e in &mut now.entities {
            let step = if sequence { 0.096 } else { 0.012 };
            e.position[0] += step;
            e.position[2] -= step;
        }
        session.show(now, false);
    }
}
