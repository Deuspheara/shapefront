//! Plain-data ruleset consumed by the sim (loaded from RON by the content crate).
use crate::{Fx, TICK_HZ};

/// Per-unit-kind stats. `step` is distance moved per tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitDef {
    pub hp: i32,
    pub dmg: i32,
    pub step: Fx,
    pub range: Fx,
    /// Ticks between attacks.
    pub cooldown: u8,
    /// Projectile distance per tick; zero means the attack lands instantly.
    pub proj_step: Fx,
}

impl UnitDef {
    /// Build from per-second speed (raw Fx bits) so the per-tick step is exact integer math.
    pub fn new(hp: i32, dmg: i32, speed_bits_per_sec: i32, range_bits: i32) -> Self {
        Self {
            hp,
            dmg,
            step: Fx::from_bits(speed_bits_per_sec / TICK_HZ as i32),
            range: Fx::from_bits(range_bits),
            cooldown: TICK_HZ as u8,
            proj_step: Fx::ZERO,
        }
    }
    /// Make this a projectile attacker; speed is raw Fx bits per second.
    pub fn with_projectile(mut self, speed_bits_per_sec: i32) -> Self {
        self.proj_step = Fx::from_bits(speed_bits_per_sec / TICK_HZ as i32);
        self
    }
}

/// Unit stats plus an N x N attacker -> defender damage multiplier matrix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ruleset {
    pub defs: Vec<UnitDef>,
    matrix: Vec<Fx>, // defs.len()^2, row = attacker
}

impl Ruleset {
    pub fn new(defs: Vec<UnitDef>) -> Self {
        let n = defs.len();
        Self {
            defs,
            matrix: vec![Fx::ONE; n * n],
        }
    }
    pub fn set_multiplier(&mut self, attacker: usize, defender: usize, m: Fx) {
        let n = self.defs.len();
        self.matrix[attacker * n + defender] = m;
    }
    pub fn multiplier(&self, attacker: usize, defender: usize) -> Fx {
        self.matrix[attacker * self.defs.len() + defender]
    }
    pub fn kinds(&self) -> usize {
        self.defs.len()
    }

    /// Built-in 4-kind fallback (circle, square, triangle, dotring) mirroring content/units.ron.
    pub fn builtin() -> Self {
        let f = |v: f32| (v * 4096.0).round() as i32;
        let mut r = Self::new(vec![
            UnitDef::new(100, 10, f(3.0), f(1.0)),
            UnitDef::new(300, 8, f(2.0), f(1.0)),
            UnitDef::new(60, 22, f(3.4), f(1.0)),
            UnitDef::new(50, 9, f(2.8), f(12.0)).with_projectile(f(24.0)),
        ]);
        r.set_multiplier(2, 0, Fx::from_bits(f(1.5)));
        r.set_multiplier(1, 2, Fx::from_bits(f(1.4)));
        r.set_multiplier(0, 2, Fx::from_bits(f(0.8)));
        r.set_multiplier(3, 1, Fx::from_bits(f(1.2)));
        r.set_multiplier(3, 0, Fx::from_bits(f(1.1)));
        r
    }
}

pub const CIRCLE: u8 = 0;
pub const SQUARE: u8 = 1;
pub const TRIANGLE: u8 = 2;
pub const DOTRING: u8 = 3;
