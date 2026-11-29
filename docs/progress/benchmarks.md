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

(TRA-25 baseline; dense-battle numbers are recorded in the Phase 1 acceptance, TRA-28.)

## Live debug view (TRA-27)

`cargo run -p shapefront-debug-view --release -- --units 20000` renders the sim live
(macroquad; circles/squares/triangles/rings, projectiles as yellow dots). Measured on the
dev laptop with 20 000 units: ~80 fps render, sim keeps exactly 30 Hz (240 ticks in 8 s),
~0.9 ms sim time per frame. Keys: space pause, h hold, m march to centre, r restart.
