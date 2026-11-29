//! Scripted "players" for automated playtests (never used by the game itself).
use crate::army::{Army, Placement};
use crate::formation::STAMP_SPACING;
use shapefront_sim::SimRng;

/// Spend the whole budget on a single kind, packed in a block just behind the front (x ~ 500).
pub fn blob(kind: u8, budget: u32, costs: &[u32]) -> Army {
    let n = (budget / costs[kind as usize]) as i32;
    let cols = (n as f32).sqrt().ceil() as i32;
    let mut a = Army::default();
    for i in 0..n {
        let (cx, cy) = (i % cols, i / cols);
        a.try_add(Placement {
            kind,
            x: 500 - cx * STAMP_SPACING,
            y: 512 + (cy - cols / 2) * STAMP_SPACING,
        });
    }
    a
}

/// Random kinds at random spots in the front half of the field, until the budget is spent.
pub fn scatter(seed: u64, budget: u32, costs: &[u32]) -> Army {
    let mut rng = SimRng::new(seed);
    let mut a = Army::default();
    let mut left = budget;
    for _ in 0..2000 {
        if costs.iter().all(|&c| c > left) {
            break;
        }
        let kind = rng.below(costs.len() as u32) as u8;
        let c = costs[kind as usize];
        if c > left {
            continue;
        }
        let x = 300 + rng.below(200) as i32;
        let y = 380 + rng.below(260) as i32;
        if a.try_add(Placement { kind, x, y }) {
            left -= c;
        }
    }
    a
}

/// Paint `target` with the real brush, one stroke per (row, kind), as the `--demo` player does.
/// Returns the army the brush actually produced.
pub fn paint_with_brush(target: &Army, budget: u32, costs: &[u32]) -> Army {
    use crate::brush::Brush;
    let mut rows: Vec<(i32, u8)> = target.units.iter().map(|u| (u.y, u.kind)).collect();
    rows.sort();
    rows.dedup();
    let mut army = Army::default();
    let mut brush = Brush::new(0);
    for (y, kind) in rows {
        let xs: Vec<i32> = target
            .units
            .iter()
            .filter(|u| u.y == y && u.kind == kind)
            .map(|u| u.x)
            .collect();
        let (x0, x1) = (*xs.iter().min().unwrap(), *xs.iter().max().unwrap());
        brush.kind = kind;
        let left = |a: &Army| budget.saturating_sub(a.cost(costs));
        let l = left(&army);
        brush.begin(x0 as f32, y as f32, &mut army, l, costs);
        let mut x = x0 as f32;
        while x < x1 as f32 + 3.0 {
            x += 7.0;
            let l = left(&army);
            brush.drag(x.min(x1 as f32 + 3.0), y as f32, &mut army, l, costs);
        }
        brush.end();
    }
    army
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::play;
    use crate::levels;

    #[test]
    fn brush_can_paint_every_reference_solution_and_it_still_wins() {
        for l in levels::all() {
            let costs = l.costs();
            let target = l.reference_army();
            let painted = paint_with_brush(&target, l.budget, &costs);
            let mut a = painted.units.clone();
            let mut b = target.units.clone();
            a.sort();
            b.sort();
            assert_eq!(a, b, "L{}: brush must reproduce the reference", l.id);
            assert!(play(&l, &painted, 1).stats.won, "L{}", l.id);
        }
    }

    #[test]
    fn scatter_respects_budget() {
        let costs = [10, 25, 18, 20];
        for s in 0..5 {
            assert!(scatter(s, 300, &costs).cost(&costs) <= 300);
        }
    }
}
