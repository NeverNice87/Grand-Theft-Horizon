#!/usr/bin/env python3
"""Compare the latest complete airport pair. Python 3, standard library only."""
import csv
import math
import sys
from pathlib import Path
from statistics import median


def rows(path):
    with path.open(newline="") as src:
        return list(csv.DictReader(src))


def find_pair(root):
    for first in sorted(root.glob("airport-*-1-vanilla-drive.csv"), reverse=True):
        prefix = first.name.removesuffix("1-vanilla-drive.csv")
        for second in sorted(root.glob(prefix + "2-level-*-drive.csv"), reverse=True):
            pair = []
            for path in (first, second):
                cameras = path.with_name(path.name.removesuffix("drive.csv") + "camera.csv")
                if not cameras.is_file():
                    break
                drive, frames = rows(path), rows(cameras)
                if not (drive and frames and all(r.get("complete") == "1" for r in drive + frames)):
                    break
                if int(drive[-1]["run_ms"]) < 20700:
                    break
                pair.append((drive, frames))
            if len(pair) == 2:
                return prefix.rstrip("-"), pair
    sys.exit("No complete airport pair in " + str(root))


def delta(a, b):
    return (b - a + 180) % 360 - 180


def residual(series, key, time, scale):
    # Deviation from the line joining the two neighbours. Respect irregular
    # intervals and angle wrapping. This is a motion proxy, not a pixel measurement.
    points = [(int(r[time]) * scale, float(r[key])) for r in series if r[key]]
    errors = []
    for (a, x), (b, y), (c, z) in zip(points, points[1:], points[2:]):
        if 0.001 <= b - a <= 0.10 and 0.001 <= c - b <= 0.10:
            errors.append(abs(delta(x, y) - delta(x, z) * (b - a) / (c - a)))
    if not errors:
        return "n/a"
    return f"{sorted(errors)[math.ceil(len(errors) * 0.95) - 1]:.4f}°"


def turn(seq):
    return [r for r in seq if 9500 <= int(r["run_ms"]) < 17000]


def summary(drive, frames):
    d, f = turn(drive), turn(frames)
    if not d or not f:
        sys.exit("Missing full-lock segment")
    yaw = [float(r["car_yaw_deg"]) for r in d if r["car_yaw_deg"]]
    rotations = sum(delta(a, b) for a, b in zip(yaw, yaw[1:])) / 360
    print(f"Level {d[0]['level']} | {median(float(r['kmh']) for r in d):.1f} km/h median "
          f"| {rotations:+.2f} net turns | {len(f)} frames "
          f"| peak hold {max(float(r['hold']) for r in f):.3f}")
    for key in ("native_deg", "output_deg", "aim_deg", "roll_deg"):
        print(f"  {key:16} {residual(f, key, 'wall_us', 1e-6)}")
    print(f"  {'game_angle_deg':16} {residual(d, 'game_angle_deg', 'wall_ms', 1e-3)}")
    if len(yaw) < 2 or abs(rotations) < 1:
        print("  Less than one net turn measured. Check the drive before inferring stabilization.")


if __name__ == "__main__":
    default = Path.home() / ".local/share/PengVIn/mods/.pengvin/data/grand-theft-horizon"
    label, pair = find_pair(Path(sys.argv[1]) if len(sys.argv) > 1 else default)
    print(label)
    if any(r["written"] != "0" or r["vanilla"] != "1" for r in pair[0][1]):
        sys.exit("Unexpected correction in Vanilla data")
    print("Full lock, 9.5–17.0 s. 95th percentile of local angular deviations.")
    for run in pair:
        summary(*run)
