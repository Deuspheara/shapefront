//! Sim world: tick counter, RNG, SoA units, spatial hash, per-team orders and flow fields.
use crate::Projectiles;
use crate::{FlowField, Fx, Ruleset, SimRng, SpatialHash, StateHasher, Units, Vec2Fx};

pub const TICK_HZ: u32 = 30;
pub const WORLD_SIZE: u32 = 1024;
const CELL_BITS: u32 = 4; // 16-unit cells
const FLOW_CELL_BITS: u32 = 4;
pub const TEAMS: usize = 2;
const NONE: u32 = u32::MAX;
/// Marching units that see no enemy in weapon range but one within this distance close in on it
/// instead of walking past (otherwise armies in misaligned lanes interleave without fighting).
pub const AGGRO_RANGE: Fx = Fx::from_bits(16 * 4096);
/// Aggro targets are re-evaluated every this many ticks (staggered per unit) to bound the cost.
const SEEK_PERIOD: u64 = 8;
/// `Order::Attack` re-aims at the enemy centroid this often (ticks).
const ATTACK_REAIM: u64 = 30;
/// A projectile hits an enemy within this distance (must exceed max projectile step).
const HIT_RADIUS: Fx = Fx::from_bits(4096);

/// Team-level order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Stand still; attack anything in range.
    Hold,
    /// Advance along the flow field toward the target; stop to fight when an enemy is in range.
    March(Vec2Fx),
    /// Advance toward the enemy army's centroid (re-aimed every second) and fight on contact.
    Attack,
}

pub struct Sim {
    pub tick: u64,
    rng: SimRng,
    pub rules: Ruleset,
    pub units: Units,
    pub projectiles: Projectiles,
    pub grid: SpatialHash,
    orders: [Order; TEAMS],
    flow: [FlowField; TEAMS],
    // Scratch buffers sized to unit count at spawn time; never resized during `step`.
    target: Vec<u32>,
    /// Cached nearest enemy within `AGGRO_RANGE` for units with no target in weapon range.
    seek: Vec<u32>,
    pending: Vec<i32>,
    /// Units were added since the grid was last rebuilt.
    grid_dirty: bool,
}

impl Sim {
    /// Empty world; add units with [`Sim::spawn`]. `capacity` is the max unit count.
    pub fn new(seed: u64, rules: Ruleset, capacity: usize) -> Self {
        Self::with_cell_bits(seed, rules, capacity, CELL_BITS)
    }

    /// Like [`Sim::new`] with an explicit spatial-hash cell size (`1 << cell_bits` units).
    /// Denser battles run faster with smaller cells; sparse ones with larger.
    pub fn with_cell_bits(seed: u64, rules: Ruleset, capacity: usize, cell_bits: u32) -> Self {
        Self {
            tick: 0,
            rng: SimRng::new(seed),
            rules,
            units: Units::with_capacity(capacity),
            projectiles: Projectiles::new(crate::projectiles::DEFAULT_CAPACITY),
            grid: SpatialHash::new(WORLD_SIZE, cell_bits, capacity),
            orders: [Order::Hold; TEAMS],
            flow: [
                FlowField::new(WORLD_SIZE, FLOW_CELL_BITS),
                FlowField::new(WORLD_SIZE, FLOW_CELL_BITS),
            ],
            target: Vec::with_capacity(capacity),
            seek: Vec::with_capacity(capacity),
            pending: Vec::with_capacity(capacity),
            grid_dirty: false,
        }
    }

    /// Randomised two-team scenario using the built-in ruleset (tests, benches, demos).
    pub fn random(seed: u64, units: usize) -> Self {
        Self::random_in(seed, units, WORLD_SIZE)
    }

    /// Like [`Sim::random`] but packs both armies into a centred `extent`-sized square
    /// (smaller extent = denser, more combat-heavy battle). `extent <= WORLD_SIZE`.
    pub fn random_in(seed: u64, units: usize, extent: u32) -> Self {
        assert!((2..=WORLD_SIZE).contains(&extent));
        let rules = Ruleset::builtin();
        let kinds = rules.kinds() as u32;
        // Dense battles (<= 512 units across) use 8-unit cells, see docs/progress/benchmarks.md.
        let cell_bits = if extent <= 512 { 3 } else { CELL_BITS };
        let mut s = Self::with_cell_bits(seed, rules, units, cell_bits);
        let off = (WORLD_SIZE - extent) / 2;
        for i in 0..units {
            let team = (i % TEAMS) as u8;
            // Teams start on opposite halves.
            let half = extent / 2;
            let x = s.rng.below(half) + if team == 0 { 0 } else { half };
            let y = s.rng.below(extent);
            let kind = s.rng.below(kinds) as u8;
            s.spawn(
                kind,
                team,
                Vec2Fx::new(
                    Fx::from_int((x + off) as i32),
                    Fx::from_int((y + off) as i32),
                ),
            );
        }
        let mid = Fx::from_int(WORLD_SIZE as i32 / 2);
        s.set_order(
            0,
            Order::March(Vec2Fx::new(Fx::from_int(WORLD_SIZE as i32 - 40), mid)),
        );
        s.set_order(1, Order::March(Vec2Fx::new(Fx::from_int(40), mid)));
        s
    }

    pub fn spawn(&mut self, kind: u8, team: u8, pos: Vec2Fx) -> usize {
        let hp = self.rules.defs[kind as usize].hp;
        let i = self.units.push(pos, Vec2Fx::ZERO, hp, team, kind);
        self.target.push(NONE);
        self.seek.push(NONE);
        self.pending.push(0);
        self.grid_dirty = true;
        i
    }

    pub fn order(&self, team: usize) -> Order {
        self.orders[team]
    }

    /// Set a team order. `March` recomputes that team's flow field.
    pub fn set_order(&mut self, team: usize, order: Order) {
        if let Order::March(t) = order {
            self.flow[team].compute(t);
        }
        self.orders[team] = order;
        if order == Order::Attack {
            self.reaim(team);
        }
    }

    /// Point `team`'s flow field at the centroid of the living enemy (integer mean, deterministic).
    fn reaim(&mut self, team: usize) {
        let (mut sx, mut sy, mut n) = (0i64, 0i64, 0i64);
        for i in 0..self.units.len() {
            if self.units.hp[i] > 0 && self.units.team[i] as usize != team {
                sx += self.units.pos_x[i].to_bits() as i64;
                sy += self.units.pos_y[i].to_bits() as i64;
                n += 1;
            }
        }
        if n > 0 {
            let c = Vec2Fx::new(
                Fx::from_bits((sx / n) as i32),
                Fx::from_bits((sy / n) as i32),
            );
            self.flow[team].compute(c);
        }
    }

    pub fn flow_mut(&mut self, team: usize) -> &mut FlowField {
        &mut self.flow[team]
    }

    pub fn alive_count(&self, team: u8) -> usize {
        (0..self.units.len())
            .filter(|&i| self.units.alive(i) && self.units.team[i] == team)
            .count()
    }

    /// Advance one fixed tick (1/TICK_HZ s). Allocation-free.
    pub fn step(&mut self) {
        let n = self.units.len();
        if self.grid_dirty {
            self.grid.rebuild(&self.units.pos_x, &self.units.pos_y);
            self.grid_dirty = false;
        }
        for team in 0..TEAMS {
            if self.orders[team] == Order::Attack && self.tick.is_multiple_of(ATTACK_REAIM) {
                self.reaim(team);
            }
        }
        // 1. Target acquisition: nearest living enemy in range (ties -> lowest index).
        //    Pure per-unit function of read-only state, so the parallel path is bit-identical.
        {
            let (units, grid, rules) = (&self.units, &self.grid, &self.rules);
            #[cfg(feature = "parallel")]
            {
                use rayon::prelude::*;
                self.target
                    .par_iter_mut()
                    .enumerate()
                    .for_each(|(i, t)| *t = acquire(units, grid, rules, i));
            }
            #[cfg(not(feature = "parallel"))]
            for (i, t) in self.target.iter_mut().enumerate() {
                *t = acquire(units, grid, rules, i);
            }
        }
        // 1b. Aggro seek for marching units without a weapon target: refresh the cached nearest enemy within
        //     `AGGRO_RANGE` every `SEEK_PERIOD` ticks (staggered by slot), otherwise keep it while it lives.
        {
            let tick = self.tick;
            let (units, grid, target, orders) =
                (&self.units, &self.grid, &self.target, &self.orders);
            for (i, sk) in self.seek.iter_mut().enumerate() {
                let marching = !matches!(orders[units.team[i] as usize], Order::Hold);
                if !marching || target[i] != NONE || !units.alive(i) {
                    *sk = NONE;
                } else if (i as u64 + tick).is_multiple_of(SEEK_PERIOD) {
                    *sk = nearby_enemy(units, grid, i, AGGRO_RANGE);
                } else if *sk != NONE && !units.alive(*sk as usize) {
                    *sk = NONE;
                }
            }
        }
        // 2. Combat (damage buffered so attack order does not matter) and 3. movement.
        for i in 0..n {
            if !self.units.alive(i) {
                continue;
            }
            let kind = self.units.kind[i] as usize;
            let t = self.target[i];
            if self.units.cooldown[i] > 0 {
                self.units.cooldown[i] -= 1;
            }
            let mut vel = Vec2Fx::ZERO;
            if t != NONE {
                if self.units.cooldown[i] == 0 {
                    let def = &self.rules.defs[kind];
                    let m = self
                        .rules
                        .multiplier(kind, self.units.kind[t as usize] as usize);
                    let dmg = (Fx::from_int(def.dmg) * m).to_bits().saturating_add(2048) >> 12;
                    if def.proj_step == Fx::ZERO {
                        self.pending[t as usize] += dmg;
                    } else {
                        let me = self.units.pos(i);
                        let to = self.units.pos(t as usize) - me;
                        let ttl = (to.len().sat_div(def.proj_step).to_bits() >> 12).clamp(0, 60_000)
                            as u16
                            + 3;
                        let vel = to.normalized().scale(def.proj_step);
                        self.projectiles
                            .spawn(me, vel, dmg, self.units.team[i], ttl);
                    }
                    self.units.cooldown[i] = def.cooldown;
                }
            } else if self.orders[self.units.team[i] as usize] != Order::Hold {
                let s = self.seek[i];
                let dir = if s != NONE {
                    (self.units.pos(s as usize) - self.units.pos(i)).normalized()
                } else {
                    self.flow[self.units.team[i] as usize].dir_at(self.units.pos(i))
                };
                vel = dir.scale(self.rules.defs[kind].step);
            }
            self.units.vel_x[i] = vel.x;
            self.units.vel_y[i] = vel.y;
        }
        // 3b. Projectiles: move in slot order, hit the nearest living enemy within HIT_RADIUS.
        for p in 0..self.projectiles.capacity() {
            if !self.projectiles.is_live(p) {
                continue;
            }
            let pr = &mut self.projectiles;
            pr.pos_x[p] += pr.vel_x[p];
            pr.pos_y[p] += pr.vel_y[p];
            pr.ttl[p] -= 1;
            let at = pr.pos(p);
            let team = pr.team[p];
            let (px, py) = (&self.units.pos_x, &self.units.pos_y);
            let (hp, tm) = (&self.units.hp, &self.units.team);
            let mut best = NONE;
            let mut best_d = Fx::from_bits(i32::MAX);
            self.grid.query(px, py, at, HIT_RADIUS, |j| {
                if hp[j] <= 0 || tm[j] == team {
                    return;
                }
                let d = Vec2Fx::new(px[j] - at.x, py[j] - at.y).len_sq();
                if d < best_d || (d == best_d && (j as u32) < best) {
                    best_d = d;
                    best = j as u32;
                }
            });
            if best != NONE {
                self.pending[best as usize] += pr.dmg[p];
                pr.despawn(p);
            } else if pr.ttl[p] == 0 {
                pr.despawn(p);
            }
        }
        // 4. Apply damage, then integrate positions.
        let max = Fx::from_int(WORLD_SIZE as i32 - 1);
        for i in 0..n {
            self.units.hp[i] -= self.pending[i];
            self.pending[i] = 0;
            if !self.units.alive(i) {
                self.units.vel_x[i] = Fx::ZERO;
                self.units.vel_y[i] = Fx::ZERO;
                continue;
            }
            let p = self.units.pos(i) + self.units.vel(i);
            self.units.pos_x[i] = p.x.max(Fx::ZERO).min(max);
            self.units.pos_y[i] = p.y.max(Fx::ZERO).min(max);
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
            h.write_bytes(&[u.team[i], u.kind[i], u.cooldown[i]]);
        }
        let pr = &self.projectiles;
        h.write_u32(pr.live() as u32);
        h.write_u64(pr.dropped);
        for i in 0..pr.capacity() {
            if pr.is_live(i) {
                h.write_u32(i as u32);
                h.write_i32(pr.pos_x[i].to_bits());
                h.write_i32(pr.pos_y[i].to_bits());
                h.write_i32(pr.vel_x[i].to_bits());
                h.write_i32(pr.vel_y[i].to_bits());
                h.write_i32(pr.dmg[i]);
                h.write_bytes(&[pr.team[i]]);
                h.write_u32(pr.ttl[i] as u32);
            }
        }
        h.finish()
    }
}

/// Some living enemy of unit `i` within `range` (first in cell order, not necessarily the nearest), or `NONE`.
/// Early-exit scan: seeking only needs a direction to close in, not the exact nearest enemy.
fn nearby_enemy(units: &Units, grid: &SpatialHash, i: usize, range: Fx) -> u32 {
    let team = units.team[i];
    grid.query_first(&units.pos_x, &units.pos_y, units.pos(i), range, |j| {
        units.hp[j] > 0 && units.team[j] != team
    })
    .map_or(NONE, |j| j as u32)
}

/// Nearest living enemy of unit `i` within its weapon range (ties -> lowest index), or `NONE`.
fn acquire(units: &Units, grid: &SpatialHash, rules: &Ruleset, i: usize) -> u32 {
    if !units.alive(i) {
        return NONE;
    }
    let def = &rules.defs[units.kind[i] as usize];
    let me = units.pos(i);
    let team = units.team[i];
    let (px, py) = (&units.pos_x, &units.pos_y);
    let (hp, tm) = (&units.hp, &units.team);
    let mut best = NONE;
    let mut best_d = Fx::from_bits(i32::MAX);
    grid.query(px, py, me, def.range, |j| {
        if hp[j] <= 0 || tm[j] == team {
            return;
        }
        let d = Vec2Fx::new(px[j] - me.x, py[j] - me.y).len_sq();
        if d < best_d || (d == best_d && (j as u32) < best) {
            best_d = d;
            best = j as u32;
        }
    });
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{CIRCLE, DOTRING, SQUARE, TRIANGLE};

    fn v(x: i32, y: i32) -> Vec2Fx {
        Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
    }

    fn run(seed: u64, ticks: u32) -> Vec<u64> {
        let mut s = Sim::random(seed, 500);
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

    #[test]
    fn march_moves_toward_target() {
        let mut s = Sim::new(1, Ruleset::builtin(), 4);
        let u = s.spawn(CIRCLE, 0, v(100, 500));
        s.set_order(0, Order::March(v(800, 500)));
        let x0 = s.units.pos_x[u];
        for _ in 0..30 {
            s.step();
        }
        // ~3 units/s for 1 s.
        let moved = (s.units.pos_x[u] - x0).to_bits();
        assert!(moved > 2 * 4096 && moved < 4 * 4096, "moved {moved}");
    }

    #[test]
    fn hold_stays_put() {
        let mut s = Sim::new(1, Ruleset::builtin(), 4);
        let u = s.spawn(CIRCLE, 0, v(100, 500));
        s.set_order(0, Order::Hold);
        for _ in 0..30 {
            s.step();
        }
        assert_eq!(s.units.pos(u), v(100, 500));
    }

    #[test]
    fn hold_still_attacks_in_range() {
        let mut s = Sim::new(1, Ruleset::builtin(), 4);
        s.spawn(CIRCLE, 0, v(100, 500));
        let e = s.spawn(CIRCLE, 1, v(100, 500) + Vec2Fx::new(Fx::ONE, Fx::ZERO));
        s.set_order(0, Order::Hold);
        s.set_order(1, Order::Hold);
        s.step();
        assert_eq!(s.units.hp[e], 90);
    }

    #[test]
    fn matrix_applies_multiplier() {
        // triangle (22 dmg) vs circle: x1.5 = 33.
        let mut s = Sim::new(1, Ruleset::builtin(), 4);
        s.spawn(TRIANGLE, 0, v(100, 500));
        let c = s.spawn(CIRCLE, 1, v(101, 500));
        s.step();
        assert_eq!(s.units.hp[c], 100 - 33);
        // square (8) vs triangle: x1.4 = 11.2 -> 11.
        let mut s = Sim::new(1, Ruleset::builtin(), 4);
        s.spawn(SQUARE, 0, v(100, 500));
        let t = s.spawn(TRIANGLE, 1, v(101, 500));
        s.step();
        assert_eq!(s.units.hp[t], 60 - 11);
    }

    #[test]
    fn ranged_outranges_melee() {
        let mut s = Sim::new(1, Ruleset::builtin(), 4);
        s.spawn(DOTRING, 0, v(100, 500));
        let c = s.spawn(CIRCLE, 1, v(110, 500));
        s.set_order(0, Order::Hold);
        s.set_order(1, Order::Hold);
        for _ in 0..20 {
            s.step();
        }
        assert!(s.units.hp[c] < 100);
    }

    #[test]
    fn dead_units_stop_acting() {
        let mut s = Sim::new(1, Ruleset::builtin(), 4);
        let t = s.spawn(TRIANGLE, 0, v(100, 500));
        let d = s.spawn(DOTRING, 1, v(101, 500));
        s.units.hp[d] = 1;
        s.step();
        assert!(!s.units.alive(d));
        let hp = s.units.hp[t];
        for _ in 0..60 {
            s.step();
        }
        assert_eq!(s.units.hp[t], hp);
    }

    #[test]
    fn units_stop_to_fight_while_marching() {
        let mut s = Sim::new(1, Ruleset::builtin(), 4);
        let a = s.spawn(CIRCLE, 0, v(100, 500));
        s.spawn(SQUARE, 1, v(100, 500) + Vec2Fx::new(Fx::ONE, Fx::ZERO));
        s.set_order(0, Order::March(v(800, 500)));
        s.set_order(1, Order::Hold);
        for _ in 0..10 {
            s.step();
        }
        assert_eq!(s.units.pos(a), v(100, 500));
    }

    #[test]
    fn projectile_travels_and_hits() {
        let mut s = Sim::new(1, Ruleset::builtin(), 4);
        s.spawn(DOTRING, 0, v(100, 500));
        let c = s.spawn(CIRCLE, 1, v(110, 500));
        s.set_order(0, Order::Hold);
        s.set_order(1, Order::Hold);
        s.step();
        assert_eq!(s.projectiles.live(), 1);
        assert_eq!(s.units.hp[c], 100, "damage must not be instant");
        for _ in 0..20 {
            s.step();
        }
        assert_eq!(s.units.hp[c], 100 - 10); // 9 * 1.1 = 9.9 -> 10
        assert_eq!(s.projectiles.live(), 0);
    }

    #[test]
    fn pool_20k_deterministic() {
        let run = || {
            let mut s = Sim::random(5, 2000);
            for k in 0..20_000 {
                let x = Fx::from_int(k % 1000);
                let y = Fx::from_int(k / 20);
                s.projectiles.spawn(
                    Vec2Fx::new(x, y),
                    Vec2Fx::new(Fx::from_bits(300), Fx::ZERO),
                    5,
                    (k % 2) as u8,
                    200,
                );
            }
            assert_eq!(s.projectiles.live(), 20_000);
            let mut hs = Vec::new();
            for _ in 0..50 {
                s.step();
                hs.push(s.state_hash());
            }
            (hs, s.projectiles.live())
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn marching_units_seek_enemies_in_other_lanes() {
        // Enemy lane is 12 units off (within aggro range): without aggro seeking the two would walk past each other.
        let mut s = Sim::new(1, Ruleset::builtin(), 4);
        let a = s.spawn(CIRCLE, 0, v(300, 500));
        let b = s.spawn(CIRCLE, 1, v(340, 512));
        s.set_order(0, Order::March(v(900, 500)));
        s.set_order(1, Order::March(v(100, 512)));
        for _ in 0..600 {
            s.step();
        }
        assert!(
            !(s.units.alive(a) && s.units.alive(b)),
            "one of the two must have died: {} {}",
            s.units.hp[a],
            s.units.hp[b]
        );
    }

    #[test]
    fn hold_does_not_seek() {
        let mut s = Sim::new(1, Ruleset::builtin(), 4);
        let a = s.spawn(CIRCLE, 0, v(300, 500));
        s.spawn(CIRCLE, 1, v(320, 500));
        s.set_order(0, Order::Hold);
        s.set_order(1, Order::Hold);
        for _ in 0..90 {
            s.step();
        }
        assert_eq!(s.units.pos(a), v(300, 500));
    }

    #[test]
    fn attack_order_closes_distance_to_far_enemy() {
        let mut s = Sim::new(1, Ruleset::builtin(), 4);
        let a = s.spawn(CIRCLE, 0, v(100, 100));
        let e = s.spawn(SQUARE, 1, v(500, 500));
        s.set_order(0, Order::Attack);
        s.set_order(1, Order::Hold);
        let d0 = (s.units.pos(e) - s.units.pos(a)).len();
        for _ in 0..300 {
            s.step();
        }
        let d1 = (s.units.pos(e) - s.units.pos(a)).len();
        assert!(d1 < d0, "{d0:?} -> {d1:?}");
    }
}
