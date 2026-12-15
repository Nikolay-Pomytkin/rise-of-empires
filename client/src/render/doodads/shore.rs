//! Follow the same blurred coast as the beach shader, once when a map is built.

use bevy::prelude::*;
use shared::{Biome, GameMap, Terrain};

use super::super::{DoodadArt, DoodadItem};
use super::{bank, roll, smoothstep, value_noise, CoastField, Placement, Surface};

// tools/art/blender/tideline.py bakes three rock groups, two shingle
// drifts and three rush beds per climate, with transparent cell margins.
pub(super) const COLUMNS: usize = 8;

pub(super) fn atlas(server: &AssetServer) -> DoodadArt {
    let step = Vec2::new(COLUMNS as f32, Biome::ALL.len() as f32).recip();
    let items = (0..Biome::ALL.len() * COLUMNS)
        .map(|i| {
            let start = Vec2::new((i % COLUMNS) as f32, (i / COLUMNS) as f32) * step;
            DoodadItem {
                uv: [start, start + step],
                size: Vec2::new(48.0, 36.0),
                anchor: Vec2::new(24.0, 12.0),
            }
        })
        .collect();
    DoodadArt {
        image: server.load("sprites/doodads/shore.png"),
        items,
    }
}

pub(super) fn gradient(coast: &CoastField, x: i32, z: i32) -> Vec2 {
    Vec2::new(
        coast.tile(x + 1, z) - coast.tile(x - 1, z),
        coast.tile(x, z + 1) - coast.tile(x, z - 1),
    ) * 0.5
}

pub(super) fn candidate(
    map: &GameMap,
    coast: &CoastField,
    x: i32,
    z: i32,
    land: f32,
) -> Option<Placement> {
    // Give each stretch of coast one chance, from the dry side. Off-map
    // water feeds the field too, but should never turn a map edge into a beach.
    if land <= 0.32
        || x.abs() >= map.half()
        || z.abs() >= map.half()
        || map.terrain(x, z) != Terrain::Land
        || ![(1, 0), (0, 1), (-1, 0), (0, -1)]
            .iter()
            .any(|&(dx, dz)| map.terrain(x + dx, z + dz) == Terrain::Water)
    {
        return None;
    }
    let patch = value_noise(x as f32 / 5.0, z as f32 / 5.0, 37);
    let bank = map.kind() == shared::MapKind::Riverlands && bank::freshwater(map, x, z);
    let density = smoothstep(0.32, 0.68, patch);
    // Fewer anchors on rivers. Each gets a little fringe of its own.
    let chance = if bank {
        0.035 + 0.31 * density
    } else {
        0.07 + 0.55 * density
    };
    if roll(x, z, 101) >= chance {
        return None;
    }

    // Approximate how much of a ring four tiles out is land. On exposed
    // headlands the shingle dominates. In coves especially the temperate
    // margin is tufted with reeds.
    let surroundings = [(4, 0), (0, 4), (3, 3), (3, -3)]
        .into_iter()
        .map(|(dx, dz)| coast.tile(x + dx, z + dz) + coast.tile(x - dx, z - dz))
        .sum::<f32>()
        / 8.0;
    let shelter = smoothstep(0.38, 0.63, surroundings);
    let biome = map.biome(x, z);
    let rushes = match biome {
        Biome::Temperate if bank => 0.46 + 0.48 * shelter,
        _ if bank => 0.27 + 0.46 * shelter,
        Biome::Temperate => 0.08 + 0.78 * shelter,
        Biome::Winter => 0.04 + 0.22 * shelter,
        Biome::Desert => 0.02 + 0.14 * shelter,
    };
    let offset = roll(x, z, 102);
    let (start, count, target) = if roll(x, z, 103) < rushes {
        (5, 3, 0.49 + 0.09 * offset)
    } else if bank {
        (1, 4, 0.50 + 0.10 * offset)
    } else if roll(x, z, 104) < 0.36 {
        (3, 2, 0.55 + 0.09 * offset)
    } else {
        (0, 3, 0.53 + 0.08 * offset)
    };
    let column = start + ((roll(x, z, 105) * count as f32) as usize).min(count - 1);

    // A step along the gradient puts each foot at its tide level. Jitter
    // along the tangent breaks up ranks without moving them into deep water.
    let gradient = gradient(coast, x, z);
    let slope = gradient.length();
    // A thin spit can be so smoothed away that the beach would be
    // further than the next tile. Leave these gaps open.
    if slope < 0.11 || (target - land).abs() > 0.74 * slope {
        return None;
    }
    let normal = gradient / slope;
    let grid = Vec2::new(x as f32, z as f32)
        + normal * ((target - land) / slope)
        + normal.perp() * (roll(x, z, 106) - 0.5) * 0.8;
    Some(Placement {
        grid,
        biome,
        surface: if bank {
            Surface::Riverbank
        } else {
            Surface::Coast
        },
        item: biome as usize * COLUMNS + column,
        scale: if bank {
            1.05 + 0.53 * roll(x, z, 107)
        } else {
            0.76 + 0.46 * roll(x, z, 107)
        },
    })
}
