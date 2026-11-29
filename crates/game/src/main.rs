//! SHAPEFRONT game binary (Bevy 0.20 + bevy_kira_audio). Phase 2 fills this in.
use bevy::prelude::*;
use bevy_kira_audio::AudioPlugin;

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, AudioPlugin))
        .add_systems(Startup, |mut c: Commands| {
            c.spawn(Camera2d);
        })
        .run();
}
