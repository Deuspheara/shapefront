# Benchmarks

Criterion benches live in `crates/sim-bench/benches/`. Run locally:

```
cargo bench -p shapefront-sim-bench --bench step
```

## Regression gate (CI)

The `bench` job (PRs only) benchmarks the PR base and the PR head **on the same runner**
and runs `scripts/bench_gate.py`, which fails the job if any benchmark median is more than
10% slower than base. Same-runner A/B comparison (base in a separate worktree) avoids the noise of comparing against
numbers recorded on other machines. The criterion report is uploaded as an artifact.

To compare locally:

```
cargo bench -p shapefront-sim-bench --bench step -- --save-baseline base   # on base
cargo bench -p shapefront-sim-bench --bench step -- --baseline base        # on your change
python3 scripts/bench_gate.py
```

## Results (Apple-silicon dev laptop, release profile, 1 thread)

`Sim::step` — one 30 Hz tick, two teams, mixed unit kinds, random start positions
(budget at 30 Hz: 33.3 ms).

| Units  | Median per tick | % of 33 ms budget |
|--------|-----------------|-------------------|
| 1 000  | 0.041 ms        | 0.1 %             |
| 5 000  | 0.275 ms        | 0.8 %             |
| 20 000 | 2.20 ms         | 6.6 %             |

Dense stress (`sim_step_dense/20000_in_256`): 20k units packed into a 256x256 square, measured
mid-engagement (5 ticks after start, the heaviest phase): **10.0 ms** per tick (30% of budget).
`Sim::random_in` picks 8-unit grid cells for dense battles; with the default 16-unit cells this
scenario was 36 ms (over budget), while sparse battles prefer 16-unit cells (2.2 ms vs 3.7 ms).

## Phase 1 acceptance (TRA-28)

`crates/sim/tests/acceptance.rs`: 20 000 units, 300 ticks (10 s game time), run twice, per-tick
state hashes must match (runs in CI). Average cost per tick including a full state hash each
tick, release, dev laptop:

| Scenario                      | ms / tick | Budget (33.3 ms) |
|-------------------------------|-----------|------------------|
| 20k, whole 1024 map           | 3.0       | 9 %              |
| 20k, packed into 256x256      | 13.8      | 41 %             |

Check the budget locally with `SHAPEFRONT_STRICT_PERF=1 cargo test --release -p shapefront-sim --test acceptance`.
Cross-platform determinism is covered by the 20-scenario golden-hash gate (Linux, Windows, WASM).
Next target (Phase 2+): 50k units + 20k projectiles; headroom available via the `parallel` feature.

## Live debug view (TRA-27)

`cargo run -p shapefront-debug-view --release -- --units 20000` renders the sim live
(macroquad; circles/squares/triangles/rings, projectiles as yellow dots). Measured on the
dev laptop with 20 000 units: ~80 fps render, sim keeps exactly 30 Hz (240 ticks in 8 s),
~0.9 ms sim time per frame. Keys: space pause, h hold, m march to centre, r restart.
