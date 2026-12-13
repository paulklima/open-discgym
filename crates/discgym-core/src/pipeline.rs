// SPDX-License-Identifier: MIT OR Apache-2.0
//! The processing chain from report bytes to what live view, games and joystick use:
//! discard the stale first report, degrees, zero point, shock flag, One-Euro smoothing,
//! and the "no data" status.

use crate::filter::{OneEuro, OneEuroParams};
use crate::zero::{ZeroParams, ZeroSearch, ZeroState};
use crate::{RawReport, ReportError, Tilt};

/// Tilt beyond this (degrees, either axis) is impossible for a board lying on the floor
/// (mechanical stops about ±11–12.5°; hitting a stop by hand briefly reads up to 13.2°), so it comes from acceleration: a push, a tap,
/// stepping off, or the board being lifted. Hypothesis: taps below this (up to ~3°) are
/// short enough to be harmless and are not flagged.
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
    not_level: bool,
    fx: OneEuro,
    fy: OneEuro,
    smooth: Option<Tilt>,
    last_time_s: Option<f64>,
}

impl Pipeline {
    /// A new pipeline without zero point.
    #[must_use]
    pub fn new(params: PipelineParams) -> Self {
        Self {
            params,
            seq: 0,
            zero: None,
            search: ZeroSearch::new(params.zero),
            not_level: false,
            fx: OneEuro::new(params.filter),
            fy: OneEuro::new(params.filter),
            smooth: None,
            last_time_s: None,
        }
    }

    /// Forgets the zero point and searches a new one (e.g. a "calibrate" button).
    pub fn recalibrate(&mut self) {
        self.zero = None;
        self.not_level = false;
        self.search = ZeroSearch::new(self.params.zero);
        self.reset_filter();
    }

    fn reset_filter(&mut self) {
        self.fx.reset();
        self.fy.reset();
        self.smooth = None;
    }

    /// Processes one report. Returns `Ok(None)` for the first report, which is stale
    /// (it was waiting in the device buffer) and is discarded.
    ///
    /// # Errors
    /// [`ReportError`] if the report has the wrong length.
    pub fn push(&mut self, report: &[u8], time_s: f64) -> Result<Option<Frame>, ReportError> {
        let raw = RawReport::parse(report)?;
        let seq = self.seq;
        self.seq += 1;
        self.last_time_s = Some(time_s);
        if seq == 0 {
            return Ok(None);
        }
        let absolute = Tilt::from_raw(&raw);
        let shock = absolute.x_deg.abs() > SHOCK_TILT_DEG || absolute.y_deg.abs() > SHOCK_TILT_DEG;

        if self.zero.is_none() {
            match self.search.push(absolute) {
                ZeroState::Found(z) => {
                    self.zero = Some(z);
                    self.not_level = false;
                    self.reset_filter(); // the smoothed signal starts fresh at the new reference
                }
                ZeroState::NotLevel => self.not_level = true,
                ZeroState::Searching => {}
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

        let smooth = match (shock, self.smooth) {
            (true, Some(last)) => last,
            _ => Tilt {
                x_deg: self.fx.update(deg.x_deg),
                y_deg: self.fy.update(deg.y_deg),
            },
        };
        self.smooth = Some(smooth);

        let status = match (self.zero, self.not_level) {
            (Some(_), _) => Status::Ok,
            (None, true) => Status::NotLevel,
            (None, false) => Status::NotCalibrated,
        };
        Ok(Some(Frame {
            seq,
            time_s,
            raw,
            absolute,
            deg,
            smooth,
            zero: self.zero,
            status,
            shock,
        }))
    }

    /// Status at time `now_s` (same clock as the reports): [`Status::NoData`] if the last
    /// report is older than [`NO_DATA_AFTER_S`] or none has arrived.
    #[must_use]
    pub fn status_at(&self, now_s: f64) -> Status {
        match self.last_time_s {
            Some(t) if now_s - t <= NO_DATA_AFTER_S => match (self.zero, self.not_level) {
                (Some(_), _) => Status::Ok,
                (None, true) => Status::NotLevel,
                (None, false) => Status::NotCalibrated,
            },
            _ => Status::NoData,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::REPORT_LEN;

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
}
