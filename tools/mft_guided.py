#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""mft_guided - guided recording with the MFT Challenge Disc (USB 17b5:0010).

Shows step by step what to do and writes every raw report, labelled with its
phase, to a CSV under recordings/. Next to it goes a .meta.json with protocol,
orientation, timing of every step and the check result.
Standard library only; read-only, never sends anything to the board.

Always tilt the board BY HAND, never stand on it.

Pace: before every movement the script waits for ENTER (board lies still, hands
free, read the instruction calmly). Then a 5 s countdown, then the phase is
recorded. Rest phases afterwards continue automatically.

    python3 tools/mft_guided.py --list         # protocols and their status
    python3 tools/mft_guided.py axes           # one protocol
    python3 tools/mft_guided.py all            # all; already successful ones are skipped
    python3 tools/mft_guided.py all --redo     # all, including successful ones

"Successful" = technical check passed (rate, no gaps, enough data per step) AND
confirmed at the end that everything was done as shown.

Without a board (testing, demo): --replay recordings/tilt-hand.csv [--fast]
"""

from __future__ import annotations

import argparse
import csv
import datetime as dt
import json
import os
import select
import sys
import time
from pathlib import Path
from typing import NamedTuple

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parent
sys.path.insert(0, str(HERE))
from mft_probe import hidraw_nodes  # noqa: E402

N_BYTES = 64
NOMINAL_HZ = 30

# --------------------------------------------------------------------------- protocols


class Step(NamedTuple):
    phase: str  # label in the CSV
    duration: float  # seconds recorded
    text: str  # instruction
    enter: bool = False  # wait for ENTER first (a movement starts)


REST = "Leave the board LEVEL, do NOT touch it"
BACK = "Back to LEVEL, then let go"
LAY_DOWN = "Lay the board down flat, let go"
HOLD = 7
DIRECTIONS = [
    ("front", "to the FRONT (away from you)"),
    ("back", "to the BACK (towards you)"),
    ("left", "to the LEFT"),
    ("right", "to the RIGHT"),
]


def p_axes(rounds):
    s = [Step("rest", 6, REST)]
    for _ in range(rounds):
        for key, text in DIRECTIONS:
            s += [
                Step(key, HOLD, f"Slowly tilt by hand {text}, about half as far as possible, and HOLD", True),
                Step("rest", 5, BACK),
            ]
    return s


def p_stops(rounds):
    s = [Step("rest", 6, REST)]
    for _ in range(rounds):
        for key, text in DIRECTIONS:
            s += [
                Step(f"{key}-stop", HOLD, f"Tilt by hand {text} until the rim touches the floor, and HOLD", True),
                Step("rest", 5, BACK),
            ]
    return s


def p_angles(rounds):
    s = [Step("rest", 6, REST + " - put a phone with a spirit-level app in the middle of the board")]
    for _ in range(rounds):
        for key, text in (("front", "to the FRONT"), ("right", "to the RIGHT")):
            for k, deg in enumerate((5, 10, 15)):
                s.append(
                    Step(
                        f"{key}-{deg:02d}deg",
                        8,
                        f"Tilt {text} until the phone shows {deg}°, and HOLD"
                        + ("" if k else " (continues without ENTER: 10°, 15°, stop)"),
                        enter=(k == 0),
                    )
                )
            s.append(Step(f"{key}-stop", 8, f"Tilt {text} to the stop - read the angle on the phone and REMEMBER it"))
            s.append(Step("rest", 5, BACK))
    return s


def p_circle(rounds):
    s = [Step("rest", 5, REST)]
    for _ in range(rounds):
        s += [
            Step("circle-cw", 12, "Slowly tilt in a circle CLOCKWISE (seen from above), about 4 s per turn", True),
            Step("rest", 5, BACK),
            Step("circle-ccw", 12, "Slowly tilt in a circle COUNTER-CLOCKWISE, about 4 s per turn", True),
            Step("rest", 5, BACK),
        ]
    return s


def p_upright(rounds):
    s = [Step("rest", 5, REST)]
    for _ in range(rounds):
        for key, text in (("front", "FRONT"), ("back", "BACK"), ("left", "LEFT"), ("right", "RIGHT")):
            s += [
                Step(
                    f"upright-{key}-down",
                    8,
                    f"Hold the board VERTICALLY in your hands, {text} edge DOWN, keep still",
                    True,
                ),
                Step("rest", 5, LAY_DOWN),
            ]
        s += [
            Step("upside-down", 8, "Hold the board flat UPSIDE DOWN (top side facing down), keep still", True),
            Step("rest", 5, LAY_DOWN),
        ]
    return s


def p_rotate(rounds):
    s = [Step("rotation-000", 10, REST)]
    for _ in range(rounds):
        for deg in (90, 180, 270, 360):
            s += [
                Step(
                    "rotating",
                    6,
                    f"Turn the board flat on the floor by 90° clockwise (total {deg}°), then let go",
                    True,
                ),
                Step(f"rotation-{deg % 360:03d}", 10, REST),
            ]
    return s


def p_shock(rounds):
    s = [Step("rest", 5, REST)]
    for _ in range(rounds):
        s += [
            Step("tap", 6, "Leave the board flat, tap the rim LIGHTLY from the side 3x with a finger", True),
            Step("rest", 5, REST),
            Step(
                "slide",
                6,
                "Hold the board flat and slide it HORIZONTALLY back and forth over the floor (no tilting)",
                True,
            ),
            Step("rest", 5, REST),
        ]
    return s


def p_drift(rounds):
    return [Step("rest", 60 * rounds, REST + " (do not bump table/floor)")]


# Order = order for "all"
PROTOCOLS = {
    "axes": (p_axes, 2, "front, back, left, right, hold half tilted"),
    "stops": (p_stops, 1, "each direction to the stop (rim on the floor)"),
    "angles": (p_angles, 1, "5°, 10°, 15°, stop to the front and right (phone spirit level)"),
    "circle": (p_circle, 1, "slow circles, both directions"),
    "upright": (p_upright, 1, "board vertical on each edge, upside down (gravity reference)"),
    "rotate": (p_rotate, 1, "flat, turned by 90° each (sensor zero vs. floor tilt)"),
    "shock": (p_shock, 1, "tap and slide (does the sensor react to acceleration?)"),
    "drift": (p_drift, 1, "60 s rest (noise, zero-point drift)"),
}


def steps_for(name, rounds=None):
    fn, default_rounds, _ = PROTOCOLS[name]
    return fn(rounds or default_rounds)


# --------------------------------------------------------------------------- sources


class HidrawSource:
    kind = "board"

    def __init__(self, dev: Path):
        self.name = str(dev)
        self.fd = os.open(dev, os.O_RDONLY | os.O_NONBLOCK)
        self.t0 = time.monotonic()

    def now(self) -> float:
        return time.monotonic() - self.t0

    def read(self, timeout: float) -> bytes | None:
        r, _, _ = select.select([self.fd], [], [], timeout)
        return os.read(self.fd, N_BYTES) if r else None

    def drain(self):
        """Discard buffered (stale) reports, see docs/protocol.md."""
        while self.read(0) is not None:
            pass

    def close(self):
        os.close(self.fd)


def load_replay(path: Path) -> list[tuple[float, bytes]]:
    """Reads both CSV formats: plain (time,length,b0..) and labelled (header row, columns b0..b63)."""
    rows = []
    with open(path, newline="") as fh:
        header = None
        for r in csv.reader(fh):
            if not r:
                continue
            if header is None and not r[0].replace(".", "", 1).isdigit():
                header = r
                continue
            if header:
                d = dict(zip(header, r, strict=False))
                n = int(d["length"])
                rows.append((float(d["time"]), bytes(int(d[f"b{k}"]) for k in range(n))))
            else:
                n = int(r[1])
                rows.append((float(r[0]), bytes(int(x) for x in r[2 : 2 + n])))
    if not rows:
        raise SystemExit(f"{path}: no data")
    return rows


class ReplaySource:
    """Plays back a recording (looped). fast=True: virtual time, no waiting."""

    kind = "replay"

    def __init__(self, path: Path, fast: bool):
        self.name = f"replay:{path}"
        self.data = load_replay(path)
        self.duration = self.data[-1][0] - self.data[0][0] + 1 / NOMINAL_HZ
        self.fast = fast
        self.i, self.loop = 0, 0
        self.t_virt = 0.0
        self.t0 = time.monotonic()

    def _next_time(self) -> float:
        return self.data[self.i][0] - self.data[0][0] + self.loop * self.duration

    def now(self) -> float:
        return self.t_virt if self.fast else time.monotonic() - self.t0

    def read(self, timeout: float) -> bytes | None:
        t = self._next_time()
        if self.fast:
            self.t_virt = max(self.t_virt, t)
        else:
            wait = t - self.now()
            if wait > timeout:
                time.sleep(timeout)
                return None
            if wait > 0:
                time.sleep(wait)
        d = self.data[self.i][1]
        self.i += 1
        if self.i >= len(self.data):
            self.i, self.loop = 0, self.loop + 1
        return d

    def drain(self):
        pass

    def close(self):
        pass


# --------------------------------------------------------------------------- user interaction


class Keyboard:
    """Non-blocking ENTER check. active=False: never wait (tests, --no-wait)."""

    def __init__(self, active: bool):
        self.active = active

    def flush(self):
        while self.active and select.select([sys.stdin], [], [], 0)[0]:
            if not sys.stdin.readline():
                break

    def enter(self) -> bool:
        if not self.active:
            return True
        if select.select([sys.stdin], [], [], 0)[0]:
            sys.stdin.readline()
            return True
        return False


class Display:
    def __init__(self, tty: bool, countdown: float = 5):
        self.tty = tty
        self.countdown = countdown

    def clear(self, beep=False):
        if self.tty:
            sys.stdout.write(("\a" if beep else "") + "\033[2J\033[H")

    def waiting(self, i, n, s: Step):
        self.clear()
        if self.tty:
            print(f"Step {i + 1}/{n}   PREVIEW   [{s.phase}]   {s.duration:g} s\n")
            print("  ***  DO NOTHING YET - leave the board still  ***\n")
            print(f"  Coming up:  {s.text}\n")
            print(f"  1. Read.  2. Press ENTER.  3. Wait {self.countdown:g} s.")
            print("  4. Only act at the BEEP - and hold until the next BEEP.\n")
        sys.stdout.flush()

    def countdown_screen(self, s: Step):
        self.clear()
        if self.tty:
            print(f"GET READY   [{s.phase}]   -   DO NOT MOVE YET, wait for the BEEP\n")
            print(f"  Coming up:  {s.text}\n")
        sys.stdout.flush()

    def step(self, i, n, s: Step):
        self.clear(beep=True)
        if self.tty:
            # Deliberately NO preview of the next step: it tempted users to do it too
            # early. The beep is the signal to change.
            print(f"Step {i + 1}/{n}   NOW   [{s.phase}]   {s.duration:g} s\n")
            print(f"  >>>  {s.text}  <<<\n")
            print("  Stay like this until the next BEEP.\n")
        else:
            print(f"Step {i + 1}/{n} [{s.phase}] {s.duration:g} s: {s.text}")
        sys.stdout.flush()

    def status(self, label, remaining, n, last):
        if not self.tty:
            return
        raw = " ".join(f"{x:3d}" for x in last[:8]) if last else "-"
        clock = (
            "waiting for ENTER"
            if remaining is None
            else f"{label} {remaining:4.1f} s  {'█' * int(remaining + 0.999):<10}"
        )
        sys.stdout.write(f"\r  {clock}  reports {n:5d}  bytes 0-7: {raw}\033[K")
        sys.stdout.flush()


# --------------------------------------------------------------------------- recording


def record(source, steps, path: Path, display: Display, keyboard: Keyboard, countdown: float):
    """Records one protocol. Returns a dict with timing, counters and the check."""
    path.parent.mkdir(parents=True, exist_ok=True)
    counts = [0] * len(steps)
    timing = []
    st = {"n": 0, "last": None, "t_last": None, "gap": 0.0}
    source.drain()
    with open(path, "w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(["time", "step", "phase", "length"] + [f"b{k}" for k in range(N_BYTES)])
        t_start = source.now()

        def t():
            return source.now() - t_start

        def collect(i, phase, until=None, on_enter=False, count=False, label="left"):
            while True:
                if until is not None and t() >= until:
                    return
                if on_enter and keyboard.enter():
                    return
                d = source.read(0.05)
                if d is not None:
                    tz = t()
                    w.writerow([f"{tz:.4f}", i, phase, len(d)] + list(d) + [""] * (N_BYTES - len(d)))
                    if st["t_last"] is not None:
                        st["gap"] = max(st["gap"], tz - st["t_last"])
                    st["t_last"], st["n"], st["last"] = tz, st["n"] + 1, d
                    if count:
                        counts[i] += 1
                display.status(label, None if until is None else max(0.0, until - t()), st["n"], st["last"])

        end = 0.0
        for i, s in enumerate(steps):
            if s.enter and keyboard.active:
                display.waiting(i, len(steps), s)
                keyboard.flush()
                collect(i, "waiting", on_enter=True)
                display.countdown_screen(s)
                collect(i, "countdown", until=t() + countdown, label="start in")
                begin = t()
            else:
                begin = end  # fixed schedule so that nothing accumulates
            display.step(i, len(steps), s)
            collect(i, s.phase, until=begin + s.duration, count=True)
            end = begin + s.duration
            timing.append(
                {
                    "step": i,
                    "phase": s.phase,
                    "instruction": s.text,
                    "start": round(begin, 4),
                    "end": round(end, 4),
                    "reports": counts[i],
                }
            )
        total = t()

    problems = []
    rate = st["n"] / total if total else 0.0
    if st["n"] == 0:
        problems.append("no data received")
    elif not 25 <= rate <= 35:
        problems.append(f"rate {rate:.1f} Hz instead of ~{NOMINAL_HZ} Hz")
    if st["gap"] > 0.25:
        problems.append(f"gap of {st['gap']:.2f} s")
    for i, s in enumerate(steps):
        expected = 0.7 * s.duration * NOMINAL_HZ
        if counts[i] < expected:
            problems.append(f"step {i + 1} [{s.phase}]: only {counts[i]} reports (min. {expected:.0f})")
    return {
        "steps": timing,
        "reports": st["n"],
        "duration_s": round(total, 2),
        "rate_hz": round(rate, 1),
        "max_gap_s": round(st["gap"], 3),
        "check": {"technical_ok": not problems, "problems": problems},
    }


def write_meta(path: Path, meta: dict):
    mp = path.with_suffix(".meta.json")
    mp.write_text(json.dumps(meta, indent=2, ensure_ascii=False) + "\n")
    # Started with sudo: hand the files to the calling user instead of root.
    if os.geteuid() == 0 and os.environ.get("SUDO_UID"):
        uid = int(os.environ["SUDO_UID"])
        gid = int(os.environ.get("SUDO_GID", uid))
        for p in (path, mp, path.parent):
            if p.exists():
                os.chown(p, uid, gid)


def successful_recording(folder: Path, name: str, kind: str) -> Path | None:
    """Newest valid recording of this protocol (same kind: board/replay) or None."""
    for mp in sorted(folder.glob(f"{name}-*.meta.json"), reverse=True):
        try:
            m = json.loads(mp.read_text())
        except (OSError, ValueError):
            continue
        if m.get("protocol") == name and m.get("kind") == kind and m.get("valid"):
            return mp
    return None


def ask(text: str, lower: bool = True) -> str:
    try:
        answer = input(text).strip()
        return answer.lower() if lower else answer
    except EOFError:
        return ""


def run_protocol(name, source, folder: Path, output: Path | None, a, display, keyboard) -> str:
    """Record one protocol. Returns 'valid', 'invalid' or 'aborted'."""
    steps = steps_for(name, a.rounds)
    stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
    path = output or folder / f"{name}-{stamp}.csv"
    meta = {
        "protocol": name,
        "front": a.front,
        "source": source.name,
        "kind": source.kind,
        "started": dt.datetime.now().isoformat(timespec="seconds"),
        "remark": "board tilted by hand, no load",
    }
    try:
        meta.update(record(source, steps, path, display, keyboard, a.countdown))
    except KeyboardInterrupt:
        meta.update(aborted=True, valid=False)
        write_meta(path, meta)
        print(f"\nAborted - {path.name} is incomplete and does not count.")
        return "aborted"

    display.clear(beep=True)
    ck = meta["check"]
    print(f"Done '{name}': {meta['reports']} reports in {meta['duration_s']:.1f} s ≈ {meta['rate_hz']} Hz → {path}")
    print("  Technical check: " + ("OK" if ck["technical_ok"] else "NOT OK"))
    for p in ck["problems"]:
        print(f"    - {p}")

    meta["execution_ok"] = None
    if keyboard.active:
        keyboard.flush()
        answer = ask("  Did everything go as shown? [y/n] ")
        meta["execution_ok"] = answer.startswith("y")
        note = ask("  Note (e.g. angles read, anything unusual; ENTER = none): ", lower=False)
        if note:
            meta["note"] = note
    meta["valid"] = ck["technical_ok"] and meta["execution_ok"] is not False
    write_meta(path, meta)
    print("  → " + ("counts as SUCCESSFUL" if meta["valid"] else "does NOT count ('all' will repeat it)"))
    return "valid" if meta["valid"] else "invalid"


def list_protocols(folder: Path):
    for name, (fn, rounds, desc) in PROTOCOLS.items():
        s = fn(rounds)
        ok = successful_recording(folder, name, "board")
        status = f"done ({ok.name.removesuffix('.meta.json')})" if ok else "open"
        print(f"{name:9} {sum(x.duration for x in s):4.0f} s  {desc:62}  {status}")


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("protocol", nargs="?", choices=[*PROTOCOLS, "all"], help="which recording")
    ap.add_argument("--list", action="store_true", help="show protocols and their status")
    ap.add_argument("--redo", action="store_true", help="with 'all': repeat successful ones too")
    ap.add_argument("--rounds", type=int, help="repetitions (default per protocol)")
    ap.add_argument("--countdown", type=float, default=5, help="countdown after ENTER in s (default %(default)s)")
    ap.add_argument("--front", default="towards the USB cable", help="where 'front' is, default: %(default)s")
    ap.add_argument("--folder", default=str(PROJECT / "recordings"), help="target folder (default: recordings/)")
    ap.add_argument("--output", help="CSV path (single protocol only)")
    ap.add_argument("--replay", help="play back a recording instead of reading the board (test without board)")
    ap.add_argument("--fast", action="store_true", help="with --replay: do not wait in real time")
    ap.add_argument("--no-wait", action="store_true", help="never wait for ENTER, ask nothing")
    a = ap.parse_args(argv)
    if a.output and a.protocol == "all":
        ap.error("--output works with a single protocol only; 'all' names its files itself (see --folder)")
    folder = Path(a.folder)

    if a.list or not a.protocol:
        list_protocols(folder)
        if not a.protocol:
            print("\nUsage e.g.: python3 tools/mft_guided.py all")
        return 0

    if a.replay:
        source = ReplaySource(Path(a.replay), a.fast)
    else:
        nodes = list(hidraw_nodes())
        if not nodes:
            print("Board not found (no hidraw node for 17b5:0010).")
            return 1
        dev = Path("/dev") / nodes[0].name
        try:
            source = HidrawSource(dev)
        except PermissionError:
            print(
                f"{dev} not readable - install the udev rule (see 70-mft-challenge-disc.rules) "
                "or run tools/sensor/grant-access.sh."
            )
            return 1

    interactive = sys.stdin.isatty() and sys.stdout.isatty() and not a.no_wait and not a.fast
    display = Display(interactive, a.countdown)
    keyboard = Keyboard(interactive)

    print("Tilt the board by HAND, never stand on it.")
    print(f"Lay the board flat so that 'front' = {a.front} points AWAY from you.  Source: {source.name}")

    try:
        if a.protocol != "all":
            status = run_protocol(
                a.protocol, source, folder, Path(a.output) if a.output else None, a, display, keyboard
            )
            return {"valid": 0, "invalid": 1, "aborted": 130}[status]

        results = {}
        names = list(PROTOCOLS)
        for k, name in enumerate(names):
            old = None if a.redo else successful_recording(folder, name, source.kind)
            if old:
                results[name] = f"skipped (already successful: {old.name.removesuffix('.meta.json')})"
                print(f"[{k + 1}/{len(names)}] {name}: {results[name]}")
                continue
            if interactive:
                display.clear()
                s = steps_for(name, a.rounds)
                print(f"Test {k + 1}/{len(names)}: {name.upper()}  -  {PROTOCOLS[name][2]}")
                print(f"  {len(s)} steps, {sum(x.duration for x in s):.0f} s recording plus your pauses\n")
                answer = ask("  ENTER = go,  s = skip,  q = quit: ")
                if answer == "q":
                    results[name] = "not done (quit)"
                    break
                if answer == "s":
                    results[name] = "skipped (by you)"
                    continue
            status = run_protocol(name, source, folder, None, a, display, keyboard)
            results[name] = status
            if status == "aborted":
                break
            if interactive:
                ask("  Continue with ENTER … ")
        print("\nSummary:")
        for name in names:
            print(f"  {name:9} {results.get(name, 'not done')}")
        if "aborted" in results.values():
            return 130
        return 1 if "invalid" in results.values() else 0
    except KeyboardInterrupt:  # Ctrl+C at a prompt; during a recording run_protocol handles it
        print("\nAborted.")
        return 130
    finally:
        source.close()


if __name__ == "__main__":
    sys.exit(main())
