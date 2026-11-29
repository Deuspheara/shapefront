# Pacing targets and economy

## Pacing (instrumented via opt-in telemetry)
| Layer | Target interval | Examples |
|---|---|---|
| Micro | < 5 s of active input | brush pops, budget ticks, callouts |
| Meso | 1-4 min | battle end, rating stamps, gold |
| Macro | 10-20 min | new unit, city boss, set completion |
| Mega | 2-4 h | act finale, rare card, new mode |

## Faucets
Battle gold (win or lose), rating multipliers, first-clear bonus, daily challenge, rest bonus (capped, accumulates, never lost), set-completion rewards (cosmetic).

## Sinks
Troops (returned after battle), capacity, permanent upgrades, unit unlocks. Cosmetics are earned, not bought with soft currency.

## Rules
- Gold is never lost. Troops return after battle.
- Every level is beatable at its intended budget; grind buys convenience only.
- `crates/econ-sim` simulates 1,000 sessions and asserts the table above. Tuning lives in `content/economy.ron`.
