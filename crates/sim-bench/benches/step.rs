use criterion::{criterion_group, criterion_main, BatchSize, BenchmarkId, Criterion};
use shapefront_sim::Sim;

/// One fixed tick of a two-team battle at several unit counts. A fresh warmed-up sim is
/// built per sample batch so the measured state does not drift as units die.
fn step(c: &mut Criterion) {
    let mut g = c.benchmark_group("sim_step");
    for &n in &[1_000usize, 5_000, 20_000] {
        g.sample_size(if n >= 20_000 { 20 } else { 50 });
        g.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            b.iter_batched(
                || {
                    let mut s = Sim::random(0xBE4C, n);
                    for _ in 0..5 {
                        s.step();
                    }
                    s
                },
                |mut s| {
                    s.step();
                    s
                },
                BatchSize::LargeInput,
            )
        });
    }
    g.finish();
}

criterion_group!(benches, step);
criterion_main!(benches);
