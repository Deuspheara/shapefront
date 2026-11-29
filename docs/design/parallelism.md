# Parallelism evaluation (TRA-26)

**Question:** rayon with ordered reduction vs. single thread (+SIMD) for `Sim::step`?

## What was tried

Target acquisition (phase 1 of `step`: nearest living enemy in weapon range per unit) is a
pure function of read-only state (`acquire(units, grid, rules, i)`) writing to a distinct
slot per unit. It was parallelised with `rayon::par_iter_mut().enumerate()` behind the
`parallel` cargo feature of `shapefront-sim`.

Determinism: each output slot depends only on immutable inputs, never on thread scheduling,
so no floating point or reduction-order issues exist (the sim is fixed-point). The
determinism gate golden hashes pass unchanged with `--features parallel` (checked locally and
in CI on Linux). Damage application stays serial and index-ordered.

## Measurements

Apple-silicon dev laptop, 10 logical cores, release, `cargo bench -p shapefront-sim-bench`
(median per tick):

| Units  | Single thread | rayon (`parallel`) | Speed-up |
|--------|---------------|--------------------|----------|
| 1 000  | 0.039 ms      | 0.100 ms           | 0.4x (slower: pool overhead) |
| 5 000  | 0.283 ms      | 0.227 ms           | 1.2x |
| 20 000 | 2.20 ms       | 0.67 ms            | 3.3x |

Target acquisition is therefore ~70% of a tick at 20k units.

## Decision

- **Default: single-threaded.** At 20k units a tick costs 2.2 ms of a 33.3 ms budget; even
  the 50k-unit target is expected to fit single-threaded. WASM builds (web viewer, and the
  determinism gate) have no threads, and the single-thread path keeps replays and the server
  trivially reproducible.
- **`parallel` stays as an opt-in feature** for native builds that want headroom (large
  battles, server). Enable only above roughly 3-5k units; below that it is slower.
- **SIMD not evaluated.** The hot loop is gather-heavy (grid cell scans) and fixed-point;
  gains would need a restructure and are not justified while we are 15x under budget. Revisit
  if 50k units misses budget in Phase 2+.
- Re-measure when the sim gets heavier (AoE, abilities); the bench harness supports
  `--features parallel`.
