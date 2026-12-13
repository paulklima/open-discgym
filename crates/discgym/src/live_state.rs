// SPDX-License-Identifier: MIT OR Apache-2.0
//! State of a live view, fed by [`SourceEvent`]s; no Bevy, so it is tested headless.

use discgym_core::source::SourceEvent;
use discgym_core::{Frame, Pipeline, PipelineParams, Status, Tilt};

use crate::view::{RateMeter, Trace};

/// How a source ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// After saying why (end of a recording or of stdin).
    Normal,
    /// Without saying why: its thread died.
    Failed,
}

/// Everything the live view shows, updated from the source events.
#[derive(Debug, Clone)]
pub(crate) struct LiveState {
    /// One pipeline per connection: replaced on every [`SourceEvent::Connected`].
    pipeline: Pipeline,
    /// Description of the source from the last `Connected`.
    pub(crate) source: String,
    /// Reason from the last `Disconnected`, cleared on `Connected`.
    pub(crate) disconnected: Option<String>,
    /// The source closed its channel (end of a recording or of stdin), and how.
    pub(crate) ended: Option<End>,
    /// The source plays a recording (set by whoever started it, not read from its name).
    pub(crate) replay: bool,
    /// The last event was a `Disconnected` (a source says why before it ends).
    said_goodbye: bool,
    /// Last processed report of the current connection.
    pub(crate) last: Option<Frame>,
    /// Shock reports since the start.
    pub(crate) shocks: u64,
    /// Time of the last shock report (source clock).
    pub(crate) last_shock_s: Option<f64>,
    /// Last report of the current connection that could not be processed.
    pub(crate) last_error: Option<String>,
    /// Reports that could not be processed (skipped) since the start.
    pub(crate) bad_reports: u64,
    trace: Trace,
    rate: RateMeter,
    now_s: f64,
}

impl Default for LiveState {
    fn default() -> Self {
        Self {
            pipeline: Pipeline::new(PipelineParams::default()),
            source: "waiting for the source".into(),
            disconnected: None,
            ended: None,
            replay: false,
            said_goodbye: false,
            last: None,
            shocks: 0,
            last_shock_s: None,
            last_error: None,
            bad_reports: 0,
            trace: Trace::default(),
            rate: RateMeter::default(),
            now_s: 0.0,
        }
    }
}

impl LiveState {
    /// Processes one event of the source.
    pub(crate) fn handle(&mut self, event: SourceEvent) {
        self.said_goodbye = matches!(event, SourceEvent::Disconnected(_));
        match event {
            SourceEvent::Connected(what) => {
                // A new connection starts a new pipeline: its first report is stale.
                self.pipeline = Pipeline::new(PipelineParams::default());
                self.source = what;
                self.disconnected = None;
                self.last = None;
                self.last_error = None;
                self.trace.clear();
                self.rate.clear();
            }
            SourceEvent::Disconnected(why) => self.disconnected = Some(why),
            SourceEvent::Report { data, time_s } => {
                self.rate.push(time_s);
                match self.pipeline.push(&data, time_s) {
                    Ok(Some(f)) => {
                        if f.shock {
                            self.shocks += 1;
                            self.last_shock_s = Some(time_s);
                        } else if f.status == Status::Ok {
                            self.trace.push(time_s, f.smooth);
                        }
                        self.last = Some(f);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        self.bad_reports += 1;
                        self.last_error = Some(e.to_string());
                    }
                }
            }
        }
    }

    /// A live state for a source that plays a recording (`replay`) or not.
    pub(crate) fn new(replay: bool) -> Self {
        Self {
            replay,
            ..Self::default()
        }
    }

    /// The source closed its channel. Without a `Disconnected` just before, it stopped
    /// unexpectedly ([`End::Failed`]).
    pub(crate) fn end(&mut self) {
        if self.ended.is_none() {
            self.ended = Some(if self.said_goodbye {
                End::Normal
            } else {
                End::Failed
            });
        }
    }

    /// Advances the clock to `now_s` (source clock): ages the trace and the rate meter.
    pub(crate) fn tick(&mut self, now_s: f64) {
        self.now_s = now_s;
        self.trace.prune(now_s);
        self.rate.prune(now_s);
    }

    /// Current time on the source clock, as of the last [`tick`](Self::tick).
    pub(crate) fn now_s(&self) -> f64 {
        self.now_s
    }

    /// Status at the time of the last [`tick`](Self::tick) (includes "no data").
    pub(crate) fn status(&self) -> Status {
        self.pipeline.status_at(self.now_s)
    }

    /// Forgets the zero point and searches a new one; clears the trace.
    pub(crate) fn recalibrate(&mut self) {
        self.pipeline.recalibrate();
        self.trace.clear();
    }

    /// Measured report rate.
    pub(crate) fn rate_hz(&self) -> Option<f64> {
        self.rate.rate_hz()
    }

    /// Trace points with their opacity, oldest first.
    pub(crate) fn trace(&self) -> impl Iterator<Item = (Tilt, f32)> + '_ {
        self.trace.faded(self.now_s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use discgym_core::REPORT_LEN;

    /// A report with raw values (a, b); (265, 196) is about level.
    fn report(a: i16, b: i16, time_s: f64) -> SourceEvent {
        let mut d = vec![0u8; REPORT_LEN];
        d[0..2].copy_from_slice(&a.to_be_bytes());
        d[2..4].copy_from_slice(&b.to_be_bytes());
        SourceEvent::Report { data: d, time_s }
    }

    /// Feeds `n` level reports at 30 Hz from `t0`; returns the time after the last one.
    fn feed_level(s: &mut LiveState, t0: f64, n: u32) -> f64 {
        let mut t = t0;
        for i in 0..n {
            t = t0 + f64::from(i) / 30.0;
            s.handle(report(265, 196, t));
            s.tick(t);
        }
        t
    }

    #[test]
    fn calibrates_then_ok_with_trace_and_rate() {
        let mut s = LiveState::default();
        s.handle(SourceEvent::Connected("test".into()));
        assert_eq!(s.source, "test");
        s.tick(0.0);
        assert_eq!(s.status(), Status::NoData);
        let t = feed_level(&mut s, 0.0, 5);
        assert_eq!(s.status(), Status::NotCalibrated);
        let t = feed_level(&mut s, t + 1.0 / 30.0, 60);
        assert_eq!(s.status(), Status::Ok);
        assert!(s.trace().count() > 10);
        let r = s.rate_hz().unwrap();
        assert!((r - 30.0).abs() < 0.5, "{r}");
        s.tick(t + 1.0);
        assert_eq!(s.status(), Status::NoData);
        assert_eq!(s.rate_hz(), None);
    }

    #[test]
    fn reconnect_starts_a_new_pipeline() {
        let mut s = LiveState::default();
        s.handle(SourceEvent::Connected("a".into()));
        let t = feed_level(&mut s, 0.0, 60);
        assert_eq!(s.status(), Status::Ok);
        s.handle(SourceEvent::Disconnected("board unplugged".into()));
        assert_eq!(s.disconnected.as_deref(), Some("board unplugged"));
        s.handle(SourceEvent::Connected("b".into()));
        assert_eq!(s.disconnected, None);
        assert!(s.last.is_none());
        assert_eq!(s.trace().count(), 0);
        // The first report after reconnecting is discarded; no zero point yet.
        s.handle(report(265, 196, t + 1.0));
        s.tick(t + 1.0);
        assert!(s.last.is_none());
        assert_eq!(s.status(), Status::NotCalibrated);
    }

    #[test]
    fn shocks_are_counted_and_not_traced() {
        let mut s = LiveState::default();
        s.handle(SourceEvent::Connected("a".into()));
        let t = feed_level(&mut s, 0.0, 60);
        let before = s.trace().count();
        let held = s.last.unwrap().smooth;
        // Raw a = 775 is 90° on x: far beyond the shock threshold.
        s.handle(report(775, 196, t + 0.033));
        s.tick(t + 0.033);
        assert_eq!(s.shocks, 1);
        assert_eq!(s.last_shock_s, Some(t + 0.033));
        assert_eq!(s.last.unwrap().smooth, held);
        assert_eq!(s.trace().count(), before);
    }

    #[test]
    fn recalibrate_and_errors_and_end() {
        let mut s = LiveState::default();
        s.handle(SourceEvent::Connected("a".into()));
        let t = feed_level(&mut s, 0.0, 60);
        s.recalibrate();
        assert_eq!(s.status(), Status::NotCalibrated);
        assert_eq!(s.trace().count(), 0);
        s.handle(SourceEvent::Report {
            data: vec![0; 3],
            time_s: t + 0.033,
        });
        assert!(s.last_error.is_some());
        assert_eq!(s.bad_reports, 1);
        s.handle(SourceEvent::Disconnected("end of recording".into()));
        s.end();
        assert_eq!(s.ended, Some(End::Normal));
        s.end();
        assert_eq!(
            s.ended,
            Some(End::Normal),
            "ending twice keeps the first verdict"
        );
    }

    #[test]
    fn bad_report_is_cleared_on_reconnect_but_counted() {
        let mut s = LiveState::default();
        s.handle(SourceEvent::Connected("a".into()));
        s.handle(SourceEvent::Report {
            data: vec![0; 3],
            time_s: 0.0,
        });
        assert!(s.last_error.is_some());
        s.handle(SourceEvent::Connected("b".into()));
        assert_eq!(s.last_error, None);
        assert_eq!(s.bad_reports, 1);
    }

    #[test]
    fn source_ending_without_a_reason_has_failed() {
        let mut s = LiveState::new(true);
        assert!(s.replay);
        s.handle(SourceEvent::Connected("replay x".into()));
        feed_level(&mut s, 0.0, 3);
        s.end();
        assert_eq!(s.ended, Some(End::Failed));
        assert!(!LiveState::default().replay);
    }

    #[test]
    fn live_hand_recording_reaches_ok_and_counts_shocks() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../recordings/live-hand-20261213.csv");
        let text = std::fs::read_to_string(path).unwrap();
        let samples = discgym_core::replay::parse_csv(&text).unwrap();
        let mut expected = Pipeline::new(PipelineParams::default());
        let mut expected_shocks = 0;
        let mut s = LiveState::default();
        s.handle(SourceEvent::Connected("replay".into()));
        let mut seen_ok = false;
        for x in &samples {
            if let Some(f) = expected.push(&x.report, x.time_s).unwrap() {
                expected_shocks += u64::from(f.shock);
            }
            s.handle(SourceEvent::Report {
                data: x.report.clone(),
                time_s: x.time_s,
            });
            s.tick(x.time_s);
            seen_ok |= s.status() == Status::Ok;
            if s.status() == Status::Ok {
                assert!(s.trace().count() > 0);
            }
        }
        assert!(seen_ok);
        assert_eq!(s.shocks, expected_shocks);
        let r = s.rate_hz().unwrap();
        assert!((25.0..35.0).contains(&r), "{r}");
    }
}
