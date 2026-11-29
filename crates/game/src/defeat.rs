//! Defeat flow (TRA-40): gold first, an *honest* near-miss from real sim stats, a 3 s turning-point replay
//! window, one actionable tip, instant retry with the painted army kept and a ghost overlay.
//!
//! Honesty rule (docs/research/R4-near-misses.md, ethics checklist): the margin text is computed from the
//! recorded battle only. `near_miss` returns `None` unless the loss really was close; nothing is ever
//! invented, rounded in the player's favour, or triggered by a roll.
use crate::army::{Army, Placement};
use shapefront_sim::rules::DOTRING;
use shapefront_sim::{Ruleset, TICK_HZ};

/// "Close" means the enemy had at most this share of its army standing at the end.
pub const NEAR_MISS_ENEMY_SHARE: f32 = 0.25;
pub const REPLAY_TICKS: u64 = 3 * TICK_HZ as u64;

/// What the defeat screen needs from the finished battle.
#[derive(Clone, Debug, PartialEq)]
pub struct DefeatStats {
    pub player_start: u32,
    pub player_surviving: u32,
    pub enemy_start: u32,
    pub enemy_surviving: u32,
    /// Player units lost / started, per kind.
    pub player_start_by_kind: Vec<u32>,
    pub player_lost_by_kind: Vec<u32>,
    pub enemy_start_by_kind: Vec<u32>,
    pub budget_cap: u32,
    pub budget_spent: u32,
    /// Smoothed momentum (team 0 view) sampled every sim tick.
    pub momentum_per_tick: Vec<f32>,
    pub was_flanked: bool,
}

/// Honest near-miss line, or `None` when it was not close.
pub fn near_miss(s: &DefeatStats) -> Option<String> {
    if s.enemy_start == 0 || s.enemy_surviving == 0 {
        return None; // not a defeat, or nothing to report
    }
    let share = s.enemy_surviving as f32 / s.enemy_start as f32;
    (share <= NEAR_MISS_ENEMY_SHARE).then(|| {
        format!(
            "So close: the enemy had {} of {} shapes left.",
            s.enemy_surviving, s.enemy_start
        )
    })
}

/// Plain factual margin, always shown (also when it was not close).
pub fn margin_line(s: &DefeatStats) -> String {
    if s.enemy_start == 0 {
        return String::new();
    }
    format!(
        "You had {} of {} shapes left; the enemy kept {} of {}.",
        s.player_surviving, s.player_start, s.enemy_surviving, s.enemy_start
    )
}

/// Tick range `[start, end)` (3 s) around the largest 1 s drop in momentum: the turning point.
pub fn turning_point(momentum: &[f32]) -> Option<(u64, u64)> {
    let w = TICK_HZ as usize;
    if momentum.len() <= w {
        return None;
    }
    let (mut best_i, mut best_drop) = (0usize, 0.0f32);
    for i in w..momentum.len() {
        let drop = momentum[i - w] - momentum[i];
        if drop > best_drop {
            best_drop = drop;
            best_i = i;
        }
    }
    if best_drop <= 0.0 {
        return None;
    }
    let centre = best_i as u64;
    let start = centre.saturating_sub(REPLAY_TICKS / 2);
    let end = (start + REPLAY_TICKS).min(momentum.len() as u64);
    Some((end.saturating_sub(REPLAY_TICKS), end))
}

/// Kind with the best damage multiplier against `target`.
pub fn counter_for(rules: &Ruleset, target: usize) -> usize {
    (0..rules.kinds())
        .max_by_key(|&k| rules.multiplier(k, target).to_bits())
        .unwrap_or(0)
}

/// One actionable tip, derived only from the stats. `names[k]` is the display name for kind `k`.
pub fn tip(s: &DefeatStats, rules: &Ruleset, names: &[&str]) -> String {
    // 1. Unspent budget is the cheapest fix.
    if s.budget_cap > 0
        && (s.budget_cap - s.budget_spent.min(s.budget_cap)) * 100 / s.budget_cap >= 15
    {
        return format!(
            "You left {} gold unspent - add more shapes.",
            s.budget_cap - s.budget_spent
        );
    }
    // 2. Exposed flank.
    if s.was_flanked {
        return "Your flank was exposed - guard the sides or angle your line.".into();
    }
    // 3. Archers died first.
    let archers_lost = s
        .player_lost_by_kind
        .get(DOTRING as usize)
        .copied()
        .unwrap_or(0);
    let archers_start = s
        .player_start_by_kind
        .get(DOTRING as usize)
        .copied()
        .unwrap_or(0);
    if archers_start >= 4 && archers_lost * 2 >= archers_start {
        return "Your archers fell early - put a wall of squares in front of them.".into();
    }
    // 4. Counter the enemy's biggest group.
    if let Some((k, _)) = s
        .enemy_start_by_kind
        .iter()
        .enumerate()
        .max_by_key(|(_, n)| **n)
    {
        let c = counter_for(rules, k);
        if c != k && rules.multiplier(c, k).to_bits() > 4096 {
            return format!(
                "The enemy is mostly {}s - {}s hit them harder.",
                names[k], names[c]
            );
        }
    }
    "Try a different formation: split your army or shift the weight to one side.".into()
}

/// Retry state: the painted army is kept and the previous attempt is drawn as a ghost.
#[derive(Clone, Debug)]
pub struct Retry {
    pub army: Army,
    pub ghost: Vec<Placement>,
}

impl Retry {
    /// Instant retry: no menu, army identical to the last attempt.
    pub fn new(last: &Army) -> Self {
        Self {
            army: last.clone(),
            ghost: last.units.clone(),
        }
    }
    /// Ghost units not present in the current army (what you removed), and current ones not in the ghost.
    pub fn diff(&self) -> (Vec<Placement>, Vec<Placement>) {
        let removed = self
            .ghost
            .iter()
            .filter(|g| !self.army.units.contains(g))
            .copied()
            .collect();
        let added = self
            .army
            .units
            .iter()
            .filter(|u| !self.ghost.contains(u))
            .copied()
            .collect();
        (removed, added)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats() -> DefeatStats {
        DefeatStats {
            player_start: 100,
            player_surviving: 0,
            enemy_start: 100,
            enemy_surviving: 40,
            player_start_by_kind: vec![60, 20, 0, 20],
            player_lost_by_kind: vec![60, 20, 0, 5],
            enemy_start_by_kind: vec![10, 0, 90, 0],
            budget_cap: 1000,
            budget_spent: 990,
            momentum_per_tick: vec![],
            was_flanked: false,
        }
    }

    #[test]
    fn no_fake_near_miss() {
        let mut s = stats();
        assert_eq!(near_miss(&s), None, "40% of enemy left is not a near miss");
        s.enemy_surviving = 8;
        assert_eq!(
            near_miss(&s).unwrap(),
            "So close: the enemy had 8 of 100 shapes left."
        );
        // The number in the text is exactly the real one, never rounded toward 'closer'.
        s.enemy_surviving = 25;
        assert!(near_miss(&s).unwrap().contains("25 of 100"));
        s.enemy_surviving = 26;
        assert_eq!(near_miss(&s), None);
        s.enemy_surviving = 0;
        assert_eq!(near_miss(&s), None, "a win is not a near miss");
    }

    #[test]
    fn margin_line_is_factual() {
        assert_eq!(
            margin_line(&stats()),
            "You had 0 of 100 shapes left; the enemy kept 40 of 100."
        );
    }

    #[test]
    fn turning_point_finds_largest_drop() {
        let mut m = vec![0.6f32; 300];
        for (i, v) in m.iter_mut().enumerate().skip(150) {
            *v = (0.6 - (i - 150) as f32 * 0.02).max(0.2);
        }
        let (a, b) = turning_point(&m).unwrap();
        assert_eq!(b - a, REPLAY_TICKS);
        assert!(a <= 165 && b >= 165, "{a}..{b}");
        assert_eq!(
            turning_point(&vec![0.5; 300]),
            None,
            "no drop -> no fake turning point"
        );
        assert_eq!(turning_point(&[0.5; 10]), None);
    }

    #[test]
    fn tips_follow_the_stats() {
        let rules = Ruleset::builtin();
        let names = ["circle", "square", "triangle", "dotring"];
        let mut s = stats();
        assert!(
            tip(&s, &rules, &names).contains("triangles")
                || tip(&s, &rules, &names).contains("squares")
        );
        s.budget_spent = 500;
        assert!(tip(&s, &rules, &names).contains("500 gold unspent"));
        s.budget_spent = 1000;
        s.was_flanked = true;
        assert!(tip(&s, &rules, &names).contains("flank"));
        s.was_flanked = false;
        s.player_lost_by_kind[3] = 12;
        assert!(tip(&s, &rules, &names).contains("archers"));
    }

    #[test]
    fn counter_picks_best_multiplier() {
        let rules = Ruleset::builtin();
        assert_eq!(counter_for(&rules, 0), 2, "triangle counters circle");
        assert_eq!(counter_for(&rules, 2), 1, "square counters triangle");
    }

    #[test]
    fn retry_keeps_army_and_diffs_ghost() {
        let mut a = Army::default();
        a.try_add(Placement {
            kind: 0,
            x: 100,
            y: 100,
        });
        a.try_add(Placement {
            kind: 1,
            x: 120,
            y: 100,
        });
        let mut r = Retry::new(&a);
        assert_eq!(r.army, a);
        assert_eq!(r.diff(), (vec![], vec![]));
        r.army.units.pop();
        r.army.try_add(Placement {
            kind: 3,
            x: 200,
            y: 200,
        });
        let (removed, added) = r.diff();
        assert_eq!(
            removed,
            vec![Placement {
                kind: 1,
                x: 120,
                y: 100
            }]
        );
        assert_eq!(
            added,
            vec![Placement {
                kind: 3,
                x: 200,
                y: 200
            }]
        );
    }
}
