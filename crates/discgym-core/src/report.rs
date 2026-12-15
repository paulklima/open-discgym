// SPDX-License-Identifier: MIT OR Apache-2.0
//! The 64-byte HID input report of the board.

use std::fmt;

/// Length of one HID input report in bytes.
pub const REPORT_LEN: usize = 64;

/// Raw sensor values of one report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawReport {
    /// Bytes 0–1, signed big-endian: front/back axis. Rises when the front (USB cable side) goes down.
    pub a: i16,
    /// Bytes 2–3, signed big-endian: left/right axis. Rises when the left side goes down.
    pub b: i16,
    /// Byte 4: meaning unknown, rises slowly (temperature? hypothesis).
    pub byte4: u8,
}

/// A report that cannot be parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportError {
    /// The report does not have [`REPORT_LEN`] bytes.
    WrongLength(usize),
}

impl fmt::Display for ReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongLength(n) => write!(f, "report has {n} instead of {REPORT_LEN} bytes"),
        }
    }
}

impl std::error::Error for ReportError {}

impl RawReport {
    /// Parses one HID input report.
    ///
    /// # Errors
    /// [`ReportError::WrongLength`] if `data` is not exactly [`REPORT_LEN`] bytes long.
    pub fn parse(data: &[u8]) -> Result<Self, ReportError> {
        if data.len() != REPORT_LEN {
            return Err(ReportError::WrongLength(data.len()));
        }
        Ok(Self {
            a: i16::from_be_bytes([data[0], data[1]]),
            b: i16::from_be_bytes([data[2], data[3]]),
            byte4: data[4],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_big_endian_signed() {
        let mut d = [0u8; REPORT_LEN];
        d[0..2].copy_from_slice(&(-2000i16).to_be_bytes());
        d[2..4].copy_from_slice(&209i16.to_be_bytes());
        d[4] = 101;
        assert_eq!(
            RawReport::parse(&d),
            Ok(RawReport {
                a: -2000,
                b: 209,
                byte4: 101
            })
        );
    }

    #[test]
    fn rejects_wrong_length() {
        assert_eq!(
            RawReport::parse(&[0; 10]),
            Err(ReportError::WrongLength(10))
        );
    }
}
