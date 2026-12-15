// SPDX-License-Identifier: MIT OR Apache-2.0
//! The processing chain on the recordings in `recordings/` (no board needed).

use std::path::PathBuf;

use discgym_core::filter::{OneEuro, OneEuroParams};
use discgym_core::{Frame, Pipeline, PipelineParams, RawReport, Status, Tilt, replay};

fn load(name: &str) -> Vec<replay::Sample> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../recordings")
        .join(name);
    replay::parse_csv(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn run(name: &str) -> Vec<(Option<String>, Frame)> {
    let mut p = Pipeline::new(PipelineParams::default());
    load(name)
        .into_iter()
        .filter_map(|s| p.push(&s.report, s.time_s).unwrap().map(|f| (s.phase, f)))
        .collect()
}

#[test]
fn one_euro_matches_independent_python_reference() {
    let golden = include_str!("data/one_euro.csv");
    let mut f = OneEuro::new(OneEuroParams::default());
    for row in golden.lines().skip(1) {
        let c: Vec<f64> = row.split(',').map(|v| v.parse().unwrap()).collect();
        let y = f.update(c[1]);
        assert!((y - c[2]).abs() < 1e-6, "row {}: {y} vs {}", c[0], c[2]);
    }
}

#[test]
fn zero_point_is_found_at_rest_and_is_level() {
    for name in [
        "axes-20261211-174115.csv",
        "stops-20261211-174455.csv",
        "circle-20261211-174734.csv",
        "drift-20261211-175557.csv",
        "shock-20261211-175451.csv",
    ] {
        let frames = run(name);
        let first_ok = frames.iter().position(|(_, f)| f.status == Status::Ok);
        let i = first_ok.unwrap_or_else(|| panic!("{name}: no zero point"));
        let (phase, f) = &frames[i];
        let z = f.zero.unwrap();
        // found after the 20-report window, while the board rests (all these start with "rest")
        assert!(i < 60, "{name}: zero point only after {i} reports");
        assert_eq!(phase.as_deref(), Some("rest"), "{name}");
        assert!(
            z.x_deg.abs() < 3.0 && z.y_deg.abs() < 3.0,
            "{name}: zero {z:?}"
        );
        // close to the mean absolute tilt of the whole first rest phase
        let rest: Vec<_> = frames
            .iter()
            .take_while(|(p, _)| p.as_deref() == Some("rest"))
            .map(|(_, f)| f.absolute)
            .collect();
        let n = rest.len() as f64;
        let mx = rest.iter().map(|t| t.x_deg).sum::<f64>() / n;
        let my = rest.iter().map(|t| t.y_deg).sum::<f64>() / n;
        assert!(
            (z.x_deg - mx).abs() < 0.15 && (z.y_deg - my).abs() < 0.15,
            "{name}: zero {z:?}, rest mean ({mx}, {my}) over {n} reports"
        );
    }
}

#[test]
fn held_tilt_never_becomes_the_zero_point() {
    // Only the reports of `stops` where the board is held at a stop (beyond 8°). The vendor
    // reference would take such a calm window as zero point; ours reports "not level".
    let mut p = Pipeline::new(PipelineParams::default());
    let mut statuses = Vec::new();
    for s in load("stops-20261211-174455.csv") {
        let t = Tilt::from_raw(&RawReport::parse(&s.report).unwrap());
        if (t.x_deg.abs() > 8.0 || t.y_deg.abs() > 8.0)
            && let Some(f) = p.push(&s.report, s.time_s).unwrap()
        {
            statuses.push(f.status);
        }
    }
    assert!(
        statuses.len() > 200,
        "{} reports at the stops",
        statuses.len()
    );
    assert!(!statuses.contains(&Status::Ok));
    assert!(statuses.contains(&Status::NotLevel));
}

#[test]
fn shocks_only_where_expected() {
    let count = |name: &str| run(name).iter().filter(|(_, f)| f.shock).count();
    for name in [
        "axes-20261211-174115.csv",
        "stops-20261211-174455.csv",
        "circle-20261211-174734.csv",
        "drift-20261211-175557.csv",
    ] {
        assert_eq!(count(name), 0, "{name}");
    }
    // In `shock` only when the board is grabbed to be slid (42.2 s, at the end of the
    // countdown of the "slide" step, which starts at 42.24 s), never at rest or while tapped.
    let frames = run("shock-20261211-175451.csv");
    let shocks: Vec<_> = frames
        .iter()
        .filter(|(_, f)| f.shock)
        .map(|(p, f)| (p.clone().unwrap_or_default(), f.time_s))
        .collect();
    assert_ne!(shocks.len(), 0);
    assert!(
        shocks
            .iter()
            .all(|(p, t)| (p == "countdown" || p == "slide") && (41.0..48.3).contains(t)),
        "{shocks:?}"
    );
    // Every shock frame of a calibrated board holds `smooth`.
    for w in frames.windows(2) {
        let (prev, cur) = (&w[0].1, &w[1].1);
        if cur.shock && prev.status == Status::Ok {
            assert_eq!(cur.smooth, prev.smooth, "{cur:?}");
        }
    }
}

#[test]
fn smooth_follows_movement_with_little_delay() {
    // At the stops the smoothed value reaches the same tilt as the raw value.
    let frames = run("stops-20261211-174455.csv");
    let max = |f: fn(&Frame) -> f64| {
        frames
            .iter()
            .map(|(_, fr)| f(fr))
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let raw = max(|f| f.deg.y_deg);
    let smooth = max(|f| f.smooth.y_deg);
    assert!((raw - smooth).abs() < 0.5, "raw {raw} smooth {smooth}");
}

#[test]
fn relative_tilt_is_absolute_minus_zero() {
    // Every frame of `axes`: `absolute` is the conversion of that very sample (no frame is
    // lost or shifted), the zero point never changes once found, and `deg` is relative to it.
    let samples = load("axes-20261211-174115.csv");
    let frames = run("axes-20261211-174115.csv");
    assert_eq!(
        frames.len(),
        samples.len() - 1,
        "only the stale first report is dropped"
    );
    let zero = frames.iter().find_map(|(_, f)| f.zero).unwrap();
    for ((_, f), s) in frames.iter().zip(&samples[1..]) {
        assert_eq!(
            f.absolute,
            Tilt::from_raw(&RawReport::parse(&s.report).unwrap())
        );
        let z = f.zero.unwrap_or(Tilt {
            x_deg: 0.0,
            y_deg: 0.0,
        });
        if f.zero.is_some() {
            assert_eq!(z, zero);
        }
        assert!(
            (f.deg.x_deg + z.x_deg - f.absolute.x_deg).abs() < 1e-12,
            "{f:?}"
        );
        assert!(
            (f.deg.y_deg + z.y_deg - f.absolute.y_deg).abs() < 1e-12,
            "{f:?}"
        );
    }
}

#[test]
fn smoothing_uses_report_times() {
    // `circle` has one dropped report (a 67 ms gap). Up to it the pipeline's smoothing is
    // exactly the fixed-rate One-Euro filter (whose Python reference is `one_euro.csv`);
    // the jitter of a steady 30 Hz stream does not change it. At the gap it counts two
    // periods instead of one.
    let samples = load("circle-20261211-174734.csv");
    let frames = run("circle-20261211-174734.csv");
    let gap = samples
        .windows(2)
        .position(|w| w[1].time_s - w[0].time_s > 0.05)
        .expect("circle has a dropped report")
        + 1;
    // frames[i] is sample i + 1; the filter restarts at the zero point
    let start = frames
        .iter()
        .position(|(_, f)| f.status == Status::Ok)
        .unwrap();
    assert!(start + 1 < gap);
    let mut fixed = OneEuro::new(OneEuroParams::default());
    let mut worst: f64 = 0.0;
    for (i, (_, f)) in frames.iter().enumerate().skip(start) {
        let y = fixed.update(f.deg.y_deg);
        if i + 1 < gap {
            assert!((y - f.smooth.y_deg).abs() < 1e-6, "frame {i}: {y} vs {f:?}");
        } else if i + 1 == gap {
            let moved_fixed = (y - frames[i - 1].1.smooth.y_deg).abs();
            let moved = (f.smooth.y_deg - frames[i - 1].1.smooth.y_deg).abs();
            assert!(moved > moved_fixed, "frame {i}: {moved} vs {moved_fixed}");
        }
        worst = worst.max((y - f.smooth.y_deg).abs());
    }
    // after the gap both converge again
    assert!(worst < 1.0, "{worst}");
}

#[test]
fn live_session_via_sensor_tool() {
    // Recorded live from the board with `sensor stream --raw` (tools/sensor/), tilted by hand:
    // front, back, left, right to the stops, taps at 26-27 s, a strong push at 29-32 s,
    // rest, and a last movement from 58 s.
    let frames = run("live-hand-20261213.csv");
    let at = |a: f64, b: f64| {
        frames
            .iter()
            .filter(move |(_, f)| (a..b).contains(&f.time_s))
    };
    let max = |a, b, g: fn(&Frame) -> f64| {
        at(a, b)
            .map(|(_, f)| g(f))
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let min =
        |a, b, g: fn(&Frame) -> f64| at(a, b).map(|(_, f)| g(f)).fold(f64::INFINITY, f64::min);
    assert!(max(1.0, 5.0, |f| f.deg.y_deg) > 10.5, "front");
    assert!(min(10.0, 13.0, |f| f.deg.y_deg) < -10.5, "back");
    assert!(min(17.0, 20.0, |f| f.deg.x_deg) < -10.5, "left");
    assert!(max(21.0, 24.0, |f| f.deg.x_deg) > 10.5, "right");
    assert!(
        at(0.0, 28.5).all(|(_, f)| !f.shock),
        "no shock while tilting or tapping"
    );
    assert!(at(28.5, 33.0).any(|(_, f)| f.shock), "the push is a shock");
    assert!(at(33.0, 57.0).all(|(_, f)| !f.shock));
}

/// The recording as if the floor were tilted by `deg` degrees around one axis (`front`:
/// front down for positive `deg`; otherwise right down). In-range values are rotated, values
/// beyond 1 g (shocks) are shifted by the same raw offset.
fn on_tilted_floor(samples: &[replay::Sample], deg: f64, front: bool) -> Vec<replay::Sample> {
    let (zero, one_g, sign, at) = if front {
        (discgym_core::tilt::A_0G, discgym_core::tilt::A_1G, 1.0, 0)
    } else {
        (discgym_core::tilt::B_0G, discgym_core::tilt::B_1G, -1.0, 2)
    };
    samples
        .iter()
        .map(|s| {
            let mut s = s.clone();
            let raw = f64::from(i16::from_be_bytes([s.report[at], s.report[at + 1]]));
            let v = (raw - zero) / one_g;
            let shifted = if v.abs() <= 1.0 {
                zero + one_g * (v.asin() + sign * deg.to_radians()).sin()
            } else {
                raw + sign * one_g * deg.to_radians().sin()
            };
            #[allow(clippy::cast_possible_truncation)]
            let shifted = shifted.round().clamp(-32768.0, 32767.0) as i16;
            s.report[at..at + 2].copy_from_slice(&shifted.to_be_bytes());
            s
        })
        .collect()
}

fn frames_of(samples: &[replay::Sample]) -> Vec<Frame> {
    let mut p = Pipeline::new(PipelineParams::default());
    samples
        .iter()
        .filter_map(|s| p.push(&s.report, s.time_s).unwrap())
        .collect()
}

#[test]
fn tilted_floor_gives_no_false_shocks_at_the_stops() {
    // The review's method (I1): hand-tilted recordings without real shocks, replayed as if
    // the floor were tilted by up to 5° (the zero search accepts up to 5°).
    let calm: [(&str, f64); 4] = [
        ("stops-20261211-174455.csv", f64::INFINITY),
        ("axes-20261211-174115.csv", f64::INFINITY),
        ("circle-20261211-174734.csv", f64::INFINITY),
        ("live-hand-20261213.csv", 28.5), // before the push
    ];
    let mut report = Vec::new();
    for floor in [-5.0, -4.0, 4.0, 5.0] {
        for front in [true, false] {
            let (mut before, mut after, mut frames) = (0, 0, 0);
            for (name, until) in calm {
                let samples: Vec<_> = load(name)
                    .into_iter()
                    .filter(|s| s.time_s < until)
                    .collect();
                let fr = frames_of(&on_tilted_floor(&samples, floor, front));
                let ok: Vec<_> = fr.iter().filter(|f| f.status == Status::Ok).collect();
                // the floor tilt sits below the 5° limit only if rest is on the right side
                if ok.is_empty() {
                    continue;
                }
                frames += ok.len();
                // the old rule: absolute tilt beyond the threshold
                before += ok
                    .iter()
                    .filter(|f| {
                        f.absolute.x_deg.abs() > discgym_core::pipeline::SHOCK_TILT_DEG
                            || f.absolute.y_deg.abs() > discgym_core::pipeline::SHOCK_TILT_DEG
                    })
                    .count();
                // Shocks with a zero point. Before it is found the absolute rule still applies,
                // e.g. in `stops` at a floor of 5° to the right the first rest reads 5.1°.
                after += ok.iter().filter(|f| f.shock).count();
            }
            report.push(format!(
                "floor {floor:+}° {}: {frames} calibrated frames, absolute rule {before}, shocks {after}",
                if front { "front" } else { "right" }
            ));
            assert!(frames > 5000, "{report:#?}");
            assert_eq!(after, 0, "{report:#?}");
        }
    }
    println!("{report:#?}");
}

#[test]
fn tilted_floor_keeps_real_shocks() {
    for floor in [-5.0, -4.0, 0.0, 4.0, 5.0] {
        for front in [true, false] {
            let shock = frames_of(&on_tilted_floor(
                &load("shock-20261211-175451.csv"),
                floor,
                front,
            ));
            let live = frames_of(&on_tilted_floor(
                &load("live-hand-20261213.csv"),
                floor,
                front,
            ));
            let n = shock.iter().filter(|f| f.shock).count();
            let push = live
                .iter()
                .filter(|f| (28.5..33.0).contains(&f.time_s) && f.shock)
                .count();
            println!("floor {floor:+}° front {front}: shock recording {n}, live push {push}");
            assert!(n > 0 && push > 0, "floor {floor} front {front}: {n} {push}");
        }
    }
}
