# SPDX-License-Identifier: MIT OR Apache-2.0
"""The Rust golden values are current: make_golden.py, run on a copy, gives the same files.

If this fails, the Python reference (tools/sensor/sensor.py, make_golden.py) or a recording
changed without `make golden`. Regenerate and commit the files.
"""

import shutil
import subprocess
import sys
from pathlib import Path

PROJECT = Path(__file__).resolve().parent.parent
DATA = Path("crates") / "discgym-core" / "tests" / "data"


def test_golden_values_are_current(tmp_path):
    (tmp_path / DATA).mkdir(parents=True)
    shutil.copy2(PROJECT / DATA / "make_golden.py", tmp_path / DATA)
    (tmp_path / "tools" / "sensor").mkdir(parents=True)
    shutil.copy2(PROJECT / "tools" / "sensor" / "sensor.py", tmp_path / "tools" / "sensor")
    (tmp_path / "recordings").symlink_to(PROJECT / "recordings", target_is_directory=True)

    subprocess.run([sys.executable, "-I", str(tmp_path / DATA / "make_golden.py")], check=True, capture_output=True)

    for name in ("golden.csv", "one_euro.csv"):
        fresh = (tmp_path / DATA / name).read_bytes()
        committed = (PROJECT / DATA / name).read_bytes()
        assert fresh == committed, f"{DATA / name} is out of date: run `make golden` and commit it"
