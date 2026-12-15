#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Writes reference values for the Rust tests.

- golden.csv: tilt values from the Python sensor tool
- one_euro.csv: an independent One-Euro implementation (Casiez et al. 2012) on the stops recording

Run from the project folder: python3 crates/discgym-core/tests/data/make_golden.py
"""

import csv
import math
import sys
from pathlib import Path

PROJECT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(PROJECT / "tools" / "sensor"))
import sensor  # noqa: E402

STEP = 15  # every 15th report (~2 per second) keeps the file small


def main():
    out = Path(__file__).with_name("golden.csv")
    with open(out, "w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(["recording", "row", "a", "b", "byte4", "x_deg", "y_deg"])
        for rec in sorted((PROJECT / "recordings").glob("*-*.csv")):
            if not rec.name[0].isalpha() or not rec.read_text().startswith("time,"):
                continue
            with open(rec, newline="") as f:
                for i, r in enumerate(csv.DictReader(f)):
                    if i % STEP:
                        continue
                    data = bytes(int(r[f"b{k}"]) for k in range(int(r["length"])))
                    p = sensor.parse_report(data)
                    w.writerow(
                        [rec.name, i, p["raw"]["a"], p["raw"]["b"], p["raw"]["byte4"], p["deg"]["x"], p["deg"]["y"]]
                    )
    print(out)
    write_one_euro()


def one_euro(xs, rate=30.0, min_cutoff=1.06, beta=1.0, d_cutoff=1.0):
    def alpha(fc):
        return 1 / (1 + rate / (2 * math.pi * fc))

    out, xf, dxf = [], None, 0.0
    for x in xs:
        if xf is None:
            xf = x
        else:
            dxf += alpha(d_cutoff) * ((x - xf) * rate - dxf)
            xf += alpha(min_cutoff + beta * abs(dxf)) * (x - xf)
        out.append(xf)
    return out


def write_one_euro():
    rec = PROJECT / "recordings" / "stops-20261211-174455.csv"
    with open(rec, newline="") as f:
        ys = [
            sensor.asin_deg(sensor.int16_be(int(r["b0"]), int(r["b1"])), sensor.A_0G, sensor.A_1G)
            for r in csv.DictReader(f)
        ]
    out = Path(__file__).with_name("one_euro.csv")
    with open(out, "w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(["row", "y_deg", "one_euro"])
        for i, (y, f) in enumerate(zip(ys, one_euro(ys), strict=True)):
            w.writerow([i, f"{y:.9f}", f"{f:.9f}"])
    print(out)


if __name__ == "__main__":
    main()
