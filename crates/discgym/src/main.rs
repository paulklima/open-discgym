// SPDX-License-Identifier: MIT OR Apache-2.0
//! `discgym`: application for the USB MFT Challenge Disc.
//!
//! The GUI (live view, recording, games, joystick) is not built yet. For now:
//! - `discgym replay <csv>`: zero point, tilt range and shocks of a recording.
//! - `discgym live --stdin`: live text view of reports piped in from
//!   `sensor stream --raw` (`tools/sensor/`), e.g. from a sandbox without USB access.

use std::process::ExitCode;

use std::io::{BufRead, IsTerminal, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use discgym_core::{Frame, Pipeline, PipelineParams, Status, replay};

const USAGE: &str = "usage: discgym replay <recording.csv>
       sensor stream --raw --duration 60 | discgym live --stdin
       discgym --version";

/// How often the live text view prints a line.
const PRINT_EVERY: Duration = Duration::from_millis(200);

fn status_name(s: Status) -> &'static str {
    match s {
        Status::Ok => "ok",
        Status::NotCalibrated => "not_calibrated",
        Status::NotLevel => "not_level",
        Status::NoData => "no_data",
    }
}

fn live_line(t: f64, status: Status, f: Option<&Frame>) -> String {
    match f {
        Some(f) if status != Status::NoData => format!(
            "{t:7.1} s  {:<14}  deg x {:+6.2} y {:+6.2}  smooth x {:+6.2} y {:+6.2}{}",
            status_name(status),
            f.deg.x_deg,
            f.deg.y_deg,
            f.smooth.x_deg,
            f.smooth.y_deg,
            if f.shock { "  SHOCK" } else { "" }
        ),
        _ => format!("{t:7.1} s  {}", status_name(status)),
    }
}

/// Live text view of reports from `sensor stream --raw` on stdin. Ends when stdin ends.
fn live_stdin() -> ExitCode {
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if let Some(report) = replay::parse_sensor_line(&line)
                && tx.send(report).is_err()
            {
                break;
            }
        }
    });
    let start = Instant::now();
    let tty = std::io::stdout().is_terminal();
    let mut pipeline = Pipeline::new(PipelineParams::default());
    let mut last: Option<Frame> = None;
    let mut next_print = start;
    let mut shocks = 0u64;
    loop {
        let ended = match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(report) => {
                match pipeline.push(&report, start.elapsed().as_secs_f64()) {
                    Ok(Some(f)) => {
                        shocks += u64::from(f.shock);
                        last = Some(f);
                    }
                    Ok(None) => {}
                    Err(e) => eprintln!("discgym: {e}"),
                }
                false
            }
            Err(mpsc::RecvTimeoutError::Timeout) => false,
            Err(mpsc::RecvTimeoutError::Disconnected) => true,
        };
        let now = Instant::now();
        if now >= next_print || ended {
            let t = start.elapsed().as_secs_f64();
            let line = live_line(t, pipeline.status_at(t), last.as_ref());
            if tty {
                print!("\r{line:<90}");
            } else {
                println!("{line}");
            }
            let _ = std::io::stdout().flush();
            next_print = now + PRINT_EVERY;
        }
        if ended {
            if tty {
                println!();
            }
            println!("end of input; shock reports: {shocks}");
            return ExitCode::SUCCESS;
        }
    }
}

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
        ["live", "--stdin"] => live_stdin(),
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
