//! Natural stands of timber. A grove can arc around a little clearing or
//! break into two uneven groups with a few outlying trees.

use super::{SplitMix, TREE_SPACING};

pub(super) fn forest_offsets(rng: &mut SplitMix, count: usize) -> Vec<(f32, f32)> {
    // Keep the 11×11 draws of the old cluster generator in the scatter
    // stream. Varying one stand shouldn't relocate subsequent deposits.
    let mut shape = SplitMix(rng.0 ^ 0x6772_6f76_6573);
    let mut unit = || (shape.next() % 1001) as f32 / 1000.0;
    let slope = 2.0 * unit() - 1.0;
    let length = (1.0 + slope * slope).sqrt();
    let (dx, dz) = if unit() < 0.5 {
        (1.0, slope)
    } else {
        (slope, 1.0)
    };
    let bend = (unit() - 0.5) * 0.40;
    let split = (unit() * 3.5 - 1.0).max(0.0);
    let taper = 0.52 + 0.42 * unit();
    let spacing = TREE_SPACING + 0.2;

    let mut points = Vec::new();
    let mut unit = || (rng.next() % 1001) as f32 / 1000.0;
    for row in -5..=5 {
        for column in -5..=5 {
            // Stagger rows and jitter each trunk within a half-tile patch.
            // Even at opposite extremes the one-tile footprints stay clear.
            let x = (column as f32 + 0.5 * (row & 1) as f32) * spacing + (unit() - 0.5) * 0.5;
            let z = row as f32 * spacing + (unit() - 0.5) * 0.5;
            let noise = unit() * 3.8;
            if x * x + z * z > 25.0 {
                continue;
            }
            // Score land along a bent axis. Moving its two favoured spots
            // apart opens a glade. Noise softens the edge of each stand.
            let along = (x * dx + z * dz) / length;
            let across = (z * dx - x * dz) / length;
            let width = across - bend * (along * along - 5.0);
            let end = (along.abs() - split) * taper;
            points.push((width * width + end * end + noise, x, z));
        }
    }
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    points
        .into_iter()
        .take(count)
        .map(|(_, x, z)| (x, z))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{claim_nodes, squares_overlap, EntityId, GameMap, MapKind, ResourceType};

    #[test]
    fn groves_fit_the_site_and_preserve_the_scatter_stream() {
        for seed in 0..256 {
            let mut rng = SplitMix(seed);
            let trees = forest_offsets(&mut rng, 18);
            assert_eq!(trees.len(), 18);
            for (i, &(x, z)) in trees.iter().enumerate() {
                assert!(x * x + z * z <= 25.0);
                assert!(trees[..i]
                    .iter()
                    .all(|&(u, v)| !squares_overlap(x, z, 1, u, v, 1)));
            }
            let mut original = SplitMix(seed);
            super::super::cluster_offsets(&mut original, 18, TREE_SPACING, 0.35, 0.4);
            assert_eq!(rng.next(), original.next());
        }
    }

    #[test]
    fn a_starting_grove_supports_a_full_camp() {
        let map = GameMap::generate(MapKind::Open, 1, 32);
        let half = ResourceType::Wood.solid_half();
        for seed in 0..128 {
            let trees = forest_offsets(&mut SplitMix(seed), super::super::START_FOREST);
            let solids: Vec<_> = trees.iter().map(|&(x, z)| (x, z, half)).collect();
            let free = trees
                .iter()
                .enumerate()
                .map(|(i, &(x, z))| (EntityId(i as u64 + 1), x, z));
            let works = |(x, z)| {
                trees
                    .iter()
                    .all(|&(u, v)| !squares_overlap(x, z, 2, u, v, 1))
                    && claim_nodes(&map, (x, z), 6.0, 9, free.clone(), half, &solids, 1).len() == 9
            };
            let sites = (-4..=4).flat_map(|x| (-4..=4).map(move |z| (x as f32, z as f32)));
            assert!(
                sites.into_iter().any(works),
                "no room for nine woodcutters in grove {seed}"
            );
        }
    }
}
