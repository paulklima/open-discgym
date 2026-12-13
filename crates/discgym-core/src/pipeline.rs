// SPDX-License-Identifier: MIT OR Apache-2.0
//! The processing chain from report bytes to what live view, games and joystick use:
//! discard the stale first report, degrees, zero point, shock flag, One-Euro smoothing,
//! and the "no data" status.

use crate::filter::{OneEuro, OneEuroParams};
use crate::zero::{ZeroParams, ZeroSearch, ZeroState};
use crate::{RawReport, ReportError, Tilt};

/// Tilt beyond this (degrees, either axis) is impossible for a board lying on the floor
/// (mechanical stops about ±11–12.5° relative to the board's rest position; hitting a stop by
/// hand briefly reads up to 13.2°), so it comes from acceleration: a push, a tap, stepping
/// off, or the board being lifted.
///
/// Once a zero point exists, the tilt **relative to the zero point** (`deg`) is checked, so
/// a floor that is not level (the zero search accepts up to ±5°) does not move the stops
/// towards the threshold. Before that, the absolute tilt is checked.
///
/// Hypothesis: taps that stay below this (live test: up to 4.8°, jumps of 3–7° per report)
/// last only 1–3 reports, are harmless for live use and are not flagged.
pub const SHOCK_TILT_DEG: f64 = 15.0;

/// Without a report for this long, the status becomes [`Status::NoData`] (the board sends at 30 Hz).
pub const NO_DATA_AFTER_S: f64 = 0.5;

/// Parameters of the [`Pipeline`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PipelineParams {
    /// Live smoothing.
    pub filter: OneEuroParams,
    /// Zero-point search.
    pub zero: ZeroParams,
}

/// Overall state of the signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Zero point set, data arriving.
    Ok,
    /// No zero point yet: the board has not been still long enough.
    NotCalibrated,
    /// No zero point yet: the board is still but not lying level.
    NotLevel,
    /// No report for more than [`NO_DATA_AFTER_S`].
    NoData,
}

/// One processed report.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Sequence number of the report since the pipeline started (the discarded first report is 0).
    pub seq: u64,
    /// Time of the report in seconds (source clock).
    pub time_s: f64,
    /// Raw values.
    pub raw: RawReport,
    /// Tilt against gravity, unfiltered, without zero point.
    pub absolute: Tilt,
    /// Tilt relative to the zero point, unfiltered (= `absolute` while there is no zero point).
    pub deg: Tilt,
    /// `deg` smoothed with the One-Euro filter. Holds its last value during a shock.
    pub smooth: Tilt,
    /// Zero point (absolute tilt at rest), if found.
    pub zero: Option<Tilt>,
    /// Status after this report.
    pub status: Status,
    /// The report is a shock (see [`SHOCK_TILT_DEG`]).
    pub shock: bool,
}

/// Processing chain for one board.
#[derive(Debug, Clone)]
pub struct Pipeline {
    params: PipelineParams,
    seq: u64,
    zero: Option<Tilt>,
    search: ZeroSearch,
    /// Reports left during which the status stays [`Status::NotLevel`] after the last
    /// still-but-tilted window.
    not_level_left: usize,
    fx: OneEuro,
    fy: OneEuro,
    smooth: Option<Tilt>,
    /// Time of the last report that updated the filters.
    last_filter_s: Option<f64>,
    last_time_s: Option<f64>,
    bad_reports: u64,
}

fn beyond_shock(t: Tilt) -> bool {
    t.x_deg.abs() > SHOCK_TILT_DEG || t.y_deg.abs() > SHOCK_TILT_DEG
}

impl Pipeline {
    /// A new pipeline without zero point. Invalid parameters are replaced by their
    /// defaults ([`ZeroParams::sanitized`], [`OneEuroParams::sanitized`]), so this never
    /// panics.
    #[must_use]
    pub fn new(params: PipelineParams) -> Self {
        let params = PipelineParams {
            filter: params.filter.sanitized(),
            zero: params.zero.sanitized(),
        };
        Self {
            params,
            seq: 0,
            zero: None,
            search: ZeroSearch::new(params.zero),
            not_level_left: 0,
            fx: OneEuro::new(params.filter),
            fy: OneEuro::new(params.filter),
            smooth: None,
            last_filter_s: None,
            last_time_s: None,
            bad_reports: 0,
        }
    }

    /// The parameters in use (after replacing invalid values).
    #[must_use]
    pub fn params(&self) -> PipelineParams {
        self.params
    }

    /// Forgets the zero point and searches a new one (e.g. a "calibrate" button). The
    /// smoothed value starts fresh.
    pub fn recalibrate(&mut self) {
        self.zero = None;
        self.not_level_left = 0;
        self.search = ZeroSearch::new(self.params.zero);
        self.reset_filter();
    }

    fn reset_filter(&mut self) {
        self.fx.reset();
        self.fy.reset();
        self.smooth = None;
        self.last_filter_s = None;
    }

    /// Number of reports with the wrong length so far. They are rejected by [`Self::push`]
    /// and do not count as data for [`Self::status_at`], so a board that only sends such
    /// reports shows [`Status::NoData`]; this counter tells the two cases apart.
    #[must_use]
    pub fn bad_reports(&self) -> u64 {
        self.bad_reports
    }

    /// Processes one report. Returns `Ok(None)` for the first report, which is stale
    /// (it was waiting in the device buffer) and is discarded.
    ///
    /// Smoothing uses the report times: a gap of about two report periods (a dropped
    /// report) counts as two periods, and after a gap longer than [`NO_DATA_AFTER_S`] the
    /// smoothing starts fresh. At a steady 30 Hz this is the plain One-Euro filter.
    ///
    /// During a shock `smooth` holds its last value. If there is none yet (first frame,
    /// after [`Self::recalibrate`], a new zero point or a long gap), `smooth` is the zero
    /// point itself (0°, 0°) and the shock does not enter the filter.
    ///
    /// # Errors
    /// [`ReportError`] if the report has the wrong length (counted in [`Self::bad_reports`]).
    pub fn push(&mut self, report: &[u8], time_s: f64) -> Result<Option<Frame>, ReportError> {
        let raw = RawReport::parse(report).inspect_err(|_| self.bad_reports += 1)?;
        let seq = self.seq;
        self.seq += 1;
        self.last_time_s = Some(time_s);
        if seq == 0 {
            return Ok(None);
        }
        let absolute = Tilt::from_raw(&raw);

        if self.zero.is_none() {
            match self.search.push(absolute) {
                ZeroState::Found(z) => {
                    self.zero = Some(z);
                    self.not_level_left = 0;
                    self.reset_filter(); // the smoothed signal starts fresh at the new reference
                }
                ZeroState::NotLevel => self.not_level_left = self.params.zero.window,
                ZeroState::Searching => {
                    self.not_level_left = self.not_level_left.saturating_sub(1);
                }
            }
        }
        let zero = self.zero.unwrap_or(Tilt {
            x_deg: 0.0,
            y_deg: 0.0,
        });
        let deg = Tilt {
            x_deg: absolute.x_deg - zero.x_deg,
            y_deg: absolute.y_deg - zero.y_deg,
        };
        let shock = beyond_shock(if self.zero.is_some() { deg } else { absolute });

        let smooth = match (shock, self.smooth) {
            (true, Some(last)) => last,
            (true, None) => Tilt {
                x_deg: 0.0,
                y_deg: 0.0,
            },
            (false, _) => {
                let periods = self.periods_since_last_filter(time_s);
                let s = Tilt {
                    x_deg: self.fx.update_after(deg.x_deg, periods),
                    y_deg: self.fy.update_after(deg.y_deg, periods),
                };
                self.smooth = Some(s);
                self.last_filter_s = Some(time_s);
                s
            }
        };

        Ok(Some(Frame {
            seq,
            time_s,
            raw,
            absolute,
            deg,
            smooth,
            zero: self.zero,
            status: self.calibration_status(),
            shock,
        }))
    }

    /// Report periods since the last filter update, rounded so that the jitter of a steady
    /// 30 Hz stream counts as exactly one period. Resets the filter after a long gap.
    fn periods_since_last_filter(&mut self, time_s: f64) -> f64 {
        let Some(last) = self.last_filter_s else {
            return 1.0;
        };
        let dt = time_s - last;
        if dt <= NO_DATA_AFTER_S {
            (dt * self.params.filter.rate_hz).round().max(1.0)
        } else {
            // also for a time that is not a number
            self.reset_filter();
            1.0
        }
    }

    fn calibration_status(&self) -> Status {
        match (self.zero, self.not_level_left > 0) {
            (Some(_), _) => Status::Ok,
            (None, true) => Status::NotLevel,
            (None, false) => Status::NotCalibrated,
        }
    }

    /// Status at time `now_s` (same clock as the reports): [`Status::NoData`] if the last
    /// report is older than [`NO_DATA_AFTER_S`] or none has arrived.
    ///
    /// The discarded first report counts as data: right after it the status is
    /// [`Status::NotCalibrated`], although no [`Frame`] exists yet. [`Status::NotLevel`]
    /// is held for one zero-search window (default 20 reports, 0.67 s) after the board was last
    /// still but tilted, so it does not flicker while the board is held at a stop and
    /// gives way to [`Status::NotCalibrated`] once the board moves.
    #[must_use]
    pub fn status_at(&self, now_s: f64) -> Status {
        match self.last_time_s {
            Some(t) if now_s - t <= NO_DATA_AFTER_S => self.calibration_status(),
            _ => Status::NoData,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::REPORT_LEN;
    use crate::tilt::{A_0G, A_1G};

    fn report(a: i16, b: i16) -> [u8; REPORT_LEN] {
        let mut d = [0u8; REPORT_LEN];
        d[0..2].copy_from_slice(&a.to_be_bytes());
        d[2..4].copy_from_slice(&b.to_be_bytes());
        d
    }

    #[test]
    fn first_report_is_discarded() {
        let mut p = Pipeline::new(PipelineParams::default());
        assert_eq!(p.push(&report(285, 209), 0.0), Ok(None));
        assert_eq!(p.push(&report(285, 209), 0.033).unwrap().unwrap().seq, 1);
    }

    #[test]
    fn calibrates_and_reports_relative_tilt() {
        let mut p = Pipeline::new(PipelineParams::default());
        let mut last = None;
        for i in 0..30 {
            last = p.push(&report(285, 209), f64::from(i) / 30.0).unwrap();
        }
        let f = last.unwrap();
        assert_eq!(f.status, Status::Ok);
        assert!(f.deg.x_deg.abs() < 1e-9 && f.deg.y_deg.abs() < 1e-9);
        assert!(f.absolute.y_deg > 1.0, "absolute keeps the floor tilt");
    }

    #[test]
    fn shock_holds_smooth_value() {
        let mut p = Pipeline::new(PipelineParams::default());
        for i in 0..30 {
            p.push(&report(285, 209), f64::from(i) / 30.0).unwrap();
        }
        let f = p.push(&report(1200, 209), 1.0).unwrap().unwrap();
        assert!(f.shock);
        assert!(f.smooth.y_deg.abs() < 1e-9);
    }

    #[test]
    fn no_data_after_half_a_second() {
        let mut p = Pipeline::new(PipelineParams::default());
        assert_eq!(p.status_at(0.0), Status::NoData);
        p.push(&report(285, 209), 1.0).unwrap();
        assert_eq!(p.status_at(1.4), Status::NotCalibrated);
        assert_eq!(p.status_at(1.6), Status::NoData);
    }

    fn calibrated() -> Pipeline {
        let mut p = Pipeline::new(PipelineParams::default());
        for i in 0..30 {
            p.push(&report(285, 209), f64::from(i) / 30.0).unwrap();
        }
        p
    }

    #[test]
    fn shock_on_the_first_frame_does_not_leak_into_smooth() {
        let mut p = Pipeline::new(PipelineParams::default());
        p.push(&report(285, 209), 0.0).unwrap();
        let f = p.push(&report(1200, 209), 0.033).unwrap().unwrap();
        assert!(f.shock);
        assert_eq!(
            f.smooth,
            Tilt {
                x_deg: 0.0,
                y_deg: 0.0
            }
        );
        let calm = p.push(&report(285, 209), 0.067).unwrap().unwrap();
        assert!(!calm.shock);
        assert!(
            (calm.smooth.y_deg - calm.deg.y_deg).abs() < 1e-12,
            "{calm:?}"
        );
    }

    #[test]
    fn shock_right_after_recalibrate_does_not_leak_into_smooth() {
        let mut p = calibrated();
        p.recalibrate();
        let f = p.push(&report(1200, 209), 1.0).unwrap().unwrap();
        assert!(f.shock);
        assert_eq!(f.status, Status::NotCalibrated);
        assert_eq!(
            f.smooth,
            Tilt {
                x_deg: 0.0,
                y_deg: 0.0
            }
        );
        let calm = p.push(&report(285, 209), 1.033).unwrap().unwrap();
        assert!(
            (calm.smooth.y_deg - calm.deg.y_deg).abs() < 1e-12,
            "{calm:?}"
        );
    }

    #[test]
    fn recalibrate_searches_a_new_zero_point() {
        let mut p = calibrated();
        let old = p
            .push(&report(285, 209), 1.0)
            .unwrap()
            .unwrap()
            .zero
            .unwrap();
        p.recalibrate();
        assert_eq!(p.status_at(1.0), Status::NotCalibrated);
        let mut last = None;
        for i in 0..25 {
            last = p
                .push(&report(300, 180), 1.1 + f64::from(i) / 30.0)
                .unwrap();
        }
        let f = last.unwrap();
        assert_eq!(f.status, Status::Ok);
        let new = f.zero.unwrap();
        assert!(
            new.y_deg > old.y_deg && new.x_deg > old.x_deg,
            "{old:?} {new:?}"
        );
        assert!(f.deg.x_deg.abs() < 1e-9 && f.deg.y_deg.abs() < 1e-9);
        assert!(
            f.smooth.y_deg.abs() < 1e-9,
            "smooth starts fresh at the new zero point"
        );
    }

    #[test]
    #[allow(clippy::cast_possible_truncation)]
    fn shock_is_relative_to_the_zero_point() {
        // Floor tilted almost 5° to the front: the zero point is at y = +4.9°.
        let a_at = |deg: f64| (A_0G + A_1G * deg.to_radians().sin()).round() as i16;
        let mut p = Pipeline::new(PipelineParams::default());
        for i in 0..30 {
            p.push(&report(a_at(4.9), 197), f64::from(i) / 30.0)
                .unwrap();
        }
        // the stop 12.5° further on reads 17.4° absolute: not a shock
        let f = p.push(&report(a_at(17.4), 197), 1.0).unwrap().unwrap();
        assert!(f.absolute.y_deg > SHOCK_TILT_DEG && !f.shock, "{f:?}");
        // 15.5° beyond the zero point is
        let f = p.push(&report(a_at(20.4), 197), 1.033).unwrap().unwrap();
        assert!(f.shock, "{f:?}");
        // and so is a large tilt against the floor's direction
        let f = p.push(&report(a_at(-11.0), 197), 1.067).unwrap().unwrap();
        assert!(f.shock, "{f:?}");
        // without a zero point the absolute tilt counts
        p.recalibrate();
        let f = p.push(&report(a_at(17.4), 197), 1.1).unwrap().unwrap();
        assert!(f.shock, "{f:?}");
    }

    #[test]
    fn not_level_gives_way_when_the_board_moves() {
        let mut p = Pipeline::new(PipelineParams::default());
        let mut t = 0.0;
        let mut push = |p: &mut Pipeline, a: i16| {
            t += 1.0 / 30.0;
            p.push(&report(a, 197), t).unwrap().map(|f| f.status)
        };
        push(&mut p, 265);
        // held still at a stop (~11°)
        let mut last = None;
        for _ in 0..25 {
            last = push(&mut p, 413);
        }
        assert_eq!(last, Some(Status::NotLevel));
        // a single jittery report at the stop does not flicker
        assert_eq!(push(&mut p, 425), Some(Status::NotLevel));
        assert_eq!(push(&mut p, 413), Some(Status::NotLevel));
        // moving for 2 s back towards level (never still for a whole window)
        let statuses: Vec<_> = (0..60)
            .map(|i| push(&mut p, 413 - i * 2 - i % 2 * 5))
            .collect();
        assert_eq!(
            statuses.last(),
            Some(&Some(Status::NotCalibrated)),
            "{statuses:?}"
        );
        assert_eq!(p.status_at(t), Status::NotCalibrated);
    }

    #[test]
    fn dropped_report_counts_as_two_periods() {
        let step = |gap: f64| {
            let mut p = calibrated();
            p.push(&report(285, 209), 1.0).unwrap();
            p.push(&report(345, 209), 1.0 + gap)
                .unwrap()
                .unwrap()
                .smooth
                .y_deg
        };
        let one = step(1.0 / 30.0);
        let jitter = step(0.0329);
        let two = step(2.0 / 30.0);
        assert!(
            (one - jitter).abs() < f64::EPSILON,
            "jitter counts as one period"
        );
        assert!(two > one, "{one} {two}");
        // after a gap longer than NO_DATA_AFTER_S the smoothing starts fresh
        let fresh = step(0.6);
        let mut p = calibrated();
        let deg = p.push(&report(345, 209), 1.0).unwrap().unwrap().deg.y_deg;
        assert!((fresh - deg).abs() < 1e-12, "{fresh} {deg}");
    }

    #[test]
    fn wrong_length_reports_are_counted() {
        let mut p = Pipeline::new(PipelineParams::default());
        assert!(p.push(&[0; 10], 0.0).is_err());
        assert!(p.push(&[], 0.1).is_err());
        assert_eq!(p.bad_reports(), 2);
        assert_eq!(p.status_at(0.1), Status::NoData);
    }

    #[test]
    fn invalid_parameters_do_not_panic() {
        let params = PipelineParams {
            filter: OneEuroParams {
                rate_hz: 0.0,
                ..OneEuroParams::default()
            },
            zero: ZeroParams {
                window: 0,
                ..ZeroParams::default()
            },
        };
        let mut p = Pipeline::new(params);
        assert_eq!(p.params(), PipelineParams::default());
        for i in 0..30 {
            p.push(&report(285, 209), f64::from(i) / 30.0).unwrap();
        }
        assert_eq!(p.status_at(1.0), Status::Ok);
    }
}
