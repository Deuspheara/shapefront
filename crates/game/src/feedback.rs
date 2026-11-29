//! Feedback system (TRA-35), driven by `content/feedback_spec.ron` (docs/design/feedback-spec.md).
//!
//! * Events carry a significance 0-100 which maps to a tier (ambient/minor/major/peak).
//! * A per-second juice budget caps non-ambient feedback; within a frame the lowest-significance events
//!   are dropped first. Peak-tier events are never starved (they are rare and each has a long cooldown) but
//!   still count against the window.
//! * Ambient events never fire individually; they feed the aggregated battle roar.
//! * Reduced motion swaps each cue's visual for its `reduced_motion_alt` (informational parts stay).
//! * The spec hot-reloads from disk; a broken edit keeps the previous spec.
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

pub const SPEC_SRC: &str = include_str!("../../../content/feedback_spec.ron");

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct TierDef {
    pub name: String,
    pub min: u32,
    pub max: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct EventDef {
    pub id: String,
    pub significance: u32,
    pub visual: String,
    pub audio: String,
    pub haptic: String,
    pub timing_ms: u32,
    pub cooldown_ms: u64,
    pub reduced_motion_alt: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct FeedbackSpec {
    pub juice_budget_per_sec: u32,
    pub tiers: Vec<TierDef>,
    pub events: Vec<EventDef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Ambient,
    Minor,
    Major,
    Peak,
}

#[derive(Debug, PartialEq)]
pub enum SpecError {
    Parse(String),
    Invalid(String),
}

impl FeedbackSpec {
    pub fn parse(src: &str) -> Result<Self, SpecError> {
        let spec: FeedbackSpec = ron::from_str(src).map_err(|e| SpecError::Parse(e.to_string()))?;
        spec.validate()?;
        Ok(spec)
    }

    pub fn builtin() -> Self {
        Self::parse(SPEC_SRC).expect("content/feedback_spec.ron is valid")
    }

    fn validate(&self) -> Result<(), SpecError> {
        let bad = |m: String| Err(SpecError::Invalid(m));
        if self.juice_budget_per_sec == 0 {
            return bad("juice_budget_per_sec must be > 0".into());
        }
        // Tiers must tile 0..=100 without gaps or overlaps.
        let mut next = 0;
        for t in &self.tiers {
            if t.min != next || t.max < t.min {
                return bad(format!("tier {} does not continue at {next}", t.name));
            }
            next = t.max + 1;
        }
        if next != 101 {
            return bad("tiers must cover 0..=100".into());
        }
        let mut seen = std::collections::HashSet::new();
        for e in &self.events {
            if e.significance > 100 {
                return bad(format!("{} significance > 100", e.id));
            }
            if !seen.insert(&e.id) {
                return bad(format!("duplicate event id {}", e.id));
            }
        }
        Ok(())
    }

    pub fn event(&self, id: &str) -> Option<&EventDef> {
        self.events.iter().find(|e| e.id == id)
    }

    pub fn tier_of(&self, significance: u32) -> Tier {
        let name = self
            .tiers
            .iter()
            .find(|t| (t.min..=t.max).contains(&significance))
            .map(|t| t.name.as_str())
            .unwrap_or("ambient");
        match name {
            "minor" => Tier::Minor,
            "major" => Tier::Major,
            "peak" => Tier::Peak,
            _ => Tier::Ambient,
        }
    }
}

/// Scale an event's authored significance by a 0..1 magnitude (how big this instance was).
/// Magnitude 1 keeps the authored value; 0 keeps 60% of it. Never exceeds 100.
pub fn significance(base: u32, magnitude: f32) -> u32 {
    let m = magnitude.clamp(0.0, 1.0);
    ((base as f32 * (0.6 + 0.4 * m)).round() as u32).min(100)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub id: String,
    pub tier: Tier,
    pub significance: u32,
    pub visual: String,
    pub audio: String,
    pub haptic: String,
    pub timing_ms: u32,
    /// Visual swapped for the reduced-motion alternative.
    pub reduced_motion: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Drop {
    Unknown,
    Cooldown,
    JuiceBudget,
}

#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub id: &'a str,
    /// 0..1, see [`significance`].
    pub magnitude: f32,
}

/// Aggregated "battle roar" state fed by ambient events.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Roar {
    /// Smoothed ambient events per second.
    pub rate: f32,
    /// 0..1 loudness/density parameter for the audio and particle fields.
    pub level: f32,
}

/// Events/s at which the roar is at ~63% (1 - 1/e).
pub const ROAR_REF_RATE: f32 = 200.0;

pub struct Feedback {
    pub spec: FeedbackSpec,
    pub reduced_motion: bool,
    last_fired: HashMap<String, u64>,
    window: Vec<(u64, u32)>, // (time, points)
    ambient_acc: f32,
    ambient_last_ms: u64,
    roar: Roar,
    /// Frame-level log of what was dropped, for tests/telemetry.
    pub dropped_total: u64,
}

impl Feedback {
    pub fn new(spec: FeedbackSpec) -> Self {
        Self {
            spec,
            reduced_motion: false,
            last_fired: HashMap::new(),
            window: Vec::new(),
            ambient_acc: 0.0,
            ambient_last_ms: 0,
            roar: Roar::default(),
            dropped_total: 0,
        }
    }

    pub fn window_points(&self, now_ms: u64) -> u32 {
        self.window
            .iter()
            .filter(|(t, _)| now_ms.saturating_sub(*t) < 1000)
            .map(|(_, p)| p)
            .sum()
    }

    /// Resolve all requests that happened this frame. Highest significance first; returns fired cues in that
    /// order plus every drop with its reason.
    pub fn resolve(&mut self, now_ms: u64, reqs: &[Request]) -> (Vec<Cue>, Vec<(String, Drop)>) {
        self.window
            .retain(|(t, _)| now_ms.saturating_sub(*t) < 1000);
        let mut scored: Vec<(u32, &Request, &EventDef)> = Vec::new();
        let mut drops = Vec::new();
        for r in reqs {
            match self.spec.event(r.id) {
                Some(def) => scored.push((significance(def.significance, r.magnitude), r, def)),
                None => drops.push((r.id.to_string(), Drop::Unknown)),
            }
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.id.cmp(&b.2.id)));
        let mut fired = Vec::new();
        let mut spent: u32 = self.window.iter().map(|(_, p)| p).sum();
        for (sig, _r, def) in scored {
            let tier = self.spec.tier_of(sig);
            if tier == Tier::Ambient {
                // Ambient never fires individually: it becomes roar density.
                self.ambient_acc += 1.0;
                continue;
            }
            if let Some(&t) = self.last_fired.get(&def.id) {
                if now_ms.saturating_sub(t) < def.cooldown_ms {
                    drops.push((def.id.clone(), Drop::Cooldown));
                    continue;
                }
            }
            if tier != Tier::Peak && spent + sig > self.spec.juice_budget_per_sec {
                drops.push((def.id.clone(), Drop::JuiceBudget));
                continue;
            }
            spent += sig;
            self.window.push((now_ms, sig));
            self.last_fired.insert(def.id.clone(), now_ms);
            fired.push(Cue {
                id: def.id.clone(),
                tier,
                significance: sig,
                visual: if self.reduced_motion && def.reduced_motion_alt != "same" {
                    def.reduced_motion_alt.clone()
                } else {
                    def.visual.clone()
                },
                audio: def.audio.clone(),
                haptic: def.haptic.clone(),
                timing_ms: def.timing_ms,
                reduced_motion: self.reduced_motion,
            });
        }
        self.dropped_total += drops.len() as u64;
        (fired, drops)
    }

    /// Count ambient happenings (hits, deaths...) this frame; they are aggregated, never played singly.
    pub fn ambient(&mut self, count: u32) {
        self.ambient_acc += count as f32;
    }

    /// Advance the roar to `now_ms` (call once per frame). Smoothing ~1 s.
    pub fn update_roar(&mut self, now_ms: u64) -> Roar {
        let dt = now_ms.saturating_sub(self.ambient_last_ms) as f32 / 1000.0;
        if dt > 0.0 {
            let inst = self.ambient_acc / dt;
            let a = 1.0 - (-dt / 1.0).exp();
            self.roar.rate += (inst - self.roar.rate) * a;
            self.roar.level = 1.0 - (-self.roar.rate / ROAR_REF_RATE).exp();
            self.ambient_acc = 0.0;
            self.ambient_last_ms = now_ms;
        }
        self.roar
    }

    pub fn roar(&self) -> Roar {
        self.roar
    }

    /// Cooldowns are per battle.
    pub fn reset_battle(&mut self) {
        self.last_fired.clear();
        self.window.clear();
        self.ambient_acc = 0.0;
        self.roar = Roar::default();
    }
}

/// Polls a spec file and hot-reloads it when its mtime changes. Parse errors keep the old spec.
pub struct SpecWatcher {
    path: PathBuf,
    mtime: Option<SystemTime>,
    pub last_error: Option<String>,
}

impl SpecWatcher {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        Self {
            path,
            mtime,
            last_error: None,
        }
    }

    /// Returns a new spec if the file changed and parses.
    pub fn poll(&mut self) -> Option<FeedbackSpec> {
        let m = std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok()?;
        if Some(m) == self.mtime {
            return None;
        }
        self.mtime = Some(m);
        let src = std::fs::read_to_string(&self.path).ok()?;
        match FeedbackSpec::parse(&src) {
            Ok(s) => {
                self.last_error = None;
                Some(s)
            }
            Err(e) => {
                self.last_error = Some(format!("{e:?}"));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fb() -> Feedback {
        Feedback::new(FeedbackSpec::builtin())
    }

    #[test]
    fn shipped_spec_is_valid_and_tiers_map() {
        let s = FeedbackSpec::builtin();
        assert_eq!(s.events.len(), 13);
        assert_eq!(s.tier_of(0), Tier::Ambient);
        assert_eq!(s.tier_of(19), Tier::Ambient);
        assert_eq!(s.tier_of(20), Tier::Minor);
        assert_eq!(s.tier_of(79), Tier::Major);
        assert_eq!(s.tier_of(80), Tier::Peak);
        assert_eq!(s.tier_of(100), Tier::Peak);
    }

    #[test]
    fn invalid_specs_rejected() {
        assert!(matches!(FeedbackSpec::parse("("), Err(SpecError::Parse(_))));
        let gap = "(juice_budget_per_sec: 100, tiers: [(name:\"a\",min:0,max:10)], events: [])";
        assert!(matches!(
            FeedbackSpec::parse(gap),
            Err(SpecError::Invalid(_))
        ));
    }

    #[test]
    fn juice_budget_drops_lowest_significance_first() {
        let mut f = fb();
        // callout 55 + stamp 75 + budget_notch 45 = 175 > 100: stamp (highest) and the next fit, rest dropped.
        let reqs = [
            Request {
                id: "budget_notch",
                magnitude: 1.0,
            },
            Request {
                id: "stamp",
                magnitude: 1.0,
            },
            Request {
                id: "callout",
                magnitude: 1.0,
            },
        ];
        let (fired, drops) = f.resolve(0, &reqs);
        assert_eq!(
            fired.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            vec!["stamp"]
        );
        assert_eq!(drops.len(), 2);
        assert!(drops.iter().all(|d| d.1 == Drop::JuiceBudget));
        assert_eq!(f.window_points(0), 75);
        // A second later the window has refilled.
        let (fired, _) = f.resolve(1100, &reqs[2..]);
        assert_eq!(fired.len(), 1);
    }

    #[test]
    fn peak_events_never_starved() {
        let mut f = fb();
        f.resolve(
            0,
            &[
                Request {
                    id: "stamp",
                    magnitude: 1.0,
                },
                Request {
                    id: "callout",
                    magnitude: 1.0,
                },
            ],
        );
        let (fired, _) = f.resolve(
            10,
            &[Request {
                id: "final_blow",
                magnitude: 1.0,
            }],
        );
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].tier, Tier::Peak);
    }

    #[test]
    fn cooldowns_apply() {
        let mut f = fb();
        let r = [Request {
            id: "callout",
            magnitude: 1.0,
        }];
        assert_eq!(f.resolve(0, &r).0.len(), 1);
        let (fired, drops) = f.resolve(2000, &r);
        assert!(fired.is_empty() && drops[0].1 == Drop::Cooldown);
        assert_eq!(f.resolve(8000, &r).0.len(), 1);
    }

    #[test]
    fn unknown_and_ambient_never_fire() {
        let mut f = fb();
        let (fired, drops) = f.resolve(
            0,
            &[
                Request {
                    id: "nope",
                    magnitude: 1.0,
                },
                Request {
                    id: "brush_pop",
                    magnitude: 0.0,
                },
            ],
        );
        assert!(drops[0].1 == Drop::Unknown);
        // brush_pop significance 15 * 0.6 = 9 -> ambient: aggregated, not fired.
        assert!(fired.is_empty());
        assert!(f.update_roar(1000).rate > 0.0);
    }

    #[test]
    fn reduced_motion_swaps_visual_keeps_audio() {
        let mut f = fb();
        f.reduced_motion = true;
        let (fired, _) = f.resolve(
            0,
            &[Request {
                id: "king_crown",
                magnitude: 1.0,
            }],
        );
        assert_eq!(fired[0].visual, "no_slowmo");
        assert_eq!(fired[0].audio, "bass_hit");
        let (fired, _) = f.resolve(
            2000,
            &[Request {
                id: "callout",
                magnitude: 1.0,
            }],
        );
        assert_eq!(fired[0].visual, "callout_text", "'same' keeps the visual");
    }

    #[test]
    fn aggregated_roar_scales_with_ambient_rate() {
        let mut f = fb();
        let mut t = 0;
        for _ in 0..30 {
            t += 100;
            f.ambient(5); // 50/s
            f.update_roar(t);
        }
        let low = f.roar();
        for _ in 0..60 {
            t += 100;
            f.ambient(100); // 1000/s
            f.update_roar(t);
        }
        let high = f.roar();
        assert!(low.level > 0.0 && high.level > low.level && high.level <= 1.0);
        assert!(high.rate > 500.0);
    }

    #[test]
    fn spec_hot_reload_and_bad_edit_keeps_old() {
        let dir = std::env::temp_dir().join(format!("sf_spec_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("spec.ron");
        std::fs::write(&p, SPEC_SRC).unwrap();
        let mut w = SpecWatcher::new(&p);
        assert!(w.poll().is_none(), "unchanged");
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(
            &p,
            SPEC_SRC.replace("juice_budget_per_sec: 100", "juice_budget_per_sec: 42"),
        )
        .unwrap();
        let s = w.poll().expect("reloaded");
        assert_eq!(s.juice_budget_per_sec, 42);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&p, "(broken").unwrap();
        assert!(w.poll().is_none());
        assert!(w.last_error.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn significance_scaling() {
        assert_eq!(significance(100, 1.0), 100);
        assert_eq!(significance(50, 0.0), 30);
        assert_eq!(significance(100, 5.0), 100);
    }
}
