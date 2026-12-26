//! Regional maps as recorded by saved matches through 0.15.
//! Keep these coordinates and the order of the random draws intact.

use super::waterways::{sample, shore};
use super::{fbm, smooth, value_noise, MapKind, RiverTile, Rng, Terrain};

pub(super) fn generate(kind: MapKind, seed: u64, half: i32) -> (Vec<Terrain>, Vec<RiverTile>) {
    let side = (2 * half + 1) as usize;
    let scale = half as f32 / 256.0;
    let mut rng = Rng(seed ^ 0x7265_6769_6f6e);
    let coast_seed = rng.next() as u32;
    let mut tiles = Vec::with_capacity(side * side);
    for z in 0..side {
        for x in 0..side {
            tiles.push(coast(kind, coast_seed, x as f32 / scale, z as f32 / scale));
        }
    }
    let river = if kind == MapKind::Riverlands {
        rivers(&mut rng, scale, side, &mut tiles)
    } else {
        Vec::new()
    };
    (tiles, river)
}

fn coast(kind: MapKind, seed: u32, x: f32, z: f32) -> Terrain {
    // Keep a continuous sailing lane around the outer coast. Inland Sea
    // instead has an unbroken rim of land.
    let edge = x.min(z).min(512.0 - x).min(512.0 - z);
    if edge <= 12.0 {
        return if kind == MapKind::InlandSea {
            Terrain::Land
        } else {
            Terrain::Water
        };
    }
    // Warp the whole coast on a broad scale, then break up the shoreline
    // on a finer one. Skew the noise grid to avoid axis-aligned inlets.
    let noise =
        |size, salt| 2.0 * fbm((x + 0.55 * z) / size, (z - 0.55 * x) / size, seed ^ salt) - 1.0;
    let u = x + 35.0 * noise(110.0, 0x51);
    let v = z + 35.0 * noise(100.0, 0xa7);
    let detail = 10.0 * noise(22.0, 0x3c);
    let (a, b) = ((u - 256.0).abs() / 227.0, (v - 256.0).abs() / 220.0);
    let mainland = 75.0 * (1.0 - a * a * a - b * b * b);
    let land = match kind {
        MapKind::Riverlands => {
            // A broad tidal basin opens the river mouth to the outer sea.
            let inlet = shore(u, v, &[(245., 492., 78., 94.), (298., 457., 39., 60.)]);
            // Keep both sources inland even when the outer coast cuts deep.
            let headwaters = shore(x, z, &[(140., 112., 84., 57.), (382., 112., 84., 57.)]);
            mainland.max(-headwaters).min(inlet)
        }
        MapKind::InlandSea => {
            let sea = shore(
                u,
                v,
                &[
                    (255., 137., 62., 87.),
                    (276., 241., 119., 113.),
                    (227., 320., 87., 85.),
                    (199., 360., 51., 56.),
                    (325., 174., 55., 61.),
                ],
            );
            let islands = shore(
                u,
                v,
                &[
                    (296., 235., 22., 28.),
                    (237., 199., 12., 17.),
                    (222., 330., 19., 13.),
                ],
            );
            sea.max(-islands)
        }
        MapKind::TwinBays => {
            // Opposing hooks leave a wide land bridge between their tips.
            let bays = shore(
                u,
                v,
                &[
                    (237., -8., 81., 175.),
                    (262., 122., 53., 95.),
                    (279., 479., 79., 147.),
                    (249., 391., 55., 89.),
                ],
            );
            mainland.min(bays)
        }
        _ => unreachable!("only regional maps have regional coastlines"),
    };
    if land + detail > 0.0 {
        Terrain::Land
    } else {
        Terrain::Water
    }
}

fn rivers(rng: &mut Rng, scale: f32, side: usize, tiles: &mut [Terrain]) -> Vec<RiverTile> {
    let seed = rng.next() as u32;
    // Move the whole watershed as well as individual bends. Both arms and
    // the trunk share exactly the same confluence, even on small maps.
    let shift = rng.range(-15., 15.);
    let mut bend = |x, z, spread: f32| {
        (
            x + shift + rng.range(-spread, spread),
            z + rng.range(-5., 5.),
        )
    };
    let join = bend(254., 230., 6.);
    let left = [
        bend(133., 92., 12.),
        bend(149., 107., 12.),
        bend(196., 112., 12.),
        bend(171., 153., 14.),
        bend(218., 173., 10.),
        bend(212., 197., 9.),
        bend(251., 209., 6.),
        join,
    ];
    let right = [
        bend(390., 92., 12.),
        bend(356., 113., 12.),
        bend(374., 142., 12.),
        bend(344., 151., 10.),
        bend(287., 171., 12.),
        bend(303., 199., 8.),
        join,
    ];
    let trunk = [
        join,
        bend(252., 255., 9.),
        bend(207., 263., 15.),
        bend(208., 297., 15.),
        bend(241., 319., 15.),
        bend(284., 329., 16.),
        bend(251., 372., 15.),
        bend(274., 398., 11.),
        (248., 432.), // The current continues into the bay at the mouth.
    ];
    let mut river = vec![RiverTile::default(); tiles.len()];
    let mut depth = vec![0.0f32; tiles.len()];
    for (path, tidal) in [(&left[..], false), (&right[..], false), (&trunk[..], true)] {
        sample(path, scale, |x, z, flow| {
            let radius = if tidal {
                5.0 + (z - 230.) / 64.0 + 14.0 * smooth(((z - 339.) / 80.).clamp(0., 1.))
            } else {
                2.1 + (z - 90.) / 70.
            };
            let ripple = 0.90 + 0.20 * value_noise(x / 18., z / 18., seed);
            let radius = (radius * ripple * scale).max(1.05);
            let (x, z) = (x * scale, z * scale);
            let bounds = |v: f32| (v - radius) as usize..=((v + radius) as usize).min(side - 1);
            for row in bounds(z) {
                for col in bounds(x) {
                    let k = row * side + col;
                    let (u, v) = (col as f32 - x, row as f32 - z);
                    let d = radius * radius - (u * u + v * v);
                    if d > depth[k] {
                        depth[k] = d;
                        river[k].flow = flow;
                        tiles[k] = Terrain::Water;
                    }
                }
            }
        });
    }
    river
}
