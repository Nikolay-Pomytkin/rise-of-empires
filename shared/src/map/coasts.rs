//! Large features of the naval maps. Pick them before looking for starts,
//! so a city placed by the shore sees the same coast as the finished map.

use super::{smooth, Rng, COMPASS};

/// Two sounds along the channel. Their outer banks bite into opposite
/// continents, leaving room for landings on either side of a narrower run.
pub(super) struct Strait {
    narrow: f32,
    lean: f32,
    offset: f32,
    bend: f32,
    sounds: [Sound; 2],
}

struct Sound {
    at: f32,
    reach: f32,
    width: f32,
}

impl Strait {
    pub(super) fn new(seed: u32) -> Self {
        let mut rng = Rng(u64::from(seed) ^ 0x7374_7261_6974);
        let neck = rng.range(-0.22, 0.22);
        let bend = if rng.next() & 1 == 0 { 0.85 } else { -0.85 };
        let mut sound = |side: f32| {
            let distance = rng.range(0.27, 0.7);
            Sound {
                at: neck + side * distance,
                reach: distance * rng.range(0.83, 1.25),
                width: rng.range(0.085, 0.165),
            }
        };
        let sounds = [sound(-1.), sound(1.)];
        Self {
            narrow: rng.range(0.083, 0.14),
            lean: rng.range(-0.095, 0.095),
            offset: rng.range(-0.045, 0.045),
            bend,
            sounds,
        }
    }

    /// Centre and half-width in tiles. Even on the outside of a bend,
    /// the bank recedes from the sailing lane down the middle.
    pub(super) fn section(&self, along: f32, half: f32) -> (f32, f32) {
        let t = along / half;
        let swell = |s: &Sound| {
            let r = ((t - s.at) / s.reach).abs().min(1.);
            s.width * (1. - smooth(r))
        };
        let (a, b) = (swell(&self.sounds[0]), swell(&self.sounds[1]));
        let centre = self.offset + self.lean * t.clamp(-1., 1.) + self.bend * (a - b);
        let width = (self.narrow + a + b).max(centre.abs() + 0.075);
        (half * centre, half * width)
    }
}

/// A longer axis and a bay on one side of each island. Only its outline
/// changes. The straits are still measured between the original centres.
pub(super) struct Island {
    axis: (f32, f32),
    stretch: f32,
    mouth: f32,
    depth: f32,
}

impl Island {
    pub(super) fn new(rng: &mut Rng) -> Self {
        Self {
            axis: COMPASS[rng.next() as usize % COMPASS.len()],
            stretch: rng.range(0.10, 0.24),
            mouth: rng.range(-0.48, 0.48),
            depth: rng.range(0.16, 0.46),
        }
    }

    /// Coordinates relative to the island centre, in island radii.
    pub(super) fn radius(&self, x: f32, z: f32) -> f32 {
        let (dx, dz) = self.axis;
        let along = dx * x + dz * z;
        let across = dx * z - dz * x;
        let bay = smooth((1. - 2. * (along - self.mouth).abs()).max(0.));
        1.04 + self.stretch * (along.abs() - across.abs()) - self.depth * bay * across.max(0.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{islands, split, Split, Terrain};

    #[test]
    fn both_sounds_have_room_to_land_and_a_clear_run_between_them() {
        for seed in 0..16 {
            let channel = Strait::new(seed);
            for sound in &channel.sounds {
                let (_, width) = channel.section(sound.at * 256., 256.);
                assert!(width >= (channel.narrow + 0.08) * 256.);
            }
            for along in -362..=362 {
                let (centre, width) = channel.section(along as f32, 256.);
                assert!(width - centre.abs() >= 14.);
            }
        }
        // Check the finished channel after coastal noise and city clearing.
        for axis in [Split::EastWest, Split::NorthSouth] {
            let (tiles, _) = split(17, 256, 8, axis, false);
            for (i, tile) in tiles.iter().enumerate() {
                let (x, z) = ((i % 513) as f32 - 256., (i / 513) as f32 - 256.);
                if axis.rotate(x, z).0.abs() <= 10. {
                    assert_eq!(*tile, Terrain::Water);
                }
            }
        }
    }

    #[test]
    fn island_shapes_change_without_losing_their_interiors() {
        let (old, _) = islands(31, 256, 4, false, true);
        let (new, starts) = islands(31, 256, 4, false, false);
        let changed = old.iter().zip(&new).filter(|(a, b)| a != b).count();
        assert!(changed > old.len() / 40);
        for (x, z) in starts {
            for (dx, dz) in COMPASS {
                let i = (256. + z + dz * 14.).round() as usize * 513
                    + (256. + x + dx * 14.).round() as usize;
                assert_eq!(new[i], Terrain::Land);
            }
        }
    }
}
