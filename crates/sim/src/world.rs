//! Minimal sim world: tick counter, RNG, and a placeholder entity set to be replaced by
//! SoA storage (TRA-21).
use crate::{Fx, SimRng, StateHasher, Vec2Fx};

pub const TICK_HZ: u32 = 30;

#[derive(Clone, Debug)]
pub struct Sim {
    pub tick: u64,
    rng: SimRng,
    pub pos: Vec<Vec2Fx>,
    pub vel: Vec<Vec2Fx>,
}

impl Sim {
    pub fn new(seed: u64, units: usize) -> Self {
        let mut rng = SimRng::new(seed);
        let mut pos = Vec::with_capacity(units);
        let mut vel = Vec::with_capacity(units);
        for _ in 0..units {
            let p = Vec2Fx::new(
                Fx::from_int(rng.below(1000) as i32),
                Fx::from_int(rng.below(1000) as i32),
            );
            let v = Vec2Fx::new(
                Fx::from_bits(rng.below(8192) as i32 - 4096),
                Fx::from_bits(rng.below(8192) as i32 - 4096),
            );
            pos.push(p);
            vel.push(v);
        }
        Self {
            tick: 0,
            rng,
            pos,
            vel,
        }
    }

    /// Advance one fixed tick (1/TICK_HZ s).
    pub fn step(&mut self) {
        for i in 0..self.pos.len() {
            self.pos[i] = self.pos[i] + self.vel[i];
            if self.rng.below(64) == 0 {
                self.vel[i] = Vec2Fx::new(self.vel[i].y, -self.vel[i].x);
            }
        }
        self.tick += 1;
    }

    /// Hash of full sim state in fixed order.
    pub fn state_hash(&self) -> u64 {
        let mut h = StateHasher::new();
        h.write_u64(self.tick);
        h.write_u32(self.rng.clone().next_u32());
        for (p, v) in self.pos.iter().zip(&self.vel) {
            h.write_i32(p.x.to_bits());
            h.write_i32(p.y.to_bits());
            h.write_i32(v.x.to_bits());
            h.write_i32(v.y.to_bits());
        }
        h.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(seed: u64, ticks: u32) -> Vec<u64> {
        let mut s = Sim::new(seed, 500);
        (0..ticks)
            .map(|_| {
                s.step();
                s.state_hash()
            })
            .collect()
    }

    #[test]
    fn same_seed_same_hash() {
        assert_eq!(run(42, 200), run(42, 200));
    }

    #[test]
    fn different_seed_differs() {
        assert_ne!(run(1, 10), run(2, 10));
    }
}
