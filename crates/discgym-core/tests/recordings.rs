// SPDX-License-Identifier: MIT OR Apache-2.0
//! Replays the recordings in `recordings/` and compares with the Python reference
//! (`tests/data/golden.csv`, written by `tests/data/make_golden.py`).

use std::collections::HashMap;
use std::path::PathBuf;

use discgym_core::{RawReport, Tilt, replay};

fn project() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(name: &str) -> Vec<replay::Sample> {
    let text = std::fs::read_to_string(project().join("recordings").join(name)).unwrap();
    replay::parse_csv(&text).unwrap()
}

#[test]
fn matches_python_reference() {
    let golden = include_str!("data/golden.csv");
    let mut cache: HashMap<String, Vec<replay::Sample>> = HashMap::new();
    let mut checked = 0;
    for row in golden.lines().skip(1) {
        let c: Vec<&str> = row.split(',').collect();
        let samples = cache.entry(c[0].to_owned()).or_insert_with(|| load(c[0]));
        let s = &samples[c[1].parse::<usize>().unwrap()];
        let raw = RawReport::parse(&s.report).unwrap();
        assert_eq!(raw.a.to_string(), c[2], "{row}");
        assert_eq!(raw.b.to_string(), c[3], "{row}");
        assert_eq!(raw.byte4.to_string(), c[4], "{row}");
        let t = Tilt::from_raw(&raw);
        // Python rounds to 3 decimals.
        assert!(
            (t.x_deg - c[5].parse::<f64>().unwrap()).abs() <= 0.0006,
            "{row}"
        );
        assert!(
            (t.y_deg - c[6].parse::<f64>().unwrap()).abs() <= 0.0006,
            "{row}"
        );
        checked += 1;
    }
    assert!(checked > 1000, "only {checked} golden rows");
}

#[test]
fn plain_format_matches_python_reference() {
    // First report of tilt-hand.csv, values from tools/sensor/sensor.py.
    let samples = load("tilt-hand.csv");
    let raw = RawReport::parse(&samples[0].report).unwrap();
    assert_eq!((raw.a, raw.b, raw.byte4), (212, 198, 99));
    let t = Tilt::from_raw(&raw);
    assert!(
        (t.x_deg - -0.106).abs() <= 0.0006 && (t.y_deg - -3.921).abs() <= 0.0006,
        "{t:?}"
    );
}

#[test]
fn stops_recording_reaches_both_stops() {
    let tilts: Vec<Tilt> = load("stops-20261211-174455.csv")
        .iter()
        .map(|s| Tilt::from_raw(&RawReport::parse(&s.report).unwrap()))
        .collect();
    let max = |f: fn(&Tilt) -> f64| tilts.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let min = |f: fn(&Tilt) -> f64| tilts.iter().map(f).fold(f64::INFINITY, f64::min);
    for v in [
        max(|t| t.x_deg),
        -min(|t| t.x_deg),
        max(|t| t.y_deg),
        -min(|t| t.y_deg),
    ] {
        assert!((9.0..14.0).contains(&v), "stop at {v}°");
    }
}
