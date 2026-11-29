//! Headless battle runner: plays a level against an army to completion (used by tests, the level validator,
//! bot playtests, and the game itself to feed ratings and the defeat screen).
use crate::army::Army;
use crate::levels::Level;
use crate::momentum::{raw_momentum, strength};
use crate::results::BattleStats;
use shapefront_content::phase1_ruleset;
use shapefront_sim::{Fx, Order, Sim, Vec2Fx, TICK_HZ};

/// Longest battle simulated before it is called a draw (counts as not won).
pub const MAX_TICKS: u64 = 120 * TICK_HZ as u64;

#[derive(Clone, Debug)]
pub struct BattleReport {
    pub stats: BattleStats,
    pub ticks: u64,
    pub timed_out: bool,
    /// Raw team-0 momentum per tick (every tick).
    pub momentum: Vec<f32>,
    pub player_start_by_kind: Vec<u32>,
    pub player_lost_by_kind: Vec<u32>,
    pub enemy_start_by_kind: Vec<u32>,
}

pub fn kind_counts(sim: &Sim, team: u8, alive_only: bool) -> Vec<u32> {
    let mut c = vec![0u32; sim.rules.kinds()];
    for i in 0..sim.units.len() {
        if sim.units.team[i] == team && (!alive_only || sim.units.hp[i] > 0) {
            c[sim.units.kind[i] as usize] += 1;
        }
    }
    c
}

/// Build the opening sim for `level` with `army` as team 0.
pub fn build_sim(level: &Level, army: &Army, seed: u64) -> Sim {
    let rules = phase1_ruleset().expect("units.ron");
    let enemy = level.enemy_army();
    let mut sim = Sim::new(seed, rules, army.len() + enemy.len() + 8);
    army.spawn_into(&mut sim, 0);
    for p in &enemy.units {
        sim.spawn(p.kind, 1, Vec2Fx::new(Fx::from_int(p.x), Fx::from_int(p.y)));
    }
    sim
}

pub fn orders() -> [Order; 2] {
    let mid = Fx::from_int(512);
    [
        Order::March(Vec2Fx::new(Fx::from_int(1000), mid)),
        Order::March(Vec2Fx::new(Fx::from_int(24), mid)),
    ]
}

pub fn play(level: &Level, army: &Army, seed: u64) -> BattleReport {
    let mut sim = build_sim(level, army, seed);
    let o = orders();
    sim.set_order(0, o[0]);
    sim.set_order(1, o[1]);
    let start = [kind_counts(&sim, 0, true), kind_counts(&sim, 1, true)];
    let (p0, e0) = (sim.alive_count(0) as u32, sim.alive_count(1) as u32);
    let mut momentum = Vec::new();
    let mut ticks = 0;
    while ticks < MAX_TICKS && sim.alive_count(0) > 0 && sim.alive_count(1) > 0 {
        sim.step();
        ticks += 1;
        momentum.push(raw_momentum(&sim));
    }
    let (p1, e1) = (sim.alive_count(0) as u32, sim.alive_count(1) as u32);
    let after = kind_counts(&sim, 0, true);
    let lost: Vec<u32> = start[0].iter().zip(&after).map(|(a, b)| a - b).collect();
    let kinds_used = start[0].iter().filter(|&&n| n > 0).count() as u32;
    let _ = strength;
    BattleReport {
        stats: BattleStats {
            won: e1 == 0 && p1 > 0,
            duration_ms: ticks * 1000 / TICK_HZ as u64,
            start_units: p0,
            surviving_units: p1,
            enemy_start_units: e0,
            enemy_surviving_units: e1,
            gold_on_board: army.cost(&level.costs()),
            kinds_used,
            estimate_was_underdog: false,
        },
        ticks,
        timed_out: ticks >= MAX_TICKS,
        momentum,
        player_start_by_kind: start[0].clone(),
        player_lost_by_kind: lost,
        enemy_start_by_kind: start[1].clone(),
    }
}
