//! Determinism gate: per-tick state hashes for 20 scenarios must equal the committed golden
//! file on every target (Linux, Windows, WASM). Any divergence fails CI.
use shapefront_sim::scenarios::{first_divergence, golden_text, SCENARIO_COUNT, SCENARIO_TICKS};

const GOLDEN: &str = include_str!("golden/determinism.txt");

#[test]
fn golden_hashes_match() {
    let actual = golden_text();
    if let Some(d) = first_divergence(GOLDEN, &actual) {
        panic!("determinism divergence on {}: {d}", std::env::consts::OS);
    }
}

#[test]
fn golden_has_all_scenarios() {
    assert_eq!(GOLDEN.lines().count(), SCENARIO_COUNT * SCENARIO_TICKS);
}

#[test]
fn gate_detects_divergence() {
    let tampered = GOLDEN.replacen("0", "1", 1);
    assert!(first_divergence(GOLDEN, &tampered).is_some());
    assert!(first_divergence(GOLDEN, GOLDEN).is_none());
}
