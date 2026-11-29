# Phase 2 playtests

The Phase 2 epic (TRA-29) is "done when the playtest bar is met on 5 levels". The design spec section that defines
that bar (§8) is not in this repository, so this file states the bar the code actually enforces and is explicit about
what is still open.

## What is automated (and enforced in CI)
`crates/game/src/levels.rs` and `bots.rs` tests, plus the generated notes in this directory
(`cargo run -p shapefront-game --example playtest_notes --release`, deterministic, seed 1):

| # | Bar | Enforced by |
|---|---|---|
| 1 | Every level has a reference solution inside its budget that **wins** and earns DECISIVE | `every_level_is_beatable_at_its_budget` |
| 2 | A cheaper reference earns HEROIC (the notch is attainable) | same |
| 3 | Doing nothing never wins | same |
| 4 | Both references are legal placements and the real brush reproduces the reference exactly (so a player can paint it) | `reference_armies_are_legal_placements`, `brush_can_paint_every_reference_solution_and_it_still_wins` |
| 5 | The reference battle ends inside 60 s and is reproducible | `reference_battles_are_reproducible_and_paced` |
| 6 | Enemy always starts outside the player's field | `enemy_never_starts_inside_the_player_field` |

Reported, not enforced (see each level note): decision depth (how many single-kind blocks win at full budget),
random-paint win rate, feedback events seen in the reference battle (first contact, callouts, final blow), a sample
defeat-flow text.

## What is NOT done
**No human has played these levels yet.** The bot notes cannot tell whether the wind-up feels good, whether the
callouts are readable, or whether the pacing is fun. Each level note ends with a "Human session" form to fill in.
Until at least one real session per level is recorded, the epic's "playtest bar met" cannot honestly be ticked.

## Known balance caveat
Unit balance is still the Phase 1 draft (`content/units.ron`); the full roster and rebalance is TRA-44. Levels 2-4
were authored around what the sim actually does today (e.g. circles are the cost-efficient answer to heavy squares and
to archers), not around the intended rock-paper-scissors, so expect them to change after TRA-44.

## Summary (generated)
See [summary.generated.md](summary.generated.md).
