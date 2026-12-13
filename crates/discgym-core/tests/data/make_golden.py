#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Writes golden.csv: reference tilt values from the Python sensor tool for the Rust tests.

Run from the project folder: python3 crates/discgym-core/tests/data/make_golden.py
"""

import csv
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


if __name__ == "__main__":
    main()
