//! Results ceremony (TRA-39): title slam, stamps one at a time (escalating), gold count-up
//! (base -> multipliers -> total), true-only records, next-goal pointer. ~6 s, skippable at any moment.
//! See docs/design/feedback-spec.md "Results ceremony" and docs/design/ratings.md.
//!
//! Stamp rules here are the minimal Phase 2 set; the full transparent ratings engine is TRA-46.

pub const TITLE_MS: u64 = 500;
pub const STAMP_MS: u64 = 450;
pub const COUNTUP_MS: u64 = 1500;
pub const RECORD_MS: u64 = 600;
/// Cap on the summed gold multiplier.
pub const MULTIPLIER_CAP: f32 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stamp {
    Decisive,
    Heroic,
    Flawless,
    Upset,
    OneShape,
    LastStand,
}

impl Stamp {
    pub fn label(self) -> &'static str {
        match self {
            Stamp::Decisive => "DECISIVE",
            Stamp::Heroic => "HEROIC",
            Stamp::Flawless => "FLAWLESS",
            Stamp::Upset => "UPSET",
            Stamp::OneShape => "ONE-SHAPE",
            Stamp::LastStand => "LAST STAND",
        }
    }
    /// Gold multiplier (draft values from docs/design/ratings.md).
    pub fn multiplier(self) -> f32 {
        match self {
            Stamp::Decisive => 1.25,
            Stamp::Heroic => 1.5,
            Stamp::Flawless => 1.2,
            Stamp::Upset => 1.3,
            Stamp::OneShape => 1.2,
            Stamp::LastStand => 1.2,
        }
    }
}

/// Real numbers from the finished battle.
#[derive(Clone, Debug, PartialEq)]
pub struct BattleStats {
    pub won: bool,
    pub duration_ms: u64,
    pub start_units: u32,
    pub surviving_units: u32,
    pub enemy_start_units: u32,
    pub enemy_surviving_units: u32,
    pub gold_on_board: u32,
    pub kinds_used: u32,
    /// The pre-fight estimate said "Underdog" *and* was shown to the player.
    pub estimate_was_underdog: bool,
}

/// Per-level thresholds shown in setup.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelGoals {
    /// DECISIVE: win within this many seconds ...
    pub decisive_secs: u32,
    /// ... and lose less than this percent of the army.
    pub decisive_max_loss_pct: u32,
    pub heroic_gold_cap: u32,
    pub base_gold: u32,
    /// Level index (ONE-SHAPE applies from level 10).
    pub level: u32,
}

/// Stamps earned by a *win* (a defeat earns none).
pub fn earned_stamps(s: &BattleStats, g: &LevelGoals) -> Vec<Stamp> {
    if !s.won || s.start_units == 0 {
        return vec![];
    }
    let lost = s.start_units - s.surviving_units.min(s.start_units);
    let loss_pct = lost as f32 * 100.0 / s.start_units as f32;
    let mut v = Vec::new();
    if s.duration_ms <= g.decisive_secs as u64 * 1000 && loss_pct < g.decisive_max_loss_pct as f32 {
        v.push(Stamp::Decisive);
    }
    if s.gold_on_board <= g.heroic_gold_cap {
        v.push(Stamp::Heroic);
    }
    if loss_pct < 2.0 {
        v.push(Stamp::Flawless);
    }
    if s.estimate_was_underdog {
        v.push(Stamp::Upset);
    }
    if g.level >= 10 && s.kinds_used == 1 {
        v.push(Stamp::OneShape);
    }
    if (s.surviving_units as f32) < s.start_units as f32 * 0.03 {
        v.push(Stamp::LastStand);
    }
    v
}

/// Additive multiplier (e.g. HEROIC + DECISIVE = 1.75), capped.
pub fn total_multiplier(stamps: &[Stamp]) -> f32 {
    (1.0 + stamps.iter().map(|s| s.multiplier() - 1.0).sum::<f32>()).min(MULTIPLIER_CAP)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Records {
    pub fastest_win_ms: Option<u64>,
    pub fewest_losses: Option<u32>,
}

/// Records beaten by this win. Only strictly better than an existing record counts - a first clear sets the
/// baseline silently, so nothing is ever claimed that is not true.
pub fn new_records(s: &BattleStats, prev: &Records) -> Vec<String> {
    let mut out = Vec::new();
    if !s.won {
        return out;
    }
    if prev.fastest_win_ms.is_some_and(|p| s.duration_ms < p) {
        out.push("Fastest win on this level!".into());
    }
    let lost = s.start_units - s.surviving_units.min(s.start_units);
    if prev.fewest_losses.is_some_and(|p| lost < p) {
        out.push("Fewest losses on this level!".into());
    }
    out
}

/// Goal-gradient pointer to the next purchase.
pub fn next_goal(gold_after: u32, cheapest_upgrade_cost: Option<u32>) -> String {
    match cheapest_upgrade_cost {
        None => "All upgrades unlocked".into(),
        Some(c) if gold_after >= c => "Upgrade available!".into(),
        Some(c) => format!("Next upgrade: {} gold away", c - gold_after),
    }
}

/// Everything the ceremony shows, computed once from real numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub won: bool,
    pub stamps: Vec<Stamp>,
    pub base_gold: u32,
    pub multiplier: f32,
    pub total_gold: u32,
    pub records: Vec<String>,
    pub next_goal: String,
}

impl Outcome {
    /// Gold is never lost: a defeat still pays the base (green, shown first).
    pub fn compute(
        s: &BattleStats,
        g: &LevelGoals,
        prev: &Records,
        gold_before: u32,
        cheapest_upgrade: Option<u32>,
    ) -> Self {
        let stamps = earned_stamps(s, g);
        let multiplier = total_multiplier(&stamps);
        let base_gold = g.base_gold;
        let total_gold = (base_gold as f32 * multiplier).round() as u32;
        Self {
            won: s.won,
            records: new_records(s, prev),
            next_goal: next_goal(gold_before + total_gold, cheapest_upgrade),
            stamps,
            base_gold,
            multiplier,
            total_gold,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CeremonyEvent {
    TitleSlam,
    /// Feedback id `stamp`; `scale` escalates per stamp.
    Stamp {
        index: usize,
        scale: f32,
    },
    CountUpStart,
    /// Coin shower size is amount-based, never random.
    CoinShower {
        scale: f32,
    },
    Record {
        index: usize,
    },
    GoalShown,
    Done,
}

/// Snapshot of what is on screen at a time.
#[derive(Clone, Debug, PartialEq)]
pub struct CeremonyView {
    pub title: bool,
    pub stamps_shown: usize,
    pub gold_display: u32,
    /// Stage of the count-up: 0 none, 1 base, 2 multiplier, 3 total.
    pub gold_stage: u8,
    pub records_shown: usize,
    pub goal: bool,
    pub done: bool,
}

pub struct Ceremony {
    pub outcome: Outcome,
    skipped: bool,
    stamp_start: u64,
    count_start: u64,
    record_start: u64,
    goal_at: u64,
    done_at: u64,
}

fn shower_scale(total: u32) -> f32 {
    (total as f32 / 500.0).clamp(0.1, 1.0)
}

pub fn stamp_scale(i: usize) -> f32 {
    1.0 + 0.2 * i as f32
}

impl Ceremony {
    pub fn new(outcome: Outcome) -> Self {
        let stamp_start = TITLE_MS;
        let count_start = stamp_start + STAMP_MS * outcome.stamps.len() as u64;
        let record_start = count_start + COUNTUP_MS;
        let goal_at = record_start + RECORD_MS * outcome.records.len() as u64;
        Self {
            outcome,
            skipped: false,
            stamp_start,
            count_start,
            record_start,
            goal_at,
            done_at: goal_at + 300,
        }
    }

    pub fn duration_ms(&self) -> u64 {
        self.done_at
    }

    /// Skip-all: always available, lands on the final state.
    pub fn skip(&mut self) {
        self.skipped = true;
    }

    pub fn view(&self, t: u64) -> CeremonyView {
        let t = if self.skipped { self.done_at } else { t };
        let o = &self.outcome;
        let stamps_shown = if t < self.stamp_start {
            0
        } else {
            (((t - self.stamp_start) / STAMP_MS) as usize + 1).min(o.stamps.len())
        };
        let stamps_shown = if t >= self.count_start {
            o.stamps.len()
        } else {
            stamps_shown
        };
        let (gold_display, gold_stage) = if t < self.count_start {
            (0, 0)
        } else if t >= self.record_start {
            (o.total_gold, 3)
        } else {
            // First third: count to base; second: apply multiplier; last: settle on total.
            let u = (t - self.count_start) as f32 / COUNTUP_MS as f32;
            // Accelerating ticks: ease-in.
            if u < 0.5 {
                let k = (u / 0.5).powi(2);
                ((o.base_gold as f32 * k).round() as u32, 1)
            } else {
                let k = ((u - 0.5) / 0.5).clamp(0.0, 1.0);
                (
                    o.base_gold + ((o.total_gold as f32 - o.base_gold as f32) * k).round() as u32,
                    2,
                )
            }
        };
        let records_shown = if t < self.record_start {
            0
        } else {
            (((t - self.record_start) / RECORD_MS) as usize + 1).min(o.records.len())
        };
        let records_shown = if t >= self.goal_at {
            o.records.len()
        } else {
            records_shown
        };
        CeremonyView {
            title: true,
            stamps_shown,
            gold_display,
            gold_stage,
            records_shown,
            goal: t >= self.goal_at,
            done: t >= self.done_at,
        }
    }

    /// Feedback events crossed in `(from, to]`; `from = None` on the first call includes t = 0 (the title
    /// slam). After `skip()` nothing fires (silent jump to the end).
    pub fn events(&self, from: Option<u64>, to: u64) -> Vec<CeremonyEvent> {
        if self.skipped {
            return vec![];
        }
        let crossed = |at: u64| from.is_none_or(|f| f < at) && at <= to;
        let mut ev = Vec::new();
        let o = &self.outcome;
        if crossed(0) {
            ev.push(CeremonyEvent::TitleSlam);
        }
        for i in 0..o.stamps.len() {
            if crossed(self.stamp_start + STAMP_MS * i as u64) {
                ev.push(CeremonyEvent::Stamp {
                    index: i,
                    scale: stamp_scale(i),
                });
            }
        }
        if crossed(self.count_start) {
            ev.push(CeremonyEvent::CountUpStart);
            ev.push(CeremonyEvent::CoinShower {
                scale: shower_scale(o.total_gold),
            });
        }
        for i in 0..o.records.len() {
            if crossed(self.record_start + RECORD_MS * i as u64) {
                ev.push(CeremonyEvent::Record { index: i });
            }
        }
        if crossed(self.goal_at) {
            ev.push(CeremonyEvent::GoalShown);
        }
        if crossed(self.done_at) {
            ev.push(CeremonyEvent::Done);
        }
        ev
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goals() -> LevelGoals {
        LevelGoals {
            decisive_secs: 40,
            decisive_max_loss_pct: 30,
            heroic_gold_cap: 100,
            base_gold: 100,
            level: 3,
        }
    }
    fn win() -> BattleStats {
        BattleStats {
            won: true,
            duration_ms: 30_000,
            start_units: 100,
            surviving_units: 80,
            enemy_start_units: 100,
            enemy_surviving_units: 0,
            gold_on_board: 90,
            kinds_used: 2,
            estimate_was_underdog: false,
        }
    }
    fn prev() -> Records {
        Records {
            fastest_win_ms: None,
            fewest_losses: None,
        }
    }

    #[test]
    fn stamps_follow_rules() {
        let st = earned_stamps(&win(), &goals());
        assert_eq!(st, vec![Stamp::Decisive, Stamp::Heroic]);
        assert!(
            (total_multiplier(&st) - 1.75).abs() < 1e-6,
            "HEROIC + DECISIVE = x1.75"
        );
        let mut s = win();
        s.surviving_units = 99;
        s.gold_on_board = 500;
        s.duration_ms = 90_000;
        assert_eq!(earned_stamps(&s, &goals()), vec![Stamp::Flawless]);
        s.won = false;
        assert!(earned_stamps(&s, &goals()).is_empty());
    }

    #[test]
    fn one_shape_only_from_level_10_and_multiplier_capped() {
        let mut s = win();
        s.kinds_used = 1;
        assert!(!earned_stamps(&s, &goals()).contains(&Stamp::OneShape));
        let mut g = goals();
        g.level = 10;
        assert!(earned_stamps(&s, &g).contains(&Stamp::OneShape));
        let all = [
            Stamp::Decisive,
            Stamp::Heroic,
            Stamp::Flawless,
            Stamp::Upset,
            Stamp::OneShape,
            Stamp::LastStand,
        ];
        assert_eq!(total_multiplier(&all), MULTIPLIER_CAP);
    }

    #[test]
    fn records_only_when_true() {
        let s = win();
        assert!(
            new_records(&s, &prev()).is_empty(),
            "first clear claims nothing"
        );
        let p = Records {
            fastest_win_ms: Some(40_000),
            fewest_losses: Some(10),
        };
        assert_eq!(
            new_records(&s, &p),
            vec!["Fastest win on this level!".to_string()]
        );
        let p = Records {
            fastest_win_ms: Some(20_000),
            fewest_losses: Some(20),
        };
        assert!(
            new_records(&s, &p).is_empty(),
            "20 lost is not fewer than 20"
        );
        let mut l = s.clone();
        l.won = false;
        assert!(new_records(
            &l,
            &Records {
                fastest_win_ms: Some(99_999),
                fewest_losses: Some(99)
            }
        )
        .is_empty());
    }

    #[test]
    fn next_goal_pointer() {
        assert_eq!(next_goal(30, Some(150)), "Next upgrade: 120 gold away");
        assert_eq!(next_goal(150, Some(150)), "Upgrade available!");
        assert_eq!(next_goal(0, None), "All upgrades unlocked");
    }

    #[test]
    fn defeat_still_pays_base_gold() {
        let mut s = win();
        s.won = false;
        let o = Outcome::compute(&s, &goals(), &prev(), 0, Some(200));
        assert_eq!((o.total_gold, o.base_gold, o.stamps.len()), (100, 100, 0));
    }

    fn ceremony() -> Ceremony {
        let p = Records {
            fastest_win_ms: Some(40_000),
            fewest_losses: None,
        };
        Ceremony::new(Outcome::compute(&win(), &goals(), &p, 20, Some(300)))
    }

    #[test]
    fn timeline_is_about_six_seconds_or_less_and_ordered() {
        let c = ceremony();
        // 500 title + 2 stamps*450 + 1500 count-up + 1 record*600 + 300 = 3800ms.
        assert_eq!(c.duration_ms(), 500 + 900 + 1500 + 600 + 300);
        assert!(c.duration_ms() <= 6000);
        let v0 = c.view(100);
        assert!(v0.title && v0.stamps_shown == 0 && v0.gold_stage == 0);
        assert_eq!(c.view(500).stamps_shown, 1);
        assert_eq!(c.view(950).stamps_shown, 2);
        let mid = c.view(1400 + 700);
        assert_eq!(mid.gold_stage, 1);
        let end = c.view(c.duration_ms());
        assert!(
            end.done
                && end.goal
                && end.gold_display == c.outcome.total_gold
                && end.records_shown == 1
        );
        // Gold never decreases while counting.
        let mut last = 0;
        for t in (1400..2900).step_by(25) {
            let g = c.view(t).gold_display;
            assert!(g >= last);
            last = g;
        }
        assert_eq!(c.outcome.total_gold, 175);
    }

    #[test]
    fn events_fire_once_in_order_with_escalating_stamps() {
        let c = ceremony();
        let mut all = vec![];
        let mut t = 0;
        let mut prev = None;
        while t < c.duration_ms() + 100 {
            all.extend(c.events(prev, t));
            prev = Some(t);
            t += 16;
        }
        assert_eq!(all.first(), Some(&CeremonyEvent::TitleSlam));
        let scales: Vec<f32> = all
            .iter()
            .filter_map(|e| {
                if let CeremonyEvent::Stamp { scale, .. } = e {
                    Some(*scale)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(scales.len(), 2);
        assert!(scales[1] > scales[0]);
        assert_eq!(
            all.iter()
                .filter(|e| **e == CeremonyEvent::GoalShown)
                .count(),
            1
        );
        assert_eq!(all.last(), Some(&CeremonyEvent::Done));
        assert_eq!(
            all.iter()
                .filter(|e| matches!(e, CeremonyEvent::TitleSlam))
                .count(),
            1
        );
    }

    #[test]
    fn coin_shower_is_amount_based_not_random() {
        assert!(shower_scale(50) < shower_scale(300));
        assert_eq!(shower_scale(300), shower_scale(300));
        assert_eq!(shower_scale(9999), 1.0);
    }

    #[test]
    fn skip_lands_on_final_state_immediately_and_silently() {
        let mut c = ceremony();
        c.skip();
        let v = c.view(0);
        assert!(
            v.done
                && v.goal
                && v.stamps_shown == 2
                && v.gold_display == 175
                && v.records_shown == 1
        );
        assert!(c.events(None, 10_000).is_empty());
    }
}
