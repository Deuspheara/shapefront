//! SHAPEFRONT game binary (Bevy 0.20 + bevy_kira_audio).
//!
//! Play:  `cargo run -p shapefront-game --features app --release -- [--level N] [--demo] [--reduced-motion]`
//! Bench: `cargo run -p shapefront-game --features app --release -- --units 50000 --exit-after 10 [--no-vsync]`
//! (renders a random battle with the SDF renderer and prints the average frame time, TRA-31).
use bevy::camera::ScalingMode;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::window::PresentMode;
use shapefront_game::render::{RenderStats, ShapeRenderPlugin, SimRes};
use shapefront_sim::{Sim, TICK_HZ};
use std::time::Instant;

fn arg<T: std::str::FromStr>(name: &str, default: T) -> T {
    let a: Vec<String> = std::env::args().collect();
    a.iter()
        .position(|x| x == name)
        .and_then(|i| a.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

#[derive(Resource)]
struct Bench {
    exit_after: f32,
    start: Instant,
    frames: u64,
    worst_ms: f32,
    sim_ms_total: f64,
    sim_steps: u64,
    capture_dir: Option<String>,
    capture_every: u64,
}

fn main() {
    // `--units N` runs the renderer benchmark (TRA-31); otherwise the playable slice starts.
    if !std::env::args().any(|a| a == "--units") {
        let has = |f: &str| std::env::args().any(|a| a == f);
        shapefront_game::app::run(shapefront_game::app::Config {
            level: arg::<usize>("--level", 1).saturating_sub(1),
            demo: has("--demo"),
            reduced_motion: has("--reduced-motion"),
            exit_after: arg("--exit-after", 0.0),
            capture_dir: std::env::args().skip_while(|a| a != "--capture-dir").nth(1),
            capture_every: arg("--capture-every", 2),
            mute: has("--mute"),
        });
        return;
    }
    let units: usize = arg("--units", 20_000);
    let seed: u64 = arg("--seed", 1);
    let exit_after: f32 = arg("--exit-after", 0.0);
    let vsync = !std::env::args().any(|a| a == "--no-vsync");
    let sim = Sim::random(seed, units);
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/assets").into(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "SHAPEFRONT".into(),
                        resolution: (1100u32, 800u32).into(),
                        present_mode: if vsync {
                            PresentMode::AutoVsync
                        } else {
                            PresentMode::AutoNoVsync
                        },
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(ShapeRenderPlugin)
        .insert_resource(SimRes(sim))
        .insert_resource(ClearColor(Color::srgb(0.17, 0.17, 0.18)))
        .insert_resource(Time::<Fixed>::from_hz(TICK_HZ as f64))
        .insert_resource(Bench {
            exit_after,
            start: Instant::now(),
            frames: 0,
            worst_ms: 0.0,
            sim_ms_total: 0.0,
            sim_steps: 0,
            capture_dir: std::env::args().skip_while(|a| a != "--capture-dir").nth(1),
            capture_every: arg("--capture-every", 2),
        })
        .add_systems(Startup, |mut c: Commands| {
            c.spawn((
                Camera2d,
                Projection::from(OrthographicProjection {
                    scaling_mode: ScalingMode::FixedVertical {
                        viewport_height: 1060.0,
                    },
                    ..OrthographicProjection::default_2d()
                }),
            ));
        })
        .add_systems(FixedUpdate, step_sim)
        .add_systems(Update, bench)
        .run();
}

fn step_sim(mut sim: ResMut<SimRes>, mut b: ResMut<Bench>) {
    let t = Instant::now();
    sim.0.step();
    b.sim_ms_total += t.elapsed().as_secs_f64() * 1000.0;
    b.sim_steps += 1;
}

fn bench(
    mut commands: Commands,
    time: Res<Time>,
    mut b: ResMut<Bench>,
    stats: Res<RenderStats>,
    mut exit: MessageWriter<AppExit>,
) {
    b.frames += 1;
    if let Some(dir) = &b.capture_dir {
        if b.frames.is_multiple_of(b.capture_every) {
            let _ = std::fs::create_dir_all(dir);
            let path = format!("{dir}/frame_{:05}.png", b.frames / b.capture_every);
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
        }
    }
    b.worst_ms = b.worst_ms.max(time.delta_secs() * 1000.0);
    let el = b.start.elapsed().as_secs_f32();
    if b.exit_after > 0.0 && el >= b.exit_after {
        println!(
            "frames={} avg_fps={:.1} avg_frame_ms={:.2} worst_frame_ms={:.1} sim_ms_per_tick={:.2} drawn={} draw_calls={}",
            b.frames,
            b.frames as f32 / el,
            el * 1000.0 / b.frames as f32,
            b.worst_ms,
            b.sim_ms_total / b.sim_steps.max(1) as f64,
            stats.drawn,
            stats.draw_calls
        );
        exit.write(AppExit::Success);
    }
}
