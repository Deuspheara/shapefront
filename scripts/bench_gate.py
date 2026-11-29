#!/usr/bin/env python3
"""Fail if any criterion benchmark is slower than its saved baseline by more than a threshold.

Usage: bench_gate.py [--baseline base] [--threshold 0.10]
Run after `cargo bench -- --save-baseline base` (on base) and `cargo bench -- --baseline base`
(on head); criterion then holds `<baseline>/estimates.json` and `new/estimates.json` per bench.
Compares medians.
"""
import argparse, json, pathlib, sys

ap = argparse.ArgumentParser()
ap.add_argument("--baseline", default="base")
ap.add_argument("--threshold", type=float, default=0.10)
ap.add_argument("--dir", default="target/criterion")
a = ap.parse_args()

root = pathlib.Path(a.dir)
rows, failed = [], False
for base in sorted(root.glob(f"**/{a.baseline}/estimates.json")):
    bench = base.parent.parent
    new = bench / "new" / "estimates.json"
    if not new.exists():
        continue
    b = json.loads(base.read_text())["median"]["point_estimate"]
    n = json.loads(new.read_text())["median"]["point_estimate"]
    delta = (n - b) / b
    bad = delta > a.threshold
    failed |= bad
    rows.append((str(bench.relative_to(root)), b / 1e6, n / 1e6, delta * 100, bad))

if not rows:
    print("no benchmarks compared (missing baseline?)")
    sys.exit(1)
print(f"{'bench':32} {'base ms':>10} {'new ms':>10} {'delta':>8}")
for name, b, n, d, bad in rows:
    print(f"{name:32} {b:10.3f} {n:10.3f} {d:+7.1f}%{'  REGRESSION' if bad else ''}")
if failed:
    print(f"FAIL: regression over {a.threshold:.0%}")
    sys.exit(1)
print("OK")
