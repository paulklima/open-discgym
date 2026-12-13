// SPDX-License-Identifier: MIT OR Apache-2.0
//! `discgym`: application for the USB MFT Challenge Disc.
//!
//! The GUI (live view, recording, games, joystick) is not built yet. For now the
//! program only replays a recording and prints the tilt range, as a first
//! end-to-end path through `discgym-core`.

use std::process::ExitCode;

use discgym_core::{RawReport, Tilt, replay};

const USAGE: &str = "usage: discgym replay <recording.csv> | discgym --version";

fn summarise(path: &str) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let samples = replay::parse_csv(&text).map_err(|e| format!("{path}: {e}"))?;
    let mut tilts = Vec::with_capacity(samples.len());
    for s in &samples {
        let raw = RawReport::parse(&s.report).map_err(|e| format!("{path}: {e}"))?;
        tilts.push(Tilt::from_raw(&raw));
    }
    let range = |f: fn(&Tilt) -> f64| {
        tilts
            .iter()
            .map(f)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            })
    };
    let (x_lo, x_hi) = range(|t| t.x_deg);
    let (y_lo, y_hi) = range(|t| t.y_deg);
    let duration = samples.last().map_or(0.0, |s| s.time_s) - samples[0].time_s;
    Ok(format!(
        "{} reports, {duration:.1} s\nx: {x_lo:+.2}° … {x_hi:+.2}°\ny: {y_lo:+.2}° … {y_hi:+.2}°",
        samples.len()
    ))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["--version"] => {
            println!("discgym {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["replay", path] => match summarise(path) {
            Ok(s) => {
                println!("{s}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("discgym: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(64)
        }
    }
}
