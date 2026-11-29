//! Fixed scenario set used by the cross-platform determinism gate (and benches).
use crate::{Fx, Order, Sim, Vec2Fx, WORLD_SIZE};

pub const SCENARIO_COUNT: usize = 20;
pub const SCENARIO_TICKS: usize = 120;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

/// Build scenario `i` (0..SCENARIO_COUNT). Varies seed, size, orders and obstacles.
pub fn scenario(i: usize) -> Sim {
    assert!(i < SCENARIO_COUNT);
    const SIZES: [usize; 5] = [60, 250, 600, 1200, 2500];
    let n = SIZES[i % SIZES.len()];
    let mut s = Sim::random(0x5EED_0000 + i as u64, n);
    let w = WORLD_SIZE as i32;
    match i % 4 {
        0 => {} // default: both march
        1 => s.set_order(1, Order::Hold),
        2 => {
            // Walls with gaps, both march across the map diagonally.
            for team in 0..2 {
                for cy in 0..40 {
                    s.flow_mut(team).set_blocked(32, cy, true);
                    s.flow_mut(team).set_blocked(20, 63 - cy, true);
                }
            }
            s.set_order(0, Order::March(v(w - 30, w - 30)));
            s.set_order(1, Order::March(v(30, 30)));
        }
        _ => {
            s.set_order(0, Order::Hold);
            s.set_order(1, Order::Hold);
        }
    }
    s
}

/// Per-tick state hashes for scenario `i` (after each of `SCENARIO_TICKS` steps).
pub fn run_scenario(i: usize) -> Vec<u64> {
    let mut s = scenario(i);
    (0..SCENARIO_TICKS)
        .map(|_| {
            s.step();
            s.state_hash()
        })
        .collect()
}

/// Golden-file text: one `scenario tick hash` line per tick.
pub fn golden_text() -> String {
    let mut out = String::new();
    for i in 0..SCENARIO_COUNT {
        for (t, h) in run_scenario(i).iter().enumerate() {
            out.push_str(&format!("{i} {} {h:016x}\n", t + 1));
        }
    }
    out
}

/// Compare two golden texts; returns a description of the first divergence.
pub fn first_divergence(expected: &str, actual: &str) -> Option<String> {
    let (mut e, mut a) = (expected.lines(), actual.lines());
    let mut line = 1;
    loop {
        match (e.next(), a.next()) {
            (None, None) => return None,
            (Some(x), Some(y)) if x == y => {}
            (x, y) => {
                return Some(format!(
                    "line {line}: expected {:?}, got {:?}",
                    x.unwrap_or("<eof>"),
                    y.unwrap_or("<eof>")
                ));
            }
        }
        line += 1;
    }
}
