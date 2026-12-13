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
    assert!(count("shock-20261211-175451.csv") > 0);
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
    let frames = run("axes-20261211-174115.csv");
    let (_, f) = frames.iter().rev().find(|(_, f)| f.zero.is_some()).unwrap();
    let z = f.zero.unwrap();
    let t = Tilt::from_raw(
        &RawReport::parse(&load("axes-20261211-174115.csv").last().unwrap().report).unwrap(),
    );
    assert!((f.deg.x_deg - (t.x_deg - z.x_deg)).abs() < 1e-12);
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
