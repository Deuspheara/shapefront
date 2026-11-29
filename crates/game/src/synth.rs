//! Procedural audio synthesis (no recorded or generated assets ship, see docs/design/audio-decision.md).
//! Produces mono f32 buffers and 16-bit PCM WAV bytes: SFX one-shots and the five music-layer loops.
use crate::music::{BeatClock, Layer};

pub const SAMPLE_RATE: u32 = 22_050;
pub const BPM: f32 = 110.0;
pub const LOOP_BARS: u32 = 4;

fn t_of(i: usize) -> f32 {
    i as f32 / SAMPLE_RATE as f32
}

/// Plucked note (decaying harmonics). `timbre` 0..3 changes the harmonic mix.
pub fn pluck(freq: f32, timbre: usize, secs: f32) -> Vec<f32> {
    let n = (secs * SAMPLE_RATE as f32) as usize;
    let harm: [f32; 3] = match timbre % 3 {
        0 => [1.0, 0.4, 0.15],
        1 => [1.0, 0.1, 0.5],
        _ => [0.8, 0.6, 0.0],
    };
    (0..n)
        .map(|i| {
            let t = t_of(i);
            let env = (-t * 14.0).exp() * (1.0 - (-t * 600.0).exp());
            let mut s = 0.0;
            for (k, h) in harm.iter().enumerate() {
                s += h * (std::f32::consts::TAU * freq * (k + 1) as f32 * t).sin();
            }
            s * env * 0.35
        })
        .collect()
}

/// Bright two-partial "ting".
pub fn ting() -> Vec<f32> {
    let n = (0.35 * SAMPLE_RATE as f32) as usize;
    (0..n)
        .map(|i| {
            let t = t_of(i);
            let e = (-t * 9.0).exp();
            ((std::f32::consts::TAU * 1760.0 * t).sin()
                + 0.5 * (std::f32::consts::TAU * 2637.0 * t).sin())
                * e
                * 0.3
        })
        .collect()
}

/// Kick-style drum hit.
pub fn drum_hit(secs: f32) -> Vec<f32> {
    let n = (secs * SAMPLE_RATE as f32) as usize;
    let mut phase = 0.0f32;
    (0..n)
        .map(|i| {
            let t = t_of(i);
            let f = 50.0 + 110.0 * (-t * 28.0).exp();
            phase += std::f32::consts::TAU * f / SAMPLE_RATE as f32;
            phase.sin() * (-t * 7.0).exp() * 0.8
        })
        .collect()
}

/// Noise burst ("bass crunch") with a deterministic LCG so output is reproducible.
pub fn crunch() -> Vec<f32> {
    let n = (0.25 * SAMPLE_RATE as f32) as usize;
    let mut x: u32 = 0x1234_5678;
    (0..n)
        .map(|i| {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (x >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
            let t = t_of(i);
            (noise * 0.6 + (std::f32::consts::TAU * 55.0 * t).sin() * 0.6) * (-t * 14.0).exp() * 0.8
        })
        .collect()
}

/// Length in samples of one music loop (exact bars at `BPM`).
pub fn loop_len() -> usize {
    let beat = BeatClock::new(BPM, 0).beat_ms() / 1000.0;
    (beat * 4.0 * LOOP_BARS as f64 * SAMPLE_RATE as f64).round() as usize
}

fn mix_at(dst: &mut [f32], start: usize, src: &[f32], gain: f32) {
    for (i, s) in src.iter().enumerate() {
        if let Some(d) = dst.get_mut(start + i) {
            *d += s * gain;
        }
    }
}

/// One loop of a music layer. All layers have identical length so they stay phase-locked.
pub fn music_loop(layer: Layer) -> Vec<f32> {
    let len = loop_len();
    let mut out = vec![0.0f32; len];
    let beat = (BeatClock::new(BPM, 0).beat_ms() / 1000.0 * SAMPLE_RATE as f64) as usize;
    let beats = (4 * LOOP_BARS) as usize;
    // A minor pentatonic root notes per bar.
    let roots = [110.0f32, 110.0, 98.0, 123.47];
    match layer {
        Layer::Drum => {
            let kick = drum_hit(0.3);
            for b in 0..beats {
                if b % 4 == 0 || b % 4 == 2 {
                    mix_at(&mut out, b * beat, &kick, 1.0);
                } else {
                    mix_at(&mut out, b * beat, &kick, 0.35);
                }
            }
        }
        Layer::Bass => {
            for b in 0..beats {
                let note = pluck(roots[b / 4] * 0.5, 0, 0.45);
                mix_at(&mut out, b * beat, &note, 1.6);
            }
        }
        Layer::Melody => {
            let scale = [1.0f32, 1.2, 1.5, 1.8, 2.0];
            for b in 0..beats {
                let f = roots[b / 4] * 2.0 * scale[(b * 3 + b / 4) % 5];
                mix_at(&mut out, b * beat + beat / 2, &pluck(f, 1, 0.4), 1.0);
            }
        }
        Layer::Pad => {
            for (i, o) in out.iter_mut().enumerate() {
                let t = t_of(i);
                let bar = (i * LOOP_BARS as usize / len).min(3);
                let f = roots[bar];
                let swell = 0.5
                    + 0.5
                        * (std::f32::consts::TAU * t / (LOOP_BARS as f32 * 4.0 * (60.0 / BPM)))
                            .sin()
                            .abs();
                *o = ((std::f32::consts::TAU * f * t).sin()
                    + 0.6 * (std::f32::consts::TAU * f * 1.5 * t).sin())
                    * 0.12
                    * swell;
            }
        }
        Layer::Tension => {
            for (i, o) in out.iter_mut().enumerate() {
                let t = t_of(i);
                let rise = i as f32 / len as f32;
                // Tritone beating, rising.
                *o = ((std::f32::consts::TAU * 220.0 * t).sin()
                    + (std::f32::consts::TAU * 311.13 * t).sin())
                    * 0.1
                    * (0.4 + 0.6 * rise);
            }
        }
    }
    for s in out.iter_mut() {
        *s = s.clamp(-1.0, 1.0);
    }
    out
}

/// 16-bit mono PCM WAV bytes.
pub fn to_wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data_len as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data_len).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    w.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        w.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::LAYERS;

    #[test]
    fn all_layers_same_length_exact_bars_and_in_range() {
        let len = loop_len();
        // 110 bpm, 16 beats = 8.727 s.
        assert!((len as f32 / SAMPLE_RATE as f32 - 8.727).abs() < 0.01);
        for l in LAYERS {
            let b = music_loop(l);
            assert_eq!(b.len(), len, "{l:?}");
            assert!(b.iter().all(|s| s.abs() <= 1.0 && s.is_finite()));
            assert!(b.iter().any(|s| s.abs() > 0.02), "{l:?} is silent");
        }
    }

    #[test]
    fn synthesis_is_deterministic() {
        assert_eq!(music_loop(Layer::Melody), music_loop(Layer::Melody));
        assert_eq!(crunch(), crunch());
    }

    #[test]
    fn wav_header_is_valid() {
        let w = to_wav(&ting());
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        let data_len = u32::from_le_bytes([w[40], w[41], w[42], w[43]]) as usize;
        assert_eq!(w.len(), 44 + data_len);
        assert_eq!(
            u32::from_le_bytes([w[24], w[25], w[26], w[27]]),
            SAMPLE_RATE
        );
    }

    #[test]
    fn pluck_pitch_rises_with_frequency() {
        // Zero-crossing count scales with frequency.
        let zc = |b: &[f32]| b.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!(zc(&pluck(880.0, 0, 0.3)) > zc(&pluck(440.0, 0, 0.3)));
        assert!(!drum_hit(0.2).is_empty());
    }
}
