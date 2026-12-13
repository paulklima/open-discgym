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

const USAGE: &str = "usage: discgym                         live view window, the board over USB
       discgym --replay <recording.csv>  live view window, a recording played in a loop
       discgym live --window [--replay <recording.csv>]   the same, explicit
       discgym live                    live text view, the board over USB (Ctrl+C ends)
       discgym live --replay <recording.csv>   live text view of a recording
       sensor stream --raw --duration 60 | discgym live --stdin
       discgym replay <recording.csv>  text summary of a recording (zero point, tilt
                                       range, shocks); not a live view
       discgym system status | install [--dry-run] | uninstall [--dry-run]
                                       Linux: access to the board without root
       discgym --version
Options of `live` may come in any order.";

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
/// the board source runs until the program is stopped (Ctrl+C). Bad reports are skipped
/// and counted. Exits with failure if the source stops without saying why (its thread
/// died).
fn live(source: &SourceHandle) -> ExitCode {
    let tty = std::io::stdout().is_terminal();
    let mut pipeline = Pipeline::new(PipelineParams::default());
    let mut last: Option<Frame> = None;
    let mut next_print = Instant::now();
    let (mut shocks, mut bad) = (0u64, 0u64);
    let mut said_goodbye = false;
    loop {
        let ended = match source.events.recv_timeout(Duration::from_millis(50)) {
            Ok(event) => {
                said_goodbye = matches!(event, SourceEvent::Disconnected(_));
                match event {
                    SourceEvent::Report { data, time_s } => match pipeline.push(&data, time_s) {
                        Ok(Some(f)) => {
                            shocks += u64::from(f.shock);
                            last = Some(f);
                        }
                        Ok(None) => {}
                        Err(e) => {
                            bad += 1;
                            eprintln!("discgym: bad report skipped: {e}");
                        }
                    },
                    SourceEvent::Connected(what) => {
                        // A new connection starts a new pipeline: its first report is stale.
                        pipeline = Pipeline::new(PipelineParams::default());
                        last = None;
                        eprintln!("{}discgym: connected: {what}", if tty { "\n" } else { "" });
                    }
                    SourceEvent::Disconnected(why) => {
                        eprintln!(
                            "{}discgym: disconnected: {why}",
                            if tty { "\n" } else { "" }
                        );
                    }
                }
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
            println!("end of input; shock reports: {shocks}; bad reports skipped: {bad}");
            if !said_goodbye {
                eprintln!("discgym: the source stopped unexpectedly");
                return ExitCode::FAILURE;
            }
            return ExitCode::SUCCESS;
        }
    }
}

fn read_recording(path: &str) -> Result<Vec<replay::Sample>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    replay::parse_csv(&text).map_err(|e| format!("{path}: {e}"))
}

/// A tilt beyond this (degrees, either axis, relative to the zero point) is not where a
/// board lying on the floor can be tilted to: the mechanical stops are at about
/// ±11–12.5°, and hitting a stop by hand briefly reads up to about 13.2°. Such readings
/// come from acceleration (a push, a tap); the summary leaves them out of the tilt range
/// even when the pipeline did not flag them as a shock.
const BEYOND_STOP_DEG: f64 = 13.5;

/// Text summary of a recording: zero point, tilt range and shocks. Bad reports are
/// skipped and counted, as in the live view. The tilt range leaves out shock reports
/// and readings beyond the mechanical stop, and says how many.
fn summarise(path: &str) -> Result<String, String> {
    summarise_samples(&read_recording(path)?)
}

fn summarise_samples(samples: &[replay::Sample]) -> Result<String, String> {
    let mut pipeline = Pipeline::new(PipelineParams::default());
    let mut frames = Vec::with_capacity(samples.len());
    let mut bad: Vec<String> = Vec::new();
    for s in samples {
        match pipeline.push(&s.report, s.time_s) {
            Ok(Some(f)) => frames.push(f),
            Ok(None) => {}
            Err(e) => bad.push(e.to_string()),
        }
    }
    let (t_min, t_max) = samples
        .iter()
        .map(|s| s.time_s)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| {
            (lo.min(t), hi.max(t))
        });
    if !t_min.is_finite() {
        return Err("no reports".into());
    }
    let mut out = vec![format!("{} reports, {:.1} s", samples.len(), t_max - t_min)];
    if let Some(first) = bad.first() {
        out.push(format!(
            "bad reports skipped: {} (first: {first})",
            bad.len()
        ));
    }
    let shocks = frames.iter().filter(|f| f.shock).count();
    match frames.iter().find(|f| f.status == Status::Ok) {
        Some(f) => {
            let z = f.zero.unwrap_or(f.absolute);
            out.push(format!(
                "zero point after {:.2} s: x {:+.2}°, y {:+.2}° (floor tilt)",
                f.time_s - t_min,
                z.x_deg,
                z.y_deg
            ));
            let calibrated = frames.iter().filter(|f| f.status == Status::Ok && !f.shock);
            let beyond = |f: &&Frame| {
                f.deg.x_deg.abs() > BEYOND_STOP_DEG || f.deg.y_deg.abs() > BEYOND_STOP_DEG
            };
            let beyond_stop = calibrated.clone().filter(beyond).count();
            let used: Vec<&Frame> = calibrated.filter(|f| !beyond(f)).collect();
            let range = |g: fn(&Frame) -> f64| {
                used.iter()
                    .map(|f| g(f))
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                        (lo.min(v), hi.max(v))
                    })
            };
            if used.is_empty() {
                out.push("tilt range: no usable reports".into());
            } else {
                let (x_lo, x_hi) = range(|f| f.deg.x_deg);
                let (y_lo, y_hi) = range(|f| f.deg.y_deg);
                out.push(format!("x: {x_lo:+.2}° … {x_hi:+.2}° (relative to zero)"));
                out.push(format!("y: {y_lo:+.2}° … {y_hi:+.2}° (relative to zero)"));
            }
            out.push(format!(
                "tilt range without {shocks} shock report(s) and {beyond_stop} reading(s) \
                 beyond the mechanical stop (over {BEYOND_STOP_DEG}°: a push or tap, not a \
                 tilt)"
            ));
        }
        None => out.push("no zero point: the board never lay still and level for 0.67 s".into()),
    }
    out.push(format!("shock reports: {shocks}"));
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

/// Where the live view gets its reports.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Input {
    Board,
    Stdin,
    Replay(String),
}

/// A parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Cmd {
    Version,
    Help,
    /// Live view: `window` or text.
    Live {
        window: bool,
        input: Input,
    },
    /// Text summary of a recording.
    Summary(String),
    System(Vec<String>),
    Usage,
}

/// Parses the arguments (without the program name). The options of `live` may come in
/// any order, each once.
fn parse(args: &[&str]) -> Cmd {
    match args {
        [] => Cmd::Live {
            window: true,
            input: Input::Board,
        },
        ["--version"] => Cmd::Version,
        ["--help" | "-h" | "help"] => Cmd::Help,
        ["--replay", path] => Cmd::Live {
            window: true,
            input: Input::Replay((*path).to_owned()),
        },
        ["replay", path] => Cmd::Summary((*path).to_owned()),
        ["system", rest @ ..] => Cmd::System(rest.iter().map(|s| (*s).to_owned()).collect()),
        ["live", rest @ ..] => parse_live(rest),
        _ => Cmd::Usage,
    }
}

fn parse_live(mut rest: &[&str]) -> Cmd {
    let (mut window, mut input) = (false, None);
    loop {
        match rest {
            [] => break,
            ["--window", tail @ ..] if !window => {
                window = true;
                rest = tail;
            }
            ["--stdin", tail @ ..] if input.is_none() => {
                input = Some(Input::Stdin);
                rest = tail;
            }
            ["--replay", path, tail @ ..] if input.is_none() && !path.starts_with("--") => {
                input = Some(Input::Replay((*path).to_owned()));
                rest = tail;
            }
            _ => return Cmd::Usage,
        }
    }
    let input = input.unwrap_or(Input::Board);
    if window && input == Input::Stdin {
        return Cmd::Usage;
    }
    Cmd::Live { window, input }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match parse(&args) {
        Cmd::Version => {
            println!("discgym {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Cmd::Help => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Cmd::Live { window, input } => {
            if window && let Err(e) = window::check_can_open() {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
            let replay = matches!(input, Input::Replay(_));
            let source = match input {
                Input::Board => source::spawn_hid(),
                Input::Stdin => source::spawn_stdin(),
                Input::Replay(path) => match read_recording(&path) {
                    Ok(samples) => source::spawn_replay(&path, samples, window),
                    Err(e) => {
                        eprintln!("discgym: {e}");
                        return ExitCode::FAILURE;
                    }
                },
            };
            if window {
                window::run(source, replay)
            } else {
                live(&source)
            }
        }
        Cmd::System(rest) => {
            let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
            system(&rest)
        }
        Cmd::Summary(path) => match summarise(&path) {
            Ok(s) => {
                println!("{s}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("discgym: {e}");
                ExitCode::FAILURE
            }
        },
        Cmd::Usage => {
            eprintln!("{USAGE}");
            ExitCode::from(64)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live_cmd(window: bool, input: Input) -> Cmd {
        Cmd::Live { window, input }
    }

    #[test]
    fn parses_commands_and_live_options_in_any_order() {
        let r = || Input::Replay("x.csv".into());
        assert_eq!(parse(&[]), live_cmd(true, Input::Board));
        assert_eq!(parse(&["--replay", "x.csv"]), live_cmd(true, r()));
        assert_eq!(parse(&["live"]), live_cmd(false, Input::Board));
        assert_eq!(parse(&["live", "--window"]), live_cmd(true, Input::Board));
        assert_eq!(parse(&["live", "--stdin"]), live_cmd(false, Input::Stdin));
        assert_eq!(parse(&["live", "--replay", "x.csv"]), live_cmd(false, r()));
        for a in [
            &["live", "--window", "--replay", "x.csv"][..],
            &["live", "--replay", "x.csv", "--window"],
        ] {
            assert_eq!(parse(a), live_cmd(true, r()), "{a:?}");
        }
        assert_eq!(parse(&["replay", "x.csv"]), Cmd::Summary("x.csv".into()));
        assert_eq!(
            parse(&["system", "status"]),
            Cmd::System(vec!["status".into()])
        );
        assert_eq!(parse(&["-h"]), Cmd::Help);
        assert_eq!(parse(&["--version"]), Cmd::Version);
        for bad in [
            &["live", "--window", "--window"][..],
            &["live", "--stdin", "--replay", "x.csv"],
            &["live", "--window", "--stdin"],
            &["live", "--replay"],
            &["live", "--replay", "--window"],
            &["replay"],
            &["frobnicate"],
        ] {
            assert_eq!(parse(bad), Cmd::Usage, "{bad:?}");
        }
    }

    fn recording(name: &str) -> Vec<replay::Sample> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../recordings")
            .join(name);
        replay::parse_csv(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// Value of `axis` ("x" or "y") in a summary: (low, high).
    fn range(summary: &str, axis: &str) -> (f64, f64) {
        let line = summary
            .lines()
            .find(|l| l.starts_with(&format!("{axis}: ")))
            .unwrap();
        let nums: Vec<f64> = line[3..]
            .split(['°', '…'])
            .filter_map(|p| p.trim().parse().ok())
            .collect();
        (nums[0], nums[1])
    }

    #[test]
    fn summary_range_stays_within_the_stop_and_says_what_was_left_out() {
        let s = summarise_samples(&recording("live-hand-20261213.csv")).unwrap();
        for axis in ["x", "y"] {
            let (lo, hi) = range(&s, axis);
            assert!(lo >= -BEYOND_STOP_DEG && hi <= BEYOND_STOP_DEG, "{s}");
        }
        assert!(s.contains("shock report(s)"), "{s}");
        assert!(s.contains("beyond the mechanical stop"), "{s}");
    }

    #[test]
    fn summary_skips_bad_reports_and_handles_unsorted_times() {
        let mut samples = recording("tilt.csv");
        let n = samples.len();
        samples[10].report.truncate(3);
        let s = summarise_samples(&samples).unwrap();
        assert!(s.contains("bad reports skipped: 1 (first: "), "{s}");
        assert!(s.starts_with(&format!("{n} reports, 20.0 s")), "{s}");
        assert!(s.contains("zero point after"), "{s}");

        // Times out of order: the duration is still the span.
        samples.swap(0, n - 1);
        let s = summarise_samples(&samples).unwrap();
        assert!(s.starts_with(&format!("{n} reports, 20.0 s")), "{s}");
    }
}
