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
}
