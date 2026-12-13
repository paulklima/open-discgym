// SPDX-License-Identifier: MIT OR Apache-2.0
//! One-Euro filter for the live signal (Casiez, Roussel, Vogel 2012).
//!
//! Chosen in the filter study (`docs/architecture.md`, "Filter for the live signal"):
//! at the same rest noise as the vendor's EMA 1/4 it lags 13 ms instead of 82 ms.
//! For live view, games and joystick only; measurements use the unfiltered signal.

use std::f64::consts::PI;

/// Parameters of a [`OneEuro`] filter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OneEuroParams {
    /// Sample rate in Hz.
    pub rate_hz: f64,
    /// Cutoff at rest in Hz: lower = smoother at rest.
    pub min_cutoff_hz: f64,
    /// Cutoff increase per unit of speed (here per °/s): higher = less lag when moving.
    pub beta: f64,
    /// Cutoff of the speed estimate in Hz.
    pub d_cutoff_hz: f64,
}

impl Default for OneEuroParams {
    /// Values from the filter study for the board at 30 Hz.
    fn default() -> Self {
        Self {
            rate_hz: 30.0,
            min_cutoff_hz: 1.06,
            beta: 1.0,
            d_cutoff_hz: 1.0,
        }
    }
}

/// One-Euro filter for one axis.
#[derive(Debug, Clone)]
pub struct OneEuro {
    p: OneEuroParams,
    state: Option<(f64, f64)>, // (filtered value, filtered speed)
}

impl OneEuro {
    /// A new filter; the first sample passes unchanged.
    #[must_use]
    pub fn new(p: OneEuroParams) -> Self {
        Self { p, state: None }
    }

    fn alpha(&self, cutoff_hz: f64) -> f64 {
        let tau = 1.0 / (2.0 * PI * cutoff_hz);
        1.0 / (1.0 + tau * self.p.rate_hz)
    }

    /// Filters the next sample.
    pub fn update(&mut self, x: f64) -> f64 {
        let (xf, dxf) = match self.state {
            None => (x, 0.0),
            Some((xf, dxf)) => {
                let dxf = dxf + self.alpha(self.p.d_cutoff_hz) * ((x - xf) * self.p.rate_hz - dxf);
                let cutoff = self.p.min_cutoff_hz + self.p.beta * dxf.abs();
                (xf + self.alpha(cutoff) * (x - xf), dxf)
            }
        };
        self.state = Some((xf, dxf));
        xf
    }

    /// Forgets the history; the next sample passes unchanged.
    pub fn reset(&mut self) {
        self.state = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_sample_passes_and_constant_stays() {
        let mut f = OneEuro::new(OneEuroParams::default());
        assert!((f.update(3.0) - 3.0).abs() < f64::EPSILON);
        for _ in 0..100 {
            assert!((f.update(3.0) - 3.0).abs() < 1e-12);
        }
    }

    #[test]
    fn follows_a_step_without_overshoot() {
        let mut f = OneEuro::new(OneEuroParams::default());
        f.update(0.0);
        let ys: Vec<f64> = (0..60).map(|_| f.update(10.0)).collect();
        assert!(ys.iter().all(|&y| y <= 10.0 + 1e-9));
        assert!(ys[5] > 9.0, "{ys:?}");
    }
}
