//! Momentum bar, event callouts and the director camera (TRA-37).
//!
//! Everything here takes `&Sim`: the type system guarantees the director and the callout detectors can
//! never alter the simulation (feedback spec: "Director camera: never alters sim").
use shapefront_sim::rules::DOTRING;
use shapefront_sim::{Sim, TICK_HZ};

fn fx(v: shapefront_sim::Fx) -> f32 {
    v.to_bits() as f32 / 4096.0
}

/// Army strength of `team`: sum of remaining hp weighted by the unit's damage output.
pub fn strength(sim: &Sim, team: u8) -> f64 {
    let u = &sim.units;
    (0..u.len())
        .filter(|&i| u.team[i] == team && u.hp[i] > 0)
        .map(|i| u.hp[i] as f64 * sim.rules.defs[u.kind[i] as usize].dmg as f64)
        .sum()
}

/// Raw momentum for team 0: share of total strength, 0..1 (0.5 = even).
pub fn raw_momentum(sim: &Sim) -> f32 {
    let (a, b) = (strength(sim, 0), strength(sim, 1));
    if a + b <= 0.0 {
        0.5
    } else {
        (a / (a + b)) as f32
    }
}

/// Smoothed tug-of-war value; window = 2 s of ticks (feedback spec "smoothing window 2 s").
#[derive(Clone, Debug)]
pub struct Momentum {
    ring: Vec<f32>,
    head: usize,
    filled: usize,
}

pub const SMOOTH_TICKS: usize = 2 * TICK_HZ as usize;

impl Default for Momentum {
    fn default() -> Self {
        Self {
            ring: vec![0.5; SMOOTH_TICKS],
            head: 0,
            filled: 0,
        }
    }
}

impl Momentum {
    pub fn push(&mut self, raw: f32) {
        self.ring[self.head] = raw;
        self.head = (self.head + 1) % SMOOTH_TICKS;
        self.filled = (self.filled + 1).min(SMOOTH_TICKS);
    }
    pub fn sample(&mut self, sim: &Sim) {
        self.push(raw_momentum(sim));
    }
    /// Team-0 momentum averaged over the window (0.5 before any sample).
    pub fn smoothed(&self) -> f32 {
        if self.filled == 0 {
            return 0.5;
        }
        self.ring[..self.filled.max(1)]
            .iter()
            .take(SMOOTH_TICKS)
            .sum::<f32>()
            / self.filled as f32
    }
    /// Momentum from `team`'s point of view.
    pub fn for_team(&self, team: u8) -> f32 {
        if team == 0 {
            self.smoothed()
        } else {
            1.0 - self.smoothed()
        }
    }
}

// ------------------------------------------------------------------ callouts

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CalloutKind {
    Flanked,
    LineBroken,
    ArchersDown,
    Rout,
}

impl CalloutKind {
    pub fn text(self) -> &'static str {
        match self {
            Self::Flanked => "FLANKED!",
            Self::LineBroken => "LINE BROKEN",
            Self::ArchersDown => "ARCHERS DOWN",
            Self::Rout => "ROUT",
        }
    }
    fn idx(self) -> usize {
        self as usize
    }
}

/// A detected happening. `team` is the side it happened *to*.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detection {
    pub kind: CalloutKind,
    pub team: u8,
    pub x: f32,
    pub y: f32,
    /// 0..1 how severe (feeds significance scoring).
    pub magnitude: f32,
}

/// Snapshot taken at fight start: the front line and archer counts, against which later states compare.
#[derive(Clone, Debug)]
pub struct Baseline {
    front: [Vec<usize>; 2],
    archers: [usize; 2],
    total: [usize; 2],
}

fn centroid(sim: &Sim, team: u8) -> Option<(f32, f32)> {
    let u = &sim.units;
    let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
    for i in (0..u.len()).filter(|&i| u.team[i] == team && u.hp[i] > 0) {
        sx += fx(u.pos_x[i]);
        sy += fx(u.pos_y[i]);
        n += 1.0;
    }
    (n > 0.0).then(|| (sx / n, sy / n))
}

impl Baseline {
    pub fn capture(sim: &Sim) -> Self {
        let u = &sim.units;
        let mut front: [Vec<usize>; 2] = [vec![], vec![]];
        let mut archers = [0; 2];
        let mut total = [0; 2];
        for team in 0..2u8 {
            let Some(c) = centroid(sim, team) else {
                continue;
            };
            let Some(e) = centroid(sim, 1 - team) else {
                continue;
            };
            let dir = (e.0 - c.0).signum();
            let mut mine: Vec<(f32, usize)> = (0..u.len())
                .filter(|&i| u.team[i] == team && u.hp[i] > 0)
                .map(|i| (fx(u.pos_x[i]) * dir, i))
                .collect();
            total[team as usize] = mine.len();
            archers[team as usize] = mine.iter().filter(|(_, i)| u.kind[*i] == DOTRING).count();
            // Front 20%: furthest toward the enemy.
            mine.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap().then(a.1.cmp(&b.1)));
            let k = (mine.len() as f32 * 0.2).ceil() as usize;
            front[team as usize] = mine.iter().take(k).map(|&(_, i)| i).collect();
        }
        Self {
            front,
            archers,
            total,
        }
    }
}

/// Run all detectors. Pure function of `(sim, baseline)`.
pub fn detect(sim: &Sim, base: &Baseline) -> Vec<Detection> {
    let u = &sim.units;
    let mut out = Vec::new();
    for team in 0..2u8 {
        let t = team as usize;
        let alive = (0..u.len())
            .filter(|&i| u.team[i] == team && u.hp[i] > 0)
            .count();
        let (Some(c), Some(e)) = (centroid(sim, team), centroid(sim, 1 - team)) else {
            continue;
        };
        // ROUT: fewer than 25% of the army still stands.
        if base.total[t] >= 8 && (alive as f32) < base.total[t] as f32 * 0.25 {
            out.push(Detection {
                kind: CalloutKind::Rout,
                team,
                x: c.0,
                y: c.1,
                magnitude: 1.0 - alive as f32 / base.total[t] as f32,
            });
        }
        // LINE BROKEN: under 40% of the original front rank still stands.
        let f = &base.front[t];
        if f.len() >= 3 {
            let up = f.iter().filter(|&&i| u.hp[i] > 0).count();
            if (up as f32) < f.len() as f32 * 0.4 {
                out.push(Detection {
                    kind: CalloutKind::LineBroken,
                    team,
                    x: c.0,
                    y: c.1,
                    magnitude: 1.0 - up as f32 / f.len() as f32,
                });
            }
        }
        // FLANKED: at least 12% of the enemy (min 5 units) stands behind our centroid.
        let dir = (e.0 - c.0).signum();
        let behind: Vec<usize> = (0..u.len())
            .filter(|&i| {
                u.team[i] == 1 - team && u.hp[i] > 0 && (fx(u.pos_x[i]) - c.0) * dir < -4.0
            })
            .collect();
        let enemy_alive = (0..u.len())
            .filter(|&i| u.team[i] == 1 - team && u.hp[i] > 0)
            .count();
        if behind.len() >= 5 && behind.len() as f32 >= enemy_alive as f32 * 0.12 {
            out.push(Detection {
                kind: CalloutKind::Flanked,
                team,
                x: c.0,
                y: c.1,
                magnitude: (behind.len() as f32 / enemy_alive as f32).min(1.0),
            });
        }
        // ARCHERS DOWN: at least 4 archers at start and under half remain.
        if base.archers[t] >= 4 {
            let a = (0..u.len())
                .filter(|&i| u.team[i] == team && u.kind[i] == DOTRING && u.hp[i] > 0)
                .count();
            if (a as f32) < base.archers[t] as f32 * 0.5 {
                out.push(Detection {
                    kind: CalloutKind::ArchersDown,
                    team,
                    x: c.0,
                    y: c.1,
                    magnitude: 1.0 - a as f32 / base.archers[t] as f32,
                });
            }
        }
    }
    out
}

pub const CALLOUT_ON_SCREEN_MS: u64 = 1200;
pub const CALLOUT_COOLDOWN_MS: u64 = 8000;
pub const MAX_ON_SCREEN: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownCallout {
    pub det: Detection,
    pub shown_at: u64,
}

/// Gatekeeper: per-callout cooldown 8 s, max 2 on screen, 1.2 s lifetime.
#[derive(Default, Debug)]
pub struct CalloutQueue {
    last: [[Option<u64>; 2]; 4],
    pub visible: Vec<ShownCallout>,
}

impl CalloutQueue {
    /// Feed detections for this frame; returns the ones newly shown (most severe first).
    pub fn update(&mut self, now_ms: u64, mut dets: Vec<Detection>) -> Vec<Detection> {
        self.visible
            .retain(|s| now_ms - s.shown_at < CALLOUT_ON_SCREEN_MS);
        dets.sort_by(|a, b| b.magnitude.partial_cmp(&a.magnitude).unwrap());
        let mut shown = Vec::new();
        for d in dets {
            if self.visible.len() >= MAX_ON_SCREEN {
                break;
            }
            let slot = &mut self.last[d.kind.idx()][d.team as usize];
            if slot.is_some_and(|t| now_ms - t < CALLOUT_COOLDOWN_MS) {
                continue;
            }
            *slot = Some(now_ms);
            self.visible.push(ShownCallout {
                det: d,
                shown_at: now_ms,
            });
            shown.push(d);
        }
        shown
    }
}

// ------------------------------------------------------------------ director camera

pub const CUT_MIN_GAP_MS: u64 = 2500;
const GRID: usize = 8;
const CELL: f32 = shapefront_sim::WORLD_SIZE as f32 / GRID as f32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraTarget {
    pub x: f32,
    pub y: f32,
    /// World units visible across; smaller = closer.
    pub span: f32,
}

/// Frames the highest-significance region (recent damage density). Read-only over the sim.
pub struct DirectorCamera {
    prev_hp: Vec<i32>,
    heat: [f32; GRID * GRID],
    pub target: CameraTarget,
    last_cut_ms: Option<u64>,
    cell: Option<usize>,
    pub cuts: u32,
}

impl Default for DirectorCamera {
    fn default() -> Self {
        Self {
            prev_hp: Vec::new(),
            heat: [0.0; GRID * GRID],
            target: CameraTarget {
                x: 512.0,
                y: 512.0,
                span: 1024.0,
            },
            last_cut_ms: None,
            cell: None,
            cuts: 0,
        }
    }
}

impl DirectorCamera {
    /// Call after each sim tick (or per frame). Never mutates the sim.
    pub fn update(&mut self, now_ms: u64, sim: &Sim) -> CameraTarget {
        let u = &sim.units;
        if self.prev_hp.len() != u.len() {
            self.prev_hp.resize(u.len(), 0);
            for i in 0..u.len() {
                self.prev_hp[i] = u.hp[i];
            }
        }
        for h in self.heat.iter_mut() {
            *h *= 0.97;
        }
        for i in 0..u.len() {
            let lost = self.prev_hp[i] - u.hp[i];
            self.prev_hp[i] = u.hp[i];
            if lost > 0 {
                let cx = (fx(u.pos_x[i]) / CELL) as usize;
                let cy = (fx(u.pos_y[i]) / CELL) as usize;
                self.heat[cy.min(GRID - 1) * GRID + cx.min(GRID - 1)] += lost as f32;
            }
        }
        let (best, best_heat) = self.heat.iter().enumerate().fold(
            (0usize, 0.0f32),
            |a, (i, &h)| if h > a.1 { (i, h) } else { a },
        );
        let cur_heat = self.cell.map(|c| self.heat[c]).unwrap_or(0.0);
        let may_cut = self
            .last_cut_ms
            .is_none_or(|t| now_ms - t >= CUT_MIN_GAP_MS);
        if best_heat > 1.0 && Some(best) != self.cell && may_cut && best_heat > cur_heat * 1.3 {
            self.cell = Some(best);
            self.last_cut_ms = Some(now_ms);
            self.cuts += 1;
            self.target = CameraTarget {
                x: (best % GRID) as f32 * CELL + CELL / 2.0,
                y: (best / GRID) as f32 * CELL + CELL / 2.0,
                span: 384.0,
            };
        }
        self.target
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shapefront_sim::rules::{CIRCLE, SQUARE};
    use shapefront_sim::{Fx, Order, Ruleset, Vec2Fx};

    fn v(x: i32, y: i32) -> Vec2Fx {
        Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
    }

    fn line(sim: &mut Sim, team: u8, kind: u8, x: i32, n: i32) {
        for i in 0..n {
            sim.spawn(kind, team, v(x, 100 + i * 6));
        }
    }

    #[test]
    fn momentum_even_and_lopsided() {
        let mut s = Sim::new(1, Ruleset::builtin(), 64);
        line(&mut s, 0, CIRCLE, 300, 10);
        line(&mut s, 1, CIRCLE, 700, 10);
        assert!((raw_momentum(&s) - 0.5).abs() < 1e-6);
        line(&mut s, 0, CIRCLE, 310, 10);
        assert!(raw_momentum(&s) > 0.6);
    }

    #[test]
    fn momentum_is_smoothed_over_two_seconds() {
        let mut m = Momentum::default();
        for _ in 0..SMOOTH_TICKS {
            m.push(0.2);
        }
        assert!((m.smoothed() - 0.2).abs() < 1e-5);
        m.push(1.0); // one spike
        assert!(
            m.smoothed() < 0.25,
            "spike barely moves it: {}",
            m.smoothed()
        );
        for _ in 0..SMOOTH_TICKS {
            m.push(0.9);
        }
        assert!((m.smoothed() - 0.9).abs() < 1e-5);
        assert!((m.for_team(1) - 0.1).abs() < 1e-5);
    }

    #[test]
    fn detects_line_broken_and_rout() {
        let mut s = Sim::new(1, Ruleset::builtin(), 64);
        line(&mut s, 0, CIRCLE, 300, 20);
        line(&mut s, 1, CIRCLE, 700, 20);
        let base = Baseline::capture(&s);
        assert!(detect(&s, &base).is_empty());
        // Kill the team-0 front rank (x closest to the enemy are all x=300, so kill 17 of 20 -> front gone).
        for h in s.units.hp.iter_mut().take(17) {
            *h = 0;
        }
        let d = detect(&s, &base);
        assert!(
            d.iter()
                .any(|x| x.kind == CalloutKind::LineBroken && x.team == 0),
            "{d:?}"
        );
        assert!(d.iter().any(|x| x.kind == CalloutKind::Rout && x.team == 0));
        assert!(!d
            .iter()
            .any(|x| x.team == 1 && x.kind == CalloutKind::LineBroken));
    }

    #[test]
    fn detects_flanked() {
        let mut s = Sim::new(1, Ruleset::builtin(), 64);
        line(&mut s, 0, SQUARE, 300, 10);
        line(&mut s, 1, CIRCLE, 700, 10);
        let base = Baseline::capture(&s);
        // Team 1 sends 6 units behind team 0.
        line(&mut s, 1, CIRCLE, 200, 6);
        let d = detect(&s, &base);
        assert!(
            d.iter()
                .any(|x| x.kind == CalloutKind::Flanked && x.team == 0),
            "{d:?}"
        );
    }

    #[test]
    fn callout_cooldown_and_cap() {
        let mut q = CalloutQueue::default();
        let d = |kind, team| Detection {
            kind,
            team,
            x: 0.0,
            y: 0.0,
            magnitude: 0.5,
        };
        assert_eq!(q.update(0, vec![d(CalloutKind::Flanked, 0)]).len(), 1);
        // Same callout again inside 8 s: suppressed.
        assert!(q.update(2000, vec![d(CalloutKind::Flanked, 0)]).is_empty());
        assert_eq!(q.update(8000, vec![d(CalloutKind::Flanked, 0)]).len(), 1);
        // Max two on screen at once.
        let mut q = CalloutQueue::default();
        let shown = q.update(
            0,
            vec![
                d(CalloutKind::Flanked, 0),
                d(CalloutKind::Rout, 0),
                d(CalloutKind::LineBroken, 0),
            ],
        );
        assert_eq!(shown.len(), 2);
        // Lifetime 1.2 s frees a slot.
        assert_eq!(q.update(1300, vec![d(CalloutKind::LineBroken, 0)]).len(), 1);
    }

    #[test]
    fn director_never_alters_sim_and_cuts_are_spaced() {
        let mut s = Sim::new(3, Ruleset::builtin(), 600);
        for i in 0..300 {
            s.spawn(CIRCLE, 0, v(300 + (i % 10) * 4, 100 + (i / 10) * 4));
            s.spawn(CIRCLE, 1, v(301 + (i % 10) * 4, 100 + (i / 10) * 4));
        }
        s.set_order(0, Order::Hold);
        s.set_order(1, Order::Hold);
        let mut twin = Sim::new(3, Ruleset::builtin(), 600);
        for i in 0..300 {
            twin.spawn(CIRCLE, 0, v(300 + (i % 10) * 4, 100 + (i / 10) * 4));
            twin.spawn(CIRCLE, 1, v(301 + (i % 10) * 4, 100 + (i / 10) * 4));
        }
        twin.set_order(0, Order::Hold);
        twin.set_order(1, Order::Hold);
        let mut cam = DirectorCamera::default();
        let mut cut_times = vec![];
        let mut last_cuts = 0;
        for tick in 0..300u64 {
            s.step();
            twin.step();
            let t = tick * 33;
            cam.update(t, &s);
            if cam.cuts != last_cuts {
                last_cuts = cam.cuts;
                cut_times.push(t);
            }
        }
        assert_eq!(
            s.state_hash(),
            twin.state_hash(),
            "camera on/off cannot change the sim"
        );
        assert!(cam.cuts >= 1);
        assert!(
            cut_times.windows(2).all(|w| w[1] - w[0] >= CUT_MIN_GAP_MS),
            "{cut_times:?}"
        );
    }
}
