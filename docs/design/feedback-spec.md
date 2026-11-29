# Feedback Spec Table

Source of truth for tuning is `content/feedback_spec.ron`; this document explains it. Row: interaction → mechanism → visual → audio → haptic → timing → anti-habituation. Research refs: R1..R12 in `docs/research/`.

## Significance and juice budget
Each event has a significance score 0-100. Feedback tiers:

| Score | Tier | Allowed feedback |
|---|---|---|
| 0-19 | ambient | aggregated into battle-roar density and particle fields only |
| 20-49 | minor | small particle, soft sound layer, no shake |
| 50-79 | major | sound sting, short shake, callout text, optional haptic tick |
| 80-100 | peak | hit-stop, camera kick, full audio layer, haptic pulse, slow-mo allowed |

A per-second **juice budget** (default 100 points/s) caps how much non-ambient feedback may fire. When exceeded, lowest-significance events are dropped first. Ambient events never fire individually. Reduced-motion mode removes shake, flash and slow-mo while keeping every informational element (text, icons, sound).

## Setup phase
| Interaction | Mechanism | Visual | Audio | Haptic | Timing | Anti-habituation |
|---|---|---|---|---|---|---|
| Brush stroke | IKEA effect, immediate feedback (R7) | unit pop scale 1.0→1.15→1.0, trail shimmer | soft pluck, pitch rises with army size inside stroke, resets per stroke | tick every 10 units | 60 ms pop | pitch scale cycles through 3 timbres per session |
| Counter roll | competence | digit roll-up | none | none | 200 ms | none |
| Budget notch crossed | goal-gradient (R6) | notch glows gold, "HEROIC possible" badge | crisp ting | light pulse | 150 ms | one-shot per crossing; muted if crossing repeated within 2 s |
| Crown the King | ceremony | 400 ms slow-mo zoom, crown drop, aura ring shows exact units | bass hit | strong pulse | 400 ms | none (rare) |
| Enemy hover | prediction (R1) | unit-type tooltip | none | none | instant | none |
| Win-chance estimate | RPE expectation (R1) | Underdog/Even/Favored label, never numeric | none | none | on demand | hidden on HEROIC attempts |
| Undo/redo | autonomy | quick rewind of last units | soft reverse tick | none | 80 ms | none |

## FIGHT
| Moment | Mechanism | Visual | Audio | Haptic | Timing | Anti-habituation |
|---|---|---|---|---|---|---|
| Wind-up | anticipation (R1) | armies lean forward, camera pulls back to frame fronts | music drops to single drum, horn | rising rumble | 900 ms | horn variants per act |
| Release | cue-reward | armies surge | music kicks in on quantized downbeat | pulse | on next beat | none |
| First contact | peak of opening | radial shockwave on contact line, camera kick | bass crunch | strong pulse | 70 ms hit-stop | only the first contact gets it |

## During battle
| Element | Mechanism | Visual | Audio | Haptic | Timing | Anti-habituation |
|---|---|---|---|---|---|---|
| Momentum bar | suspense (R1) | smoothed tug-of-war bar | adaptive layers follow it | none | continuous | smoothing window 2 s |
| Callouts | legibility (R2) | small text + icon | short sound | tick | 1.2 s on screen | per-callout cooldown 8 s, max 2 on screen |
| Comeback | peak (R8) | bar crosses <25% → >50%, army colour saturates briefly, clip flag | sting | pulse | 600 ms | once per battle |
| Last stand | tension | <3% units: slow-mo 0.5×, vignette | heartbeat | heartbeat pulse | until end | once per side per battle |
| Final blow | peak-end (R8) | 1 s slow-mo, freeze frame, orbit winner | big sting | strong pulse | 1000 ms | none |
| Director camera | awe (R10) | auto-frame highest-significance region | none | none | cuts >= 2.5 s apart | never alters sim |

## Results ceremony (~6 s, skippable)
| Beat | Mechanism | Visual | Audio | Haptic | Timing | Anti-habituation |
|---|---|---|---|---|---|---|
| Title slam | peak-end | VICTORY/DEFEAT | slam | pulse | 500 ms | none |
| Stamps | stacked variable reward | one at a time, escalating size | each stamp bigger | pulse per stamp | 450 ms each | skip-all always available |
| Gold count-up | accumulation | base → ×multipliers → total, coin shower scaled to amount | accelerating tick | tick | 1.5 s | shower scale is amount-based, never random |
| Records | competence | "Fastest win on level 12!" | chime | none | 600 ms | only when true |
| Card drop | variable free reward | face-down card flips, rarity glow, odds on hover | flip + rarity sting | pulse | 800 ms | odds and pity counter visible |
| Next goal | goal-gradient (R6) | "Next upgrade: 120 gold away" + Upgrade/Next/Share | none | none | static | none |

## Defeat
Gold first (green). Honest near-miss from real sim stats (R4), 3 s replay of the turning point, one actionable tip derived from stats, instant retry with the painted army kept, "retry with ghost" overlay. No fake near-miss.

## Upgrade tree
Endowed progress on first nodes (R5), affordable nodes pulse softly, nodes 1-2 purchases away show dotted path (R6). Purchase: 250 ms lock-in, glow travels to next nodes, sound climbs a musical scale with depth. New unit unlock: full-screen reveal, signature animation, 10-second sandbox with 200 of the unit vs dummies.

## Data schema (RON)
See `content/feedback_spec.ron`. Each entry: `id, significance, visual, audio, haptic, timing_ms, cooldown_ms, reduced_motion_alt`.
