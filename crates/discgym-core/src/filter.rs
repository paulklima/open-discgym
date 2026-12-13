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

impl OneEuroParams {
    /// These parameters with every invalid field replaced by its [default](Self::default),
    /// and one message per correction: `rate_hz`, `min_cutoff_hz` and `d_cutoff_hz` must be
    /// finite and above 0, `beta` finite and not negative.
    #[must_use]
    pub fn checked(self) -> (Self, Vec<String>) {
        let d = Self::default();
        let mut fixes = Vec::new();
        let mut fix = |name: &str, v: f64, ok: bool, default: f64| {
            if ok && v.is_finite() {
                v
            } else {
                fixes.push(format!("filter {name} {v} is invalid, using {default}"));
                default
            }
        };
        let p = Self {
            rate_hz: fix("rate_hz", self.rate_hz, self.rate_hz > 0.0, d.rate_hz),
            min_cutoff_hz: fix(
                "min_cutoff_hz",
                self.min_cutoff_hz,
                self.min_cutoff_hz > 0.0,
                d.min_cutoff_hz,
            ),
            beta: fix("beta", self.beta, self.beta >= 0.0, d.beta),
            d_cutoff_hz: fix(
                "d_cutoff_hz",
                self.d_cutoff_hz,
                self.d_cutoff_hz > 0.0,
                d.d_cutoff_hz,
            ),
        };
        (p, fixes)
    }

    /// These parameters with every invalid field replaced by its default (see
    /// [`Self::checked`], which also says what was corrected). [`OneEuro::new`] applies
    /// this, so a filter never divides by zero, never freezes and never passes the input
    /// through unfiltered.
    #[must_use]
    pub fn sanitized(self) -> Self {
        self.checked().0
    }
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
    /// A new filter; the first sample passes unchanged. Invalid parameters are replaced
    /// by their defaults ([`OneEuroParams::sanitized`]).
    #[must_use]
    pub fn new(p: OneEuroParams) -> Self {
        Self {
            p: p.sanitized(),
            state: None,
        }
    }

    /// The parameters in use (after [`OneEuroParams::sanitized`]).
    #[must_use]
    pub fn params(&self) -> OneEuroParams {
        self.p
    }

    /// Smoothing factor for `cutoff_hz` when `periods` sample periods have passed.
    fn alpha(&self, cutoff_hz: f64, periods: f64) -> f64 {
        let tau = 1.0 / (2.0 * PI * cutoff_hz);
        1.0 / (1.0 + tau * self.p.rate_hz / periods)
    }

    /// Filters the next sample, one sample period (`1 / rate_hz`) after the previous one.
    pub fn update(&mut self, x: f64) -> f64 {
        self.update_after(x, 1.0)
    }

    /// Filters the next sample, `periods` sample periods after the previous one (e.g. 2.0
    /// after one dropped report), so the speed estimate stays in units per second.
    /// `periods` that are not finite or below 1 count as 1. A sample that is not finite is
    /// ignored: the last filtered value is returned (`NaN` if there is none yet).
    pub fn update_after(&mut self, x: f64, periods: f64) -> f64 {
        if !x.is_finite() {
            return self.state.map_or(f64::NAN, |(xf, _)| xf);
        }
        let periods = if periods.is_finite() {
            periods.max(1.0)
        } else {
            1.0
        };
        let (xf, dxf) = match self.state {
            None => (x, 0.0),
            Some((xf, dxf)) => {
                let speed = (x - xf) * self.p.rate_hz / periods;
                let dxf = dxf + self.alpha(self.p.d_cutoff_hz, periods) * (speed - dxf);
                let cutoff = self.p.min_cutoff_hz + self.p.beta * dxf.abs();
                (xf + self.alpha(cutoff, periods) * (x - xf), dxf)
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

    #[test]
    fn without_beta_it_is_a_plain_ema() {
        // beta = 0: the cutoff is constant, so One-Euro reduces to an EMA with
        // alpha = 1 / (1 + rate / (2 pi fc)), computed here independently.
        let p = OneEuroParams {
            beta: 0.0,
            ..OneEuroParams::default()
        };
        let alpha = 1.0 / (1.0 + p.rate_hz / (2.0 * PI * p.min_cutoff_hz));
        let mut f = OneEuro::new(p);
        let mut ema = 0.0;
        f.update(0.0);
        for i in 0..100 {
            let x = (f64::from(i) * 0.3).sin() * 5.0;
            ema += alpha * (x - ema);
            assert!((f.update(x) - ema).abs() < 1e-9, "sample {i}");
        }
    }

    #[test]
    fn invalid_parameters_fall_back_to_defaults() {
        let d = OneEuroParams::default();
        let bad = OneEuroParams {
            rate_hz: 0.0,
            min_cutoff_hz: 0.0,
            beta: -1.0,
            d_cutoff_hz: f64::NAN,
        };
        assert_eq!(bad.sanitized(), d);
        assert_eq!(
            bad.checked().1,
            [
                "filter rate_hz 0 is invalid, using 30",
                "filter min_cutoff_hz 0 is invalid, using 1.06",
                "filter beta -1 is invalid, using 1",
                "filter d_cutoff_hz NaN is invalid, using 1"
            ]
        );
        assert_eq!(d.checked().1, Vec::<String>::new());
        assert_eq!(OneEuro::new(bad).params(), d);
        let ok = OneEuroParams { beta: 0.0, ..d };
        assert_eq!(ok.sanitized(), ok, "beta 0 is valid");
        // rate 0 used to pass the input through, cutoff 0 / beta 0 used to freeze it
        let mut f = OneEuro::new(bad);
        f.update(0.0);
        let y = f.update(10.0);
        assert!(y > 0.0 && y < 10.0, "{y}");
    }

    #[test]
    fn non_finite_samples_do_not_poison_the_state() {
        let mut f = OneEuro::new(OneEuroParams::default());
        assert!(f.update(f64::NAN).is_nan());
        assert!((f.update(2.0) - 2.0).abs() < f64::EPSILON);
        assert!((f.update(f64::INFINITY) - 2.0).abs() < f64::EPSILON);
        assert!((f.update(2.0) - 2.0).abs() < 1e-12);
    }

    #[test]
    fn a_gap_of_two_periods_lowers_the_speed_estimate() {
        // A step after a dropped report moves as far as after two single periods
        // would suggest, not twice as fast.
        let mut one = OneEuro::new(OneEuroParams::default());
        let mut two = OneEuro::new(OneEuroParams::default());
        one.update(0.0);
        two.update(0.0);
        let y1 = one.update_after(4.0, 1.0);
        let y2 = two.update_after(4.0, 2.0);
        assert!(
            y2 > y1,
            "more time passed, so the filter moves further: {y1} {y2}"
        );
        // invalid gaps count as one period
        let mut a = one.clone();
        assert!((a.update_after(1.0, f64::NAN) - one.update_after(1.0, 0.5)).abs() < f64::EPSILON);
    }
}
