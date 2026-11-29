# Phase 2 - feel slice: progress

Capture video: [phase2-capture.mp4](phase2-capture.mp4) (levels 1-5, ~3.5 min, 1280x800, 30 fps, **no audio**) and a
[contact sheet](phase2-contact-sheet.png). Recorded by the game itself in demo mode - a scripted player paints each
level's reference solution with the real brush, presses FIGHT and the ceremony plays:

```
cargo run -p shapefront-game --features app --release -- --demo --level N --mute \
    --capture-dir /tmp/capN --capture-every 2     # PNG frames, virtual 60 Hz clock
ffmpeg -framerate 30 -i /tmp/capN/frame_%05d.png -vf scale=1280:800 -c:v libx264 -pix_fmt yuv420p -crf 26 levelN.mp4
```

What the video shows: brush pop-in and budget notch, 900 ms wind-up with camera pull-back, release on the beat grid,
first-contact hit-stop, momentum bar, callouts, last stand / final blow slow-mo, results ceremony with stamps and gold
count-up. What it does not show: audio (the synthesised music layers and SFX play in the live game but are not part
of the recording), haptics (no device), and a real person playing (see docs/playtests/README.md).

## Play it
`cargo run -p shapefront-game --features app --release` - drag to paint, `1-4` unit, `Z/Y` undo/redo, `C` clear,
`E` print template code, `Space` FIGHT, `Enter` skip ceremony, `R` retry with ghost, `N` next level.
`--reduced-motion` removes shake/flash/slow-mo/hit-stop; `--mute` silences audio.

## Issue status
| Issue | Module | Notes |
|---|---|---|
| TRA-30 | `Cargo.toml`, docs/design/audio-decision.md | Bevy 0.20.1, bevy_kira_audio |
| TRA-31 | `render.rs`, assets/shaders/sdf_shape.wesl | 50k @ 69 fps, docs/progress/renderer.md |
| TRA-32 | `brush.rs` | |
| TRA-33 | `formation.rs` | |
| TRA-34 | `budget.rs` | |
| TRA-35 | `feedback.rs` | |
| TRA-36 | `fight.rs` | |
| TRA-37 | `momentum.rs` | |
| TRA-38 | `moments.rs` | |
| TRA-39 | `results.rs` | |
| TRA-40 | `defeat.rs` | |
| TRA-41 | `music.rs`, `synth.rs`, `audio.rs` | |
| TRA-42 | `levels.rs`, `battle.rs`, `bots.rs`, `app.rs`, content/levels.ron | bot playtests; human playtest still open |
| TRA-79 | sim `world.rs` | aggro seek + Attack order, found while building the levels |

## Known gaps / honest notes
- Human playtests not done (docs/playtests/README.md).
- The upgrade tree does not exist yet (Phase 3), so the ceremony's "next goal" points at the next level instead.
- Template code UI is print-to-stdout only; no on-screen template field yet.
- Callout/cue visuals are text + camera shake + slow-mo; shockwave, crown aura, coin shower etc. named in the
  feedback spec are logged as cues (and audio plays) but have no dedicated particle visuals yet.
- Haptics: cues carry the haptic id, nothing consumes it (no device layer yet).
