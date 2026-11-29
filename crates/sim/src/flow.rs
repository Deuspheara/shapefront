//! Flow field over a coarse grid: BFS distance from a target cell, then per-cell steering
//! direction toward the lowest-distance neighbour. Buffers are allocated once; `compute`
//! reuses them.
use crate::{Fx, Vec2Fx};

const UNREACHED: u16 = u16::MAX;
/// 0.7071 in Fx bits, used so diagonal steps have ~unit length without a sqrt.
const DIAG: i32 = 2896;
/// 8 neighbours in fixed order (dx, dy).
const DIRS: [(i32, i32); 8] = [
    (0, -1),
    (1, 0),
    (0, 1),
    (-1, 0),
    (1, -1),
    (1, 1),
    (-1, 1),
    (-1, -1),
];

pub struct FlowField {
    cell_bits: u32,
    dim: usize,
    dist: Vec<u16>,
    queue: Vec<u32>,
    blocked: Vec<bool>,
    dir: Vec<Vec2Fx>,
}

impl FlowField {
    pub fn new(world_size: u32, cell_bits: u32) -> Self {
        let dim = world_size.div_ceil(1 << cell_bits).max(1) as usize;
        Self {
            cell_bits,
            dim,
            dist: vec![UNREACHED; dim * dim],
            queue: vec![0; dim * dim],
            blocked: vec![false; dim * dim],
            dir: vec![Vec2Fx::ZERO; dim * dim],
        }
    }

    fn coord(&self, v: Fx) -> usize {
        (v.to_bits() >> (12 + self.cell_bits)).clamp(0, self.dim as i32 - 1) as usize
    }

    pub fn set_blocked(&mut self, cx: usize, cy: usize, b: bool) {
        self.blocked[cy * self.dim + cx] = b;
    }

    /// Recompute toward `target` (world coords). Allocation-free.
    pub fn compute(&mut self, target: Vec2Fx) {
        let d = self.dim;
        self.dist.fill(UNREACHED);
        let t = self.coord(target.y) * d + self.coord(target.x);
        let (mut head, mut tail) = (0usize, 0usize);
        if !self.blocked[t] {
            self.dist[t] = 0;
            self.queue[tail] = t as u32;
            tail += 1;
        }
        while head < tail {
            let c = self.queue[head] as usize;
            head += 1;
            let (cx, cy) = ((c % d) as i32, (c / d) as i32);
            for &(dx, dy) in &DIRS[..4] {
                let (nx, ny) = (cx + dx, cy + dy);
                if nx < 0 || ny < 0 || nx >= d as i32 || ny >= d as i32 {
                    continue;
                }
                let n = ny as usize * d + nx as usize;
                if self.blocked[n] || self.dist[n] != UNREACHED {
                    continue;
                }
                self.dist[n] = self.dist[c] + 1;
                self.queue[tail] = n as u32;
                tail += 1;
            }
        }
        for c in 0..d * d {
            self.dir[c] = Vec2Fx::ZERO;
            if self.dist[c] == UNREACHED || self.dist[c] == 0 {
                continue;
            }
            let (cx, cy) = ((c % d) as i32, (c / d) as i32);
            let mut best = self.dist[c];
            for &(dx, dy) in &DIRS {
                let (nx, ny) = (cx + dx, cy + dy);
                if nx < 0 || ny < 0 || nx >= d as i32 || ny >= d as i32 {
                    continue;
                }
                let n = ny as usize * d + nx as usize;
                // No corner cutting past blocked cells.
                if dx != 0
                    && dy != 0
                    && (self.blocked[cy as usize * d + nx as usize]
                        || self.blocked[ny as usize * d + cx as usize])
                {
                    continue;
                }
                if self.dist[n] < best {
                    best = self.dist[n];
                    let s = if dx != 0 && dy != 0 { DIAG } else { 4096 };
                    self.dir[c] = Vec2Fx::new(Fx::from_bits(dx * s), Fx::from_bits(dy * s));
                }
            }
        }
    }

    /// Steering direction at a world position (zero at target / unreachable).
    pub fn dir_at(&self, p: Vec2Fx) -> Vec2Fx {
        self.dir[self.coord(p.y) * self.dim + self.coord(p.x)]
    }

    /// BFS cell distance at a world position (`u16::MAX` if unreachable).
    pub fn dist_at(&self, p: Vec2Fx) -> u16 {
        self.dist[self.coord(p.y) * self.dim + self.coord(p.x)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32, y: i32) -> Vec2Fx {
        Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
    }

    #[test]
    fn points_toward_target() {
        let mut f = FlowField::new(128, 4); // 8x8
        f.compute(p(120, 8));
        assert_eq!(f.dist_at(p(120, 8)), 0);
        let d = f.dir_at(p(8, 8));
        assert!(d.x > Fx::ZERO);
    }

    #[test]
    fn routes_around_wall() {
        let mut f = FlowField::new(128, 4);
        for cy in 0..7 {
            f.set_blocked(4, cy, true);
        }
        f.compute(p(120, 8));
        // Start left of wall near top: must go down (gap at cy=7), not straight through.
        assert!(f.dist_at(p(8, 8)) > 7);
        assert!(f.dir_at(p(8, 8)).y > Fx::ZERO || f.dir_at(p(8, 8)).x > Fx::ZERO);
    }

    #[test]
    fn unreachable_is_zero() {
        let mut f = FlowField::new(64, 4);
        for i in 0..4 {
            f.set_blocked(2, i, true);
        }
        f.compute(p(60, 8));
        assert_eq!(f.dist_at(p(8, 8)), u16::MAX);
        assert_eq!(f.dir_at(p(8, 8)), Vec2Fx::ZERO);
    }
}
