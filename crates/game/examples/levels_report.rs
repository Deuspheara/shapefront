//! Bot playtest: `cargo run -p shapefront-game --example levels_report --release`
use shapefront_game::army::Army;
use shapefront_game::battle::play;
use shapefront_game::{bots, levels};

fn main() {
    let all = match std::env::args().nth(1) {
        Some(p) => levels::load(&std::fs::read_to_string(p).unwrap()).unwrap(),
        None => levels::all(),
    };
    for l in all {
        let costs = l.costs();
        let refa = l.reference_army();
        let her = l.heroic_army();
        let r = play(&l, &refa, 1);
        let h = play(&l, &her, 1);
        let e = play(&l, &Army::default(), 1);
        let blobs: Vec<String> = (0..4u8)
            .map(|k| {
                let b = play(&l, &bots::blob(k, l.budget, &costs), 1);
                format!(
                    "{}:{}",
                    ["C", "S", "T", "D"][k as usize],
                    if b.stats.won { "W" } else { "L" }
                )
            })
            .collect();
        let wins = (0..20)
            .filter(|&s| {
                play(&l, &bots::scatter(100 + s, l.budget, &costs), 1)
                    .stats
                    .won
            })
            .count();
        println!(
            "L{} {}: ref cost {} won {} t={}s left {}/{} | heroic cost {} won {} t={}s | empty {} | blobs {:?} | scatter {}/20 | enemy {} (cost {})",
            l.id, l.name, refa.cost(&costs), r.stats.won, r.stats.duration_ms / 1000, r.stats.surviving_units, r.stats.start_units,
            her.cost(&costs), h.stats.won, h.stats.duration_ms / 1000, e.stats.won, blobs, wins, l.enemy_army().len(), l.enemy_army().cost(&costs)
        );
    }
}
