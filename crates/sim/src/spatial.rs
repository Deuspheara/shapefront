//! Uniform spatial hash (grid) built by stable counting sort.
//!
//! All buffers are allocated once in `new`; `rebuild` and `query` never allocate.
//! Items within a cell are in ascending index order and cells are visited in row-major
//! order, so query results are deterministic.
use crate::{Fx, Vec2Fx};

pub struct SpatialHash {
    cell_bits: u32, // cell size = 1 << cell_bits world units
    w: usize,
    h: usize,
    cell_start: Vec<u32>, // len w*h + 1
    cursor: Vec<u32>,     // scratch, len w*h
    items: Vec<u32>,      // len capacity
    cell_of: Vec<u32>,    // scratch, len capacity
    count: usize,
}

impl SpatialHash {
    /// `world_size` world units per side (positions clamp into the grid),
    /// cell size = `1 << cell_bits`, `capacity` = max units.
    pub fn new(world_size: u32, cell_bits: u32, capacity: usize) -> Self {
        let cs = 1u32 << cell_bits;
        let dim = world_size.div_ceil(cs).max(1) as usize;
        Self {
            cell_bits,
            w: dim,
            h: dim,
            cell_start: vec![0; dim * dim + 1],
            cursor: vec![0; dim * dim],
            items: vec![0; capacity],
            cell_of: vec![0; capacity],
            count: 0,
        }
    }

    fn cell_coord(&self, v: Fx, dim: usize) -> usize {
        let c = v.to_bits() >> (12 + self.cell_bits);
        c.clamp(0, dim as i32 - 1) as usize
    }

    /// Rebuild from SoA positions. Panics if more units than capacity.
    pub fn rebuild(&mut self, pos_x: &[Fx], pos_y: &[Fx]) {
        let n = pos_x.len();
        assert!(n <= self.items.len(), "spatial hash capacity exceeded");
        self.count = n;
        self.cell_start.fill(0);
        for i in 0..n {
            let c = self.cell_coord(pos_y[i], self.h) * self.w + self.cell_coord(pos_x[i], self.w);
            self.cell_of[i] = c as u32;
            self.cell_start[c + 1] += 1;
        }
        for c in 0..self.w * self.h {
            self.cell_start[c + 1] += self.cell_start[c];
        }
        self.cursor
            .copy_from_slice(&self.cell_start[..self.w * self.h]);
        for i in 0..n {
            let c = self.cell_of[i] as usize;
            self.items[self.cursor[c] as usize] = i as u32;
            self.cursor[c] += 1;
        }
    }

    /// Call `f(index)` for every unit within `radius` of `center` (inclusive), in
    /// deterministic order. Allocation-free.
    pub fn query(
        &self,
        pos_x: &[Fx],
        pos_y: &[Fx],
        center: Vec2Fx,
        radius: Fx,
        mut f: impl FnMut(usize),
    ) {
        let r2 = radius * radius;
        let x0 = self.cell_coord(center.x - radius, self.w);
        let x1 = self.cell_coord(center.x + radius, self.w);
        let y0 = self.cell_coord(center.y - radius, self.h);
        let y1 = self.cell_coord(center.y + radius, self.h);
        for cy in y0..=y1 {
            for cx in x0..=x1 {
                let c = cy * self.w + cx;
                let (s, e) = (self.cell_start[c] as usize, self.cell_start[c + 1] as usize);
                for &i in &self.items[s..e] {
                    let i = i as usize;
                    let d = Vec2Fx::new(pos_x[i] - center.x, pos_y[i] - center.y);
                    if d.len_sq() <= r2 {
                        f(i);
                    }
                }
            }
        }
    }

    /// First unit (deterministic cell order, then index) within `radius` of `center` for which `pred`
    /// holds, stopping the scan there. Cheaper than [`SpatialHash::query`] when any match will do.
    pub fn query_first(
        &self,
        pos_x: &[Fx],
        pos_y: &[Fx],
        center: Vec2Fx,
        radius: Fx,
        mut pred: impl FnMut(usize) -> bool,
    ) -> Option<usize> {
        let r2 = radius * radius;
        let x0 = self.cell_coord(center.x - radius, self.w);
        let x1 = self.cell_coord(center.x + radius, self.w);
        let y0 = self.cell_coord(center.y - radius, self.h);
        let y1 = self.cell_coord(center.y + radius, self.h);
        for cy in y0..=y1 {
            for cx in x0..=x1 {
                let c = cy * self.w + cx;
                let (s, e) = (self.cell_start[c] as usize, self.cell_start[c + 1] as usize);
                for &i in &self.items[s..e] {
                    let i = i as usize;
                    let d = Vec2Fx::new(pos_x[i] - center.x, pos_y[i] - center.y);
                    if d.len_sq() <= r2 && pred(i) {
                        return Some(i);
                    }
                }
            }
        }
        None
    }

    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}
