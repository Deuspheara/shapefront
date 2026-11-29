//! Painting brush (TRA-32): strokes lay units along the pointer path with a 60 ms pop-in overshoot,
//! a rising pluck per placement batch and a rolling counter. Feedback spec rows: `brush_pop`, counter roll.
use crate::army::{Army, Placement, MIN_SPACING};

/// Pop-in duration (feedback spec `brush_pop.timing_ms`).
pub const POP_MS: f32 = 60.0;
pub const POP_PEAK: f32 = 1.15;
/// A pluck sounds every this many placed units; a haptic tick every `TICK_EVERY`.
pub const PLUCK_EVERY: usize = 3;
pub const TICK_EVERY: usize = 10;
/// Counter digit roll-up duration.
pub const COUNTER_ROLL_MS: f32 = 200.0;

/// Pop scale at `t_ms` after placement: 0 -> 1.15 (overshoot) -> 1.0 at 60 ms.
/// `reduced_motion` swaps in the `no_scale` alternative (always 1.0).
pub fn pop_scale(t_ms: f32, reduced_motion: bool) -> f32 {
    if reduced_motion || t_ms >= POP_MS {
        return 1.0;
    }
    let peak_t = POP_MS * 0.6;
    if t_ms <= 0.0 {
        0.0
    } else if t_ms < peak_t {
        let u = t_ms / peak_t;
        POP_PEAK * (1.0 - (1.0 - u) * (1.0 - u)) // ease-out to the overshoot
    } else {
        let u = (t_ms - peak_t) / (POP_MS - peak_t);
        POP_PEAK + (1.0 - POP_PEAK) * u
    }
}

/// Pentatonic steps (semitones) climbed within a stroke; wraps up an octave each cycle.
const PENTATONIC: [i32; 5] = [0, 2, 4, 7, 9];
/// Three timbres cycled per session so the sound does not habituate.
pub const TIMBRES: usize = 3;

/// Semitone offset of the `n`th pluck (0-based) in a stroke. Strictly increasing.
pub fn pluck_semitones(n: usize) -> i32 {
    PENTATONIC[n % 5] + 12 * (n / 5) as i32
}

/// Playback-rate ratio for a semitone offset, capped at +2 octaves so it never turns shrill.
pub fn pitch_ratio(semitones: i32) -> f32 {
    2f32.powf(semitones.min(24) as f32 / 12.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BrushEvent {
    /// Unit placed: start its pop animation.
    Pop {
        index: usize,
    },
    Pluck {
        ratio: f32,
        timbre: usize,
    },
    HapticTick,
}

/// One in-progress stroke. Pitch rises with the number of units placed in the stroke and resets per stroke.
#[derive(Debug, Default)]
pub struct Stroke {
    last: Option<(f32, f32)>,
    placed: usize,
    plucks: usize,
}

#[derive(Debug, Default)]
pub struct Brush {
    pub kind: u8,
    /// Spacing between units along the stroke (world units).
    pub spacing: i32,
    stroke: Option<Stroke>,
    strokes_this_session: usize,
}

impl Brush {
    pub fn new(kind: u8) -> Self {
        Self {
            kind,
            spacing: MIN_SPACING + 2,
            ..Default::default()
        }
    }

    pub fn begin(
        &mut self,
        x: f32,
        y: f32,
        army: &mut Army,
        budget_left: u32,
        costs: &[u32],
    ) -> Vec<BrushEvent> {
        self.stroke = Some(Stroke::default());
        self.strokes_this_session += 1;
        let (k, s) = (self.kind, self.spacing);
        self.drag_inner(x, y, army, budget_left, costs, k, s)
    }

    pub fn drag(
        &mut self,
        x: f32,
        y: f32,
        army: &mut Army,
        budget_left: u32,
        costs: &[u32],
    ) -> Vec<BrushEvent> {
        let (k, s) = (self.kind, self.spacing);
        self.drag_inner(x, y, army, budget_left, costs, k, s)
    }

    pub fn end(&mut self) {
        self.stroke = None;
    }

    pub fn strokes(&self) -> usize {
        self.strokes_this_session
    }

    #[allow(clippy::too_many_arguments)]
    fn drag_inner(
        &mut self,
        x: f32,
        y: f32,
        army: &mut Army,
        mut budget_left: u32,
        costs: &[u32],
        kind: u8,
        spacing: i32,
    ) -> Vec<BrushEvent> {
        let timbre = (self.strokes_this_session.saturating_sub(1)) % TIMBRES;
        let Some(st) = self.stroke.as_mut() else {
            return vec![];
        };
        let mut ev = Vec::new();
        // Walk the segment from the last stamped point to the pointer, stamping every `spacing`.
        let from = st.last.unwrap_or((x, y));
        let (dx, dy) = (x - from.0, y - from.1);
        let dist = (dx * dx + dy * dy).sqrt();
        let steps = if st.last.is_none() {
            0
        } else {
            (dist / spacing as f32).floor() as usize
        };
        let mut candidates: Vec<(f32, f32)> = Vec::new();
        if st.last.is_none() {
            candidates.push((x, y));
        }
        for i in 1..=steps {
            let t = (i * spacing as usize) as f32 / dist;
            candidates.push((from.0 + dx * t, from.1 + dy * t));
        }
        let mut last = st.last;
        for (cx, cy) in candidates {
            last = Some((cx, cy));
            let cost = costs[kind as usize];
            if cost > budget_left {
                break;
            }
            let p = Placement {
                kind,
                x: cx.round() as i32,
                y: cy.round() as i32,
            };
            if army.try_add(p) {
                budget_left -= cost;
                st.placed += 1;
                ev.push(BrushEvent::Pop {
                    index: army.len() - 1,
                });
                if st.placed % PLUCK_EVERY == 1 {
                    ev.push(BrushEvent::Pluck {
                        ratio: pitch_ratio(pluck_semitones(st.plucks)),
                        timbre,
                    });
                    st.plucks += 1;
                }
                if st.placed % TICK_EVERY == 0 {
                    ev.push(BrushEvent::HapticTick);
                }
            }
        }
        st.last = last.or(st.last);
        ev
    }
}

/// Rolling counter: value displayed `t_ms` into a roll from `from` to `to` (ease-out, 200 ms).
pub fn counter_display(from: u32, to: u32, t_ms: f32) -> u32 {
    if t_ms >= COUNTER_ROLL_MS {
        return to;
    }
    let u = (t_ms / COUNTER_ROLL_MS).clamp(0.0, 1.0);
    let e = 1.0 - (1.0 - u) * (1.0 - u);
    (from as f32 + (to as f32 - from as f32) * e).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    const COSTS: [u32; 4] = [10, 25, 18, 20];

    #[test]
    fn pop_overshoots_then_settles_in_60ms() {
        assert_eq!(pop_scale(0.0, false), 0.0);
        let peak = (0..=60)
            .map(|t| pop_scale(t as f32, false))
            .fold(0.0, f32::max);
        assert!((peak - POP_PEAK).abs() < 0.01, "peak {peak}");
        assert_eq!(pop_scale(60.0, false), 1.0);
        assert_eq!(pop_scale(500.0, false), 1.0);
        assert_eq!(pop_scale(10.0, true), 1.0, "reduced motion: no scale");
    }

    #[test]
    fn pitch_rises_per_pluck_and_resets_per_stroke() {
        let ratios: Vec<f32> = (0..10).map(|n| pitch_ratio(pluck_semitones(n))).collect();
        assert!(ratios.windows(2).all(|w| w[1] > w[0]));
        let mut army = Army::default();
        let mut b = Brush::new(0);
        let plucks = |ev: &[BrushEvent]| -> Vec<f32> {
            ev.iter()
                .filter_map(|e| {
                    if let BrushEvent::Pluck { ratio, .. } = e {
                        Some(*ratio)
                    } else {
                        None
                    }
                })
                .collect()
        };
        let mut all = b.begin(50.0, 50.0, &mut army, 1000, &COSTS);
        for i in 1..=20 {
            all.extend(b.drag(50.0 + i as f32 * 6.0, 50.0, &mut army, 1000, &COSTS));
        }
        b.end();
        let p = plucks(&all);
        assert!(p.len() >= 5 && p.windows(2).all(|w| w[1] > w[0]), "{p:?}");
        // New stroke restarts at the root pitch.
        let first = plucks(&b.begin(50.0, 200.0, &mut army, 1000, &COSTS));
        assert_eq!(first, vec![1.0]);
    }

    #[test]
    fn stroke_places_spaced_units_and_respects_budget() {
        let mut army = Army::default();
        let mut b = Brush::new(0);
        b.begin(20.0, 20.0, &mut army, 35, &COSTS);
        let left = 35 - army.cost(&COSTS);
        let ev = b.drag(120.0, 20.0, &mut army, left, &COSTS);
        assert!(ev.iter().any(|e| matches!(e, BrushEvent::Pop { .. })));
        assert_eq!(army.len(), 3, "35 budget / 10 each");
        let xs: Vec<i32> = army.units.iter().map(|u| u.x).collect();
        assert!(xs.windows(2).all(|w| w[1] - w[0] >= MIN_SPACING));
    }

    #[test]
    fn timbre_cycles_per_stroke() {
        let mut army = Army::default();
        let mut b = Brush::new(0);
        let mut timbres = vec![];
        for s in 0..4 {
            let ev = b.begin(30.0, 30.0 + s as f32 * 30.0, &mut army, 1000, &COSTS);
            for e in ev {
                if let BrushEvent::Pluck { timbre, .. } = e {
                    timbres.push(timbre);
                }
            }
            b.end();
        }
        assert_eq!(timbres, vec![0, 1, 2, 0]);
    }

    #[test]
    fn counter_rolls_in_200ms() {
        assert_eq!(counter_display(0, 100, 0.0), 0);
        assert!(counter_display(0, 100, 100.0) > 50);
        assert_eq!(counter_display(0, 100, 200.0), 100);
    }

    #[test]
    fn haptic_tick_every_ten() {
        let mut army = Army::default();
        let mut b = Brush::new(0);
        let mut ev = b.begin(10.0, 10.0, &mut army, 10_000, &COSTS);
        for i in 1..=40 {
            ev.extend(b.drag(10.0 + i as f32 * 6.0, 10.0, &mut army, 10_000, &COSTS));
        }
        let ticks = ev.iter().filter(|e| **e == BrushEvent::HapticTick).count();
        assert_eq!(ticks, army.len() / TICK_EVERY);
    }
}
