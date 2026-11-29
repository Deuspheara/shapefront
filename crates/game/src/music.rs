//! Music timing. [`BeatClock`] is the game-side beat grid used to quantise audio cues (docs/design/audio-decision.md).
//! Adaptive layer mixing is added in the same module (TRA-41).

/// Fixed-tempo beat grid in game milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeatClock {
    pub bpm: f32,
    /// Time of beat 0.
    pub origin_ms: u64,
    pub beats_per_bar: u32,
}

impl BeatClock {
    pub fn new(bpm: f32, origin_ms: u64) -> Self {
        assert!(bpm > 0.0);
        Self {
            bpm,
            origin_ms,
            beats_per_bar: 4,
        }
    }

    pub fn beat_ms(&self) -> f64 {
        60_000.0 / self.bpm as f64
    }

    /// Time of beat `n`.
    pub fn beat_time(&self, n: u64) -> u64 {
        self.origin_ms + (n as f64 * self.beat_ms()).round() as u64
    }

    /// Index of the beat that is playing at `t` (0 before the origin).
    pub fn beat_at(&self, t: u64) -> u64 {
        if t < self.origin_ms {
            return 0;
        }
        ((t - self.origin_ms) as f64 / self.beat_ms()).floor() as u64
    }

    /// First beat boundary at or after `t`.
    pub fn next_beat_at_or_after(&self, t: u64) -> u64 {
        if t <= self.origin_ms {
            return self.origin_ms;
        }
        let n = self.beat_at(t);
        let bt = self.beat_time(n);
        if bt >= t {
            bt
        } else {
            self.beat_time(n + 1)
        }
    }

    /// First bar line (beat 0 of a bar) at or after `t`.
    pub fn next_downbeat_at_or_after(&self, t: u64) -> u64 {
        let mut n = self.beat_at(self.next_beat_at_or_after(t));
        while !n.is_multiple_of(self.beats_per_bar as u64) {
            n += 1;
        }
        self.beat_time(n)
    }
}

// ------------------------------------------------------------------ adaptive layers (TRA-41)

/// Music layers. All loops share length and tempo so they stay in sync when volumes change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    /// Setup bed: calm, quiet.
    Pad,
    /// Single drum: the only layer during FIGHT wind-up, and the pulse of the whole battle.
    Drum,
    Bass,
    /// Bright line that rises when the player is winning.
    Melody,
    /// Dissonant swell when losing / last stand.
    Tension,
}

pub const LAYERS: [Layer; 5] = [
    Layer::Pad,
    Layer::Drum,
    Layer::Bass,
    Layer::Melody,
    Layer::Tension,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MusicState {
    #[default]
    Setup,
    /// 900 ms wind-up: music drops to one drum.
    WindUp,
    Battle,
    /// Result screen: everything fades to the pad.
    Results,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayerVolumes {
    pub pad: f32,
    pub drum: f32,
    pub bass: f32,
    pub melody: f32,
    pub tension: f32,
}

impl LayerVolumes {
    pub fn get(&self, l: Layer) -> f32 {
        match l {
            Layer::Pad => self.pad,
            Layer::Drum => self.drum,
            Layer::Bass => self.bass,
            Layer::Melody => self.melody,
            Layer::Tension => self.tension,
        }
    }
    fn lerp_to(&mut self, t: &LayerVolumes, a: f32) {
        let f = |c: &mut f32, x: f32| *c += (x - *c) * a;
        f(&mut self.pad, t.pad);
        f(&mut self.drum, t.drum);
        f(&mut self.bass, t.bass);
        f(&mut self.melody, t.melody);
        f(&mut self.tension, t.tension);
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Target mix for a state. `momentum` is the player's smoothed 0..1 momentum; `last_stand` adds tension.
pub fn target_mix(state: MusicState, momentum: f32, last_stand: bool) -> LayerVolumes {
    match state {
        MusicState::Setup => LayerVolumes {
            pad: 0.7,
            drum: 0.0,
            bass: 0.0,
            melody: 0.0,
            tension: 0.0,
        },
        MusicState::WindUp => LayerVolumes {
            pad: 0.0,
            drum: 1.0,
            bass: 0.0,
            melody: 0.0,
            tension: 0.0,
        },
        MusicState::Results => LayerVolumes {
            pad: 0.8,
            drum: 0.0,
            bass: 0.0,
            melody: 0.0,
            tension: 0.0,
        },
        MusicState::Battle => LayerVolumes {
            pad: 0.0,
            drum: 1.0,
            bass: 0.35 + 0.5 * smoothstep(0.2, 0.5, momentum),
            melody: smoothstep(0.5, 0.8, momentum),
            tension: if last_stand {
                1.0
            } else {
                1.0 - smoothstep(0.15, 0.45, momentum)
            },
        },
    }
}

/// Smooths layer volumes toward the target mix (no clicks): ~`fade_ms` to close 95% of a step.
#[derive(Clone, Debug)]
pub struct MusicDirector {
    pub volumes: LayerVolumes,
    pub fade_ms: f32,
}

impl Default for MusicDirector {
    fn default() -> Self {
        Self {
            volumes: LayerVolumes::default(),
            fade_ms: 1200.0,
        }
    }
}

impl MusicDirector {
    pub fn update(
        &mut self,
        dt_ms: f32,
        state: MusicState,
        momentum: f32,
        last_stand: bool,
    ) -> LayerVolumes {
        let target = target_mix(state, momentum, last_stand);
        // Wind-up and results cut faster so the drop is felt.
        let fade = if matches!(state, MusicState::WindUp) {
            150.0
        } else {
            self.fade_ms
        };
        let a = 1.0 - (-3.0 * dt_ms / fade).exp();
        self.volumes.lerp_to(&target, a);
        self.volumes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beat_grid_quantises() {
        let c = BeatClock::new(120.0, 0); // 500 ms beats
        assert_eq!(c.next_beat_at_or_after(0), 0);
        assert_eq!(c.next_beat_at_or_after(1), 500);
        assert_eq!(c.next_beat_at_or_after(900), 1000);
        assert_eq!(c.next_beat_at_or_after(1000), 1000);
        assert_eq!(c.next_downbeat_at_or_after(900), 2000);
        assert_eq!(c.beat_at(1499), 2);
    }

    #[test]
    fn origin_offset() {
        let c = BeatClock::new(100.0, 250); // 600 ms beats
        assert_eq!(c.next_beat_at_or_after(100), 250);
        assert_eq!(c.next_beat_at_or_after(251), 850);
    }

    #[test]
    fn windup_is_drum_only_after_fade() {
        let mut d = MusicDirector::default();
        for _ in 0..100 {
            d.update(16.0, MusicState::Battle, 0.9, false);
        }
        assert!(d.volumes.melody > 0.9);
        for _ in 0..60 {
            d.update(16.0, MusicState::WindUp, 0.9, false);
        }
        let v = d.volumes;
        assert!(
            v.drum > 0.95 && v.bass < 0.05 && v.melody < 0.05 && v.pad < 0.05,
            "{v:?}"
        );
    }

    #[test]
    fn layers_follow_momentum() {
        let mix = |m| target_mix(MusicState::Battle, m, false);
        let (lose, even, win) = (mix(0.1), mix(0.5), mix(0.9));
        assert!(win.melody > even.melody && even.melody >= lose.melody);
        assert!(lose.tension > even.tension && even.tension >= win.tension);
        assert!(win.bass > lose.bass);
        assert_eq!(win.melody, 1.0);
        assert_eq!(lose.melody, 0.0);
        // Last stand forces tension regardless of momentum.
        assert_eq!(target_mix(MusicState::Battle, 0.9, true).tension, 1.0);
    }

    #[test]
    fn volumes_move_smoothly_without_jumps() {
        let mut d = MusicDirector::default();
        let mut prev = d.volumes.drum;
        for _ in 0..200 {
            let v = d.update(16.0, MusicState::Battle, 0.5, false).drum;
            assert!((v - prev).abs() < 0.1, "step {}", (v - prev).abs());
            prev = v;
        }
        assert!(prev > 0.95);
    }

    #[test]
    fn setup_and_results_are_pad_only() {
        for s in [MusicState::Setup, MusicState::Results] {
            let t = target_mix(s, 0.5, false);
            assert!(
                t.pad > 0.0
                    && t.drum == 0.0
                    && t.melody == 0.0
                    && t.bass == 0.0
                    && t.tension == 0.0
            );
        }
    }
}
