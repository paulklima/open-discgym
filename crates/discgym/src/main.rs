// SPDX-License-Identifier: MIT OR Apache-2.0
//! `discgym`: application for the USB MFT Challenge Disc.
//!
//! The GUI (live view, recording, games, joystick) is not built yet. For now the
//! program only replays a recording and prints the tilt range, as a first
//! end-to-end path through `discgym-core`.

use std::process::ExitCode;

use discgym_core::{Pipeline, PipelineParams, Status, replay};

const USAGE: &str = "usage: discgym replay <recording.csv> | discgym --version";

fn summarise(path: &str) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let samples = replay::parse_csv(&text).map_err(|e| format!("{path}: {e}"))?;
    let mut pipeline = Pipeline::new(PipelineParams::default());
    let mut frames = Vec::with_capacity(samples.len());
    for s in &samples {
        if let Some(f) = pipeline
            .push(&s.report, s.time_s)
            .map_err(|e| format!("{path}: {e}"))?
        {
            frames.push(f);
        }
    }
    let duration = samples.last().map_or(0.0, |s| s.time_s) - samples[0].time_s;
    let mut out = vec![format!("{} reports, {duration:.1} s", samples.len())];
    match frames.iter().find(|f| f.status == Status::Ok) {
        Some(f) => {
            let z = f.zero.unwrap_or(f.absolute);
            out.push(format!(
                "zero point after {:.2} s: x {:+.2}°, y {:+.2}° (floor tilt)",
                f.time_s - samples[0].time_s,
                z.x_deg,
                z.y_deg
            ));
            let range = |g: fn(&discgym_core::Frame) -> f64| {
                frames
                    .iter()
                    .filter(|f| f.status == Status::Ok && !f.shock)
                    .map(g)
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                        (lo.min(v), hi.max(v))
                    })
            };
            let (x_lo, x_hi) = range(|f| f.deg.x_deg);
            let (y_lo, y_hi) = range(|f| f.deg.y_deg);
            out.push(format!(
                "x: {x_lo:+.2}° … {x_hi:+.2}° (relative to zero, shocks excluded)"
            ));
            out.push(format!("y: {y_lo:+.2}° … {y_hi:+.2}°"));
        }
        None => out.push("no zero point: the board never lay still and level for 0.67 s".into()),
    }
    out.push(format!(
        "shock reports: {}",
        frames.iter().filter(|f| f.shock).count()
    ));
    Ok(out.join("\n"))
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
