# Design ethics

SHAPEFRONT uses what is known about reward, anticipation and competence to make play *feel* great and to make sharing *genuinely* rewarding. It never uses those mechanisms to extract money, punish absence or deceive.

## Hard rules
1. **No paid randomness.** No loot boxes, gacha, paid packs or paid "mystery" items. Paid cosmetics (if any) are direct purchase and fully shown before buying.
2. **Random drops are free and earned** (from battles), with **odds visible** on every drop and a visible pity counter.
3. **No fake scarcity, no fake timers.** Every countdown corresponds to a real event.
4. **No punishing streaks.** Nothing is ever taken away for absence. The rest bonus accumulates while away, is capped, and is never lost.
5. **No rigged outcomes.** The simulation is deterministic. The director controls camera, music and pacing only, never results. No hidden dynamic difficulty. Assists are player-chosen and visible.
6. **No fake near-misses.** After a loss we show the real margin from the simulation.
7. **Natural session-end.** After a defeat or a long session the game offers a winnable short skirmish or a rest banner, and never a "one more" pressure prompt.
8. **Nothing is revoked.** Referral and collection rewards, once earned, stay earned.
9. **Never wipe a painted army** without an undo or snapshot.
10. **Telemetry is opt-in**, local-first, and uploaded only with consent.

## Why (business and regulatory)
Paid random items are treated as gambling in some EU jurisdictions and drive higher age ratings. Status and details must be verified: see `docs/design/compliance.md` (unverified claims are flagged there). Staying clear keeps the game sellable everywhere, and "no loot boxes" is a marketing line.

## PR checklist
Every PR touching rewards, monetization or social features must tick the ethics checklist in `.github/pull_request_template.md`.
