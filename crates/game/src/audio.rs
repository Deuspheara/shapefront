//! Kira audio glue (feature `app`). The game decides *what* to play (pure logic modules); this plays it.
//! All sounds are synthesised at startup (`synth`), nothing is loaded from disk.
use crate::music::{Layer, LayerVolumes, LAYERS};
use crate::synth;
use bevy::prelude::*;
use bevy_kira_audio::prelude::*;
use bevy_kira_audio::AudioSource;
use std::sync::Arc;
use std::time::Duration;

#[derive(Resource)]
struct PadCh;
#[derive(Resource)]
struct DrumCh;
#[derive(Resource)]
struct BassCh;
#[derive(Resource)]
struct MelodyCh;
#[derive(Resource)]
struct TensionCh;
#[derive(Resource)]
struct SfxCh;

#[derive(Clone, Debug, PartialEq)]
pub enum Sfx {
    Pluck {
        ratio: f32,
        timbre: usize,
    },
    Ting,
    Drum,
    Crunch,
    /// Stamp, scaled by size (1.0 = first stamp).
    Stamp(f32),
    Tick(f32),
}

/// Queue of one-shots for this frame, plus the desired music mix and master volume.
#[derive(Resource, Default)]
pub struct AudioBus {
    pub sfx: Vec<Sfx>,
    pub mix: LayerVolumes,
    pub master: f32,
}

#[derive(Resource)]
struct Sounds {
    layers: [Handle<AudioSource>; 5],
    plucks: [Handle<AudioSource>; 3],
    ting: Handle<AudioSource>,
    drum: Handle<AudioSource>,
    crunch: Handle<AudioSource>,
    tick: Handle<AudioSource>,
}

fn amp_to_db(a: f32) -> f32 {
    if a <= 0.001 {
        -60.0
    } else {
        (20.0 * a.log10()).max(-60.0)
    }
}

fn source(samples: &[f32]) -> AudioSource {
    let frames: Vec<Frame> = samples.iter().map(|&s| Frame::from_mono(s)).collect();
    AudioSource {
        sound: StaticSoundData {
            sample_rate: synth::SAMPLE_RATE,
            frames: Arc::from(frames),
            settings: StaticSoundSettings::default(),
            slice: None,
        },
    }
}

pub struct GameAudioPlugin;

impl Plugin for GameAudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(bevy_kira_audio::AudioPlugin)
            .add_audio_channel::<PadCh>()
            .add_audio_channel::<DrumCh>()
            .add_audio_channel::<BassCh>()
            .add_audio_channel::<MelodyCh>()
            .add_audio_channel::<TensionCh>()
            .add_audio_channel::<SfxCh>()
            .insert_resource(AudioBus {
                master: 0.8,
                ..default()
            })
            .add_systems(Startup, start_music)
            .add_systems(PostUpdate, apply_bus);
    }
}

#[allow(clippy::too_many_arguments)]
fn start_music(
    mut commands: Commands,
    mut assets: ResMut<Assets<AudioSource>>,
    pad: Res<AudioChannel<PadCh>>,
    drum: Res<AudioChannel<DrumCh>>,
    bass: Res<AudioChannel<BassCh>>,
    melody: Res<AudioChannel<MelodyCh>>,
    tension: Res<AudioChannel<TensionCh>>,
) {
    let layers: [Handle<AudioSource>; 5] =
        std::array::from_fn(|i| assets.add(source(&synth::music_loop(LAYERS[i]))));
    let plucks: [Handle<AudioSource>; 3] =
        std::array::from_fn(|t| assets.add(source(&synth::pluck(440.0, t, 0.5))));
    // All layers start on the same frame and have identical length, so they stay phase-locked.
    pad.play(layers[0].clone()).looped().with_volume(-60.0);
    drum.play(layers[1].clone()).looped().with_volume(-60.0);
    bass.play(layers[2].clone()).looped().with_volume(-60.0);
    melody.play(layers[3].clone()).looped().with_volume(-60.0);
    tension.play(layers[4].clone()).looped().with_volume(-60.0);
    commands.insert_resource(Sounds {
        layers,
        plucks,
        ting: assets.add(source(&synth::ting())),
        drum: assets.add(source(&synth::drum_hit(0.4))),
        crunch: assets.add(source(&synth::crunch())),
        tick: assets.add(source(&synth::pluck(1200.0, 2, 0.06))),
    });
}

#[allow(clippy::too_many_arguments)]
fn apply_bus(
    mut bus: ResMut<AudioBus>,
    sounds: Option<Res<Sounds>>,
    pad: Res<AudioChannel<PadCh>>,
    drum: Res<AudioChannel<DrumCh>>,
    bass: Res<AudioChannel<BassCh>>,
    melody: Res<AudioChannel<MelodyCh>>,
    tension: Res<AudioChannel<TensionCh>>,
    sfx: Res<AudioChannel<SfxCh>>,
) {
    let Some(sounds) = sounds else { return };
    let tween = AudioTween::linear(Duration::from_millis(60));
    let m = bus.master;
    let v = bus.mix;
    pad.set_volume(amp_to_db(v.get(Layer::Pad) * m * 0.6))
        .fade_in(tween);
    drum.set_volume(amp_to_db(v.get(Layer::Drum) * m))
        .fade_in(tween);
    bass.set_volume(amp_to_db(v.get(Layer::Bass) * m))
        .fade_in(tween);
    melody
        .set_volume(amp_to_db(v.get(Layer::Melody) * m * 0.8))
        .fade_in(tween);
    tension
        .set_volume(amp_to_db(v.get(Layer::Tension) * m * 0.7))
        .fade_in(tween);
    let _ = &sounds.layers;
    for e in bus.sfx.drain(..) {
        match e {
            Sfx::Pluck { ratio, timbre } => {
                sfx.play(sounds.plucks[timbre % 3].clone())
                    .with_playback_rate(ratio as f64)
                    .with_volume(amp_to_db(0.7 * m));
            }
            Sfx::Ting => {
                sfx.play(sounds.ting.clone())
                    .with_volume(amp_to_db(0.8 * m));
            }
            Sfx::Drum => {
                sfx.play(sounds.drum.clone()).with_volume(amp_to_db(m));
            }
            Sfx::Crunch => {
                sfx.play(sounds.crunch.clone()).with_volume(amp_to_db(m));
            }
            Sfx::Stamp(scale) => {
                sfx.play(sounds.drum.clone())
                    .with_playback_rate(1.2 / scale as f64)
                    .with_volume(amp_to_db((0.5 + 0.2 * scale).min(1.0) * m));
            }
            Sfx::Tick(pitch) => {
                sfx.play(sounds.tick.clone())
                    .with_playback_rate(pitch as f64)
                    .with_volume(amp_to_db(0.4 * m));
            }
        }
    }
}
