// SPDX-License-Identifier: MIT OR Apache-2.0
//! Sources of report bytes: the board, a recording, or `sensor stream --raw` on stdin.
//!
//! Every source runs in its own background thread and delivers [`SourceEvent`]s through
//! the channel in [`SourceHandle::events`]. The consumer (live view, game, joystick)
//! drains the channel, e.g. once per frame with `try_recv`, and feeds the reports into a
//! [`Pipeline`](crate::Pipeline).
//!
//! - [`spawn_hid`] (feature `hid`, on by default): the board over USB.
//! - [`spawn_replay`]: a recording at real-time pace, optionally looped.
//! - [`spawn_stdin`]: JSON lines of `sensor stream --raw` (`tools/sensor/`).
//!
//! # Events and clock
//!
//! - [`SourceEvent::Connected`] comes first, and again after every reconnect.
//!   **Start a new [`Pipeline`](crate::Pipeline) on every `Connected`**: the first report
//!   after opening the board is stale, and only a fresh pipeline discards it.
//! - [`SourceEvent::Report`] carries the raw bytes and `time_s`, the seconds since the
//!   source started on a monotonic clock. [`SourceHandle::now_s`] reads the same clock, so
//!   `pipeline.push(&data, time_s)` and `pipeline.status_at(handle.now_s())` fit together.
//! - [`SourceEvent::Disconnected`] carries a reason for people to read. It is sent when the
//!   board is lost and whenever the reason for not reaching it changes, not on every retry.
//! - The channel closes (`recv` returns an error) when a replay or stdin source has
//!   ended. The HID source never ends on its own; it keeps retrying.
//!
//! # Stopping
//!
//! Dropping the [`SourceHandle`] tells the thread to stop. It is not joined, so dropping
//! never blocks; the thread ends after its current read (on the board within one report
//! period while it sends, i.e. about 33 ms). A stdin source ends at its next line.
//!
//! # Reconnect (HID)
//!
//! If the board is missing, cannot be opened or disappears, the source sends
//! `Disconnected` and tries to open it again every [`RETRY_EVERY`]. After re-plugging it
//! sends `Connected` again. The source never writes to the device.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use crate::replay::{Sample, parse_sensor_line};

#[cfg(feature = "hid")]
mod hid;
#[cfg(all(feature = "hid", target_os = "linux"))]
pub use hid::find_hidraw;
#[cfg(feature = "hid")]
pub use hid::spawn_hid;

/// Start of the [`SourceEvent::Disconnected`] reason when the board exists but this user
/// may not read it (Linux).
pub const NO_PERMISSION: &str = "no permission to read";

/// Whether a [`SourceEvent::Disconnected`] reason says that the board exists but this
/// user may not read it, so the user interface can point to the fix.
#[must_use]
pub fn is_permission_error(reason: &str) -> bool {
    reason.starts_with(NO_PERMISSION)
}

/// USB vendor ID of the board.
pub const VENDOR_ID: u16 = 0x17B5;
/// USB product ID of the board.
pub const PRODUCT_ID: u16 = 0x0010;
/// How often the HID source tries to open a missing board.
pub const RETRY_EVERY: Duration = Duration::from_secs(1);

/// Gap between the last and the first report of a looped replay (one report at 30 Hz).
const LOOP_GAP: Duration = Duration::from_millis(33);
/// Longest single sleep, so a stop request is noticed quickly.
const SLEEP_SLICE: Duration = Duration::from_millis(20);

/// What a source delivers.
#[derive(Debug, Clone, PartialEq)]
pub enum SourceEvent {
    /// One input report.
    Report {
        /// The raw report bytes (64 for the board).
        data: Vec<u8>,
        /// Seconds since the source started (same clock as [`SourceHandle::now_s`]).
        time_s: f64,
    },
    /// The source is delivering, e.g. `"hidraw /dev/hidraw7"` or
    /// `"replay recordings/x.csv"`. Start a new pipeline.
    Connected(String),
    /// The source is not delivering (any more); the reason is meant for people.
    Disconnected(String),
}

/// Handle of a running source. Dropping it stops the background thread.
#[derive(Debug)]
pub struct SourceHandle {
    /// The events of the source, in order.
    pub events: Receiver<SourceEvent>,
    start: Instant,
    stop: Arc<AtomicBool>,
}

impl SourceHandle {
    /// Seconds since the source started, on the clock of [`SourceEvent::Report::time_s`].
    #[must_use]
    pub fn now_s(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }
}

impl Drop for SourceHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The sending side, owned by the source thread.
struct Ctx {
    tx: Sender<SourceEvent>,
    start: Instant,
    stop: Arc<AtomicBool>,
}

impl Ctx {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Sends an event. `false` means: stop (handle dropped or receiver gone).
    fn send(&self, event: SourceEvent) -> bool {
        !self.stopped() && self.tx.send(event).is_ok()
    }

    fn report(&self, data: Vec<u8>) -> bool {
        let time_s = self.start.elapsed().as_secs_f64();
        self.send(SourceEvent::Report { data, time_s })
    }

    /// Sleeps until `until` in short slices. `false` means: stop.
    fn sleep_until(&self, until: Instant) -> bool {
        loop {
            if self.stopped() {
                return false;
            }
            let now = Instant::now();
            if now >= until {
                return true;
            }
            std::thread::sleep((until - now).min(SLEEP_SLICE));
        }
    }
}

/// Starts `run` in a named background thread.
fn spawn(name: &str, run: impl FnOnce(&Ctx) + Send + 'static) -> SourceHandle {
    let (tx, events) = mpsc::channel();
    let start = Instant::now();
    let stop = Arc::new(AtomicBool::new(false));
    let ctx = Ctx {
        tx,
        start,
        stop: Arc::clone(&stop),
    };
    std::thread::Builder::new()
        .name(format!("discgym-source-{name}"))
        .spawn(move || run(&ctx))
        .expect("cannot start the source thread");
    SourceHandle {
        events,
        start,
        stop,
    }
}

/// Plays a recording at real-time pace (the differences of [`Sample::time_s`]).
///
/// Sends `Connected("replay <label>")` first. Without `looped` it sends
/// `Disconnected("end of recording")` after the last sample and closes the channel. With
/// `looped` it starts over after one report period, skipping the recording's first
/// (stale) report on every repeat so the stream looks like one long session.
///
/// # Panics
/// If the operating system cannot start a thread.
#[must_use]
pub fn spawn_replay(label: &str, samples: Vec<Sample>, looped: bool) -> SourceHandle {
    let description = format!("replay {label}");
    spawn("replay", move |ctx| {
        if !ctx.send(SourceEvent::Connected(description)) {
            return;
        }
        if let Some(first) = samples.first() {
            let t0 = first.time_s;
            let mut skip = 0;
            let mut loop_start = Instant::now();
            loop {
                for s in &samples[skip..] {
                    let due = loop_start + Duration::from_secs_f64((s.time_s - t0).max(0.0));
                    if !ctx.sleep_until(due) || !ctx.report(s.report.clone()) {
                        return;
                    }
                }
                if !looped || samples.len() < 2 {
                    break;
                }
                let last = samples[samples.len() - 1].time_s;
                // Next start such that sample 1 follows the last sample after LOOP_GAP.
                loop_start += Duration::from_secs_f64((last - t0).max(0.0)) + LOOP_GAP;
                loop_start -= Duration::from_secs_f64((samples[1].time_s - t0).max(0.0));
                skip = 1;
            }
        }
        ctx.send(SourceEvent::Disconnected("end of recording".into()));
    })
}

/// Reads JSON lines of `sensor stream --raw` from stdin (see
/// [`parse_sensor_line`]); lines without a report are skipped.
///
/// Sends `Connected("stdin (sensor stream --raw)")` first and
/// `Disconnected("end of input")` at the end of stdin, then closes the channel.
///
/// # Panics
/// If the operating system cannot start a thread.
#[must_use]
pub fn spawn_stdin() -> SourceHandle {
    spawn("stdin", |ctx| {
        if !ctx.send(SourceEvent::Connected("stdin (sensor stream --raw)".into())) {
            return;
        }
        for line in std::io::stdin().lines() {
            let Ok(line) = line else { break };
            if let Some(report) = parse_sensor_line(&line)
                && !ctx.report(report)
            {
                return;
            }
        }
        ctx.send(SourceEvent::Disconnected("end of input".into()));
    })
}

/// An opened board, as seen by the reconnect loop.
#[cfg(any(test, feature = "hid"))]
trait Device {
    /// For [`SourceEvent::Connected`].
    fn description(&self) -> String;
    /// Reads one report into `buf`: `Ok(0)` on timeout, `Err(reason)` if the board is lost.
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, String>;
}

/// The reconnect loop of the HID source: open, read until lost, retry every `retry`.
#[cfg(any(test, feature = "hid"))]
fn run_device<D: Device>(ctx: &Ctx, mut open: impl FnMut() -> Result<D, String>, retry: Duration) {
    let mut last_reason: Option<String> = None;
    let mut buf = [0u8; 65];
    while !ctx.stopped() {
        let reason = match open() {
            Ok(mut dev) => {
                if !ctx.send(SourceEvent::Connected(dev.description())) {
                    return;
                }
                loop {
                    match dev.read(&mut buf) {
                        Ok(0) if ctx.stopped() => return,
                        Ok(0) => {}
                        Ok(n) => {
                            if !ctx.report(buf[..n].to_vec()) {
                                return;
                            }
                        }
                        Err(e) => break e,
                    }
                }
            }
            Err(e) => e,
        };
        if last_reason.as_deref() != Some(reason.as_str()) {
            if !ctx.send(SourceEvent::Disconnected(reason.clone())) {
                return;
            }
            last_reason = Some(reason);
        }
        if !ctx.sleep_until(Instant::now() + retry) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    fn samples(times: &[f64]) -> Vec<Sample> {
        times
            .iter()
            .zip(0u8..)
            .map(|(&time_s, i)| Sample {
                time_s,
                phase: None,
                report: vec![i],
            })
            .collect()
    }

    fn reports(events: &[SourceEvent]) -> Vec<(u8, f64)> {
        events
            .iter()
            .filter_map(|e| match e {
                SourceEvent::Report { data, time_s } => Some((data[0], *time_s)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn replay_keeps_pace_and_ends() {
        let h = spawn_replay("test", samples(&[10.0, 10.05, 10.15]), false);
        let events: Vec<_> = h.events.iter().collect();
        assert_eq!(events[0], SourceEvent::Connected("replay test".into()));
        assert_eq!(
            events.last(),
            Some(&SourceEvent::Disconnected("end of recording".into()))
        );
        let r = reports(&events);
        assert_eq!(r.iter().map(|r| r.0).collect::<Vec<_>>(), [0, 1, 2]);
        // Paced like the recording (relative to its first sample), with some scheduler slack.
        assert!(r[0].1 < 0.04, "{r:?}");
        assert!((0.05..0.09).contains(&(r[1].1 - r[0].1)), "{r:?}");
        assert!((0.15..0.19).contains(&(r[2].1 - r[0].1)), "{r:?}");
        assert!(h.now_s() >= r[2].1);
    }

    #[test]
    fn replay_loops_without_the_stale_first_report() {
        let h = spawn_replay("loop", samples(&[0.0, 0.01, 0.02]), true);
        let r: Vec<_> = reports(&h.events.iter().take(8).collect::<Vec<_>>());
        assert_eq!(
            r.iter().map(|r| r.0).collect::<Vec<_>>(),
            [0, 1, 2, 1, 2, 1, 2]
        );
        let gap = r[3].1 - r[2].1;
        assert!((0.03..0.07).contains(&gap), "loop gap {gap}");
        assert!(r.windows(2).all(|w| w[1].1 >= w[0].1), "monotonic: {r:?}");
    }

    #[test]
    fn dropping_the_handle_stops_the_thread() {
        let (done_tx, done_rx) = mpsc::channel();
        let h = spawn("sleepy", move |ctx| {
            let finished = ctx.sleep_until(Instant::now() + Duration::from_secs(10));
            done_tx.send(finished).unwrap();
        });
        let t = Instant::now();
        drop(h);
        let finished = done_rx.recv_timeout(Duration::from_millis(500));
        assert_eq!(finished, Ok(false), "thread did not stop");
        assert!(t.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn empty_replay_connects_and_ends() {
        let h = spawn_replay("empty", Vec::new(), true);
        let events: Vec<_> = h.events.iter().collect();
        assert_eq!(events.len(), 2);
    }

    /// A fake board: each `open` takes the next script entry.
    struct Fake {
        reads: VecDeque<Result<usize, String>>,
    }

    impl Device for Fake {
        fn description(&self) -> String {
            "fake".into()
        }
        fn read(&mut self, buf: &mut [u8]) -> Result<usize, String> {
            let r = self.reads.pop_front().unwrap_or(Err("lost".into()));
            if let Ok(n) = r {
                buf[..n].fill(7);
            }
            r
        }
    }

    #[test]
    fn hid_loop_reconnects_and_reports_changed_reasons_once() {
        let opens: Arc<Mutex<VecDeque<Result<Fake, String>>>> = Arc::new(Mutex::new(
            [
                Err("missing".into()),
                Err("missing".into()),
                Ok(Fake {
                    reads: [Ok(0), Ok(64), Ok(64)].into(),
                }),
                Err("missing".into()),
                Ok(Fake {
                    reads: [Ok(64)].into(),
                }),
            ]
            .into(),
        ));
        let script = Arc::clone(&opens);
        let h = spawn("fake", move |ctx| {
            run_device(
                ctx,
                || {
                    script
                        .lock()
                        .unwrap()
                        .pop_front()
                        .unwrap_or(Err("done".into()))
                },
                Duration::from_millis(1),
            );
        });
        let short = |e: SourceEvent| match e {
            SourceEvent::Report { data, .. } => format!("report {}", data.len()),
            SourceEvent::Connected(s) => format!("connected {s}"),
            SourceEvent::Disconnected(s) => format!("disconnected {s}"),
        };
        let got: Vec<_> = h.events.iter().take(9).map(short).collect();
        assert_eq!(
            got,
            [
                "disconnected missing",
                "connected fake",
                "report 64",
                "report 64",
                "disconnected lost",
                "disconnected missing",
                "connected fake",
                "report 64",
                "disconnected lost",
            ]
        );
    }
}
