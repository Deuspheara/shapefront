//! Phase 1 acceptance (TRA-28): 20k units at 30 Hz, deterministic, within the tick budget.
use shapefront_sim::Sim;
use std::time::Instant;

const UNITS: usize = 20_000;
const TICKS: usize = 300; // 10 s of game time

fn run(extent: u32) -> (Vec<u64>, f64) {
    let mut s = Sim::random_in(7, UNITS, extent);
    let t = Instant::now();
    let mut hashes = Vec::with_capacity(TICKS);
    for _ in 0..TICKS {
        s.step();
        hashes.push(s.state_hash());
    }
    (hashes, t.elapsed().as_secs_f64() * 1000.0 / TICKS as f64)
}

#[test]
fn twenty_k_units_deterministic_and_within_budget() {
    for extent in [1024, 256] {
        let (a, ms) = run(extent);
        let (b, _) = run(extent);
        assert_eq!(a, b, "extent {extent}: two runs diverged");
        println!("extent {extent}: {ms:.2} ms/tick (incl. state hash each tick)");
        // 30 Hz budget is 33.3 ms. Timing is only checked when asked for (shared CI runners
        // are noisy): `SHAPEFRONT_STRICT_PERF=1 cargo test --release -p shapefront-sim --test acceptance`.
        if std::env::var_os("SHAPEFRONT_STRICT_PERF").is_some() && !cfg!(debug_assertions) {
            assert!(
                ms < 33.3,
                "extent {extent}: {ms:.2} ms/tick exceeds 30 Hz budget"
            );
        }
    }
}
