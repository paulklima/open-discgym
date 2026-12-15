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
//!   ended, always after a `Disconnected` with the reason. The HID source never ends on
//!   its own; it keeps retrying.
//!
//! # Stopping
//!
//! Dropping the [`SourceHandle`] tells the thread to stop. It is not joined, so dropping
//! never blocks; the thread ends after its current read: on the board within one report
//! period while it sends, and within the 200 ms read timeout when it is silent. A stdin
//! source ends at its next line (a blocking read of stdin cannot be interrupted).
//!
//! # Reconnect (HID)
//!
//! If the board is missing, cannot be opened or disappears, the source sends
//! `Disconnected` and tries to open it again every [`RETRY_EVERY`]. After re-plugging it
//! sends `Connected` again. The source never writes to the device.

use std::io::{BufRead, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use crate::replay::{MAX_TIME_S, Sample, parse_sensor_line};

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

/// Longest line the stdin source keeps; longer lines are skipped (a `sensor` line is
/// about 300 bytes), so input without newlines cannot grow memory without bound.
const MAX_LINE: u64 = 64 * 1024;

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

/// When each sample of a replay is due, as offsets from the start of the source.
///
/// Sample `i` of the first pass is due at `time_s[i] - time_s[0]`. With `looped`, every
/// further pass skips the stale first sample and starts so that sample 1 follows the last
/// sample after [`LOOP_GAP`]. Yields `(sample index, offset)`, or an error once an offset no
/// longer fits into a [`Duration`].
#[derive(Debug, Clone)]
struct ReplayPlan {
    offsets: Vec<Duration>,
    looped: bool,
    base: Duration,
    next: usize,
    failed: bool,
}

impl ReplayPlan {
    /// Checks the sample times: finite, never going backwards and at most [`MAX_TIME_S`]
    /// after the first one. The limit keeps the behaviour the same on every OS: how far an
    /// `Instant` reaches differs (on Windows, start + 1e19 s is still valid).
    fn new(samples: &[Sample], looped: bool) -> Result<Self, String> {
        let t0 = samples.first().map_or(0.0, |s| s.time_s);
        let max = Duration::from_secs_f64(MAX_TIME_S);
        let mut prev = Duration::ZERO;
        let offsets = samples
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let d = Duration::try_from_secs_f64(s.time_s - t0)
                    .ok()
                    .filter(|d| *d >= prev && *d <= max)
                    .ok_or_else(|| format!("invalid time {} of sample {i}", s.time_s))?;
                prev = d;
                Ok(d)
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            offsets,
            looped,
            base: Duration::ZERO,
            next: 0,
            failed: false,
        })
    }
}

impl Iterator for ReplayPlan {
    type Item = Result<(usize, Duration), String>;

    fn next(&mut self) -> Option<Self::Item> {
        let n = self.offsets.len();
        if self.failed {
            return None;
        }
        if self.next == n {
            if !self.looped || n < 2 {
                return None;
            }
            let shift = self.offsets[n - 1]
                .checked_add(LOOP_GAP)
                .and_then(|d| d.checked_sub(self.offsets[1]))
                .and_then(|d| d.checked_add(self.base));
            let Some(base) = shift else {
                self.failed = true;
                return Some(Err("replay time out of range".into()));
            };
            self.base = base;
            self.next = 1;
        }
        let i = self.next;
        self.next += 1;
        let step = self.base.checked_add(self.offsets[i]).map(|d| (i, d));
        self.failed = step.is_none();
        Some(step.ok_or_else(|| "replay time out of range".into()))
    }
}

/// Plays a recording at real-time pace (the differences of [`Sample::time_s`]).
///
/// Sends `Connected("replay <label>")` first. Without `looped` it sends
/// `Disconnected("end of recording")` after the last sample and closes the channel. With
/// `looped` it starts over after one report period, skipping the recording's first
/// (stale) report on every repeat so the stream looks like one long session.
///
/// A sample is never sent before its time: its `time_s` is at least its offset from the
/// first sample. If the times are not finite, go backwards or lie more than
/// [`MAX_TIME_S`] after the first one, only `Disconnected("replay <label>: invalid time …")`
/// is sent; if a looped replay runs past what the clock can hold, it ends with
/// `Disconnected("replay <label>: replay time out of range")`.
/// [`replay::parse_csv`](crate::replay::parse_csv) rejects such recordings already.
///
/// # Panics
/// If the operating system cannot start a thread.
#[must_use]
pub fn spawn_replay(label: &str, samples: Vec<Sample>, looped: bool) -> SourceHandle {
    let label = label.to_owned();
    spawn("replay", move |ctx| {
        let plan = match ReplayPlan::new(&samples, looped) {
            Ok(plan) => plan,
            Err(e) => {
                ctx.send(SourceEvent::Disconnected(format!("replay {label}: {e}")));
                return;
            }
        };
        if !ctx.send(SourceEvent::Connected(format!("replay {label}"))) {
            return;
        }
        for step in plan {
            let due = step.and_then(|(i, offset)| {
                ctx.start
                    .checked_add(offset)
                    .map(|due| (i, due))
                    .ok_or_else(|| "replay time out of range".to_owned())
            });
            match due {
                Ok((i, due)) => {
                    if !ctx.sleep_until(due) || !ctx.report(samples[i].report.clone()) {
                        return;
                    }
                }
                Err(e) => {
                    ctx.send(SourceEvent::Disconnected(format!("replay {label}: {e}")));
                    return;
                }
            }
        }
        ctx.send(SourceEvent::Disconnected("end of recording".into()));
    })
}

/// Reads JSON lines of `sensor stream --raw` from stdin (see
/// [`parse_sensor_line`]); lines without a report and lines that are not UTF-8 are
/// skipped.
///
/// Sends `Connected("stdin (sensor stream --raw)")` first and
/// `Disconnected("end of input")` at the end of stdin (or `Disconnected("stdin (…): <error>")`
/// on a read error), then closes the channel.
///
/// Stdin is single-use: the thread holds stdin while it waits for a line, so after the
/// handle is dropped it still takes the next line before it ends. Start at most one stdin
/// source per process.
///
/// # Panics
/// If the operating system cannot start a thread.
#[must_use]
pub fn spawn_stdin() -> SourceHandle {
    spawn_lines("stdin", "stdin (sensor stream --raw)", || {
        std::io::stdin().lock()
    })
}

/// The stdin source on any reader, opened in the thread.
fn spawn_lines<R: BufRead>(
    name: &str,
    description: &'static str,
    open: impl FnOnce() -> R + Send + 'static,
) -> SourceHandle {
    spawn(name, move |ctx| {
        if !ctx.send(SourceEvent::Connected(description.into())) {
            return;
        }
        let mut reader = open();
        let mut buf = Vec::new();
        let mut too_long = false; // inside a line longer than MAX_LINE
        loop {
            buf.clear();
            match (&mut reader).take(MAX_LINE).read_until(b'\n', &mut buf) {
                Ok(0) => break,
                Ok(_) => {
                    let complete = buf.ends_with(b"\n");
                    let skip = too_long || !complete && buf.len() as u64 == MAX_LINE;
                    too_long = skip && !complete;
                    if !skip
                        && let Some(report) =
                            std::str::from_utf8(&buf).ok().and_then(parse_sensor_line)
                        && !ctx.report(report)
                    {
                        return;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    ctx.send(SourceEvent::Disconnected(format!("{description}: {e}")));
                    return;
                }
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
    /// Reads one report into `buf`: `Ok(0)` on timeout (it must not block much longer
    /// than a report period, so stop requests are noticed), `Err(reason)` if the board is lost.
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
                // a new session: report its loss even if the reason is the same as before
                last_reason = None;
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

    /// All events until the channel closes, or panics after a generous deadline (a lost
    /// event must fail the test, not hang it).
    fn all_events(h: &SourceHandle, at_most: usize) -> Vec<SourceEvent> {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut out = Vec::new();
        while out.len() < at_most {
            let left = deadline.saturating_duration_since(Instant::now());
            match h.events.recv_timeout(left) {
                Ok(e) => out.push(e),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => panic!("timeout after {out:?}"),
            }
        }
        out
    }

    fn ms(v: &[(usize, u64)]) -> Vec<Result<(usize, Duration), String>> {
        v.iter()
            .map(|&(i, m)| Ok((i, Duration::from_millis(m))))
            .collect()
    }

    #[test]
    fn replay_plan_follows_the_recording() {
        let plan = ReplayPlan::new(&samples(&[10.0, 10.05, 10.15]), false).unwrap();
        assert_eq!(plan.collect::<Vec<_>>(), ms(&[(0, 0), (1, 50), (2, 150)]));
    }

    #[test]
    fn replay_plan_loops_without_the_stale_first_report() {
        // sample 1 follows the last sample after LOOP_GAP (33 ms): 20 + 33 = 53 ms
        let plan = ReplayPlan::new(&samples(&[0.0, 0.01, 0.02]), true).unwrap();
        assert_eq!(
            plan.take(7).collect::<Vec<_>>(),
            ms(&[
                (0, 0),
                (1, 10),
                (2, 20),
                (1, 53),
                (2, 63),
                (1, 96),
                (2, 106)
            ])
        );
        let single = ReplayPlan::new(&samples(&[3.0]), true).unwrap();
        assert_eq!(single.collect::<Vec<_>>(), ms(&[(0, 0)]));
    }

    #[test]
    fn replay_plan_rejects_bad_times() {
        for times in [
            [0.0, f64::NAN],
            [0.0, f64::INFINITY],
            [0.0, 1e30],
            [0.0, 1e19],
            [5.0, 5.0 + MAX_TIME_S + 1.0],
            [1.0, 0.5],
            [f64::NAN, 1.0],
        ] {
            let e = ReplayPlan::new(&samples(&times), false).unwrap_err();
            assert!(e.starts_with("invalid time"), "{times:?}: {e}");
        }
        assert!(ReplayPlan::new(&samples(&[5.0, 5.0 + MAX_TIME_S]), false).is_ok());
        // offsets that overflow while looping end the plan with an error (built directly:
        // `new` does not accept offsets this large)
        let s = Duration::from_secs;
        let plan = ReplayPlan {
            offsets: vec![
                s(0),
                s(10_000_000_000_000_000_000),
                s(18_000_000_000_000_000_000),
            ],
            looped: true,
            base: Duration::ZERO,
            next: 0,
            failed: false,
        };
        let steps: Vec<_> = plan.take(10).collect();
        assert_eq!(steps.len(), 5, "{steps:?}");
        assert_eq!(steps[4], Err("replay time out of range".into()));
    }

    #[test]
    fn replay_keeps_pace_and_ends() {
        // Only bounds that hold under any load: a report is never early (the source
        // sleeps until it is due), reports keep their order, and the source ends.
        let h = spawn_replay("test", samples(&[10.0, 10.05, 10.15]), false);
        let events = all_events(&h, 10);
        assert_eq!(events[0], SourceEvent::Connected("replay test".into()));
        assert_eq!(
            events.last(),
            Some(&SourceEvent::Disconnected("end of recording".into()))
        );
        let r = reports(&events);
        assert_eq!(r.iter().map(|r| r.0).collect::<Vec<_>>(), [0, 1, 2]);
        for ((_, t), due) in r.iter().zip([0.0, 0.05, 0.15]) {
            assert!(*t >= due, "{r:?}");
        }
        assert!(r.windows(2).all(|w| w[1].1 >= w[0].1), "{r:?}");
        assert!(h.now_s() >= r[2].1);
    }

    #[test]
    fn replay_loops_without_the_stale_first_report() {
        let h = spawn_replay("loop", samples(&[0.0, 0.01, 0.02]), true);
        let r = reports(&all_events(&h, 8));
        assert_eq!(
            r.iter().map(|r| r.0).collect::<Vec<_>>(),
            [0, 1, 2, 1, 2, 1, 2]
        );
        for ((_, t), due) in r.iter().zip([0.0, 0.01, 0.02, 0.053, 0.063, 0.096, 0.106]) {
            assert!(*t >= due, "{r:?}");
        }
        assert!(r.windows(2).all(|w| w[1].1 >= w[0].1), "monotonic: {r:?}");
    }

    #[test]
    fn replay_with_bad_times_ends_with_a_reason() {
        let h = spawn_replay("bad", samples(&[0.0, f64::INFINITY]), false);
        assert_eq!(
            all_events(&h, 10),
            [SourceEvent::Disconnected(
                "replay bad: invalid time inf of sample 1".into()
            )]
        );
        // fits a Duration (and on Windows even the clock) but is beyond MAX_TIME_S: rejected
        // up front on every OS instead of sleeping for ages
        let h = spawn_replay("far", samples(&[0.0, 1e19]), false);
        assert_eq!(
            all_events(&h, 10),
            [SourceEvent::Disconnected(
                "replay far: invalid time 10000000000000000000 of sample 1".into()
            )]
        );
    }

    #[test]
    fn stdin_source_reads_sensor_lines() {
        let report = "00".repeat(64);
        let mut input = Vec::new();
        input.extend_from_slice(format!("{{\"report\": \"{report}\"}}\nnot json\n").as_bytes());
        // a line that is not UTF-8 is skipped, not the end of the input
        input.extend_from_slice(b"\xff\xfe\n{\"report\": \"0102\"}\n");
        // an overlong line (here a valid report followed by padding) is skipped whole
        input.extend_from_slice(b"{\"report\": \"0303\"}");
        input.extend(std::iter::repeat_n(b' ', 2 * 64 * 1024 + 10));
        input.push(b'\n');
        // the last line may lack its newline
        input.extend_from_slice(format!("{{\"report\": \"{report}\"}}").as_bytes());
        let h = spawn_lines("stdin-test", "stdin (test)", move || {
            std::io::Cursor::new(input)
        });
        let events = all_events(&h, 10);
        assert_eq!(events[0], SourceEvent::Connected("stdin (test)".into()));
        let lens: Vec<_> = events[1..events.len() - 1]
            .iter()
            .map(|e| match e {
                SourceEvent::Report { data, .. } => data.len(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(lens, [64, 2, 64]);
        assert_eq!(
            events.last(),
            Some(&SourceEvent::Disconnected("end of input".into()))
        );
    }

    #[test]
    fn stdin_source_reports_read_errors() {
        struct Broken;
        impl std::io::Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("broken pipe"))
            }
        }
        let h = spawn_lines("stdin-test", "stdin (test)", || {
            std::io::BufReader::new(Broken)
        });
        assert_eq!(
            all_events(&h, 10),
            [
                SourceEvent::Connected("stdin (test)".into()),
                SourceEvent::Disconnected("stdin (test): broken pipe".into())
            ]
        );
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
        let got: Vec<_> = all_events(&h, 13).into_iter().map(short).collect();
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
                // the same loss again after a successful reconnect is reported again
                "connected fake",
                "report 64",
                "disconnected lost",
                "disconnected done",
            ]
        );
    }
}
