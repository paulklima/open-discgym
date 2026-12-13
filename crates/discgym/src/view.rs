// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pure logic of the live view, without Bevy or egui: mapping tilt to screen
//! coordinates, the fading trace, the report rate and the status texts.

use std::collections::VecDeque;

use discgym_core::{Status, Tilt};

/// Tilt shown at the outer edge of the target (degrees).
pub(crate) const VIEW_RANGE_DEG: f64 = 12.0;
/// Spacing of the concentric rings (degrees).
pub(crate) const RING_STEP_DEG: f64 = 3.0;
/// Radius of the level zone around the zero point (degrees). Display only, not a norm.
pub(crate) const LEVEL_ZONE_DEG: f64 = 1.5;
/// Approximate mechanical stop of the board (degrees); the "edge" ring.
pub(crate) const EDGE_DEG: f64 = 11.0;
/// Length of the trace behind the dot (seconds).
pub(crate) const TRACE_S: f64 = 2.0;
/// Window over which the report rate is measured (seconds).
pub(crate) const RATE_WINDOW_S: f64 = 1.0;
/// How long the shock marker stays visible after a shock (seconds).
pub(crate) const SHOCK_MARKER_S: f64 = 0.5;

/// Safety line shown in every live view.
pub(crate) const SAFETY_LINE: &str = "Have something to hold on to. Not a medical device.";

/// Length in pixels of `deg` degrees in a target of `radius_px` showing [`VIEW_RANGE_DEG`].
// Screen coordinates are f32 (egui); f32 is far more precise than a pixel here.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn deg_to_px(deg: f64, radius_px: f32) -> f32 {
    (deg / VIEW_RANGE_DEG * f64::from(radius_px)) as f32
}

/// Screen position of a tilt in a target centred at `center` with radius `radius_px`.
///
/// x (right tilt) goes right; y (front tilt) goes **up** on screen, i.e. to smaller screen
/// y. Tilts beyond [`VIEW_RANGE_DEG`] are clamped radially onto the outer ring, so the dot
/// never leaves the target.
pub(crate) fn tilt_to_screen(tilt: Tilt, center: [f32; 2], radius_px: f32) -> [f32; 2] {
    let len = tilt.x_deg.hypot(tilt.y_deg);
    let shrink = if len > VIEW_RANGE_DEG {
        VIEW_RANGE_DEG / len
    } else {
        1.0
    };
    [
        center[0] + deg_to_px(tilt.x_deg * shrink, radius_px),
        center[1] - deg_to_px(tilt.y_deg * shrink, radius_px),
    ]
}

/// Opacity `alpha` (0..=1) scaled to 0..=`max` for a colour channel.
// Clamped to 0..=1 first, so the result fits into u8 and is never negative.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn alpha_u8(alpha: f32, max: u8) -> u8 {
    (alpha.clamp(0.0, 1.0) * f32::from(max)).round() as u8
}

/// The tilt is at or beyond the mechanical stop ([`EDGE_DEG`], radial).
pub(crate) fn at_edge(t: Tilt) -> bool {
    t.x_deg.hypot(t.y_deg) >= EDGE_DEG
}

/// Smoothed positions of the last [`TRACE_S`] seconds, oldest first.
#[derive(Debug, Clone, Default)]
pub(crate) struct Trace {
    points: VecDeque<(f64, Tilt)>,
}

impl Trace {
    /// Adds a point and drops points older than [`TRACE_S`] before it.
    pub(crate) fn push(&mut self, time_s: f64, t: Tilt) {
        self.points.push_back((time_s, t));
        self.prune(time_s);
    }

    /// Drops points older than [`TRACE_S`] before `now_s`.
    pub(crate) fn prune(&mut self, now_s: f64) {
        while self
            .points
            .front()
            .is_some_and(|(t, _)| now_s - t > TRACE_S)
        {
            self.points.pop_front();
        }
    }

    /// Forgets all points (new connection, recalibration).
    pub(crate) fn clear(&mut self) {
        self.points.clear();
    }

    /// Points with an opacity that fades from 1 (now) to 0 ([`TRACE_S`] ago), oldest first.
    pub(crate) fn faded(&self, now_s: f64) -> impl Iterator<Item = (Tilt, f32)> + '_ {
        self.points.iter().map(move |&(t, tilt)| {
            // Within 0..=1, so f32 loses nothing that matters for an opacity.
            #[allow(clippy::cast_possible_truncation)]
            let alpha = (1.0 - (now_s - t) / TRACE_S).clamp(0.0, 1.0) as f32;
            (tilt, alpha)
        })
    }
}

/// Measures the report rate from the report times of the last [`RATE_WINDOW_S`].
#[derive(Debug, Clone, Default)]
pub(crate) struct RateMeter {
    times: VecDeque<f64>,
}

impl RateMeter {
    /// Records one report.
    pub(crate) fn push(&mut self, time_s: f64) {
        self.times.push_back(time_s);
    }

    /// Drops reports older than [`RATE_WINDOW_S`] before `now_s`.
    pub(crate) fn prune(&mut self, now_s: f64) {
        while self
            .times
            .front()
            .is_some_and(|t| now_s - t > RATE_WINDOW_S)
        {
            self.times.pop_front();
        }
    }

    /// Forgets all reports.
    pub(crate) fn clear(&mut self) {
        self.times.clear();
    }

    /// Reports per second, from the intervals inside the window; `None` with fewer than
    /// two reports.
    pub(crate) fn rate_hz(&self) -> Option<f64> {
        let (first, last) = (self.times.front()?, self.times.back()?);
        let span = last - first;
        (self.times.len() >= 2 && span > 0.0).then(|| (self.times.len() - 1) as f64 / span)
    }
}

/// Short name of a status for the side panel.
pub(crate) fn status_label(s: Status) -> &'static str {
    match s {
        Status::Ok => "ok",
        Status::NotCalibrated => "calibrating",
        Status::NotLevel => "not level",
        Status::NoData => "no data",
    }
}

/// Large message over the target when the status is not ok; `None` when it is.
/// `disconnected` is the last reason the source gave for not delivering.
pub(crate) fn status_message(s: Status, disconnected: Option<&str>) -> Option<String> {
    match s {
        Status::Ok => None,
        Status::NotCalibrated => Some("Calibrating – let the board lie still and level".into()),
        Status::NotLevel => Some("Not level – put the board flat on the floor".into()),
        Status::NoData => Some(match disconnected {
            Some(why) => format!("No data – is the board plugged in?\n{why}"),
            None => "No data – is the board plugged in?".into(),
        }),
    }
}

/// The shock marker is visible: the last shock was at most [`SHOCK_MARKER_S`] ago.
pub(crate) fn shock_marker_visible(last_shock_s: Option<f64>, now_s: f64) -> bool {
    last_shock_s.is_some_and(|t| (0.0..=SHOCK_MARKER_S).contains(&(now_s - t)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tilt(x: f64, y: f64) -> Tilt {
        Tilt { x_deg: x, y_deg: y }
    }

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4
    }

    #[test]
    fn zero_tilt_is_the_centre() {
        assert!(close(
            tilt_to_screen(tilt(0.0, 0.0), [100.0, 50.0], 120.0),
            [100.0, 50.0]
        ));
    }

    #[test]
    fn right_goes_right_and_front_goes_up() {
        // 120 px for 12°: 10 px per degree.
        let c = [100.0, 100.0];
        assert!(close(
            tilt_to_screen(tilt(3.0, 0.0), c, 120.0),
            [130.0, 100.0]
        ));
        assert!(close(
            tilt_to_screen(tilt(0.0, 3.0), c, 120.0),
            [100.0, 70.0]
        ));
        assert!(close(
            tilt_to_screen(tilt(-6.0, -1.5), c, 120.0),
            [40.0, 115.0]
        ));
    }

    #[test]
    fn beyond_the_range_is_clamped_radially() {
        let c = [0.0, 0.0];
        assert!(close(
            tilt_to_screen(tilt(24.0, 0.0), c, 120.0),
            [120.0, 0.0]
        ));
        let p = tilt_to_screen(tilt(-15.0, 15.0), c, 120.0);
        assert!((p[0].hypot(p[1]) - 120.0).abs() < 1e-3);
        assert!(p[0] < 0.0 && p[1] < 0.0); // left and up
    }

    #[test]
    fn degrees_to_pixels_and_alpha() {
        assert!((deg_to_px(3.0, 120.0) - 30.0).abs() < 1e-5);
        assert_eq!(alpha_u8(0.5, 200), 100);
        assert_eq!(alpha_u8(-1.0, 200), 0);
        assert_eq!(alpha_u8(2.0, 200), 200);
    }

    #[test]
    fn edge_is_radial() {
        assert!(!at_edge(tilt(10.9, 0.0)));
        assert!(at_edge(tilt(0.0, -11.0)));
        assert!(at_edge(tilt(8.0, 8.0))); // 11.3° diagonal
    }

    #[test]
    fn trace_keeps_two_seconds_and_fades() {
        let mut tr = Trace::default();
        for i in 0..=90 {
            tr.push(f64::from(i) / 30.0, tilt(f64::from(i), 0.0)); // 3 s at 30 Hz
        }
        // Points from 1.0 s to 3.0 s remain (61 points; 2 s span inclusive).
        assert_eq!(tr.faded(0.0).count(), 61);
        let faded: Vec<_> = tr.faded(3.0).collect();
        assert!(faded[0].1.abs() < 1e-3, "oldest is transparent");
        assert!((faded[60].1 - 1.0).abs() < 1e-6, "newest is opaque");
        assert!(faded.windows(2).all(|w| w[0].1 <= w[1].1));
        tr.prune(10.0);
        assert_eq!(tr.faded(0.0).count(), 0);
    }

    #[test]
    fn trace_clear() {
        let mut tr = Trace::default();
        tr.push(0.0, tilt(1.0, 1.0));
        tr.clear();
        assert_eq!(tr.faded(0.0).count(), 0);
    }

    #[test]
    fn rate_of_a_30_hz_stream() {
        let mut m = RateMeter::default();
        assert_eq!(m.rate_hz(), None);
        for i in 0..90 {
            let t = f64::from(i) / 30.0;
            m.push(t);
            m.prune(t);
        }
        let r = m.rate_hz().unwrap();
        assert!((r - 30.0).abs() < 1e-9, "{r}");
    }

    #[test]
    fn rate_disappears_without_reports() {
        let mut m = RateMeter::default();
        m.push(0.0);
        m.push(0.033);
        assert!(m.rate_hz().is_some());
        m.prune(2.0);
        assert_eq!(m.rate_hz(), None);
        m.push(5.0);
        m.clear();
        assert_eq!(m.rate_hz(), None);
    }

    #[test]
    fn status_texts() {
        assert_eq!(status_message(Status::Ok, Some("x")), None);
        assert!(
            status_message(Status::NotCalibrated, None)
                .unwrap()
                .starts_with("Calibrating")
        );
        assert!(
            status_message(Status::NotLevel, None)
                .unwrap()
                .contains("flat on the floor")
        );
        let m = status_message(Status::NoData, Some("board not found")).unwrap();
        assert!(m.starts_with("No data – is the board plugged in?"));
        assert!(m.ends_with("\nboard not found"));
        assert_eq!(status_label(Status::NoData), "no data");
    }

    #[test]
    fn shock_marker_is_brief() {
        assert!(!shock_marker_visible(None, 1.0));
        assert!(shock_marker_visible(Some(1.0), 1.0));
        assert!(shock_marker_visible(Some(1.0), 1.4));
        assert!(!shock_marker_visible(Some(1.0), 1.6));
        assert!(!shock_marker_visible(Some(2.0), 1.0));
    }
}
