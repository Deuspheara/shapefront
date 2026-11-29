//! Budget meter (TRA-34): gold-on-board bar with HEROIC / DECISIVE notches (docs/design/ratings.md).
//!
//! - HEROIC notch = the level's gold cap. Staying at or under it keeps the HEROIC stamp possible.
//! - DECISIVE notch = cost of the level's reference solution. At or above it a DECISIVE win is feasible.
//!
//! Entering a zone lights the notch, plays a ting and shows a badge. Ting is one-shot per crossing and is
//! muted (glow stays) if the same notch fired less than 2 s ago (feedback spec `budget_notch` cooldown).
pub const TING_COOLDOWN_MS: u64 = 2000;
pub const GLOW_MS: u64 = 150;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotchKind {
    Heroic,
    Decisive,
}

impl NotchKind {
    pub fn badge(self) -> &'static str {
        match self {
            NotchKind::Heroic => "HEROIC possible",
            NotchKind::Decisive => "DECISIVE possible",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notch {
    pub kind: NotchKind,
    pub at: u32,
}

impl Notch {
    /// Is `spent` inside this notch's achievable zone?
    pub fn in_zone(&self, spent: u32) -> bool {
        match self.kind {
            NotchKind::Heroic => spent <= self.at,
            NotchKind::Decisive => spent >= self.at,
        }
    }
}

/// What the presentation layer should do after a spend change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotchSignal {
    pub kind: NotchKind,
    /// Zone entered (true) or left (false). Leaving only clears the badge.
    pub entered: bool,
    pub glow: bool,
    pub ting: bool,
}

#[derive(Clone, Debug)]
pub struct BudgetMeter {
    pub cap: u32,
    pub notches: Vec<Notch>,
    pub spent: u32,
    in_zone: Vec<bool>,
    last_ting_ms: Vec<Option<u64>>,
}

impl BudgetMeter {
    pub fn new(cap: u32, heroic_cap: u32, decisive_at: u32) -> Self {
        assert!(heroic_cap <= cap && decisive_at <= cap);
        let notches = vec![
            Notch {
                kind: NotchKind::Heroic,
                at: heroic_cap,
            },
            Notch {
                kind: NotchKind::Decisive,
                at: decisive_at,
            },
        ];
        Self {
            cap,
            // Start empty: HEROIC zone is occupied from the beginning (no signal for it).
            in_zone: notches.iter().map(|n| n.in_zone(0)).collect(),
            last_ting_ms: vec![None; notches.len()],
            notches,
            spent: 0,
        }
    }

    pub fn left(&self) -> u32 {
        self.cap - self.spent.min(self.cap)
    }

    /// Fill fraction (0..=1) and notch positions as fractions, for drawing.
    pub fn fraction(&self) -> f32 {
        self.spent as f32 / self.cap as f32
    }
    pub fn notch_fractions(&self) -> Vec<(NotchKind, f32)> {
        self.notches
            .iter()
            .map(|n| (n.kind, n.at as f32 / self.cap as f32))
            .collect()
    }

    /// Badges currently shown.
    pub fn badges(&self) -> Vec<&'static str> {
        self.notches
            .iter()
            .zip(&self.in_zone)
            .filter(|(_, z)| **z)
            .map(|(n, _)| n.kind.badge())
            .collect()
    }

    pub fn is_heroic_possible(&self) -> bool {
        self.notches
            .iter()
            .zip(&self.in_zone)
            .any(|(n, z)| *z && n.kind == NotchKind::Heroic)
    }

    /// Set the spent amount at time `now_ms`; returns signals for zones whose state changed.
    pub fn set_spent(&mut self, spent: u32, now_ms: u64) -> Vec<NotchSignal> {
        self.spent = spent.min(self.cap);
        let mut out = Vec::new();
        for i in 0..self.notches.len() {
            let z = self.notches[i].in_zone(self.spent);
            if z == self.in_zone[i] {
                continue;
            }
            self.in_zone[i] = z;
            let kind = self.notches[i].kind;
            if !z {
                out.push(NotchSignal {
                    kind,
                    entered: false,
                    glow: false,
                    ting: false,
                });
                continue;
            }
            let muted =
                self.last_ting_ms[i].is_some_and(|t| now_ms.saturating_sub(t) < TING_COOLDOWN_MS);
            if !muted {
                self.last_ting_ms[i] = Some(now_ms);
            }
            out.push(NotchSignal {
                kind,
                entered: true,
                glow: true,
                ting: !muted,
            });
        }
        out
    }
}

/// Notch glow intensity 0..1 `t_ms` after it was entered (150 ms pulse); 0 with reduced motion.
pub fn glow_intensity(t_ms: u64, reduced_motion: bool) -> f32 {
    if reduced_motion || t_ms >= GLOW_MS {
        return 0.0;
    }
    let u = t_ms as f32 / GLOW_MS as f32;
    1.0 - (2.0 * u - 1.0).abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meter() -> BudgetMeter {
        BudgetMeter::new(200, 100, 160)
    }

    #[test]
    fn starts_heroic_possible_without_signal() {
        let m = meter();
        assert!(m.is_heroic_possible());
        assert_eq!(m.badges(), vec!["HEROIC possible"]);
    }

    #[test]
    fn crossing_up_loses_heroic_and_gains_decisive() {
        let mut m = meter();
        assert!(m.set_spent(90, 0).is_empty());
        let s = m.set_spent(120, 100);
        assert_eq!(s.len(), 1);
        assert_eq!(
            (s[0].kind, s[0].entered, s[0].ting),
            (NotchKind::Heroic, false, false)
        );
        assert!(!m.is_heroic_possible());
        let s = m.set_spent(170, 200);
        assert_eq!(
            (s[0].kind, s[0].entered, s[0].glow, s[0].ting),
            (NotchKind::Decisive, true, true, true)
        );
        assert_eq!(m.badges(), vec!["DECISIVE possible"]);
    }

    #[test]
    fn ting_is_muted_within_two_seconds_but_glow_stays() {
        let mut m = meter();
        m.set_spent(170, 0); // decisive entered: ting
        m.set_spent(150, 500); // leave
        let s = m.set_spent(165, 1000); // re-enter within 2s
        assert_eq!((s[0].glow, s[0].ting), (true, false));
        m.set_spent(150, 1500);
        let s = m.set_spent(165, 5000);
        assert!(s[0].ting, "after cooldown it sounds again");
    }

    #[test]
    fn no_signal_without_change_and_fractions() {
        let mut m = meter();
        m.set_spent(50, 0);
        assert!(m.set_spent(60, 10).is_empty());
        assert_eq!(m.left(), 140);
        assert!((m.fraction() - 0.3).abs() < 1e-6);
        assert_eq!(m.notch_fractions()[0].1, 0.5);
        m.set_spent(9999, 20);
        assert_eq!(m.spent, 200);
    }

    #[test]
    fn glow_pulse_150ms() {
        assert_eq!(glow_intensity(0, false), 0.0);
        assert!((glow_intensity(75, false) - 1.0).abs() < 1e-5);
        assert_eq!(glow_intensity(150, false), 0.0);
        assert_eq!(glow_intensity(75, true), 0.0);
    }
}
