use super::*;
use crate::map::GameMap;

#[test]
fn geography_changes_with_the_seed() {
    for kind in [MapKind::Riverlands, MapKind::InlandSea, MapKind::TwinBays] {
        let (tiles, current) = generate(kind, 1, 64);
        let (other, other_current) = generate(kind, (1 << 32) | 1, 64);
        let changed = tiles.iter().zip(&other).filter(|(a, b)| a != b).count();
        assert!(
            changed > tiles.len() / 50,
            "{kind:?} only {changed} tiles changed"
        );
        if kind == MapKind::Riverlands {
            assert_ne!(current, other_current);
        } else {
            assert!(current.is_empty());
        }
        assert_eq!((tiles, current), generate(kind, 1, 64));
    }
}

// Take 16 design tiles off every bank. Large tracts must still be
// reachable from one another, even by troops marching abreast.
fn wide_mainland(map: &GameMap, seed: u64) {
    let mut dry = map.clone();
    let side = dry.side;
    for _ in 0..map.half / 16 {
        let old = dry.tiles.clone();
        for i in side..old.len() - side {
            if [i - 1, i + 1, i - side, i + side]
                .iter()
                .any(|&j| old[j] == Terrain::Water)
            {
                dry.tiles[i] = Terrain::Water;
            }
        }
    }
    let mut sizes = dry.land_regions().sizes();
    sizes.sort_unstable();
    assert!(sizes.pop().unwrap() > dry.tiles.len() / 3, "seed {seed}");
    assert!(
        sizes.iter().sum::<usize>() < dry.tiles.len() / 100,
        "seed {seed}: {sizes:?}"
    );
}

#[test]
fn rivers_flow_uninterrupted_from_inland_sources_to_the_sea() {
    let mut outlets = std::collections::BTreeSet::new();
    let mut networks = std::collections::BTreeSet::new();
    let cases = (0..16)
        .map(|seed| (64, seed))
        .chain([(64, 67), (128, 81), (256, 1), (256, 143)]);
    for (half, seed) in cases {
        let mut map = GameMap::generate(MapKind::Riverlands, seed, half);
        if half == 64 {
            wide_mainland(&map, seed);
        }
        let water = map.regions(Terrain::Water);
        let ocean = water.regions[0];
        assert_ne!(ocean, 0);
        let [u, v] = downstream(seed);
        assert_eq!(map.downstream(), [u, v]);
        assert_eq!(map.river_progress(u * half, v * half), 1.);
        assert_eq!(map.river_progress(-u * half, -v * half), 0.);
        outlets.insert([u, v]);
        let side = map.side;
        let along = |i: usize| {
            let x = (i % side) as i32 - half;
            let z = (i / side) as i32 - half;
            (half + x * u + z * v) * 256 / half
        };
        let (mut head, mut mouth) = (512, 0);
        for (i, river) in map.river.iter().enumerate() {
            if river.flow == [0, 0] {
                // Mask off still water. The current must connect on its own.
                map.tiles[i] = Terrain::Land;
                continue;
            }
            let [dx, dz] = river.flow.map(i32::from);
            assert!((125 * 125..=127 * 127).contains(&(dx * dx + dz * dz)));
            assert!(dx * u + dz * v > 0, "seed {seed}: upstream at {i}");
            assert_eq!(map.tiles[i], Terrain::Water);
            assert_eq!(water.regions[i], ocean);
            head = head.min(along(i));
            mouth = mouth.max(along(i));
        }
        assert!((96..180).contains(&head) && mouth > 420, "seed {seed}");
        assert_eq!(map.regions(Terrain::Water).count, 1, "seed {seed}");

        // Cut the channel back from the mouth. Two separate stretches
        // above a cut show a fork. Where they appear locates the join.
        let mut fork = None;
        for cut in [260, 225, 190] {
            for (i, tile) in map.tiles.iter_mut().enumerate() {
                if along(i) > cut {
                    *tile = Terrain::Land;
                }
            }
            let sizes = map.regions(Terrain::Water).sizes();
            if sizes.iter().filter(|&&s| s >= 5).count() == 2 {
                fork = Some(cut);
                break;
            }
        }
        networks.insert(fork);
    }
    assert_eq!(outlets.len(), 4);
    assert!(
        networks.contains(&None) && networks.len() >= 3,
        "{networks:?}"
    );
}

#[test]
fn inland_sea_has_a_wide_dry_rim_and_varied_islands() {
    let mut counts = std::collections::BTreeSet::new();
    for seed in [1, 99, 2024, 2, 3, 4, 5, 6, 7, 8] {
        let sea = GameMap::generate(MapKind::InlandSea, seed, 128);
        let land = sea.land_regions();
        let rim = land.regions[0];
        assert_ne!(rim, 0);
        for (i, &region) in land.regions.iter().enumerate() {
            let (x, z) = (i % sea.side, i / sea.side);
            if x.min(z).min(sea.side - 1 - x.max(z)) < sea.side / 8 {
                assert_eq!(region, rim, "seed {seed}: {x}, {z}");
            }
        }
        let count = land.sizes().iter().filter(|&&n| n >= 40).count() - 1;
        assert!((1..=4).contains(&count), "seed {seed}");
        counts.insert(count);
        let waters = sea.regions(Terrain::Water).sizes();
        assert_eq!(waters.iter().filter(|&&n| n >= 40).count(), 1);
    }
    assert!(counts.len() >= 3, "{counts:?}");
}

#[test]
fn two_separate_bays_reach_inland_from_different_pairs_of_shores() {
    let mut pairs = std::collections::BTreeSet::new();
    for seed in (0..12).chain([99, 2024]) {
        let mut map = GameMap::generate(MapKind::TwinBays, seed, 64);
        wide_mainland(&map, seed);
        let ocean = map.regions(Terrain::Water);
        let side = map.side;
        // Cut away the outer sea. Find the two arms that are left,
        // and the coast where each mouth is widest.
        let lo = side * 3 / 16;
        let hi = side - lo - 1;
        for (i, tile) in map.tiles.iter_mut().enumerate() {
            let (x, z) = (i % side, i / side);
            if x.min(z) < lo || x.max(z) > hi {
                *tile = Terrain::Land;
            }
        }
        let bays = map.regions(Terrain::Water);
        let mut coasts = Vec::new();
        for (i, size) in bays.sizes().into_iter().enumerate() {
            if size < 80 {
                continue;
            }
            let mut width = [0; 4];
            for n in lo..=hi {
                for (j, (x, z)) in [(n, lo), (hi, n), (n, hi), (lo, n)].into_iter().enumerate() {
                    let k = z * side + x;
                    if bays.regions[k] == i as u32 + 1 {
                        assert_eq!(ocean.regions[k], ocean.regions[0]);
                        width[j] += 1;
                    }
                }
            }
            let (coast, widest) = width
                .into_iter()
                .enumerate()
                .max_by_key(|&(_, w)| w)
                .unwrap();
            assert!(widest > 8, "seed {seed}");
            coasts.push(coast);
        }
        assert_eq!(coasts.len(), 2, "seed {seed}");
        let distance = coasts[0].abs_diff(coasts[1]);
        pairs.insert(distance.min(4 - distance));
    }
    assert_eq!(pairs.len(), 3, "same, adjacent and opposite coasts");
}
