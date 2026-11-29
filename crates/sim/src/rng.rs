//! Seeded PCG32 wrapper. Owned by the sim; never use OS entropy.
use rand_core::Rng;
use rand_pcg::Pcg32;

#[derive(Clone, Debug)]
pub struct SimRng(Pcg32);

impl SimRng {
    pub fn new(seed: u64) -> Self {
        // Stream fixed so a single u64 seed fully determines the sequence.
        Self(Pcg32::new(seed, 0xDA3E_39CB_94B9_5BDB))
    }
    pub fn next_u32(&mut self) -> u32 {
        self.0.next_u32()
    }
    /// Uniform in [0, n) via widening multiply (no modulo bias loop, deterministic).
    pub fn below(&mut self, n: u32) -> u32 {
        ((self.next_u32() as u64 * n as u64) >> 32) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_seed_same_stream() {
        let mut a = SimRng::new(7);
        let mut b = SimRng::new(7);
        for _ in 0..100 {
            assert_eq!(a.next_u32(), b.next_u32());
        }
        assert_ne!(SimRng::new(1).next_u32(), SimRng::new(2).next_u32());
    }
    #[test]
    fn below_in_range() {
        let mut r = SimRng::new(3);
        for _ in 0..1000 {
            assert!(r.below(10) < 10);
        }
    }
}
