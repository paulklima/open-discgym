#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Filter study: compares smoothing filters for the live tilt signal on the recordings.

Analysis script (numpy, scipy, matplotlib). Run from the project folder:

    python3 tools/analysis/filter_study.py            # table on stdout
    python3 tools/analysis/filter_study.py --plot docs/img/filter-study.png

Method (docs/architecture.md, "Comparing filters"):
- Every candidate is tuned to the SAME noise at rest as the reference EMA 1/4
  (matched noise), then compared on what that smoothing costs:
  delay and tracking error during hand movements, step response, shocks, and
  how much of the 3-12 Hz wobble band it removes.
- All filters are causal (usable live). Signals are in degrees.
"""

import argparse
import csv
import math
import sys
from pathlib import Path

import numpy as np
from scipy import optimize, signal

PROJECT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(PROJECT / "tools" / "sensor"))
import sensor  # noqa: E402

FS = 30.0  # report rate in Hz
REC = PROJECT / "recordings"


# --- data -------------------------------------------------------------------


def load(name):
    """Recording -> (phases, x_deg, y_deg) as numpy arrays."""
    phases, xs, ys = [], [], []
    with open(REC / name, newline="") as fh:
        for r in csv.DictReader(fh):
            p = sensor.parse_report(bytes(int(r[f"b{k}"]) for k in range(int(r["length"]))))
            phases.append(r["phase"])
            xs.append(-sensor.asin_deg(p["raw"]["b"], sensor.B_0G, sensor.B_1G))
            ys.append(sensor.asin_deg(p["raw"]["a"], sensor.A_0G, sensor.A_1G))
    return np.array(phases), np.array(xs), np.array(ys)


# --- filters (causal, one axis) ----------------------------------------------


def ema(x, alpha):
    return signal.lfilter([alpha], [1, alpha - 1], x, zi=[x[0] * (1 - alpha)])[0]


def butter(x, fc, order=2):
    b, a = signal.butter(order, fc, fs=FS)
    return signal.lfilter(b, a, x, zi=signal.lfilter_zi(b, a) * x[0])[0]


def one_euro(x, min_cutoff, beta, d_cutoff=1.0):
    """One-Euro filter (Casiez et al. 2012): cutoff rises with speed."""

    def a(fc):
        tau = 1 / (2 * math.pi * fc)
        return 1 / (1 + tau * FS)

    out = np.empty_like(x)
    xf, dxf = x[0], 0.0
    for i, v in enumerate(x):
        dxf += a(d_cutoff) * ((v - xf) * FS - dxf) if i else 0.0
        xf += a(min_cutoff + beta * abs(dxf)) * (v - xf)
        out[i] = xf
    return out


def kalman_cv(x, q, r=0.04**2):
    """Kalman filter with a constant-velocity model; q = white-acceleration intensity."""
    dt = 1 / FS
    F = np.array([[1, dt], [0, 1]])
    Q = q * np.array([[dt**3 / 3, dt**2 / 2], [dt**2 / 2, dt]])
    s, P = np.array([x[0], 0.0]), np.eye(2)
    out = np.empty_like(x)
    for i, z in enumerate(x):
        s, P = F @ s, F @ P @ F.T + Q
        k = P[:, 0] / (P[0, 0] + r)
        s = s + k * (z - s[0])
        P = P - np.outer(k, P[0])
        out[i] = s[0]
    return out


def median_causal(x, n):
    """Median of the last n reports (causal; delays by (n - 1) / 2 reports)."""
    padded = np.concatenate([np.full(n - 1, x[0]), x])
    return np.median(np.lib.stride_tricks.sliding_window_view(padded, n), axis=1)


# --- metrics -----------------------------------------------------------------


def reference(x):
    """Zero-phase low-pass (Butterworth 2nd, 4 Hz, forward-backward): the movement without noise and delay."""
    b, a = signal.butter(2, 4.0, fs=FS)
    return signal.filtfilt(b, a, x)


def delay_ms(out, ref):
    """Time shift d (0-400 ms) that best aligns out(t) with ref(t - d)."""
    t = np.arange(len(ref))

    def cost(d):
        shifted = np.interp(t - d, t, ref)
        return np.mean((out[20:] - shifted[20:]) ** 2)

    r = optimize.minimize_scalar(cost, bounds=(0, 12), method="bounded")
    return r.x / FS * 1000


def shock_events(x):
    """Start indices of short spikes (at most 3 reports above 1.5 deg from the local median)."""
    dev = np.abs(x - signal.medfilt(x, 31)) > 1.5
    events, i = [], 0
    while i < len(dev):
        if dev[i]:
            j = i
            while j < len(dev) and dev[j]:
                j += 1
            if j - i <= 3:
                events.append(i)
            i = j
        else:
            i += 1
    return events


def step_response(f):
    """Synthetic 10 deg step without noise: rise time 10-90 % in ms and overshoot in %."""
    x = np.concatenate([np.zeros(30), np.full(90, 10.0)])
    y = f(x)[30:]
    t10 = np.argmax(y >= 1.0)
    t90 = np.argmax(y >= 9.0)
    return (t90 - t10) / FS * 1000, max(0.0, (y.max() - 10) / 10 * 100)


def gain_at(f, hz, amplitude=0.3):
    """Amplitude response for a small sine (0.3 deg, typical wobble size; non-linear filters depend on it)."""
    t = np.arange(int(FS * 20)) / FS
    x = amplitude * np.sin(2 * math.pi * hz * t)
    k = int(FS * 10)
    return np.std(f(x)[k:]) / np.std(x[k:])


class Data:
    def __init__(self):
        p, x, y = load("drift-20261211-175557.csv")
        self.rest = [x, y]
        moving = []
        for name, phases in (
            ("axes-20261211-174115.csv", ("front", "back", "left", "right", "waiting", "countdown")),
            ("circle-20261211-174734.csv", ("circle-cw", "circle-ccw", "waiting", "countdown")),
            ("stops-20261211-174455.csv", ("front-stop", "back-stop", "left-stop", "right-stop", "waiting")),
        ):
            p, x, y = load(name)
            m = np.isin(p, phases)
            moving += [x[m], y[m]]
        self.moving = moving
        p, x, y = load("shock-20261211-175451.csv")
        self.shock = [(s, shock_events(s)) for s in (x, y)]

    def noise(self, f):
        return np.mean([np.std(f(s)[60:]) for s in self.rest])

    def evaluate(self, f):
        refs = [reference(s) for s in self.moving]
        outs = [f(s) for s in self.moving]
        lag = np.mean([delay_ms(o, r) for o, r in zip(outs, refs, strict=True)])
        err = np.sqrt(np.mean(np.concatenate([(o - r)[20:] ** 2 for o, r in zip(outs, refs, strict=True)])))
        peaks = []
        for s, events in self.shock:
            dev = np.abs(f(s) - signal.medfilt(s, 31))
            peaks += [dev[e : e + 10].max() for e in events]
        rise, over = step_response(f)
        return {
            "noise": self.noise(f),
            "lag_ms": lag,
            "track_rms": err,
            "rise_ms": rise,
            "overshoot": over,
            "shock": float(np.mean(peaks)),
            "g3": gain_at(f, 3),
            "g6": gain_at(f, 6),
            "g9": gain_at(f, 9),
        }


def match(data, family, target, lo, hi):
    """Tunes the single parameter of family so that the rest noise equals target."""
    return optimize.brentq(lambda p: data.noise(family(p)) - target, lo, hi, xtol=1e-4)


def candidates(data):
    target = data.noise(lambda s: ema(s, 0.25))
    best_beta = None
    out = [("raw (no filter)", lambda s: s), ("EMA 1/4 (reference)", lambda s: ema(s, 0.25))]
    fc = match(data, lambda c: lambda s: butter(s, c), target, 0.3, 14.0)
    out.append((f"Butterworth 2nd, {fc:.1f} Hz", lambda s, c=fc: butter(s, c)))
    # One-Euro: for each beta, min_cutoff matched to the noise; keep the beta with the least tracking error
    for beta in (0.0, 0.01, 0.03, 0.1, 0.3, 1.0, 3.0, 10.0):
        try:
            mc = match(data, lambda m, b=beta: lambda sig, m=m, b=b: one_euro(sig, m, b), target, 0.05, 14.0)
        except ValueError:  # beta so large that even the lowest cutoff is too noisy at rest
            continue
        f = lambda s, m=mc, b=beta: one_euro(s, m, b)  # noqa: E731
        e = np.sqrt(np.mean(np.concatenate([(f(s) - reference(s))[20:] ** 2 for s in data.moving])))
        if best_beta is None or e < best_beta[0]:
            best_beta = (e, beta, mc)
    _, beta, mc = best_beta
    out.append((f"One-Euro, min {mc:.2f} Hz, beta {beta:g}", lambda s, m=mc, b=beta: one_euro(s, m, b)))
    q = match(data, lambda q: lambda s: kalman_cv(s, q), target, 1e-4, 1e5)
    out.append((f"Kalman CV, q {q:.3g}", lambda s, q=q: kalman_cv(s, q)))
    out.append(("median-3 + EMA 1/4", lambda s: ema(median_causal(s, 3), 0.25)))
    for n in (3, 5):
        out.append((f"median-{n} + One-Euro", lambda s, m=mc, b=beta, n=n: one_euro(median_causal(s, n), m, b)))
    return target, out


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--plot", help="write a PNG chart to this path")
    args = ap.parse_args()
    data = Data()
    target, cands = candidates(data)
    rows = [(name, f, data.evaluate(f)) for name, f in cands]
    print(f"Matched rest noise: {target:.4f} deg (EMA 1/4)\n")
    print(
        "| Filter | Noise at rest (deg) | Delay (ms) | Tracking RMS (deg) | Step rise 10-90 % (ms) "
        "| Overshoot (%) | Shock peak (deg) | Gain 3 / 6 / 9 Hz |"
    )
    print("|---|---|---|---|---|---|---|---|")
    for name, _, m in rows:
        print(
            f"| {name} | {m['noise']:.3f} | {m['lag_ms']:.0f} | {m['track_rms']:.3f} | {m['rise_ms']:.0f} "
            f"| {m['overshoot']:.1f} | {m['shock']:.2f} | {m['g3']:.2f} / {m['g6']:.2f} / {m['g9']:.2f} |"
        )
    if args.plot:
        plot(data, rows, args.plot)


def plot(data, rows, path):
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    fig, ax = plt.subplots(3, 1, figsize=(10, 10))
    p, _x, y = load("stops-20261211-174455.csv")
    seg = slice(np.argmax(p == "front-stop") - 20, np.argmax(p == "front-stop") + 70)
    t = np.arange(len(y))[seg] / FS
    ax[0].plot(t, y[seg], color="0.6", lw=1, label="raw")
    for name, f, _ in rows[1:]:
        ax[0].plot(t, f(y)[seg], lw=1.2, label=name)
    ax[0].set(title="Small movements at the front stop (stops recording), y axis", xlabel="s", ylabel="deg")
    ax[0].legend(fontsize=7)
    tap = data.shock[1][0]
    t = np.arange(len(tap)) / FS
    ax[1].plot(t, tap, color="0.6", lw=1, label="raw")
    for name, f, _ in rows[1:]:
        ax[1].plot(t, f(tap), lw=1.2, label=name)
    ax[1].set(title="Taps and pushes (shock recording), y axis", xlabel="s", ylabel="deg")
    hz = np.linspace(0.2, 14.5, 80)
    for name, f, _ in rows[1:]:
        ax[2].plot(hz, [gain_at(f, h) for h in hz], label=name)
    ax[2].axvspan(3, 12, color="0.9")
    ax[2].set(title="Amplitude response (grey: wobble band 3-12 Hz)", xlabel="Hz", ylabel="gain")
    fig.tight_layout()
    fig.savefig(path, dpi=90)
    print(f"\nchart: {path}")


if __name__ == "__main__":
    main()
