// SPDX-License-Identifier: MIT OR Apache-2.0
//! `discgym`: application for the USB MFT Challenge Disc.
//!
//! - `discgym` (or `discgym live --window`): live view window for the board over USB.
//! - `discgym --replay <csv>` (or `discgym live --window --replay <csv>`): the live view
//!   window for a recording, played in a loop.
//! - `discgym replay <csv>`: zero point, tilt range and shocks of a recording.
//! - `discgym live`: live text view of the board over USB (reconnects after re-plugging).
//! - `discgym live --replay <csv>`: the same for a recording, at real-time pace.
//! - `discgym live --stdin`: the same for reports piped in from
//!   `sensor stream --raw` (`tools/sensor/`), e.g. from a sandbox without USB access.
//! - `discgym system status | install | uninstall`: the udev rule for access without
//!   root (Linux; see [`system`]).

mod live_state;
#[cfg(target_os = "linux")]
mod system;
mod system_ui;
mod view;
mod window;

use std::process::ExitCode;

use std::io::{IsTerminal, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use discgym_core::source::{self, SourceEvent, SourceHandle};
use discgym_core::{Frame, Pipeline, PipelineParams, Status, replay};

const USAGE: &str = "usage: discgym                        (live view window, the board over USB)
       discgym --replay <recording.csv>  (live view window, recording in a loop)
       discgym live --window [--replay <recording.csv>]   (the same, explicit)
       discgym replay <recording.csv>
       discgym live                  (text view, the board over USB; Ctrl+C ends)
       discgym live --replay <recording.csv>
       sensor stream --raw --duration 60 | discgym live --stdin
       discgym system status | install [--dry-run] | uninstall [--dry-run]
                                     (Linux: access to the board without root)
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

/// Live text view of the reports of `source`. Ends when the source ends (stdin, replay);
/// the board source runs until the program is stopped (Ctrl+C).
fn live(source: &SourceHandle) -> ExitCode {
    let tty = std::io::stdout().is_terminal();
    let mut pipeline = Pipeline::new(PipelineParams::default());
    let mut last: Option<Frame> = None;
    let mut next_print = Instant::now();
    let mut shocks = 0u64;
    loop {
        let ended = match source.events.recv_timeout(Duration::from_millis(50)) {
            Ok(SourceEvent::Report { data, time_s }) => {
                match pipeline.push(&data, time_s) {
                    Ok(Some(f)) => {
                        shocks += u64::from(f.shock);
                        last = Some(f);
                    }
                    Ok(None) => {}
                    Err(e) => eprintln!("discgym: {e}"),
                }
                false
            }
            Ok(SourceEvent::Connected(what)) => {
                // A new connection starts a new pipeline: its first report is stale.
                pipeline = Pipeline::new(PipelineParams::default());
                last = None;
                eprintln!("{}discgym: connected: {what}", if tty { "\n" } else { "" });
                false
            }
            Ok(SourceEvent::Disconnected(why)) => {
                eprintln!(
                    "{}discgym: disconnected: {why}",
                    if tty { "\n" } else { "" }
                );
                false
            }
            Err(mpsc::RecvTimeoutError::Timeout) => false,
            Err(mpsc::RecvTimeoutError::Disconnected) => true,
        };
        let now = Instant::now();
        if now >= next_print || ended {
            let t = source.now_s();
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

fn read_recording(path: &str) -> Result<Vec<replay::Sample>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    replay::parse_csv(&text).map_err(|e| format!("{path}: {e}"))
}

fn summarise(path: &str) -> Result<String, String> {
    let samples = read_recording(path)?;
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

/// `discgym system ...`: Linux only; other systems need nothing.
fn system(args: &[&str]) -> ExitCode {
    #[cfg(target_os = "linux")]
    {
        system::cli(args)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = args;
        println!(
            "Nothing to set up on this system: the board is a standard USB HID device and \
             needs no driver or rule (Windows support is experimental)."
        );
        ExitCode::SUCCESS
    }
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
        [] | ["live", "--window"] => window::run(source::spawn_hid()),
        ["--replay", path] | ["live", "--window", "--replay", path] => match read_recording(path) {
            Ok(samples) => window::run(source::spawn_replay(path, samples, true)),
            Err(e) => {
                eprintln!("discgym: {e}");
                ExitCode::FAILURE
            }
        },
        ["--help" | "-h" | "help"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        ["live"] => live(&source::spawn_hid()),
        ["live", "--stdin"] => live(&source::spawn_stdin()),
        ["live", "--replay", path] => match read_recording(path) {
            Ok(samples) => live(&source::spawn_replay(path, samples, false)),
            Err(e) => {
                eprintln!("discgym: {e}");
                ExitCode::FAILURE
            }
        },
        ["system", rest @ ..] => system(rest),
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
