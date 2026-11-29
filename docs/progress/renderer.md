# SDF renderer benchmark (TRA-31)

Renderer: `crates/game/src/render.rs` + `crates/game/assets/shaders/sdf_shape.wesl`. One dynamic quad mesh and one
`Material2d` per shape kind (circle, square, triangle, dot-ring, arrowhead, hexagon, pentagon, diamond), so a
battle draws in **one draw call per shape kind present** (4 for the Phase 1 roster). Shapes are evaluated as signed
distance fields in the fragment shader: flat fill, thin lighter rim, 1 px anti-aliased edge. No sprites.

```
cargo run -p shapefront-game --features app --release -- --units 50000 --exit-after 10 [--no-vsync]
```

Dev machine: Apple M2 Pro (Metal), macOS, window 1100x800, random two-team battle from `Sim::random`,
sim stepping live at 30 Hz on the main thread.

| Units | Mode | Avg FPS | Avg frame | Sim / tick | Draw calls |
|---|---|---|---|---|---|
| 20,000 | uncapped | 187.6 | 5.3 ms | 2.8 ms | 4 |
| 50,000 | uncapped | **69.1** | 14.5 ms | 11.4 ms | 4 |
| 50,000 | vsync (120 Hz display) | 117.9 | 8.5 ms | 10.8 ms | 4 |

Acceptance (50k units at 60 fps on dev machine): **met** (69 fps uncapped, with the sim running in the same frame).
Worst single frame was ~42 ms (start-up shader compile / first mesh upload).

Notes
- The per-frame cost is dominated by the sim tick (11 ms at 50k, 1 tick per 2 frames) and CPU quad-batch rebuild.
  If needed later: build quads in the sim thread, or move to true GPU instancing with a storage buffer.
- Assets are loaded from `crates/game/assets` (the binary points `AssetPlugin` at the crate directory); packaging
  for release should embed the shader.
- `--capture-dir DIR --capture-every N` writes PNG frames (used for the Phase 2 capture video, TRA-42).
