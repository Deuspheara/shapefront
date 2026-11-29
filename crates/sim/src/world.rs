//! Sim world: tick counter, RNG, SoA units and spatial hash. Behaviour is placeholder until TRA-22.
use crate::{Fx, SimRng, SpatialHash, StateHasher, Units, Vec2Fx};

pub const TICK_HZ: u32 = 30;

pub struct Sim {
    pub tick: u64,
    rng: SimRng,
    pub units: Units,
    pub grid: SpatialHash,
}

pub const WORLD_SIZE: u32 = 1024;
const CELL_BITS: u32 = 4; // 16-unit cells
const SEPARATION_RADIUS_BITS: i32 = 2 << 12; // 2.0 units, raw bits

impl Sim {
    pub fn new(seed: u64, units: usize) -> Self {
        let mut rng = SimRng::new(seed);
        let mut u = Units::with_capacity(units);
        for i in 0..units {
            let p = Vec2Fx::new(
                Fx::from_int(rng.below(WORLD_SIZE) as i32),
                Fx::from_int(rng.below(WORLD_SIZE) as i32),
            );
            let v = Vec2Fx::new(
                Fx::from_bits(rng.below(8192) as i32 - 4096),
                Fx::from_bits(rng.below(8192) as i32 - 4096),
            );
            u.push(p, v, 100, (i % 2) as u8);
        }
        let mut grid = SpatialHash::new(WORLD_SIZE, CELL_BITS, units);
        grid.rebuild(&u.pos_x, &u.pos_y);
        Self {
            tick: 0,
            rng,
            units: u,
            grid,
        }
    }

    /// Advance one fixed tick (1/TICK_HZ s). Allocation-free.
    pub fn step(&mut self) {
        let radius = Fx::from_bits(SEPARATION_RADIUS_BITS);
        let max = Fx::from_int(WORLD_SIZE as i32 - 1);
        for i in 0..self.units.len() {
            // Count close neighbours; crowded units slow down.
            let mut near = 0i32;
            let (px, py) = (&self.units.pos_x, &self.units.pos_y);
            self.grid
                .query(px, py, Vec2Fx::new(px[i], py[i]), radius, |_| near += 1);
            let slow = if near > 3 { 2 } else { 0 };
            let mut v = self.units.vel(i);
            v = Vec2Fx::new(
                Fx::from_bits(v.x.to_bits() >> slow),
                Fx::from_bits(v.y.to_bits() >> slow),
            );
            let mut p = self.units.pos(i) + v;
            let mut v = self.units.vel(i);
            // Bounce off world edges.
            if p.x < Fx::ZERO || p.x > max {
                v.x = -v.x;
                p.x = p.x.max(Fx::ZERO).min(max);
            }
            if p.y < Fx::ZERO || p.y > max {
                v.y = -v.y;
                p.y = p.y.max(Fx::ZERO).min(max);
            }
            if self.rng.below(64) == 0 {
                v = Vec2Fx::new(v.y, -v.x);
            }
            self.units.pos_x[i] = p.x;
            self.units.pos_y[i] = p.y;
            self.units.vel_x[i] = v.x;
            self.units.vel_y[i] = v.y;
        }
        self.grid.rebuild(&self.units.pos_x, &self.units.pos_y);
        self.tick += 1;
    }

    /// Hash of full sim state in fixed order.
    pub fn state_hash(&self) -> u64 {
        let mut h = StateHasher::new();
        h.write_u64(self.tick);
        h.write_u32(self.rng.clone().next_u32());
        let u = &self.units;
        for i in 0..u.len() {
            h.write_i32(u.pos_x[i].to_bits());
            h.write_i32(u.pos_y[i].to_bits());
            h.write_i32(u.vel_x[i].to_bits());
            h.write_i32(u.vel_y[i].to_bits());
            h.write_i32(u.hp[i]);
            h.write_bytes(&[u.team[i]]);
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
