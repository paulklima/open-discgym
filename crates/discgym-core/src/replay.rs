// SPDX-License-Identifier: MIT OR Apache-2.0
//! Reading recordings made by the Python tools (`recordings/*.csv`).
//!
//! Two formats exist:
//! - **plain** (`tools/mft_probe.py --csv`): no header, `time,length,b0,…`
//! - **labelled** (`tools/mft_guided.py`): header row `time,step,phase,length,b0..b63`

use std::fmt;

/// One recorded report.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    /// Seconds since the start of the recording.
    pub time_s: f64,
    /// Phase label of a guided recording, `None` for plain recordings.
    pub phase: Option<String>,
    /// The raw report bytes.
    pub report: Vec<u8>,
}

/// A recording that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayError {
    /// 1-based line number.
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ReplayError {}

fn err(line: usize, message: impl Into<String>) -> ReplayError {
    ReplayError {
        line,
        message: message.into(),
    }
}

fn field<'a>(
    cols: &[&'a str],
    i: Option<usize>,
    line: usize,
    name: &str,
) -> Result<&'a str, ReplayError> {
    i.and_then(|i| cols.get(i).copied())
        .ok_or_else(|| err(line, format!("missing column {name}")))
}

fn number<T: std::str::FromStr>(s: &str, line: usize, name: &str) -> Result<T, ReplayError> {
    s.trim()
        .parse()
        .map_err(|_| err(line, format!("{name}: not a number: {s:?}")))
}

/// Parses a recording in either format.
///
/// # Errors
/// A [`ReplayError`] naming the line of the first malformed row, or line 0 if there is no data.
pub fn parse_csv(text: &str) -> Result<Vec<Sample>, ReplayError> {
    let mut header: Option<Vec<&str>> = None;
    let mut out = Vec::new();
    for (idx, row) in text.lines().enumerate() {
        let line = idx + 1;
        if row.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = row.split(',').collect();
        if header.is_none() && out.is_empty() && cols[0].trim().parse::<f64>().is_err() {
            header = Some(cols);
            continue;
        }
        let sample = if let Some(h) = &header {
            let pos = |name: &str| h.iter().position(|c| c.trim() == name);
            let len: usize = number(field(&cols, pos("length"), line, "length")?, line, "length")?;
            let report = (0..len)
                .map(|k| {
                    let name = format!("b{k}");
                    number(field(&cols, pos(&name), line, &name)?, line, &name)
                })
                .collect::<Result<Vec<u8>, _>>()?;
            Sample {
                time_s: number(field(&cols, pos("time"), line, "time")?, line, "time")?,
                phase: pos("phase")
                    .and_then(|i| cols.get(i))
                    .map(|s| s.trim().to_owned()),
                report,
            }
        } else {
            let len: usize = number(field(&cols, Some(1), line, "length")?, line, "length")?;
            let bytes = cols
                .get(2..2 + len)
                .ok_or_else(|| err(line, "row shorter than its length"))?;
            Sample {
                time_s: number(cols[0], line, "time")?,
                phase: None,
                report: bytes
                    .iter()
                    .map(|s| number(s, line, "byte"))
                    .collect::<Result<_, _>>()?,
            }
        };
        out.push(sample);
    }
    if out.is_empty() {
        return Err(err(0, "no data"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_format() {
        let s = parse_csv("0.5,3,1,2,255\n").unwrap();
        assert_eq!(
            s,
            vec![Sample {
                time_s: 0.5,
                phase: None,
                report: vec![1, 2, 255]
            }]
        );
    }

    #[test]
    fn labelled_format() {
        let s = parse_csv("time,step,phase,length,b0,b1\n0.1,0,rest,2,7,8\n").unwrap();
        assert_eq!(s[0].phase.as_deref(), Some("rest"));
        assert_eq!(s[0].report, vec![7, 8]);
    }

    #[test]
    fn errors_name_the_line() {
        assert_eq!(parse_csv("0.1,2,1,x\n").unwrap_err().line, 1);
        assert_eq!(parse_csv("").unwrap_err().line, 0);
    }
}
