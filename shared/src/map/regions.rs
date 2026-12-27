//! Regional layouts. Draw the coast and the courses of the rivers once
//! on a 513×513 design grid, then scale them with the map.

use super::waterways::{sample, shore};
use super::{fbm, smooth, value_noise, MapKind, RiverTile, Rng, Terrain};

type Point = (f32, f32);
type Oval = (f32, f32, f32, f32);

#[derive(Default)]
struct Layout {
    enclosed: bool,
    water: Vec<Oval>,
    islands: Vec<Oval>,
    // The main river comes last, after any tributaries.
    channels: Vec<Vec<Point>>,
}

fn river_turns(seed: u64) -> usize {
    (Rng(seed ^ 0x7469_6465).next() % 4) as usize
}

/// Direction from the headwaters to the coast, for the current and banks.
pub(super) fn downstream(seed: u64) -> [i32; 2] {
    [[0, 1], [-1, 0], [0, -1], [1, 0]][river_turns(seed)]
}

fn rotate((x, z): Point, quarters: usize) -> Point {
    match quarters % 4 {
        0 => (x, z),
        1 => (512. - z, x),
        2 => (512. - x, 512. - z),
        _ => (z, 512. - x),
    }
}

fn turn((x, z, rx, rz): Oval, quarters: usize) -> Oval {
    let (x, z) = rotate((x, z), quarters);
    if quarters.is_multiple_of(2) {
        (x, z, rx, rz)
    } else {
        (x, z, rz, rx)
    }
}

pub(super) fn generate(kind: MapKind, seed: u64, half: i32) -> (Vec<Terrain>, Vec<RiverTile>) {
    let side = (2 * half + 1) as usize;
    let scale = half as f32 / 256.0;
    let mut rng = Rng(seed ^ 0x7265_6769_6f6e);
    let coast_seed = rng.next() as u32;
    let layout = match kind {
        MapKind::Riverlands => riverlands(&mut rng, river_turns(seed)),
        MapKind::InlandSea => inland_sea(&mut rng),
        MapKind::TwinBays => twin_bays(&mut rng),
        _ => unreachable!("only regional maps have regional coastlines"),
    };
    let mut tiles = Vec::with_capacity(side * side);
    for z in 0..side {
        for x in 0..side {
            tiles.push(layout.coast(coast_seed, x as f32 / scale, z as f32 / scale));
        }
    }
    let river = if layout.channels.is_empty() {
        Vec::new()
    } else {
        layout.rivers(&mut rng, scale, side, downstream(seed), &mut tiles)
    };
    (tiles, river)
}

fn inland_sea(rng: &mut Rng) -> Layout {
    // A broad basin with two to four arms. With two, they can be at
    // opposite ends or round a corner from one another.
    let mut layout = Layout {
        enclosed: true,
        ..Layout::default()
    };
    let (x, z) = (rng.range(229., 283.), rng.range(229., 283.));
    layout
        .water
        .push((x, z, rng.range(88., 119.), rng.range(86., 115.)));
    let arms = 2 + (rng.next() % 3) as usize;
    let first = (rng.next() % 4) as usize;
    let diagonal = rng.next().is_multiple_of(2);
    let step = if arms == 2 && rng.next().is_multiple_of(2) {
        2
    } else {
        1
    };
    for i in 0..arms {
        let (along, across) = if diagonal {
            (rng.range(56., 95.), rng.range(55., 99.))
        } else {
            (rng.range(78., 118.), rng.range(-44., 44.))
        };
        let lobe = (
            256. + across,
            256. + along,
            rng.range(56., 94.),
            rng.range(58., 86.),
        );
        let (u, v, rx, rz) = turn(lobe, first + i * step);
        let shift = |a: f32, b: f32| (a + b - 256.).clamp(148., 364.);
        layout.water.push((shift(x, u), shift(z, v), rx, rz));
    }

    // Each occupied arm has room to sail round its island. Draw without
    // replacement so two islands cannot close the same channel.
    let mut sites: Vec<_> = layout.water.iter().map(|&(x, z, ..)| (x, z)).collect();
    let count = 1 + (rng.next() % sites.len().min(4) as u64) as usize;
    for _ in 0..count {
        let at = (rng.next() % sites.len() as u64) as usize;
        let (x, z) = sites.swap_remove(at);
        let (rx, rz) = (rng.range(14., 28.), rng.range(14., 28.));
        layout.islands.push((x, z, rx, rz));
        if rng.next().is_multiple_of(2) {
            layout.islands.push((
                x + rng.range(-16., 16.),
                z + rng.range(-16., 16.),
                rz * 0.7,
                rx * 0.7,
            ));
        }
    }
    layout
}

fn twin_bays(rng: &mut Rng) -> Layout {
    let mut layout = Layout::default();
    let coast = (rng.next() % 4) as usize;
    // Distances along a coast run clockwise. Stagger the heads even
    // when the mouths are on the same shore.
    let (other, a, b) = match rng.next() % 3 {
        0 => (0, rng.range(145., 162.), rng.range(350., 367.)),
        1 => (1, rng.range(151., 242.), rng.range(265., 354.)),
        _ => (2, rng.range(160., 253.), rng.range(160., 253.)),
    };
    let short = rng.range(146., 179.);
    let long = rng.range(188., 221.);
    let (left, right) = if rng.next().is_multiple_of(2) {
        (short, long)
    } else {
        (long, short)
    };
    for (edge, x, depth) in [(coast, a, left), (coast + other, b, right)] {
        let width = rng.range(48., 68.);
        let reach = rng.range(52., 75.);
        let bend = if other == 0 { 15. } else { 39. };
        let tip = (x + rng.range(-bend, bend)).clamp(153., 359.);
        let mouth = (x, 36., width, depth * 0.58);
        let head = (tip, depth - reach, rng.range(35., 53.), reach);
        layout.water.extend([turn(mouth, edge), turn(head, edge)]);
    }
    layout
}

fn riverlands(rng: &mut Rng, quarters: usize) -> Layout {
    let mut layout = Layout::default();
    // Draw from the headwaters towards increasing z. Turn the inlet
    // and the control points together, before sampling the current.
    let mouth = rng.range(163., 349.);
    let inlet = (mouth, 486., rng.range(60., 89.), rng.range(80., 105.));
    let cove = (
        mouth + rng.range(-52., 52.),
        453.,
        rng.range(33., 56.),
        rng.range(44., 73.),
    );
    layout
        .water
        .extend([turn(inlet, quarters), turn(cove, quarters)]);

    let head = if rng.next().is_multiple_of(3) {
        (rng.range(128., 384.), rng.range(112., 165.))
    } else {
        let join = (rng.range(185., 327.), rng.range(200., 302.));
        let high = rng.range(112., 142.);
        let low = rng.range(high + 25., (join.1 - 32.).min(222.));
        let heights = if rng.next().is_multiple_of(2) {
            [high, low]
        } else {
            [low, high]
        };
        for (sign, z) in [-1., 1.].into_iter().zip(heights) {
            let x = 256. + sign * rng.range(84., 133.);
            let mut arm = vec![(x, z)];
            // Keep each arm on its own side until they meet.
            for t in [0.24, 0.48, 0.76] {
                let bend = x + (join.0 - x) * t + rng.range(-39., 39.);
                let across = (sign * (bend - join.0)).max(26.);
                arm.push((
                    (join.0 + sign * across).clamp(107., 405.),
                    z + (join.1 - z) * t,
                ));
            }
            arm.push(join);
            layout.channels.push(arm);
        }
        join
    };

    let mut trunk = vec![head];
    let mut sign = if rng.next().is_multiple_of(2) {
        1.
    } else {
        -1.
    };
    let mut z = head.1 + rng.range(21., 45.);
    while z < 384. {
        let t = (z - head.1) / (410. - head.1);
        let x = head.0 + (mouth - head.0) * t + sign * rng.range(27., 99.);
        trunk.push((x.clamp(113., 399.), z));
        z += rng.range(31., 64.);
        sign = -sign;
    }
    trunk.extend([(mouth, 409.), (mouth, 444.)]);
    layout.channels.push(trunk);
    for point in layout.channels.iter_mut().flatten() {
        *point = rotate(*point, quarters);
    }
    layout
}

impl Layout {
    fn coast(&self, seed: u32, x: f32, z: f32) -> Terrain {
        let edge = x.min(z).min(512. - x).min(512. - z);
        if self.enclosed && edge <= 64. {
            return Terrain::Land;
        }
        if !self.enclosed && edge <= 12. {
            return Terrain::Water;
        }
        let noise =
            |size, salt| 2.0 * fbm((x + 0.55 * z) / size, (z - 0.55 * x) / size, seed ^ salt) - 1.0;
        let u = x + 35. * noise(110., 0x51);
        let v = z + 35. * noise(100., 0xa7);
        let detail = 10. * noise(22., 0x3c);
        let water = shore(u, v, &self.water);
        let land = if self.enclosed {
            // Push the tips back gradually so the dry rim has no straight cuts.
            let rim = 42. * smooth(((100. - edge) / 36.).clamp(0., 1.));
            (water + rim).max(-shore(u, v, &self.islands))
        } else {
            let (a, b) = ((u - 256.) / 227., (v - 256.) / 224.);
            let mainland = 62. * (1. - a * a * a * a - b * b * b * b);
            mainland.min(water)
        };
        if land + detail > 0. {
            Terrain::Land
        } else {
            Terrain::Water
        }
    }

    fn rivers(
        &self,
        rng: &mut Rng,
        scale: f32,
        side: usize,
        [dx, dz]: [i32; 2],
        tiles: &mut [Terrain],
    ) -> Vec<RiverTile> {
        let seed = rng.next() as u32;
        let mut river = vec![RiverTile::default(); tiles.len()];
        let mut depth = vec![0.0f32; tiles.len()];
        let along = |x: f32, z: f32| 256. + (x - 256.) * dx as f32 + (z - 256.) * dz as f32;
        for (i, path) in self.channels.iter().enumerate() {
            let tidal = i + 1 == self.channels.len();
            let head = along(path[0].0, path[0].1);
            // The radius scales with the map. At full size even the
            // longest bend already has overlapping stamps.
            sample(path, scale.min(1.), |x, z, flow| {
                let s = along(x, z);
                let width = if tidal {
                    let start = if i == 0 { 2.6 } else { 5. };
                    start + (s - head) / 53. + 13. * smooth(((s - 339.) / 80.).clamp(0., 1.))
                } else {
                    2.2 + (s - head) / 72.
                };
                let ripple = 0.90 + 0.20 * value_noise(x / 18., z / 18., seed);
                let radius = (width * ripple * scale).max(1.05);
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
}

#[cfg(test)]
mod tests;
