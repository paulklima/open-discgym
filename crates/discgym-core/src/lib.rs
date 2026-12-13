// SPDX-License-Identifier: MIT OR Apache-2.0
//! Core of open-discgym: everything specific to the USB MFT Challenge Disc
//! (`17b5:0010`) lives here, behind the report → tilt boundary.
//!
//! - [`report`]: the 64-byte HID report and its raw values.
//! - [`tilt`]: conversion of raw values to degrees against gravity.
//! - [`replay`]: reading recordings (`recordings/*.csv`) for tests and replay.
//!
//! The protocol is described in `docs/protocol.md`.

pub mod replay;
pub mod report;
pub mod tilt;

pub use report::{REPORT_LEN, RawReport, ReportError};
pub use tilt::Tilt;
