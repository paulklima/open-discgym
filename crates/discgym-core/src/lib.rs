// SPDX-License-Identifier: MIT OR Apache-2.0
//! Core of open-discgym: everything specific to the USB MFT Challenge Disc
//! (`17b5:0010`) lives here, behind the report → tilt boundary.
//!
//! - [`report`]: the 64-byte HID report and its raw values.
//! - [`tilt`]: conversion of raw values to degrees against gravity.
//! - [`replay`]: reading recordings (`recordings/*.csv`) for tests and replay.
//! - [`filter`]: One-Euro smoothing for the live signal.
//! - [`zero`]: zero-point search (still **and** level).
//! - [`pipeline`]: the whole chain from report bytes to [`Frame`]s.
//! - [`source`]: background threads delivering reports from the board, a recording or stdin.
//!
//! The protocol is described in `docs/protocol.md`.

pub mod filter;
pub mod pipeline;
pub mod replay;
pub mod report;
pub mod source;
pub mod tilt;
pub mod zero;

pub use pipeline::{Frame, Pipeline, PipelineParams, Status};
pub use report::{REPORT_LEN, RawReport, ReportError};
pub use tilt::Tilt;
