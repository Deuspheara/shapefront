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

## Aggro seek + Attack order (TRA-79): intentional workload change

Phase 2 playtests showed that armies in misaligned lanes walked straight through each other (melee range is
1 unit) and battles stalemated. Marching units with no weapon target now close in on an enemy found within
`AGGRO_RANGE` (16 units; early-exit scan every 8 ticks, staggered per unit) and `Order::Attack` marches at the enemy
centroid. Hold never seeks. Golden hashes were regenerated (all three platforms still compare against the same file).

Because units now actually fight, the criterion workloads do more work per tick, so the A/B regression gate reports
a slowdown that is workload, not overhead (seeking with the scan stubbed out: +3..6 %). Local A/B on the M2 Pro
(base = renderer branch):

| bench | before | after |
|---|---|---|
| sim_step/1000 | 0.040 ms | 0.047 ms |
| sim_step/5000 | 0.288 ms | 0.365 ms |
| sim_step/20000 | 2.20 ms | 3.10 ms |
| sim_step_dense/20000_in_256 | 10.1 ms | 14.8 ms |

Still well inside the 33.3 ms tick budget (45 %). The PR carries the `bench-baseline-reset` label, which skips the
A/B gate for intentional workload changes; the new numbers become the baseline for later PRs.
