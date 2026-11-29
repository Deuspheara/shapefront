# Audio library decision (TRA-30)

**Decision: `bevy_kira_audio` 0.27.1** (Kira backend), behind the `app` feature of `shapefront-game`.

## Version check (done before choosing)
- Bevy: crates.io latest is **0.20.1** (matches the plan). The game crate uses Bevy's feature collections with
  `default-features = false`: `2d` (app + platform + 2D render) and `ui` (bevy_ui + text). Bevy's own `audio`
  collection (`bevy_audio` + vorbis) is intentionally *not* enabled.
- `bevy_kira_audio` 0.27.1 declares bevy 0.20-compatible sub-crates and builds in this workspace.

## What the game needs (docs/design/feedback-spec.md)
| Need | `bevy_audio` | `bevy_kira_audio` |
|---|---|---|
| Pluck pitch rising per stroke (playback rate per instance) | per-sink speed, no tween | `set_playback_rate` with tween |
| Adaptive music: N looping layers, volume follows momentum | volume per sink, hard steps | channels + per-instance volume tweens (smooth, no clicks) |
| Fade/duck on wind-up ("music drops to single drum") | manual | tweened volume per channel |
| Separate SFX / music / UI buses with settings sliders | manual | typed channels (`AudioChannel<T>`) |
| Beat-quantised start ("kicks in on the downbeat") | none | no clock API in the Bevy wrapper either |

## Beat grid
Neither wrapper exposes sample-accurate clocks, so quantisation lives in engine-agnostic game code
(`shapefront_game::music::BeatClock`): the fight release is scheduled for the next beat boundary of a game-side
clock and the audio call is issued on that frame. At 60 fps the error is below 17 ms, below the audible
threshold for a drum-hit cue. If that proves audible in playtests we can drop to Kira's clock API directly.

## Why not `bevy_audio`
Plain `bevy_audio` covers one-shots but makes the adaptive layer mixing and tweened ducking hand-written.
Kira gives smooth tweens and channels for free, and keeps mixing off the main thread.

## Architecture consequence
All audio *decisions* (which layer at what volume, pitch for stroke N, which event fires) are pure functions in
the engine-free part of `shapefront-game` and are unit tested. The `app` feature only translates those decisions
into Kira calls, so the library choice is easy to revisit.

## Assets
No recorded audio is shipped. Sounds are synthesised procedurally (`shapefront_game::synth`: pluck, ting, drum,
crunch...) into WAV buffers at startup, consistent with the procedural-SDF art direction (no generated assets
at runtime).
