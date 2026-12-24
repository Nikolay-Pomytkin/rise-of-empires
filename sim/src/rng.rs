//! Deterministic random number generator
//!
//! Uses Xoshiro128++ for fast, deterministic random numbers.
//! The RNG is seeded once at simulation start and produces
//! identical sequences given the same seed.

use bevy_ecs::prelude::*;
use rand::Rng;
use rand_core::SeedableRng;

#[cfg(feature = "deterministic_rng")]
use rand_xoshiro::Xoshiro128PlusPlus;

/// Deterministic RNG resource for the simulation
#[derive(Resource)]
pub struct SimRng {
    #[cfg(feature = "deterministic_rng")]
    rng: Xoshiro128PlusPlus,

    #[cfg(not(feature = "deterministic_rng"))]
    rng: rand::rngs::StdRng,

    seed: u64,
}

impl SimRng {
    pub fn new(seed: u64) -> Self {
        Self {
            #[cfg(feature = "deterministic_rng")]
            rng: Xoshiro128PlusPlus::seed_from_u64(seed),

            #[cfg(not(feature = "deterministic_rng"))]
            rng: rand::rngs::StdRng::seed_from_u64(seed),

            seed,
        }
    }

    /// Reset the RNG to its initial state
    pub fn reset(&mut self) {
        #[cfg(feature = "deterministic_rng")]
        {
            self.rng = Xoshiro128PlusPlus::seed_from_u64(self.seed);
        }

        #[cfg(not(feature = "deterministic_rng"))]
        {
            self.rng = rand::rngs::StdRng::seed_from_u64(self.seed);
        }
    }

    /// Get the seed used to initialize this RNG
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Get the current seed (for saving game state)
    pub fn current_seed(&self) -> u64 {
        self.seed
    }

    /// Set a new seed and reinitialize the RNG
    pub fn set_seed(&mut self, seed: u64) {
        self.seed = seed;
        self.reset();
    }

    /// Two values derived from the current generator state, without advancing it.
    ///
    /// Used by the state hash so runs that consumed a different amount of
    /// randomness are told apart.
    pub fn fingerprint(&self) -> [u64; 2] {
        let mut probe = self.rng.clone();
        [probe.random(), probe.random()]
    }

    /// Generate a random f32 in [0, 1)
    pub fn random(&mut self) -> f32 {
        self.rng.random()
    }

    /// Generate a random f32 in [min, max)
    pub fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        self.rng.random_range(min..max)
    }

    /// Generate a random i32 in [min, max)
    pub fn range_i32(&mut self, min: i32, max: i32) -> i32 {
        self.rng.random_range(min..max)
    }

    /// Generate a random u32 in [min, max)
    pub fn range_u32(&mut self, min: u32, max: u32) -> u32 {
        self.rng.random_range(min..max)
    }

    /// Generate a random u64
    pub fn next_u64(&mut self) -> u64 {
        self.rng.random()
    }

    /// Generate a random bool with given probability
    pub fn chance(&mut self, probability: f32) -> bool {
        self.random() < probability
    }
}

/// SplitMix64: small, fast, and identical everywhere. For what is drawn from
/// a match's seed as it is set up (where the trees and fish are, who the
/// computer opponents are), each thing with a generator of its own, so none
/// moves with another.
pub(crate) struct SplitMix(pub(crate) u64);

impl SplitMix {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number from 0 up to but not including `bound`, which isn't 0. The
    /// same on machines of any width.
    pub(crate) fn below(&mut self, bound: usize) -> usize {
        ((self.next() >> 32) % bound as u64) as usize
    }
}

impl Default for SimRng {
    fn default() -> Self {
        Self::new(12345)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_determinism() {
        let mut rng1 = SimRng::new(42);
        let mut rng2 = SimRng::new(42);

        for _ in 0..1000 {
            assert_eq!(rng1.next_u64(), rng2.next_u64());
        }
    }

    #[test]
    fn test_different_seeds() {
        let mut rng1 = SimRng::new(42);
        let mut rng2 = SimRng::new(43);

        // Very unlikely to be equal with different seeds
        let seq1: Vec<u64> = (0..10).map(|_| rng1.next_u64()).collect();
        let seq2: Vec<u64> = (0..10).map(|_| rng2.next_u64()).collect();

        assert_ne!(seq1, seq2);
    }

    #[test]
    fn test_reset() {
        let mut rng = SimRng::new(42);

        let first_run: Vec<u64> = (0..10).map(|_| rng.next_u64()).collect();

        rng.reset();

        let second_run: Vec<u64> = (0..10).map(|_| rng.next_u64()).collect();

        assert_eq!(first_run, second_run);
    }
}
