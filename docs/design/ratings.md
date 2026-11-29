# Ratings (fully transparent)

Every criterion is visible in setup, tracked live during battle, and explained on the results screen.

| Stamp | Exact rule | Gold multiplier (draft) |
|---|---|---|
| DECISIVE | Win within `T` seconds **and** lose < `X`% of the army. `T` and `X` are per-level, shown in setup. | ×1.25 |
| HEROIC | Win with gold-on-board <= the level cap (a notch on the budget bar). | ×1.5 |
| FLAWLESS | Lose < 2% of units. | ×1.2 |
| UPSET | Win when the pre-fight estimate said "Underdog". | ×1.3 |
| ONE-SHAPE | Win using a single unit type (level >= 10). | ×1.2 |
| LAST STAND | Win with < 3% of your units remaining. | ×1.2 |

Multipliers stack additively (e.g. HEROIC + DECISIVE = ×1.75), capped, and the count-up shows every step. Values are data in `content/economy.ron`. The win-chance estimate is hidden on HEROIC attempts to preserve surprise, so UPSET is only awarded when the estimate was shown.

Per-level thresholds are authored in `content/levels/*.ron` and validated by a CI test that a reference solution exists for each.
