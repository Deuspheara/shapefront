//! Fixed-capacity projectile pool (SoA + free-list). Spawning and despawning never allocate.
use crate::{Fx, Vec2Fx};

pub const DEFAULT_CAPACITY: usize = 20_000;

pub struct Projectiles {
    pub pos_x: Vec<Fx>,
    pub pos_y: Vec<Fx>,
    pub vel_x: Vec<Fx>,
    pub vel_y: Vec<Fx>,
    pub dmg: Vec<i32>,
    pub team: Vec<u8>,
    /// Remaining lifetime in ticks; 0 = slot is free.
    pub ttl: Vec<u16>,
    free: Vec<u32>,
    live: usize,
    /// Spawns refused because the pool was full (deterministic back-pressure).
    pub dropped: u64,
}

impl Projectiles {
    pub fn new(capacity: usize) -> Self {
        Self {
            pos_x: vec![Fx::ZERO; capacity],
            pos_y: vec![Fx::ZERO; capacity],
            vel_x: vec![Fx::ZERO; capacity],
            vel_y: vec![Fx::ZERO; capacity],
            dmg: vec![0; capacity],
            team: vec![0; capacity],
            ttl: vec![0; capacity],
            // Reverse order so the first spawn takes slot 0.
            free: (0..capacity as u32).rev().collect(),
            live: 0,
            dropped: 0,
        }
    }

    pub fn capacity(&self) -> usize {
        self.ttl.len()
    }
    pub fn live(&self) -> usize {
        self.live
    }

    /// Spawn into a free slot. Returns the slot, or `None` if the pool is full.
    pub fn spawn(
        &mut self,
        pos: Vec2Fx,
        vel: Vec2Fx,
        dmg: i32,
        team: u8,
        ttl: u16,
    ) -> Option<usize> {
        debug_assert!(ttl > 0);
        let Some(i) = self.free.pop() else {
            self.dropped += 1;
            return None;
        };
        let i = i as usize;
        self.pos_x[i] = pos.x;
        self.pos_y[i] = pos.y;
        self.vel_x[i] = vel.x;
        self.vel_y[i] = vel.y;
        self.dmg[i] = dmg;
        self.team[i] = team;
        self.ttl[i] = ttl;
        self.live += 1;
        Some(i)
    }

    pub fn despawn(&mut self, i: usize) {
        self.ttl[i] = 0;
        self.free.push(i as u32);
        self.live -= 1;
    }

    pub fn is_live(&self, i: usize) -> bool {
        self.ttl[i] > 0
    }
    pub fn pos(&self, i: usize) -> Vec2Fx {
        Vec2Fx::new(self.pos_x[i], self.pos_y[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_despawn_reuse() {
        let mut p = Projectiles::new(2);
        let a = p.spawn(Vec2Fx::ZERO, Vec2Fx::ZERO, 1, 0, 5).unwrap();
        let b = p.spawn(Vec2Fx::ZERO, Vec2Fx::ZERO, 1, 0, 5).unwrap();
        assert_eq!((a, b), (0, 1));
        assert!(p.spawn(Vec2Fx::ZERO, Vec2Fx::ZERO, 1, 0, 5).is_none());
        assert_eq!(p.dropped, 1);
        p.despawn(a);
        assert_eq!(p.live(), 1);
        assert_eq!(p.spawn(Vec2Fx::ZERO, Vec2Fx::ZERO, 1, 0, 5), Some(0));
    }
}
