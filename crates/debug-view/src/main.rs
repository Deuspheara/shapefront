//! Minimal live view of the sim (macroquad). Not the shipping renderer.
//!
//! `cargo run -p shapefront-debug-view --release -- [--units N] [--seed S] [--exit-after SECS]`
//! Keys: SPACE pause/resume, H hold both teams, M march both teams, R restart.
use macroquad::prelude::*;
use shapefront_sim::{Order, Sim, TICK_HZ, WORLD_SIZE};

const TEAM_COLORS: [Color; 2] = [
    Color::new(0.30, 0.65, 1.0, 1.0),
    Color::new(1.0, 0.45, 0.35, 1.0),
];

fn arg<T: std::str::FromStr>(name: &str, default: T) -> T {
    let a: Vec<String> = std::env::args().collect();
    a.iter()
        .position(|x| x == name)
        .and_then(|i| a.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn window_conf() -> Conf {
    Conf {
        window_title: "SHAPEFRONT debug view".into(),
        window_width: 1024,
        window_height: 800,
        ..Default::default()
    }
}

fn fx(v: shapefront_sim::Fx) -> f32 {
    v.to_bits() as f32 / 4096.0
}

#[macroquad::main(window_conf)]
async fn main() {
    let n: usize = arg("--units", 20_000);
    let seed: u64 = arg("--seed", 1);
    let exit_after: f64 = arg("--exit-after", 0.0);
    let mut sim = Sim::random(seed, n);
    let step_dt = 1.0 / TICK_HZ as f64;
    let (mut acc, mut paused) = (0.0f64, false);
    let (mut sim_ms_avg, mut frames) = (0.0f64, 0u64);

    loop {
        if is_key_pressed(KeyCode::Space) {
            paused = !paused;
        }
        if is_key_pressed(KeyCode::H) {
            sim.set_order(0, Order::Hold);
            sim.set_order(1, Order::Hold);
        }
        if is_key_pressed(KeyCode::R) {
            sim = Sim::random(seed, n);
        }
        if is_key_pressed(KeyCode::M) {
            let m = shapefront_sim::Vec2Fx::new(
                shapefront_sim::Fx::from_int(WORLD_SIZE as i32 / 2),
                shapefront_sim::Fx::from_int(WORLD_SIZE as i32 / 2),
            );
            sim.set_order(0, Order::March(m));
            sim.set_order(1, Order::March(m));
        }

        // Fixed-step sim, decoupled from render rate (cap catch-up to avoid a spiral).
        let t0 = get_time();
        if !paused {
            acc += (get_frame_time() as f64).min(0.25);
            let mut steps = 0;
            while acc >= step_dt && steps < 4 {
                sim.step();
                acc -= step_dt;
                steps += 1;
            }
        }
        let sim_ms = (get_time() - t0) * 1000.0;
        sim_ms_avg += (sim_ms - sim_ms_avg) * 0.05;

        clear_background(Color::new(0.06, 0.07, 0.09, 1.0));
        let scale = (screen_width().min(screen_height() - 60.0)) / WORLD_SIZE as f32;
        let u = &sim.units;
        for i in 0..u.len() {
            if !u.alive(i) {
                continue;
            }
            let (x, y) = (fx(u.pos_x[i]) * scale, fx(u.pos_y[i]) * scale + 60.0);
            let c = TEAM_COLORS[u.team[i] as usize];
            match u.kind[i] {
                0 => draw_circle(x, y, 1.6, c),
                1 => draw_rectangle(x - 1.6, y - 1.6, 3.2, 3.2, c),
                2 => draw_triangle(
                    vec2(x, y - 2.2),
                    vec2(x - 2.0, y + 1.6),
                    vec2(x + 2.0, y + 1.6),
                    c,
                ),
                _ => draw_circle_lines(x, y, 1.8, 0.8, c),
            }
        }
        let p = &sim.projectiles;
        for i in 0..p.capacity() {
            if p.is_live(i) {
                draw_rectangle(
                    fx(p.pos_x[i]) * scale,
                    fx(p.pos_y[i]) * scale + 60.0,
                    1.5,
                    1.5,
                    YELLOW,
                );
            }
        }
        frames += 1;
        draw_text(
            format!(
                "fps {:3}  tick {}  sim {:.2} ms  units {}/{}  proj {}",
                get_fps(),
                sim.tick,
                sim_ms_avg,
                sim.alive_count(0),
                sim.alive_count(1),
                sim.projectiles.live()
            ),
            10.0,
            22.0,
            22.0,
            WHITE,
        );
        draw_text(
            format!(
                "hash {:016x}   [space] pause  [h] hold  [m] march to centre  [r] restart",
                sim.state_hash()
            ),
            10.0,
            46.0,
            18.0,
            GRAY,
        );

        if exit_after > 0.0 && get_time() > exit_after {
            println!(
                "exit: frames={frames} avg_fps={:.1} tick={} sim_ms_avg={:.3} hash={:016x}",
                frames as f64 / get_time(),
                sim.tick,
                sim_ms_avg,
                sim.state_hash()
            );
            break;
        }
        next_frame().await;
    }
}
