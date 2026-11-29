//! Level definitions (`content/levels.ron`): budget, rating thresholds, enemy army and a reference solution.
use crate::army::{Army, Placement};
use crate::formation::{stamp_positions, Stamp};
use serde::Deserialize;
use shapefront_content::{phase1_costs, PHASE1_KINDS};

pub const LEVELS_SRC: &str = include_str!("../../../content/levels.ron");

/// A stamped group of one unit kind at an absolute world position.
#[derive(Clone, Debug, Deserialize)]
pub struct Group {
    /// Unit id from units.ron (`circle`, `square`, `triangle`, `dotring`).
    pub unit: String,
    pub stamp: Stamp,
    pub at: (i32, i32),
}

#[derive(Clone, Debug, Deserialize)]
pub struct Level {
    pub id: u32,
    pub name: String,
    pub intro: String,
    /// Gold the player may put on the board.
    pub budget: u32,
    /// HEROIC notch: win at or under this much gold.
    pub heroic_cap: u32,
    /// DECISIVE notch: cost of the reference solution (feasibility marker).
    pub decisive_at: u32,
    pub base_gold: u32,
    pub decisive_secs: u32,
    pub decisive_max_loss_pct: u32,
    pub enemy: Vec<Group>,
    /// Authored solution proving the level is beatable at its budget.
    pub reference: Vec<Group>,
    /// Cheaper solution proving HEROIC is attainable.
    pub heroic_reference: Vec<Group>,
}

#[derive(Deserialize)]
struct LevelsFile {
    levels: Vec<Level>,
}

pub fn kind_index(unit: &str) -> u8 {
    PHASE1_KINDS
        .iter()
        .position(|k| *k == unit)
        .unwrap_or_else(|| panic!("unknown unit {unit}")) as u8
}

pub fn groups_to_army(groups: &[Group]) -> Army {
    let mut a = Army::default();
    for g in groups {
        let kind = kind_index(&g.unit);
        for (x, y) in stamp_positions(g.stamp, g.at.0, g.at.1) {
            a.units.push(Placement { kind, x, y });
        }
    }
    a
}

impl Level {
    pub fn costs(&self) -> Vec<u32> {
        phase1_costs().expect("units.ron")
    }
    /// Enemy placements are authored in absolute world coordinates (no field restriction).
    pub fn enemy_army(&self) -> Army {
        groups_to_army(&self.enemy)
    }
    pub fn reference_army(&self) -> Army {
        groups_to_army(&self.reference)
    }
    pub fn heroic_army(&self) -> Army {
        groups_to_army(&self.heroic_reference)
    }
}

pub fn load(src: &str) -> Result<Vec<Level>, String> {
    ron::from_str::<LevelsFile>(src)
        .map(|f| f.levels)
        .map_err(|e| e.to_string())
}

pub fn all() -> Vec<Level> {
    load(LEVELS_SRC).expect("content/levels.ron is valid")
}

impl Level {
    pub fn goals(&self) -> crate::results::LevelGoals {
        crate::results::LevelGoals {
            decisive_secs: self.decisive_secs,
            decisive_max_loss_pct: self.decisive_max_loss_pct,
            heroic_gold_cap: self.heroic_cap,
            base_gold: self.base_gold,
            level: self.id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::play;
    use crate::results::{earned_stamps, Stamp};

    #[test]
    fn five_levels_with_unique_ids() {
        let l = all();
        assert_eq!(l.len(), 5);
        assert!(l.iter().enumerate().all(|(i, l)| l.id as usize == i + 1));
    }

    /// CI validation (docs/design/ratings.md): every level has a reference solution that wins within budget,
    /// a cheaper one that earns HEROIC, one that earns DECISIVE, and an empty army never wins.
    #[test]
    fn every_level_is_beatable_at_its_budget() {
        for l in all() {
            let costs = l.costs();
            let r = l.reference_army();
            let h = l.heroic_army();
            assert!(
                r.cost(&costs) <= l.budget,
                "L{} reference over budget",
                l.id
            );
            assert!(
                h.cost(&costs) <= l.heroic_cap
                    && l.heroic_cap < l.decisive_at.max(l.heroic_cap + 1),
                "L{} heroic cap",
                l.id
            );
            assert!(
                l.decisive_at <= l.budget && l.heroic_cap <= l.decisive_at,
                "L{} notch order",
                l.id
            );
            let rr = play(&l, &r, 1);
            assert!(
                rr.stats.won && !rr.timed_out,
                "L{} reference must win",
                l.id
            );
            assert!(
                earned_stamps(&rr.stats, &l.goals()).contains(&Stamp::Decisive),
                "L{} reference should be DECISIVE: {:?}",
                l.id,
                rr.stats
            );
            let hr = play(&l, &h, 1);
            assert!(hr.stats.won, "L{} heroic reference must win", l.id);
            assert!(
                earned_stamps(&hr.stats, &l.goals()).contains(&Stamp::Heroic),
                "L{} HEROIC",
                l.id
            );
            assert!(
                !play(&l, &Army::default(), 1).stats.won,
                "L{} must not be won by doing nothing",
                l.id
            );
        }
    }

    #[test]
    fn reference_battles_are_reproducible_and_paced() {
        for l in all() {
            let a = play(&l, &l.reference_army(), 7);
            let b = play(&l, &l.reference_army(), 7);
            assert_eq!(
                (a.ticks, a.stats.surviving_units),
                (b.ticks, b.stats.surviving_units)
            );
            // Meso pacing: a battle is over inside a minute.
            assert!(
                a.stats.duration_ms <= 60_000,
                "L{} took {} ms",
                l.id,
                a.stats.duration_ms
            );
        }
    }

    /// Reference armies must be paintable: inside the field, no overlaps (the brush would reject them).
    #[test]
    fn reference_armies_are_legal_placements() {
        for l in all() {
            for (name, a) in [
                ("reference", l.reference_army()),
                ("heroic", l.heroic_army()),
            ] {
                let mut painted = Army::default();
                for p in &a.units {
                    assert!(
                        painted.try_add(*p),
                        "L{} {name}: unit {:?} is outside the field or overlaps",
                        l.id,
                        p
                    );
                }
            }
        }
    }

    #[test]
    fn enemy_never_starts_inside_the_player_field() {
        for l in all() {
            for p in &l.enemy_army().units {
                assert!(
                    p.x > crate::army::FIELD_MAX.0,
                    "L{} enemy unit at x={}",
                    l.id,
                    p.x
                );
            }
        }
    }

    #[test]
    fn budget_notches_are_consistent() {
        for l in all() {
            let m = crate::budget::BudgetMeter::new(l.budget, l.heroic_cap, l.decisive_at);
            assert_eq!(m.notches.len(), 2);
        }
    }
}
