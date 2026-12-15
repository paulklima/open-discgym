// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zero point: the board's rest position, set once while it lies still and level.
//!
//! The vendor reference waits for 20 calm reports but does not check the position,
//! so a held tilt could become the zero point (`docs/protocol.md`). Here the window
//! must also be close to level.

use crate::Tilt;

/// Parameters of the zero-point search.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZeroParams {
    /// Number of consecutive reports in the window (20 = 0.67 s at 30 Hz).
    pub window: usize,
    /// Maximum spread (max − min) per axis within the window, in degrees.
    pub max_spread_deg: f64,
    /// Maximum tilt of the window mean per axis, in degrees. A level floor is about 1–1.5°,
    /// the mechanical stops are at about ±11°.
    pub max_tilt_deg: f64,
}

/// Largest accepted [`ZeroParams::window`]: 30 s of reports at 30 Hz.
pub const MAX_WINDOW: usize = 900;

impl ZeroParams {
    /// These parameters with every invalid field corrected, and one message per correction.
    /// `window` must be between 1 and [`MAX_WINDOW`] (0 becomes the default, larger values
    /// are capped), `max_spread_deg` and `max_tilt_deg` finite and not negative (otherwise
    /// the default).
    #[must_use]
    pub fn checked(self) -> (Self, Vec<String>) {
        let d = Self::default();
        let mut fixes = Vec::new();
        let window = match self.window {
            0 => {
                fixes.push(format!("zero window 0 is invalid, using {}", d.window));
                d.window
            }
            w if w > MAX_WINDOW => {
                fixes.push(format!("zero window {w} is too large, using {MAX_WINDOW}"));
                MAX_WINDOW
            }
            w => w,
        };
        let mut non_negative = |name: &str, v: f64, default: f64| {
            if v.is_finite() && v >= 0.0 {
                v
            } else {
                fixes.push(format!("zero {name} {v} is invalid, using {default}"));
                default
            }
        };
        let p = Self {
            window,
            max_spread_deg: non_negative("max_spread_deg", self.max_spread_deg, d.max_spread_deg),
            max_tilt_deg: non_negative("max_tilt_deg", self.max_tilt_deg, d.max_tilt_deg),
        };
        (p, fixes)
    }

    /// These parameters with every invalid field corrected (see [`Self::checked`], which
    /// also says what was corrected). [`ZeroSearch::new`] applies this.
    #[must_use]
    pub fn sanitized(self) -> Self {
        self.checked().0
    }
}

impl Default for ZeroParams {
    fn default() -> Self {
        Self {
            window: 20,
            max_spread_deg: 0.3,
            max_tilt_deg: 5.0,
        }
    }
}

/// State of the search after a report.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZeroState {
    /// Not enough calm reports yet.
    Searching,
    /// The board is still but tilted beyond [`ZeroParams::max_tilt_deg`]: it is held, upright or not lying flat.
    NotLevel,
    /// Zero point found: the mean of the window.
    Found(Tilt),
}

/// Finds the zero point from a stream of unfiltered tilts.
#[derive(Debug, Clone)]
pub struct ZeroSearch {
    p: ZeroParams,
    window: Vec<Tilt>,
}

impl ZeroSearch {
    /// A new search. Invalid parameters are replaced by their defaults
    /// ([`ZeroParams::sanitized`]).
    #[must_use]
    pub fn new(p: ZeroParams) -> Self {
        let p = p.sanitized();
        Self {
            p,
            window: Vec::with_capacity(p.window),
        }
    }

    /// The parameters in use (after [`ZeroParams::sanitized`]).
    #[must_use]
    pub fn params(&self) -> ZeroParams {
        self.p
    }

    /// Adds one unfiltered tilt. A tilt that is not finite empties the window (it cannot
    /// come from [`Tilt::from_raw`], which is always finite).
    pub fn push(&mut self, t: Tilt) -> ZeroState {
        if !t.x_deg.is_finite() || !t.y_deg.is_finite() {
            self.window.clear();
            return ZeroState::Searching;
        }
        if self.window.len() == self.p.window {
            self.window.remove(0);
        }
        self.window.push(t);
        if self.window.len() < self.p.window {
            return ZeroState::Searching;
        }
        let spread = |f: fn(&Tilt) -> f64| {
            let (lo, hi) = self
                .window
                .iter()
                .map(f)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                    (lo.min(v), hi.max(v))
                });
            hi - lo
        };
        if spread(|t| t.x_deg) > self.p.max_spread_deg
            || spread(|t| t.y_deg) > self.p.max_spread_deg
        {
            return ZeroState::Searching;
        }
        let n = self.window.len() as f64;
        let mean = Tilt {
            x_deg: self.window.iter().map(|t| t.x_deg).sum::<f64>() / n,
            y_deg: self.window.iter().map(|t| t.y_deg).sum::<f64>() / n,
        };
        if mean.x_deg.abs() > self.p.max_tilt_deg || mean.y_deg.abs() > self.p.max_tilt_deg {
            ZeroState::NotLevel
        } else {
            ZeroState::Found(mean)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(x: f64, y: f64) -> Tilt {
        Tilt { x_deg: x, y_deg: y }
    }

    #[test]
    fn finds_mean_of_calm_level_window() {
        let mut z = ZeroSearch::new(ZeroParams::default());
        for i in 0..19 {
            assert_eq!(
                z.push(t(1.0 + 0.01 * f64::from(i % 2), -0.5)),
                ZeroState::Searching
            );
        }
        let ZeroState::Found(m) = z.push(t(1.01, -0.5)) else {
            panic!("not found")
        };
        assert!((m.x_deg - 1.005).abs() < 1e-9 && (m.y_deg + 0.5).abs() < 1e-9);
    }

    #[test]
    fn still_but_tilted_is_not_level() {
        let mut z = ZeroSearch::new(ZeroParams::default());
        let states: Vec<_> = (0..20).map(|_| z.push(t(0.0, 11.0))).collect();
        assert_eq!(states[19], ZeroState::NotLevel);
    }

    #[test]
    fn movement_keeps_searching() {
        let mut z = ZeroSearch::new(ZeroParams::default());
        for i in 0..40 {
            assert_eq!(z.push(t(0.05 * f64::from(i), 0.0)), ZeroState::Searching);
        }
    }

    #[test]
    fn invalid_parameters_fall_back_to_defaults() {
        let bad = ZeroParams {
            window: 0,
            max_spread_deg: f64::NAN,
            max_tilt_deg: -1.0,
        };
        assert_eq!(bad.sanitized(), ZeroParams::default());
        // window 0 used to panic on the first push
        let mut z = ZeroSearch::new(bad);
        assert_eq!(z.params(), ZeroParams::default());
        let states: Vec<_> = (0..20).map(|_| z.push(t(0.5, 0.5))).collect();
        assert_eq!(states[19], ZeroState::Found(t(0.5, 0.5)));
        let one = ZeroParams {
            window: 1,
            ..ZeroParams::default()
        };
        assert_eq!(
            ZeroSearch::new(one).push(t(1.0, 1.0)),
            ZeroState::Found(t(1.0, 1.0))
        );
    }

    #[test]
    fn non_finite_tilt_restarts_the_window() {
        let mut z = ZeroSearch::new(ZeroParams::default());
        for _ in 0..19 {
            z.push(t(0.0, 0.0));
        }
        assert_eq!(z.push(t(f64::NAN, 0.0)), ZeroState::Searching);
        for _ in 0..19 {
            assert_eq!(z.push(t(0.0, 0.0)), ZeroState::Searching);
        }
        assert_eq!(z.push(t(0.0, 0.0)), ZeroState::Found(t(0.0, 0.0)));
    }
}
