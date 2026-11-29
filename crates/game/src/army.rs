//! The player's painted army: unit placements on the setup field. Integer world coordinates so that
//! templates, undo and replays are exact and platform independent.
use shapefront_sim::{Fx, Sim, Vec2Fx, WORLD_SIZE};

/// Player setup area: the left half of the world (team 0).
pub const FIELD_MIN: (i32, i32) = (8, 8);
pub const FIELD_MAX: (i32, i32) = (WORLD_SIZE as i32 / 2 - 8, WORLD_SIZE as i32 - 8);
/// Minimum centre distance between two units (world units).
pub const MIN_SPACING: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Placement {
    pub kind: u8,
    pub x: i32,
    pub y: i32,
}

pub fn in_field(x: i32, y: i32) -> bool {
    (FIELD_MIN.0..=FIELD_MAX.0).contains(&x) && (FIELD_MIN.1..=FIELD_MAX.1).contains(&y)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Army {
    pub units: Vec<Placement>,
}

impl Army {
    pub fn len(&self) -> usize {
        self.units.len()
    }
    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }
    pub fn cost(&self, costs: &[u32]) -> u32 {
        self.units.iter().map(|u| costs[u.kind as usize]).sum()
    }
    /// True if a unit would overlap an existing one.
    pub fn blocked(&self, x: i32, y: i32) -> bool {
        let m2 = MIN_SPACING * MIN_SPACING;
        self.units
            .iter()
            .any(|u| (u.x - x).pow(2) + (u.y - y).pow(2) < m2)
    }
    /// Add unit if inside the field and not overlapping. Returns whether it was added.
    pub fn try_add(&mut self, p: Placement) -> bool {
        if !in_field(p.x, p.y) || self.blocked(p.x, p.y) {
            return false;
        }
        self.units.push(p);
        true
    }
    pub fn centroid(&self) -> Option<(f32, f32)> {
        if self.units.is_empty() {
            return None;
        }
        let n = self.units.len() as f32;
        let (sx, sy) = self
            .units
            .iter()
            .fold((0i64, 0i64), |a, u| (a.0 + u.x as i64, a.1 + u.y as i64));
        Some((sx as f32 / n, sy as f32 / n))
    }
    /// Spawn the army into `sim` for `team` (mirrored across the world's vertical axis for team 1).
    pub fn spawn_into(&self, sim: &mut Sim, team: u8) {
        for u in &self.units {
            let x = if team == 0 {
                u.x
            } else {
                WORLD_SIZE as i32 - 1 - u.x
            };
            sim.spawn(
                u.kind,
                team,
                Vec2Fx::new(Fx::from_int(x), Fx::from_int(u.y)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_outside_and_overlap() {
        let mut a = Army::default();
        assert!(a.try_add(Placement {
            kind: 0,
            x: 100,
            y: 100
        }));
        assert!(!a.try_add(Placement {
            kind: 0,
            x: 101,
            y: 100
        }));
        assert!(!a.try_add(Placement {
            kind: 0,
            x: 700,
            y: 100
        }));
        assert!(a.try_add(Placement {
            kind: 1,
            x: 110,
            y: 100
        }));
        assert_eq!(a.cost(&[10, 25, 18, 20]), 35);
    }

    #[test]
    fn spawn_mirrors_for_enemy() {
        let mut a = Army::default();
        a.try_add(Placement {
            kind: 0,
            x: 100,
            y: 200,
        });
        let mut s = Sim::new(1, shapefront_sim::Ruleset::builtin(), 4);
        a.spawn_into(&mut s, 0);
        a.spawn_into(&mut s, 1);
        assert_eq!(s.units.pos_x[0], Fx::from_int(100));
        assert_eq!(s.units.pos_x[1], Fx::from_int(923));
        assert_eq!(s.units.team[1], 1);
    }
}
