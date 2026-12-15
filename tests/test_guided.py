# SPDX-License-Identifier: MIT OR Apache-2.0
"""Tests for tools/mft_guided.py - no board needed, replaying recordings."""

import csv
import json
import sys
from collections import Counter
from pathlib import Path

import pytest

PROJECT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(PROJECT / "tools"))
import mft_guided as g  # noqa: E402

RECORDING = PROJECT / "recordings" / "tilt-hand.csv"
LABELLED = PROJECT / "recordings" / "axes-20261211-174115.csv"


def run(tmp_path, *args):
    out = tmp_path / "rec.csv"
    rc = g.main([*args, "--replay", str(RECORDING), "--fast", "--no-wait", "--output", str(out)])
    return rc, out


def run_all(folder, *extra):
    return g.main(["all", "--replay", str(RECORDING), "--fast", "--no-wait", "--folder", str(folder), *extra])


def test_plain_format_readable():
    data = g.load_replay(RECORDING)
    assert len(data) > 800
    assert all(len(d) == 64 for _, d in data)


def test_labelled_recording_readable():
    data = g.load_replay(LABELLED)
    assert len(data) > 5000
    assert all(len(d) == 64 for _, d in data)


def test_recordings_use_known_phases():
    for f in sorted((PROJECT / "recordings").glob("*-2026*.csv")):
        if not f.read_text().startswith("time,"):  # plain recordings have no phases
            continue
        protocol = f.name.split("-")[0]
        known = {s.phase for s in g.steps_for(protocol)} | {"waiting", "countdown"}
        phases = {r["phase"] for r in csv.DictReader(f.open())}
        assert phases <= known, (f.name, phases - known)


def test_axes_phases_and_meta(tmp_path):
    rc, out = run(tmp_path, "axes", "--rounds", "1")
    assert rc == 0
    rows = list(csv.DictReader(out.open()))
    phases = Counter(r["phase"] for r in rows)
    assert set(phases) == {"rest", "front", "back", "left", "right"}
    for p in ("front", "back", "left", "right"):
        assert abs(phases[p] - g.HOLD * 30) <= 10, (p, phases[p])
    meta = json.loads(out.with_suffix(".meta.json").read_text())
    assert meta["protocol"] == "axes" and meta["kind"] == "replay"
    assert meta["check"]["technical_ok"], meta["check"]
    assert meta["valid"] is True and meta["execution_ok"] is None
    t = [float(r["time"]) for r in rows]
    assert t == sorted(t)
    for r in rows[::50]:
        s = meta["steps"][int(r["step"])]
        assert s["start"] <= float(r["time"]) <= s["end"] + 0.05


def test_labelled_output_replayable(tmp_path):
    _, out = run(tmp_path, "axes", "--rounds", "1")
    written = [d for _, d in g.load_replay(out)]
    source = [d for _, d in g.load_replay(RECORDING)]
    # The replay source loops the recording; every written report is the next one in order.
    assert len(written) > 1
    assert written == [source[i % len(source)] for i in range(len(written))]


def test_all_rejects_output(tmp_path):
    with pytest.raises(SystemExit) as e:
        run_all(tmp_path, "--output", str(tmp_path / "x.csv"))
    assert e.value.code == 2


def test_all_reports_invalid(tmp_path, monkeypatch):
    monkeypatch.setattr(g, "run_protocol", lambda name, *rest: "invalid" if name == "circle" else "valid")
    assert run_all(tmp_path) == 1


def test_ctrl_c_at_prompt(tmp_path, monkeypatch, capsys):
    def interrupted(*_args):
        raise KeyboardInterrupt

    monkeypatch.setattr(g, "run_protocol", interrupted)
    assert run_all(tmp_path) == 130
    assert "Aborted" in capsys.readouterr().out


@pytest.mark.parametrize("name", list(g.PROTOCOLS))
def test_every_protocol_runs(tmp_path, name):
    rc, out = run(tmp_path, name)
    assert rc == 0
    meta = json.loads(out.with_suffix(".meta.json").read_text())
    expected = sum(s.duration for s in g.steps_for(name))
    assert abs(meta["duration_s"] - expected) < 0.1
    assert {r["phase"] for r in csv.DictReader(out.open())} == {s["phase"] for s in meta["steps"]}
    assert meta["valid"]


def test_every_movement_waits_for_enter():
    # Every non-rest phase either starts with ENTER or directly follows a movement of the
    # same group (angles: 5° -> 10° -> 15° -> stop).
    for name in g.PROTOCOLS:
        s = g.steps_for(name)
        for i, x in enumerate(s):
            still = x.phase == "rest" or x.phase.startswith("rotation-")
            if not still and not x.enter:
                assert name == "angles" and i > 0 and s[i - 1].phase != "rest", (name, x.phase)


class FakeKeyboard:
    """Simulates ENTER after a few polls."""

    active = True

    def __init__(self, after=10):
        self.after, self.k = after, 0

    def flush(self):
        self.k = 0

    def enter(self):
        self.k += 1
        return self.k > self.after


def test_waiting_and_countdown_are_recorded(tmp_path):
    source = g.ReplaySource(RECORDING, fast=True)
    steps = g.steps_for("shock")
    out = tmp_path / "s.csv"
    res = g.record(source, steps, out, g.Display(False), FakeKeyboard(), countdown=5)
    phases = Counter(r["phase"] for r in csv.DictReader(out.open()))
    n_enter = sum(s.enter for s in steps)
    assert phases["countdown"] == pytest.approx(n_enter * 5 * 30, abs=10)
    assert phases["waiting"] > 0
    for s in res["steps"]:
        assert abs(s["reports"] - steps[s["step"]].duration * 30) <= 3
    assert res["check"]["technical_ok"], res["check"]


def test_gap_is_detected(tmp_path):
    class GapSource(g.ReplaySource):
        def read(self, timeout):
            d = super().read(timeout)
            if 10 < self.t_virt < 12:  # 2 s nothing
                return None
            return d

    source = GapSource(RECORDING, fast=True)
    res = g.record(source, g.steps_for("drift"), tmp_path / "d.csv", g.Display(False), g.Keyboard(False), countdown=0)
    assert not res["check"]["technical_ok"]
    assert any("gap" in p for p in res["check"]["problems"])


def test_all_and_skipping(tmp_path, capsys):
    assert run_all(tmp_path) == 0
    assert len(list(tmp_path.glob("*.meta.json"))) == len(g.PROTOCOLS)
    # second run: everything already successful -> nothing new
    assert run_all(tmp_path) == 0
    assert len(list(tmp_path.glob("*.meta.json"))) == len(g.PROTOCOLS)
    assert capsys.readouterr().out.count("skipped") >= len(g.PROTOCOLS)


def test_invalid_is_repeated(tmp_path):
    assert run_all(tmp_path) == 0
    mp = next(tmp_path.glob("circle-*.meta.json"))
    m = json.loads(mp.read_text())
    m.update(execution_ok=False, valid=False)
    mp.write_text(json.dumps(m))
    assert g.successful_recording(tmp_path, "circle", "replay") is None
    mp.rename(tmp_path / "circle-00000000-000000.meta.json")  # old stamp so the new run is unambiguous
    assert run_all(tmp_path) == 0
    assert g.successful_recording(tmp_path, "circle", "replay") is not None
    assert len(list(tmp_path.glob("circle-*.meta.json"))) == 2


def test_replay_does_not_count_for_board(tmp_path):
    assert run_all(tmp_path) == 0
    for name in g.PROTOCOLS:
        assert g.successful_recording(tmp_path, name, "board") is None


def test_list(tmp_path, capsys):
    assert g.main(["--list", "--folder", str(tmp_path)]) == 0
    text = capsys.readouterr().out
    for name in g.PROTOCOLS:
        assert name in text
    assert "open" in text
