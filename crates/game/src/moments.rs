//! Peak moments (TRA-38): comeback, last stand, final blow (docs/design/feedback-spec.md "During battle").
//!
//! * Comeback: smoothed momentum crosses from < 25% to > 50% for a side. Once per battle; flags a clip.
//! * Last stand: < 3% of a side's starting units alive. Slow-mo 0.5x + vignette until the end; once per side.
//! * Final blow: the hit that wipes out a side. 1 s slow-mo, then a freeze frame; the winner is orbited.
//!
//! Read-only over the sim; the only output that affects play is the presentation `time_scale`.
use crate::momentum::Momentum;
use shapefront_sim::Sim;

pub const COMEBACK_LOW: f32 = 0.25;
pub const COMEBACK_HIGH: f32 = 0.50;
pub const LAST_STAND_FRACTION: f32 = 0.03;
pub const LAST_STAND_SCALE: f32 = 0.5;
pub const FINAL_BLOW_MS: u64 = 1000;
pub const FINAL_BLOW_SCALE: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moment {
    /// `team` came back from the brink. `clip` = flag the replay buffer for a highlight clip.
    Comeback {
        team: u8,
        clip: bool,
    },
    LastStand {
        team: u8,
    },
    /// `winner` is `None` for a mutual wipe-out.
    FinalBlow {
        winner: Option<u8>,
        x: f32,
        y: f32,
    },
}

pub struct MomentTracker {
    start: [usize; 2],
    was_low: [bool; 2],
    comeback_done: bool,
    last_stand_done: [bool; 2],
    last_stand_active: bool,
    final_blow_at: Option<u64>,
    pub reduced_motion: bool,
}

fn alive(sim: &Sim, team: u8) -> usize {
    sim.alive_count(team)
}

impl MomentTracker {
    /// Create at fight start (counts the initial armies).
    pub fn new(sim: &Sim) -> Self {
        Self {
            start: [alive(sim, 0), alive(sim, 1)],
            was_low: [false; 2],
            comeback_done: false,
            last_stand_done: [false; 2],
            last_stand_active: false,
            final_blow_at: None,
            reduced_motion: false,
        }
    }

    pub fn is_over(&self) -> bool {
        self.final_blow_at.is_some()
    }

    /// Whether the vignette should be drawn (never in reduced motion? vignette is static, kept).
    pub fn vignette(&self) -> bool {
        self.last_stand_active && self.final_blow_at.is_none()
    }

    /// Check for moments after a sim tick. Each fires at most once.
    pub fn update(&mut self, now_ms: u64, sim: &Sim, momentum: &Momentum) -> Vec<Moment> {
        let mut out = Vec::new();
        if self.final_blow_at.is_some() {
            return out;
        }
        for team in 0..2u8 {
            let t = team as usize;
            let m = momentum.for_team(team);
            if m < COMEBACK_LOW {
                self.was_low[t] = true;
            }
            if !self.comeback_done && self.was_low[t] && m > COMEBACK_HIGH {
                self.comeback_done = true;
                out.push(Moment::Comeback { team, clip: true });
            }
            let a = alive(sim, team);
            if !self.last_stand_done[t]
                && self.start[t] > 0
                && a > 0
                && (a as f32) < self.start[t] as f32 * LAST_STAND_FRACTION
            {
                self.last_stand_done[t] = true;
                self.last_stand_active = true;
                out.push(Moment::LastStand { team });
            }
        }
        let (a0, a1) = (alive(sim, 0), alive(sim, 1));
        if (a0 == 0 || a1 == 0) && self.start[0] + self.start[1] > 0 {
            self.final_blow_at = Some(now_ms);
            let winner = match (a0, a1) {
                (0, 0) => None,
                (0, _) => Some(1),
                _ => Some(0),
            };
            let (x, y) = last_dead_position(sim, winner);
            out.push(Moment::FinalBlow { winner, x, y });
        }
        out
    }

    /// Presentation time scale to feed `FightController::time_scale`.
    pub fn time_scale(&self, now_ms: u64) -> f32 {
        if self.reduced_motion {
            return if self
                .final_blow_at
                .is_some_and(|t| now_ms >= t + FINAL_BLOW_MS)
            {
                0.0
            } else {
                1.0
            };
        }
        match self.final_blow_at {
            Some(t) if now_ms >= t + FINAL_BLOW_MS => 0.0, // freeze frame
            Some(_) => FINAL_BLOW_SCALE,
            None if self.last_stand_active => LAST_STAND_SCALE,
            None => 1.0,
        }
    }

    /// Orbit angle (radians) of the camera around the winner during the final-blow beat.
    pub fn orbit_angle(&self, now_ms: u64) -> f32 {
        match self.final_blow_at {
            Some(t) if !self.reduced_motion => {
                (now_ms.saturating_sub(t).min(FINAL_BLOW_MS) as f32 / FINAL_BLOW_MS as f32)
                    * std::f32::consts::PI
            }
            _ => 0.0,
        }
    }
}

/// Position of the killing blow: centroid of the loser's last-slot unit, else of the winner.
fn last_dead_position(sim: &Sim, winner: Option<u8>) -> (f32, f32) {
    let u = &sim.units;
    let loser = winner.map(|w| 1 - w);
    let pick = (0..u.len())
        .rev()
        .find(|&i| loser.is_none_or(|l| u.team[i] == l));
    match pick {
        Some(i) => (
            u.pos_x[i].to_bits() as f32 / 4096.0,
            u.pos_y[i].to_bits() as f32 / 4096.0,
        ),
        None => (512.0, 512.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shapefront_sim::rules::CIRCLE;
    use shapefront_sim::{Fx, Ruleset, Vec2Fx};

    fn sim(n: i32) -> Sim {
        let mut s = Sim::new(1, Ruleset::builtin(), 4 * n as usize);
        for i in 0..n {
            s.spawn(
                CIRCLE,
                0,
                Vec2Fx::new(Fx::from_int(300), Fx::from_int(10 + i * 4)),
            );
            s.spawn(
                CIRCLE,
                1,
                Vec2Fx::new(Fx::from_int(700), Fx::from_int(10 + i * 4)),
            );
        }
        s
    }

    fn feed(m: &mut Momentum, v: f32) {
        for _ in 0..crate::momentum::SMOOTH_TICKS {
            m.push(v);
        }
    }

    #[test]
    fn comeback_requires_low_then_high_once() {
        let s = sim(10);
        let mut t = MomentTracker::new(&s);
        let mut m = Momentum::default();
        feed(&mut m, 0.5);
        assert!(t.update(0, &s, &m).is_empty());
        feed(&mut m, 0.2); // team 0 below 25%
        assert!(
            t.update(1, &s, &m).is_empty(),
            "low alone is not a comeback"
        );
        feed(&mut m, 0.6);
        assert_eq!(
            t.update(2, &s, &m),
            vec![Moment::Comeback {
                team: 0,
                clip: true
            }]
        );
        feed(&mut m, 0.1);
        feed(&mut m, 0.7);
        assert!(t.update(3, &s, &m).is_empty(), "once per battle");
    }

    #[test]
    fn never_low_never_comeback() {
        let s = sim(10);
        let mut t = MomentTracker::new(&s);
        let mut m = Momentum::default();
        feed(&mut m, 0.3);
        feed(&mut m, 0.8);
        assert!(t.update(0, &s, &m).is_empty());
    }

    #[test]
    fn last_stand_under_3_percent_once_per_side_with_slowmo() {
        let mut s = sim(40); // 40 each; < 3% = fewer than 1.2 -> exactly 1 left
        let mut t = MomentTracker::new(&s);
        let m = Momentum::default();
        assert_eq!(t.time_scale(0), 1.0);
        for i in 0..s.units.len() {
            if s.units.team[i] == 0 && i > 0 {
                s.units.hp[i] = 0;
            }
        }
        assert_eq!(s.alive_count(0), 1);
        let ev = t.update(10, &s, &m);
        assert_eq!(ev, vec![Moment::LastStand { team: 0 }]);
        assert!(t.vignette());
        assert_eq!(t.time_scale(11), 0.5);
        assert!(t.update(20, &s, &m).is_empty(), "once per side");
        t.reduced_motion = true;
        assert_eq!(t.time_scale(21), 1.0, "no slow-mo in reduced motion");
    }

    #[test]
    fn final_blow_slowmo_then_freeze_and_orbit() {
        let mut s = sim(5);
        let mut t = MomentTracker::new(&s);
        let m = Momentum::default();
        for i in 0..s.units.len() {
            if s.units.team[i] == 1 {
                s.units.hp[i] = 0;
            }
        }
        let ev = t.update(5000, &s, &m);
        assert!(
            matches!(
                ev.last(),
                Some(Moment::FinalBlow {
                    winner: Some(0),
                    ..
                })
            ),
            "{ev:?}"
        );
        assert!(t.is_over() && !t.vignette());
        assert_eq!(t.time_scale(5100), FINAL_BLOW_SCALE);
        assert_eq!(t.time_scale(6000), 0.0);
        assert!(t.orbit_angle(5500) > 0.0 && t.orbit_angle(9000) <= std::f32::consts::PI + 1e-3);
        assert!(t.update(5200, &s, &m).is_empty());
    }

    #[test]
    fn mutual_wipe_has_no_winner() {
        let mut s = sim(3);
        let mut t = MomentTracker::new(&s);
        for h in s.units.hp.iter_mut() {
            *h = 0;
        }
        let ev = t.update(0, &s, &Momentum::default());
        assert!(matches!(
            ev.last(),
            Some(Moment::FinalBlow { winner: None, .. })
        ));
    }
}
