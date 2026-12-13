// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tilt in degrees against gravity, without zero point and unfiltered.

use crate::RawReport;

/// Raw units per 1 g on axis `a` (front/back), own measurement (`docs/protocol.md`).
pub const A_1G: f64 = 775.0;
/// Raw value of axis `a` at 0 g.
pub const A_0G: f64 = 265.0;
/// Raw units per 1 g on axis `b` (left/right).
pub const B_1G: f64 = 812.5;
/// Raw value of axis `b` at 0 g.
pub const B_0G: f64 = 196.5;

/// Tilt of the board in degrees against gravity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tilt {
    /// Left/right, positive when the right side goes down.
    pub x_deg: f64,
    /// Front/back, positive when the front (USB cable side) goes down.
    pub y_deg: f64,
}

/// `asin` of the normalised raw value in degrees, clamped to ±90° for shocks above 1 g.
fn asin_deg(raw: i16, zero: f64, one_g: f64) -> f64 {
    ((f64::from(raw) - zero) / one_g)
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees()
}

impl Tilt {
    /// Converts raw values to degrees. Shocks above 1 g are clamped to ±90°.
    #[must_use]
    pub fn from_raw(r: &RawReport) -> Self {
        Self {
            x_deg: -asin_deg(r.b, B_0G, B_1G),
            y_deg: asin_deg(r.a, A_0G, A_1G),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn raw(a: i16, b: i16) -> RawReport {
        RawReport { a, b, byte4: 0 }
    }

    #[test]
    fn sign_convention() {
        // large a = front down -> y > 0; large b = left down -> x < 0
        let t = Tilt::from_raw(&raw(365, 296));
        assert!(t.y_deg > 0.0 && t.x_deg < 0.0);
        assert!((t.y_deg - (100.0_f64 / 775.0).asin().to_degrees()).abs() < 1e-9);
    }

    #[test]
    fn shock_is_clamped() {
        let t = Tilt::from_raw(&raw(-2000, 5000));
        assert!((t.y_deg + 90.0).abs() < 1e-9 && (t.x_deg + 90.0).abs() < 1e-9);
    }

    proptest! {
        #[test]
        fn always_within_90_degrees(a: i16, b: i16) {
            let t = Tilt::from_raw(&raw(a, b));
            prop_assert!(t.x_deg.abs() <= 90.0 && t.y_deg.abs() <= 90.0);
        }

        #[test]
        fn monotonic_in_a(a in -1000i16..1000, d in 1i16..100) {
            prop_assert!(Tilt::from_raw(&raw(a + d, 0)).y_deg >= Tilt::from_raw(&raw(a, 0)).y_deg);
        }

        #[test]
        fn x_falls_as_b_rises(b in -1000i16..1000, d in 1i16..100) {
            // b rises when the left side goes down, x is positive when the right side goes down
            prop_assert!(Tilt::from_raw(&raw(0, b + d)).x_deg <= Tilt::from_raw(&raw(0, b)).x_deg);
        }

        #[test]
        fn signs_follow_the_side_that_goes_down(a: i16, b: i16) {
            let t = Tilt::from_raw(&raw(a, b));
            prop_assert_eq!(t.y_deg > 0.0, f64::from(a) > A_0G);
            prop_assert_eq!(t.x_deg > 0.0, f64::from(b) < B_0G);
        }
    }
}
