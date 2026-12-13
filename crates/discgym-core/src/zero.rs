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
    /// A new search.
    #[must_use]
    pub fn new(p: ZeroParams) -> Self {
        Self {
            p,
            window: Vec::with_capacity(p.window),
        }
    }

    /// Adds one unfiltered tilt.
    pub fn push(&mut self, t: Tilt) -> ZeroState {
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
}
