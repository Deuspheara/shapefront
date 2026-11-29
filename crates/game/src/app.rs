//! The playable Phase 2 slice (feature `app`): paint an army, FIGHT, watch the battle, results ceremony.
//!
//! All rules live in the engine-free modules; this file wires input, HUD, camera, audio and the sim together.
//! `--demo LEVEL` plays a level hands-free (scripted brush strokes) for the capture video.
#![allow(clippy::type_complexity, clippy::too_many_arguments)]
use crate::army::Placement;
use crate::audio::{AudioBus, GameAudioPlugin, Sfx};
use crate::battle::{build_sim, kind_counts, orders, play};
use crate::brush::{pop_scale, Brush, BrushEvent};
use crate::budget::BudgetMeter;
use crate::defeat::{self, DefeatStats, Retry};
use crate::feedback::{Cue, Feedback, FeedbackSpec, Request, SpecWatcher};
use crate::fight::{FightController, FightEvent, Phase};
use crate::formation::{encode_template, Editor};
use crate::levels::{self, Level};
use crate::moments::{Moment, MomentTracker, FINAL_BLOW_MS};
use crate::momentum::{detect, Baseline, CalloutKind, CalloutQueue, DirectorCamera, Momentum};
use crate::music::{BeatClock, MusicDirector, MusicState};
use crate::render::{ShapeRenderPlugin, SimRes, TeamColors, UnitScale};
use crate::results::{BattleStats, Ceremony, CeremonyEvent, Outcome, Records};
use crate::synth::BPM;
use bevy::camera::ScalingMode;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use shapefront_sim::{Sim, TICK_HZ};
use std::time::Instant;

pub const WORLD_HALF: f32 = 512.0;
/// Camera while painting: centre x, y (world, origin = map centre) and visible height.
const SETUP_CAM: (f32, f32, f32) = (20.0, 0.0, 340.0);

/// Centre and visible height that frame every living unit with a margin.
fn frame_of(sim: &Sim) -> (f32, f32, f32) {
    let u = &sim.units;
    let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for i in 0..u.len() {
        if u.hp[i] > 0 {
            let (x, y) = (
                u.pos_x[i].to_bits() as f32 / 4096.0 - WORLD_HALF,
                u.pos_y[i].to_bits() as f32 / 4096.0 - WORLD_HALF,
            );
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
    }
    if x0 > x1 {
        return SETUP_CAM;
    }
    let h = ((x1 - x0) / 1.6).max(y1 - y0) + 70.0;
    ((x0 + x1) / 2.0, (y0 + y1) / 2.0, h.max(200.0))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GamePhase {
    Setup,
    Fighting,
    Results,
}

pub struct Config {
    pub level: usize,
    pub demo: bool,
    pub reduced_motion: bool,
    pub exit_after: f32,
    pub capture_dir: Option<String>,
    pub capture_every: u64,
    pub mute: bool,
}

#[derive(Resource)]
pub struct Game {
    cfg: Config,
    level: Level,
    level_idx: usize,
    costs: Vec<u32>,
    editor: Editor,
    brush: Brush,
    dragging: bool,
    births: Vec<f32>, // ms of placement per army index
    meter: BudgetMeter,
    phase: GamePhase,
    now_ms: u64,
    clock: BeatClock,
    fight: Option<FightController>,
    momentum: Momentum,
    baseline: Option<Baseline>,
    moments: Option<MomentTracker>,
    callouts: CalloutQueue,
    director: DirectorCamera,
    music: MusicDirector,
    feedback: Feedback,
    spec_watch: SpecWatcher,
    ceremony: Option<Ceremony>,
    ceremony_start: u64,
    ceremony_prev: Option<u64>,
    ghost: Vec<Placement>,
    gold: u32,
    records: Vec<Records>,
    last_tick: u64,
    flanked: bool,
    last_stand: bool,
    battle_end_at: Option<u64>,
    start_kinds: Vec<u32>,
    momentum_log: Vec<f32>,
    cam: (f32, f32, f32), // x, y, viewport height
    shake: f32,
    flash: f32,
    hitstop_visual: bool,
    center_text: String,
    callout_text: [String; 2],
    badge: String,
    kind: u8,
    demo: Demo,
    started: Instant,
    frames: u64,
    log: Vec<String>,
    stroke_before: Option<Vec<Placement>>,
    enemy_start: u32,
    player_start: u32,
    enemy_start_kinds: Vec<u32>,
    defeat_lines: Vec<String>,
    music_state: MusicState,
    vignette: bool,
    orbit: f32,
}

#[derive(Default)]
struct Demo {
    strokes: Vec<(u8, i32, i32, i32)>, // kind, y, x_from, x_to
    stroke: usize,
    t: f32,
    state: u8, // 0 wait, 1 paint, 2 pause, 3 fight, 4 done-timer
    timer: f32,
    began: bool,
}

// ---- HUD marker components
#[derive(Component)]
struct HudInfo;
#[derive(Component)]
struct HudBudgetFill;
#[derive(Component)]
struct HudNotch(usize);
#[derive(Component)]
struct HudBadge;
#[derive(Component)]
struct HudMomentum;
#[derive(Component)]
struct HudCenter;
#[derive(Component)]
struct HudCallout(usize);
#[derive(Component)]
struct HudHint;
#[derive(Component)]
struct HudVignette;
#[derive(Component)]
struct MainCamera;

fn text_bundle(s: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(s),
        TextFont {
            font_size: size.into(),
            ..default()
        },
        TextColor(color),
    )
}

pub fn run(cfg: Config) {
    let level_idx = cfg.level.min(levels::all().len() - 1);
    let game = Game::new(cfg, level_idx);
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/assets").into(),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "SHAPEFRONT".into(),
                    resolution: (1280u32, 800u32).into(),
                    ..default()
                }),
                ..default()
            }),
    )
    .add_plugins(ShapeRenderPlugin)
    .add_plugins(GameAudioPlugin)
    .insert_resource(ClearColor(Color::srgb(0.17, 0.17, 0.18)))
    .insert_resource(SimRes(build_sim(&game.level, &game.editor.army, 1)))
    .insert_resource(UnitScale::default())
    .insert_resource(game)
    .add_systems(Startup, setup)
    .add_systems(
        Update,
        (
            game_system,
            hud_system,
            camera_system,
            ghost_system,
            capture_system,
        )
            .chain(),
    );
    app.run();
}

impl Game {
    fn new(cfg: Config, level_idx: usize) -> Self {
        let level = levels::all()[level_idx].clone();
        let costs = level.costs();
        let meter = BudgetMeter::new(level.budget, level.heroic_cap, level.decisive_at);
        let mut spec_watch = SpecWatcher::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../content/feedback_spec.ron"
        ));
        spec_watch.poll();
        let mut feedback = Feedback::new(FeedbackSpec::builtin());
        feedback.reduced_motion = cfg.reduced_motion;
        let mut demo = Demo::default();
        if cfg.demo {
            // Brush strokes reproducing the reference solution, row by row.
            let r = level.reference_army();
            let mut rows: Vec<(u8, i32, i32, i32)> = Vec::new();
            let mut ys: Vec<(i32, u8)> = r.units.iter().map(|u| (u.y, u.kind)).collect();
            ys.sort();
            ys.dedup();
            for (y, kind) in ys {
                let xs: Vec<i32> = r
                    .units
                    .iter()
                    .filter(|u| u.y == y && u.kind == kind)
                    .map(|u| u.x)
                    .collect();
                rows.push((
                    kind,
                    y,
                    *xs.iter().min().unwrap(),
                    *xs.iter().max().unwrap(),
                ));
            }
            demo.strokes = rows;
        }
        let n_levels = levels::all().len();
        Self {
            level,
            level_idx,
            costs,
            editor: Editor::default(),
            brush: Brush::new(0),
            dragging: false,
            births: vec![],
            meter,
            phase: GamePhase::Setup,
            now_ms: 0,
            clock: BeatClock::new(BPM, 0),
            fight: None,
            momentum: Momentum::default(),
            baseline: None,
            moments: None,
            callouts: CalloutQueue::default(),
            director: DirectorCamera::default(),
            music: MusicDirector::default(),
            feedback,
            spec_watch,
            ceremony: None,
            ceremony_start: 0,
            ceremony_prev: None,
            ghost: vec![],
            gold: 0,
            records: vec![
                Records {
                    fastest_win_ms: None,
                    fewest_losses: None
                };
                n_levels
            ],
            last_tick: 0,
            flanked: false,
            last_stand: false,
            battle_end_at: None,
            start_kinds: vec![],
            momentum_log: vec![],
            cam: SETUP_CAM,
            shake: 0.0,
            flash: 0.0,
            hitstop_visual: false,
            center_text: String::new(),
            callout_text: [String::new(), String::new()],
            badge: String::new(),
            kind: 0,
            demo,
            started: Instant::now(),
            frames: 0,
            log: vec![],
            stroke_before: None,
            enemy_start: 0,
            player_start: 0,
            enemy_start_kinds: vec![],
            defeat_lines: vec![],
            music_state: MusicState::Setup,
            vignette: false,
            orbit: 0.0,
            cfg,
        }
    }

    fn reset_battle_state(&mut self) {
        self.fight = None;
        self.momentum = Momentum::default();
        self.baseline = None;
        self.moments = None;
        self.callouts = CalloutQueue::default();
        self.director = DirectorCamera::default();
        self.ceremony = None;
        self.ceremony_prev = None;
        self.last_tick = 0;
        self.flanked = false;
        self.last_stand = false;
        self.battle_end_at = None;
        self.momentum_log.clear();
        self.feedback.reset_battle();
        self.center_text.clear();
        self.callout_text = [String::new(), String::new()];
        self.cam = SETUP_CAM;
        self.hitstop_visual = false;
    }

    fn load_level(&mut self, idx: usize) {
        let idx = idx % levels::all().len();
        self.level = levels::all()[idx].clone();
        self.level_idx = idx;
        self.costs = self.level.costs();
        self.meter = BudgetMeter::new(
            self.level.budget,
            self.level.heroic_cap,
            self.level.decisive_at,
        );
        self.editor = Editor::default();
        self.births.clear();
        self.ghost.clear();
        self.phase = GamePhase::Setup;
        self.reset_battle_state();
    }

    fn spent(&self) -> u32 {
        self.editor.army.cost(&self.costs)
    }

    fn sync_meter(&mut self, bus_reqs: &mut Vec<Request<'static>>) {
        let signals = self.meter.set_spent(self.spent(), self.now_ms);
        for s in signals {
            if s.entered {
                bus_reqs.push(Request {
                    id: "budget_notch",
                    magnitude: 1.0,
                });
                self.log.push(format!(
                    "t={} budget notch {:?} entered (ting={})",
                    self.now_ms, s.kind, s.ting
                ));
            }
        }
        self.badge = self.meter.badges().join("  ");
    }

    fn fire(&mut self, reqs: &[Request], bus: &mut AudioBus) -> Vec<Cue> {
        let (cues, _drops) = self.feedback.resolve(self.now_ms, reqs);
        for c in &cues {
            self.log.push(format!(
                "t={} cue {} [{:?}] {}/{}/{}",
                self.now_ms, c.id, c.tier, c.visual, c.audio, c.haptic
            ));
            let major = c.significance >= 50;
            if major && !self.feedback.reduced_motion {
                self.shake = self.shake.max(if c.significance >= 80 { 9.0 } else { 3.5 });
            }
            match c.id.as_str() {
                "budget_notch" if !self.feedback.reduced_motion => self.flash = 0.5,
                "first_contact" => bus.sfx.push(Sfx::Crunch),
                "fight_windup" => bus.sfx.push(Sfx::Drum),
                "king_crown" | "comeback" | "last_stand" | "final_blow" => {
                    bus.sfx.push(Sfx::Crunch)
                }
                _ => {}
            }
            if c.id == "budget_notch" {
                bus.sfx.push(Sfx::Ting);
            }
        }
        cues
    }

    fn begin_fight(&mut self, sim: &mut SimRes) {
        sim.0 = build_sim(&self.level, &self.editor.army, 1);
        self.start_kinds = kind_counts(&sim.0, 0, true);
        self.enemy_start = sim.0.alive_count(1) as u32;
        self.player_start = sim.0.alive_count(0) as u32;
        self.enemy_start_kinds = kind_counts(&sim.0, 1, true);
        self.ghost = self.editor.army.units.clone();
        self.log.push(format!(
            "t={} FIGHT with {} units: {:?}",
            self.now_ms,
            self.editor.army.len(),
            self.editor
                .army
                .units
                .iter()
                .map(|u| (u.x, u.y))
                .collect::<Vec<_>>()
        ));
        self.reset_battle_state();
        // The beat grid starts at the FIGHT press so the 900 ms wind-up resolves on a beat.
        self.clock = BeatClock::new(BPM, self.now_ms);
        let mut f = FightController::new(self.clock, orders());
        f.reduced_motion = self.feedback.reduced_motion;
        f.start(self.now_ms);
        self.fight = Some(f);
        self.phase = GamePhase::Fighting;
    }

    fn finish_battle(&mut self, sim: &Sim) {
        let (p, e) = (sim.alive_count(0) as u32, sim.alive_count(1) as u32);
        let won = e == 0 && p > 0;
        let stats = BattleStats {
            won,
            duration_ms: sim.tick * 1000 / TICK_HZ as u64,
            start_units: self.player_start,
            surviving_units: p,
            enemy_start_units: self.enemy_start,
            enemy_surviving_units: e,
            gold_on_board: self.spent(),
            kinds_used: self.start_kinds.iter().filter(|&&n| n > 0).count() as u32,
            estimate_was_underdog: false,
        };
        let goals = self.level.goals();
        let prev = self.records[self.level_idx].clone();
        let mut outcome = Outcome::compute(&stats, &goals, &prev, self.gold, None);
        let next = levels::all()
            .get(self.level_idx + 1)
            .map(|l| format!("Next: level {} - {}", l.id, l.name));
        outcome.next_goal = next.unwrap_or_else(|| "That was the last level of the slice!".into());
        self.gold += outcome.total_gold;
        if won {
            let r = &mut self.records[self.level_idx];
            r.fastest_win_ms = Some(
                r.fastest_win_ms
                    .map_or(stats.duration_ms, |b| b.min(stats.duration_ms)),
            );
            let lost = stats.start_units - stats.surviving_units;
            r.fewest_losses = Some(r.fewest_losses.map_or(lost, |b| b.min(lost)));
        }
        self.defeat_lines = if won {
            vec![]
        } else {
            let after = kind_counts(sim, 0, true);
            let lost_by_kind = self
                .start_kinds
                .iter()
                .zip(&after)
                .map(|(a, b)| a - b)
                .collect();
            let ds = DefeatStats {
                player_start: self.player_start,
                player_surviving: p,
                enemy_start: self.enemy_start,
                enemy_surviving: e,
                player_start_by_kind: self.start_kinds.clone(),
                player_lost_by_kind: lost_by_kind,
                enemy_start_by_kind: self.enemy_start_kinds.clone(),
                budget_cap: self.level.budget,
                budget_spent: self.spent(),
                momentum_per_tick: self.momentum_log.clone(),
                was_flanked: self.flanked,
            };
            let names = ["circle", "square", "triangle", "dotring"];
            let mut v = vec![defeat::margin_line(&ds)];
            if let Some(n) = defeat::near_miss(&ds) {
                v.push(n);
            }
            if let Some((a, b)) = defeat::turning_point(&ds.momentum_per_tick) {
                v.push(format!(
                    "Turning point: {:.1}s - {:.1}s (replay)",
                    a as f32 / 30.0,
                    b as f32 / 30.0
                ));
            }
            v.push(format!("Tip: {}", defeat::tip(&ds, &sim.rules, &names)));
            v
        };
        self.log.push(format!(
            "t={} battle over: won={} stats={:?} stamps={:?} gold={}",
            self.now_ms, won, stats, outcome.stamps, outcome.total_gold
        ));
        self.ceremony = Some(Ceremony::new(outcome));
        self.ceremony_start = self.now_ms;
        self.ceremony_prev = None;
        self.phase = GamePhase::Results;
    }
}

fn kind_name(k: u8) -> &'static str {
    ["circle", "square", "triangle", "dotring"]
        .get(k as usize)
        .copied()
        .unwrap_or("?")
}

fn world(p: Placement) -> Vec2 {
    Vec2::new(p.x as f32 - WORLD_HALF, p.y as f32 - WORLD_HALF)
}

fn setup(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        MainCamera,
        Projection::from(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: SETUP_CAM.2,
            },
            ..OrthographicProjection::default_2d()
        }),
        Transform::from_xyz(SETUP_CAM.0, SETUP_CAM.1, 0.0),
    ));
    let white = Color::WHITE;
    commands.spawn((
        HudInfo,
        text_bundle("", 20.0, white),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(16.0),
            top: Val::Px(12.0),
            ..default()
        },
    ));
    // Budget bar with two notches.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(16.0),
                top: Val::Px(84.0),
                width: Val::Px(320.0),
                height: Val::Px(16.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.1, 0.1, 0.11)),
        ))
        .with_children(|p| {
            p.spawn((
                HudBudgetFill,
                Node {
                    width: Val::Percent(0.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.95, 0.75, 0.3)),
            ));
            for i in 0..2 {
                p.spawn((
                    HudNotch(i),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(50.0),
                        width: Val::Px(3.0),
                        height: Val::Px(22.0),
                        top: Val::Px(-3.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.9, 0.9, 0.9)),
                ));
            }
        });
    commands.spawn((
        HudBadge,
        text_bundle("", 18.0, Color::srgb(1.0, 0.85, 0.35)),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(16.0),
            top: Val::Px(106.0),
            ..default()
        },
    ));
    // Momentum tug-of-war bar.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(30.0),
                top: Val::Px(14.0),
                width: Val::Percent(40.0),
                height: Val::Px(14.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.55, 0.57, 0.62)),
            Visibility::Hidden,
            HudMomentum,
        ))
        .with_children(|p| {
            p.spawn((
                Node {
                    width: Val::Percent(50.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.95, 0.45, 0.38)),
            ));
        });
    for i in 0..2 {
        commands.spawn((
            HudCallout(i),
            text_bundle("", 34.0, Color::srgb(1.0, 0.9, 0.5)),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(38.0),
                top: Val::Px(60.0 + i as f32 * 44.0),
                ..default()
            },
        ));
    }
    commands.spawn((
        HudCenter,
        text_bundle("", 30.0, white),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(30.0),
            top: Val::Percent(26.0),
            ..default()
        },
    ));
    commands.spawn((
        HudHint,
        text_bundle("", 16.0, Color::srgb(0.8, 0.8, 0.82)),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(16.0),
            bottom: Val::Px(10.0),
            ..default()
        },
    ));
    commands.spawn((
        HudVignette,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(Color::srgba(0.35, 0.0, 0.0, 0.0)),
        GlobalZIndex(-1),
    ));
}

#[allow(clippy::too_many_arguments)]
fn game_system(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cam_q: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    mut g: ResMut<Game>,
    mut sim: ResMut<SimRes>,
    mut scale: ResMut<UnitScale>,
    mut bus: ResMut<AudioBus>,
    mut colors: ResMut<TeamColors>,
    mut exit: MessageWriter<AppExit>,
) {
    let _ = &mut colors;
    let dt = if g.cfg.capture_dir.is_some() {
        1000 / 60
    } else {
        ((time.delta_secs() * 1000.0) as u64).min(100)
    };
    g.now_ms += dt;
    g.frames += 1;
    let now = g.now_ms;
    if g.frames.is_multiple_of(60) {
        if let Some(s) = g.spec_watch.poll() {
            g.feedback.spec = s;
            g.log.push("feedback spec hot-reloaded".into());
        }
    }
    if g.cfg.mute {
        bus.master = 0.0;
    }
    let mut reqs: Vec<Request> = Vec::new();

    // ---------------- pointer (mouse or demo script)
    let mut pointer: Option<(Vec2, bool, bool, bool)> = None; // world pos, pressed, down, released
    if let (Ok(w), Ok((cam, gt))) = (windows.single(), cam_q.single()) {
        if let Some(cp) = w.cursor_position() {
            if let Ok(wp) = cam.viewport_to_world_2d(gt, cp) {
                pointer = Some((
                    wp,
                    mouse.just_pressed(MouseButton::Left),
                    mouse.pressed(MouseButton::Left),
                    mouse.just_released(MouseButton::Left),
                ));
            }
        }
    }
    let mut want_fight = keys.just_pressed(KeyCode::Space) || keys.just_pressed(KeyCode::Enter);
    let mut want_skip = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);
    if g.cfg.demo {
        pointer = None;
        let (s, p, released) = demo_step(&mut g, dt as f32 / 1000.0);
        if let Some((pos, pressed, down)) = s {
            pointer = Some((pos, pressed, down, released));
        } else if released {
            pointer = Some((Vec2::ZERO, false, false, true));
        }
        want_fight = p;
        want_skip = false;
    }

    match g.phase {
        GamePhase::Setup => {
            for (key, k) in [
                (KeyCode::Digit1, 0u8),
                (KeyCode::Digit2, 1),
                (KeyCode::Digit3, 2),
                (KeyCode::Digit4, 3),
            ] {
                if keys.just_pressed(key) {
                    g.kind = k;
                    g.brush.kind = k;
                }
            }
            let mut changed = false;
            if keys.just_pressed(KeyCode::KeyZ) && g.editor.undo() {
                changed = true;
            }
            if keys.just_pressed(KeyCode::KeyY) && g.editor.redo() {
                changed = true;
            }
            if keys.just_pressed(KeyCode::KeyC) {
                g.editor.clear();
                changed = true;
            }
            if keys.just_pressed(KeyCode::KeyE) {
                println!("template: {}", encode_template(&g.editor.army));
            }
            if let Some((wp, pressed, down, released)) = pointer {
                let (x, y) = (wp.x + WORLD_HALF, wp.y + WORLD_HALF);
                let budget_left = g.meter.left();
                let costs = g.costs.clone();
                let mut evs = Vec::new();
                if pressed {
                    let before = g.editor.army.units.clone();
                    g.stroke_before = Some(before);
                    g.dragging = true;
                    let g2 = &mut *g;
                    evs = g2
                        .brush
                        .begin(x, y, &mut g2.editor.army, budget_left, &costs);
                } else if down && g.dragging {
                    let g2 = &mut *g;
                    evs = g2
                        .brush
                        .drag(x, y, &mut g2.editor.army, budget_left, &costs);
                }
                if released && g.dragging {
                    g.dragging = false;
                    g.brush.end();
                    if let Some(before) = g.stroke_before.take() {
                        if before.len() != g.editor.army.len() {
                            g.editor.commit_before(before);
                        }
                    }
                }
                for e in evs {
                    changed = true;
                    match e {
                        BrushEvent::Pop { index } => {
                            while g.births.len() <= index {
                                g.births.push(now as f32);
                            }
                            g.births[index] = now as f32;
                            reqs.push(Request {
                                id: "brush_pop",
                                magnitude: 0.0,
                            });
                        }
                        BrushEvent::Pluck { ratio, timbre } => {
                            bus.sfx.push(Sfx::Pluck { ratio, timbre })
                        }
                        BrushEvent::HapticTick => {}
                    }
                }
            }
            if changed {
                let n = g.editor.army.len();
                g.births.resize(n, now as f32 - 1000.0);
                sim.0 = build_sim(&g.level, &g.editor.army, 1);
                let spent = g.spent();
                let _ = spent;
                let mut notch_reqs = Vec::new();
                g.sync_meter(&mut notch_reqs);
                reqs.extend(notch_reqs);
            }
            // pop animation scale per army unit
            let n = g.editor.army.len();
            scale.0.clear();
            let rm = g.feedback.reduced_motion;
            for i in 0..n {
                let age = now as f32 - g.births.get(i).copied().unwrap_or(0.0);
                scale.0.push(pop_scale(age, rm));
            }
            g.music_state = MusicState::Setup;
            if want_fight && !g.editor.army.is_empty() {
                g.begin_fight(&mut sim);
                scale.0.clear();
            }
        }
        GamePhase::Fighting => {
            let mut fight = g.fight.take().unwrap();
            let evs = fight.update(now, &mut sim.0);
            for e in evs {
                match e {
                    FightEvent::WindUpStarted => reqs.push(Request {
                        id: "fight_windup",
                        magnitude: 1.0,
                    }),
                    FightEvent::Released { .. } => {
                        bus.sfx.push(Sfx::Drum);
                        g.baseline = Some(Baseline::capture(&sim.0));
                        let mut mt = MomentTracker::new(&sim.0);
                        mt.reduced_motion = g.feedback.reduced_motion;
                        g.moments = Some(mt);
                    }
                    FightEvent::FirstContact { .. } => reqs.push(Request {
                        id: "first_contact",
                        magnitude: 1.0,
                    }),
                }
            }
            // momentum per processed tick
            while g.last_tick < sim.0.tick {
                g.last_tick += 1;
                let raw = crate::momentum::raw_momentum(&sim.0);
                g.momentum.push(raw);
                g.momentum_log.push(raw);
            }
            g.music_state = if fight.phase == Phase::WindUp {
                MusicState::WindUp
            } else {
                MusicState::Battle
            };
            if fight.phase == Phase::Fighting {
                // detect callouts / moments
                let mut mt = g.moments.take().unwrap();
                for m in mt.update(now, &sim.0, &g.momentum) {
                    match m {
                        Moment::Comeback { team: 0, .. } => reqs.push(Request {
                            id: "comeback",
                            magnitude: 1.0,
                        }),
                        Moment::LastStand { team } => {
                            if team == 0 {
                                g.last_stand = true;
                            }
                            reqs.push(Request {
                                id: "last_stand",
                                magnitude: 1.0,
                            });
                        }
                        Moment::FinalBlow { winner, .. } => {
                            reqs.push(Request {
                                id: "final_blow",
                                magnitude: 1.0,
                            });
                            g.battle_end_at = Some(now);
                            g.log.push(format!("t={now} final blow winner={winner:?}"));
                        }
                        _ => {}
                    }
                }
                fight.time_scale = mt.time_scale(now);
                let over = mt.is_over();
                if over {
                    g.last_stand = false;
                }
                g.vignette = mt.vignette();
                g.orbit = mt.orbit_angle(now);
                g.moments = Some(mt);
                if let Some(b) = g.baseline.clone() {
                    let dets = detect(&sim.0, &b);
                    for d in g.callouts.update(now, dets) {
                        if d.kind == CalloutKind::Flanked && d.team == 0 {
                            g.flanked = true;
                        }
                        let slot = g.callouts.visible.len().saturating_sub(1).min(1);
                        g.callout_text[slot] = format!(
                            "{}{}",
                            d.kind.text(),
                            if d.team == 0 { "" } else { "  (enemy)" }
                        );
                        reqs.push(Request {
                            id: "callout",
                            magnitude: d.magnitude,
                        });
                        g.log.push(format!(
                            "t={now} callout {:?} team {} mag {:.2}",
                            d.kind, d.team, d.magnitude
                        ));
                    }
                    let vis: Vec<u64> = g.callouts.visible.iter().map(|v| v.shown_at).collect();
                    for (i, t) in g.callout_text.iter_mut().enumerate() {
                        if vis
                            .get(i)
                            .is_none_or(|&s| now - s >= crate::momentum::CALLOUT_ON_SCREEN_MS)
                        {
                            t.clear();
                        }
                    }
                }
                // Frame the living armies; the director pulls the framing toward the hottest region.
                let (fx, fy, fh) = frame_of(&sim.0);
                let dir = if g.feedback.reduced_motion {
                    None
                } else {
                    Some(g.director.update(now, &sim.0))
                };
                let (mut cx, mut cy) = (fx, fy);
                if let Some(t) = dir {
                    cx += (t.x - WORLD_HALF - fx) * 0.4;
                    cy += (t.y - WORLD_HALF - fy) * 0.4;
                }
                let h = if g.battle_end_at.is_some() {
                    fh * 0.7
                } else {
                    fh
                };
                let (x, y, ch) = g.cam;
                let k = 1.0 - (-(dt as f32) / 350.0).exp();
                g.cam = (x + (cx - x) * k, y + (cy - y) * k, ch + (h - ch) * k);
                if let Some(end) = g.battle_end_at {
                    if now >= end + FINAL_BLOW_MS + 700 {
                        g.fight = Some(fight);
                        let s = std::mem::replace(
                            &mut sim.0,
                            build_sim(&g.level, &Default::default(), 1),
                        );
                        g.finish_battle(&s);
                        sim.0 = s;
                        fight = g.fight.take().unwrap();
                    }
                } else if sim.0.tick >= crate::battle::MAX_TICKS {
                    g.fight = Some(fight);
                    let s =
                        std::mem::replace(&mut sim.0, build_sim(&g.level, &Default::default(), 1));
                    g.finish_battle(&s);
                    sim.0 = s;
                    fight = g.fight.take().unwrap();
                }
            } else {
                // wind-up: pull the camera back and lean (presentation only)
                let p = fight.windup_progress(now);
                if !g.feedback.reduced_motion {
                    g.cam.2 = SETUP_CAM.2 * (1.0 + 0.1 * p);
                }
            }
            g.hitstop_visual = fight.in_hitstop(now);
            g.fight = Some(fight);
        }
        GamePhase::Results => {
            let t = now - g.ceremony_start;
            if want_skip {
                if let Some(c) = g.ceremony.as_mut() {
                    c.skip();
                }
            }
            let evs = g
                .ceremony
                .as_ref()
                .map(|c| c.events(g.ceremony_prev, t))
                .unwrap_or_default();
            g.ceremony_prev = Some(t);
            for e in evs {
                match e {
                    CeremonyEvent::TitleSlam => bus.sfx.push(Sfx::Crunch),
                    CeremonyEvent::Stamp { scale, .. } => {
                        reqs.push(Request {
                            id: "stamp",
                            magnitude: 1.0,
                        });
                        bus.sfx.push(Sfx::Stamp(scale));
                    }
                    CeremonyEvent::CountUpStart => reqs.push(Request {
                        id: "gold_countup",
                        magnitude: 1.0,
                    }),
                    _ => {}
                }
            }
            g.center_text = results_text(&g, t);
            g.music_state = MusicState::Results;
            let done = g.ceremony.as_ref().map(|c| c.view(t).done).unwrap_or(false);
            if g.cfg.demo {
                if done {
                    g.demo.timer += dt as f32 / 1000.0;
                    if g.demo.timer > 2.0 {
                        println!("{}", g.log.join("\n"));
                        exit.write(AppExit::Success);
                    }
                }
            } else if keys.just_pressed(KeyCode::KeyR) {
                let retry = Retry::new(&g.editor.army);
                g.ghost = g.ghost.clone();
                let ghost = g.ghost.clone();
                let army = retry.army.clone();
                let cur = g.level_idx;
                g.load_level(cur);
                g.editor.load(army);
                g.ghost = ghost;
                let n = g.editor.army.len();
                g.births = vec![now as f32 - 1000.0; n];
                sim.0 = build_sim(&g.level, &g.editor.army, 1);
                let mut r = Vec::new();
                g.sync_meter(&mut r);
            } else if keys.just_pressed(KeyCode::KeyN) {
                let idx = g.level_idx + 1;
                g.load_level(idx);
                sim.0 = build_sim(&g.level, &g.editor.army, 1);
            }
        }
    }

    // audio: music mix follows momentum; feedback resolves requests
    let ms = g.momentum.smoothed();
    let (state, ls, dtf) = (g.music_state, g.last_stand, dt as f32);
    bus.mix = g.music.update(dtf, state, ms, ls);
    if !reqs.is_empty() {
        let reqs2: Vec<Request> = reqs.clone();
        let mut b = std::mem::take(&mut *bus);
        g.fire(&reqs2, &mut b);
        *bus = b;
    }
    let ru = g.feedback.update_roar(now);
    let _ = ru;
    g.shake *= (-(dt as f32) / 90.0).exp();
    g.flash *= (-(dt as f32) / 120.0).exp();

    if g.cfg.exit_after > 0.0 && g.started.elapsed().as_secs_f32() >= g.cfg.exit_after {
        println!("{}", g.log.join("\n"));
        exit.write(AppExit::Success);
    }
}

fn results_text(g: &Game, t: u64) -> String {
    let Some(c) = &g.ceremony else {
        return String::new();
    };
    let v = c.view(t);
    let o = &c.outcome;
    let mut s = String::new();
    s.push_str(if o.won { "VICTORY\n" } else { "DEFEAT\n" });
    for st in o.stamps.iter().take(v.stamps_shown) {
        s.push_str(&format!("{}  x{:.2}\n", st.label(), st.multiplier()));
    }
    match v.gold_stage {
        0 => {}
        1 => s.push_str(&format!("Gold {}\n", v.gold_display)),
        2 => s.push_str(&format!(
            "Gold {}  (x{:.2})\n",
            v.gold_display, o.multiplier
        )),
        _ => s.push_str(&format!(
            "Gold +{}  (base {} x{:.2})\n",
            o.total_gold, o.base_gold, o.multiplier
        )),
    }
    for r in o.records.iter().take(v.records_shown) {
        s.push_str(&format!("{r}\n"));
    }
    if v.goal {
        if !o.won {
            for l in &g.defeat_lines {
                s.push_str(l);
                s.push('\n');
            }
        }
        s.push_str(&o.next_goal);
        s.push('\n');
    }
    s
}

/// Scripted player for `--demo`: returns (pointer(pos, pressed, down), press_fight, released).
fn demo_step(g: &mut Game, dt: f32) -> (Option<(Vec2, bool, bool)>, bool, bool) {
    g.demo.t += dt;
    match g.demo.state {
        0 => {
            if g.demo.t > 0.7 {
                g.demo.state = 1;
                g.demo.t = 0.0;
            }
            (None, false, false)
        }
        1 => {
            let Some(&(kind, y, x0, x1)) = g.demo.strokes.get(g.demo.stroke) else {
                g.demo.state = 2;
                g.demo.t = 0.0;
                return (None, false, false);
            };
            g.kind = kind;
            g.brush.kind = kind;
            let speed = 420.0;
            let len = (x1 - x0).max(1) as f32;
            let travelled = (g.demo.t - dt).max(0.0) * speed;
            let first = !g.demo.began;
            g.demo.began = true;
            let x = x0 as f32 + travelled.min(len + 3.0);
            let pos = Vec2::new(x - WORLD_HALF, y as f32 - WORLD_HALF);
            if travelled >= len + 20.0 {
                g.demo.stroke += 1;
                g.demo.t = 0.0;
                g.demo.began = false;
                return (Some((pos, false, false)), false, true);
            }
            (Some((pos, first, true)), false, false)
        }
        2 => {
            if g.demo.t > 1.2 {
                g.demo.state = 3;
                (None, true, false)
            } else {
                (None, false, false)
            }
        }
        _ => (None, false, false),
    }
}

fn hud_system(
    g: Res<Game>,
    mut info: Query<
        &mut Text,
        (
            With<HudInfo>,
            Without<HudBadge>,
            Without<HudCenter>,
            Without<HudHint>,
            Without<HudCallout>,
        ),
    >,
    mut fill: Query<&mut Node, (With<HudBudgetFill>, Without<HudNotch>, Without<HudMomentum>)>,
    mut notches: Query<(&HudNotch, &mut Node), (Without<HudBudgetFill>, Without<HudMomentum>)>,
    mut badge: Query<
        &mut Text,
        (
            With<HudBadge>,
            Without<HudInfo>,
            Without<HudCenter>,
            Without<HudHint>,
            Without<HudCallout>,
        ),
    >,
    mut center: Query<
        &mut Text,
        (
            With<HudCenter>,
            Without<HudInfo>,
            Without<HudBadge>,
            Without<HudHint>,
            Without<HudCallout>,
        ),
    >,
    mut hint: Query<
        &mut Text,
        (
            With<HudHint>,
            Without<HudInfo>,
            Without<HudBadge>,
            Without<HudCenter>,
            Without<HudCallout>,
        ),
    >,
    mut callouts: Query<
        (&HudCallout, &mut Text),
        (
            Without<HudInfo>,
            Without<HudBadge>,
            Without<HudCenter>,
            Without<HudHint>,
        ),
    >,
    mut mom: Query<(&mut Visibility, &Children), With<HudMomentum>>,
    mut mom_fill: Query<
        &mut Node,
        (
            Without<HudBudgetFill>,
            Without<HudNotch>,
            Without<HudMomentum>,
        ),
    >,
    mut vig: Query<&mut BackgroundColor, With<HudVignette>>,
) {
    if let Ok(mut t) = info.single_mut() {
        t.0 = format!(
            "LEVEL {} - {}\nBudget {}/{}   Gold {}   Unit: {}",
            g.level.id,
            g.level.name,
            g.spent(),
            g.level.budget,
            g.gold,
            kind_name(g.kind)
        );
    }
    if let Ok(mut n) = fill.single_mut() {
        n.width = Val::Percent(g.meter.fraction() * 100.0);
    }
    for (n, mut node) in notches.iter_mut() {
        if let Some((_, f)) = g.meter.notch_fractions().get(n.0) {
            node.left = Val::Percent(f * 100.0);
        }
    }
    if let Ok(mut t) = badge.single_mut() {
        t.0 = if g.phase == GamePhase::Setup {
            g.badge.clone()
        } else {
            String::new()
        };
    }
    if let Ok(mut t) = center.single_mut() {
        t.0 = if g.phase == GamePhase::Results {
            g.center_text.clone()
        } else if g.phase == GamePhase::Setup {
            g.level.intro.clone()
        } else {
            String::new()
        };
    }
    if let Ok(mut t) = hint.single_mut() {
        t.0 = match g.phase {
            GamePhase::Setup => "Drag to paint | 1 circle 2 square 3 triangle 4 dotring | Z undo  Y redo  C clear  E template | SPACE = FIGHT".into(),
            GamePhase::Fighting => String::new(),
            GamePhase::Results => "ENTER skip | R retry (ghost) | N next level".into(),
        };
    }
    for (c, mut t) in callouts.iter_mut() {
        t.0 = g.callout_text[c.0].clone();
    }
    for (mut v, children) in mom.iter_mut() {
        *v = if g.phase == GamePhase::Setup {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        for &c in children {
            if let Ok(mut n) = mom_fill.get_mut(c) {
                n.width = Val::Percent(g.momentum.smoothed() * 100.0);
            }
        }
    }
    if let Ok(mut bg) = vig.single_mut() {
        bg.0 = Color::srgba(0.35, 0.0, 0.0, if g.vignette { 0.28 } else { 0.0 });
    }
}

fn camera_system(g: Res<Game>, mut q: Query<(&mut Transform, &mut Projection), With<MainCamera>>) {
    let Ok((mut tf, mut proj)) = q.single_mut() else {
        return;
    };
    let (x, y, h) = g.cam;
    let shake = g.shake;
    let t = g.now_ms as f32 * 0.05;
    tf.translation.x = x + shake * (t * 7.3).sin();
    tf.translation.y = y + shake * (t * 5.1).cos();
    tf.rotation = Quat::from_rotation_z(g.orbit.sin() * 0.12);
    if let Projection::Orthographic(o) = &mut *proj {
        o.scaling_mode = ScalingMode::FixedVertical { viewport_height: h };
    }
}

fn ghost_system(g: Res<Game>, mut gizmos: Gizmos) {
    if g.phase != GamePhase::Setup {
        return;
    }
    for p in &g.ghost {
        gizmos.circle_2d(world(*p), 2.6, Color::srgba(1.0, 1.0, 1.0, 0.25));
    }
}

fn capture_system(mut commands: Commands, g: Res<Game>) {
    if let Some(dir) = &g.cfg.capture_dir {
        if g.frames.is_multiple_of(g.cfg.capture_every.max(1)) {
            let _ = std::fs::create_dir_all(dir);
            let path = format!(
                "{dir}/frame_{:05}.png",
                g.frames / g.cfg.capture_every.max(1)
            );
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
        }
    }
}

/// Headless check used by tests: plays `level` with its reference army and returns whether it won.
pub fn reference_wins(level: &Level) -> bool {
    play(level, &level.reference_army(), 1).stats.won
}
