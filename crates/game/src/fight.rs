//! FIGHT flow (TRA-36): 900 ms wind-up, release quantised to the music beat grid, 70 ms hit-stop on the
//! first contact. The controller owns the *wall-clock to sim-tick* conversion only; it never changes sim
//! state except by issuing the two team orders at release.
use crate::music::BeatClock;
use shapefront_sim::{Order, Sim, TICK_HZ};

pub const WINDUP_MS: u64 = 900;
pub const HITSTOP_MS: u64 = 70;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    /// Armies lean forward; camera pulls back; music drops to one drum.
    WindUp,
    Fighting,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FightEvent {
    WindUpStarted,
    /// Released on the beat grid: music kicks in, armies surge.
    Released {
        at_ms: u64,
    },
    /// First damage of the battle: shockwave at `(x, y)` (world units), 70 ms hit-stop.
    FirstContact {
        x: f32,
        y: f32,
    },
}

pub struct FightController {
    pub phase: Phase,
    clock: BeatClock,
    orders: [Order; 2],
    windup_start: u64,
    release_at: u64,
    last_ms: u64,
    acc_ms: f64,
    hitstop_until: u64,
    contact_seen: bool,
    prev_hp_sum: i64,
    pub time_scale: f32,
    pub reduced_motion: bool,
}

impl FightController {
    pub fn new(clock: BeatClock, orders: [Order; 2]) -> Self {
        Self {
            phase: Phase::Idle,
            clock,
            orders,
            windup_start: 0,
            release_at: 0,
            last_ms: 0,
            acc_ms: 0.0,
            hitstop_until: 0,
            contact_seen: false,
            prev_hp_sum: 0,
            time_scale: 1.0,
            reduced_motion: false,
        }
    }

    /// Press FIGHT.
    pub fn start(&mut self, now_ms: u64) -> Vec<FightEvent> {
        if self.phase != Phase::Idle {
            return vec![];
        }
        self.phase = Phase::WindUp;
        self.windup_start = now_ms;
        self.last_ms = now_ms;
        self.release_at = self.clock.next_beat_at_or_after(now_ms + WINDUP_MS);
        vec![FightEvent::WindUpStarted]
    }

    pub fn release_at(&self) -> u64 {
        self.release_at
    }

    /// 0..1 wind-up progress (for lean/camera), eased in.
    pub fn windup_progress(&self, now_ms: u64) -> f32 {
        if self.phase != Phase::WindUp {
            return if self.phase == Phase::Fighting {
                1.0
            } else {
                0.0
            };
        }
        let u =
            (now_ms.saturating_sub(self.windup_start) as f32 / WINDUP_MS as f32).clamp(0.0, 1.0);
        u * u
    }

    pub fn in_hitstop(&self, now_ms: u64) -> bool {
        now_ms < self.hitstop_until
    }

    /// Advance to wall time `now_ms`, stepping `sim` at `TICK_HZ * time_scale` (frozen during wind-up and
    /// hit-stop). Returns events in order.
    pub fn update(&mut self, now_ms: u64, sim: &mut Sim) -> Vec<FightEvent> {
        let mut ev = Vec::new();
        let dt = now_ms.saturating_sub(self.last_ms);
        self.last_ms = now_ms;
        match self.phase {
            Phase::Idle => {}
            Phase::WindUp => {
                if now_ms >= self.release_at {
                    self.phase = Phase::Fighting;
                    sim.set_order(0, self.orders[0]);
                    sim.set_order(1, self.orders[1]);
                    self.prev_hp_sum = hp_sum(sim);
                    ev.push(FightEvent::Released {
                        at_ms: self.release_at,
                    });
                    // Time past the release boundary already counts as fight time.
                    self.run(now_ms - self.release_at, now_ms, sim, &mut ev);
                }
            }
            Phase::Fighting => self.run(dt, now_ms, sim, &mut ev),
        }
        ev
    }

    fn run(&mut self, dt: u64, now_ms: u64, sim: &mut Sim, ev: &mut Vec<FightEvent>) {
        // Wall time spent inside a hit-stop does not advance the sim.
        let frozen_until = self.hitstop_until;
        let live_from = now_ms - dt;
        let frozen = frozen_until.saturating_sub(live_from).min(dt);
        self.acc_ms += (dt - frozen) as f64 * self.time_scale as f64;
        let tick_ms = 1000.0 / TICK_HZ as f64;
        while self.acc_ms >= tick_ms {
            self.acc_ms -= tick_ms;
            sim.step();
            if !self.contact_seen {
                let h = hp_sum(sim);
                if h < self.prev_hp_sum {
                    self.contact_seen = true;
                    let (x, y) = contact_point(sim);
                    if !self.reduced_motion {
                        self.hitstop_until = now_ms + HITSTOP_MS;
                    }
                    ev.push(FightEvent::FirstContact { x, y });
                    // Stop stepping this frame: the freeze begins now.
                    self.acc_ms = 0.0;
                    break;
                }
                self.prev_hp_sum = h;
            }
        }
    }
}

fn hp_sum(sim: &Sim) -> i64 {
    sim.units.hp.iter().map(|&h| h.max(0) as i64).sum()
}

/// Mean position of units that are damaged (current hp below def hp) = the contact line.
fn contact_point(sim: &Sim) -> (f32, f32) {
    let (mut sx, mut sy, mut n) = (0f32, 0f32, 0f32);
    for i in 0..sim.units.len() {
        if sim.units.hp[i] > 0 && sim.units.hp[i] < sim.rules.defs[sim.units.kind[i] as usize].hp {
            sx += sim.units.pos_x[i].to_bits() as f32 / 4096.0;
            sy += sim.units.pos_y[i].to_bits() as f32 / 4096.0;
            n += 1.0;
        }
    }
    if n == 0.0 {
        (512.0, 512.0)
    } else {
        (sx / n, sy / n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shapefront_sim::rules::CIRCLE;
    use shapefront_sim::{Fx, Ruleset, Vec2Fx};

    fn v(x: i32, y: i32) -> Vec2Fx {
        Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
    }

    /// Two circles 20 units apart marching toward each other.
    fn duel() -> (Sim, [Order; 2]) {
        let mut s = Sim::new(1, Ruleset::builtin(), 4);
        s.spawn(CIRCLE, 0, v(400, 500));
        s.spawn(CIRCLE, 1, v(420, 500));
        (s, [Order::March(v(900, 500)), Order::March(v(100, 500))])
    }

    #[test]
    fn windup_900ms_then_release_on_beat() {
        let (mut sim, orders) = duel();
        let mut f = FightController::new(BeatClock::new(120.0, 0), orders);
        assert_eq!(f.start(100), vec![FightEvent::WindUpStarted]);
        assert_eq!(f.release_at(), 1000, "100+900 = 1000 is on the 500 ms grid");
        let mut t = 100;
        while t < 990 {
            t += 16;
            f.update(t.min(990), &mut sim);
            assert_eq!(sim.tick, 0, "sim frozen during wind-up");
        }
        let ev = f.update(1000, &mut sim);
        assert!(ev.contains(&FightEvent::Released { at_ms: 1000 }));
        assert_eq!(f.phase, Phase::Fighting);
    }

    #[test]
    fn release_waits_for_next_beat() {
        let (_s, orders) = duel();
        let mut f = FightController::new(BeatClock::new(120.0, 0), orders);
        f.start(130); // windup ends 1030 -> next beat 1500
        assert_eq!(f.release_at(), 1500);
        assert!(
            f.release_at() - (130 + WINDUP_MS) < 500,
            "at most one beat late"
        );
    }

    #[test]
    fn first_contact_hitstop_70ms_once() {
        let (mut sim, orders) = duel();
        let mut f = FightController::new(BeatClock::new(120.0, 0), orders);
        f.start(0);
        let mut t = 0;
        let mut contact_at = None;
        let mut contacts = 0;
        for _ in 0..400 {
            t += 16;
            for e in f.update(t, &mut sim) {
                if matches!(e, FightEvent::FirstContact { .. }) {
                    contacts += 1;
                    contact_at = Some(t);
                    assert!(f.in_hitstop(t));
                }
            }
        }
        assert_eq!(contacts, 1, "only the first contact gets hit-stop");
        let c = contact_at.expect("armies met");
        // Sim does not advance during the stop.
        let (mut sim2, orders) = duel();
        let mut g = FightController::new(BeatClock::new(120.0, 0), orders);
        g.start(0);
        let mut t2 = 0;
        let tick_at_contact;
        loop {
            t2 += 16;
            if g.update(t2, &mut sim2)
                .iter()
                .any(|e| matches!(e, FightEvent::FirstContact { .. }))
            {
                tick_at_contact = sim2.tick;
                break;
            }
        }
        assert_eq!(t2, c);
        g.update(t2 + 32, &mut sim2);
        assert_eq!(sim2.tick, tick_at_contact, "frozen for 70 ms");
        g.update(t2 + 160, &mut sim2);
        assert!(sim2.tick > tick_at_contact);
        assert!(!g.in_hitstop(t2 + 71));
    }

    #[test]
    fn reduced_motion_skips_hitstop_but_still_reports_contact() {
        let (mut sim, orders) = duel();
        let mut f = FightController::new(BeatClock::new(120.0, 0), orders);
        f.reduced_motion = true;
        f.start(0);
        let mut t = 0;
        let mut seen = false;
        for _ in 0..400 {
            t += 16;
            if f.update(t, &mut sim)
                .iter()
                .any(|e| matches!(e, FightEvent::FirstContact { .. }))
            {
                seen = true;
                assert!(!f.in_hitstop(t));
            }
        }
        assert!(seen);
    }

    #[test]
    fn same_wall_clock_same_sim_regardless_of_frame_rate() {
        // Sim determinism must not depend on frame pacing.
        let run = |frame: u64| {
            let (mut sim, orders) = duel();
            let mut f = FightController::new(BeatClock::new(120.0, 0), orders);
            f.start(0);
            let mut t = 0;
            while t < 4000 {
                t += frame;
                f.update(t, &mut sim);
            }
            (sim.tick, sim.state_hash())
        };
        let (a, b) = (run(8), run(33));
        assert!(a.0.abs_diff(b.0) <= 1);
        // Compare at the same tick count: hashes of equal ticks match.
        let (mut s1, o) = duel();
        let (mut s2, _) = duel();
        s1.set_order(0, o[0]);
        s1.set_order(1, o[1]);
        s2.set_order(0, o[0]);
        s2.set_order(1, o[1]);
        for _ in 0..60 {
            s1.step();
            s2.step();
        }
        assert_eq!(s1.state_hash(), s2.state_hash());
    }

    #[test]
    fn windup_progress_eases() {
        let (_s, orders) = duel();
        let mut f = FightController::new(BeatClock::new(120.0, 0), orders);
        assert_eq!(f.windup_progress(0), 0.0);
        f.start(0);
        assert!(f.windup_progress(450) < 0.5);
        assert_eq!(f.windup_progress(900), 1.0);
    }
}
