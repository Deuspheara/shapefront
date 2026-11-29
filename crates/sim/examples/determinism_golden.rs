//! Regenerate the golden hash file:
//! `cargo run -p shapefront-sim --example determinism_golden > crates/sim/tests/golden/determinism.txt`
fn main() {
    print!("{}", shapefront_sim::scenarios::golden_text());
}
