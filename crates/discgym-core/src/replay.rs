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
    s.parse()
        .map_err(|_| err(line, format!("{name}: not a number: {s:?}")))
}

/// Latest accepted sample time in seconds (about 11.5 days). Larger times are rejected,
/// so replay arithmetic cannot overflow.
pub const MAX_TIME_S: f64 = 1.0e6;

/// Parses and checks a sample time: finite, 0 ≤ t ≤ [`MAX_TIME_S`] and not before `prev`.
fn time(s: &str, line: usize, prev: Option<f64>) -> Result<f64, ReplayError> {
    let t: f64 = number(s, line, "time")?;
    if !t.is_finite() || !(0.0..=MAX_TIME_S).contains(&t) {
        return Err(err(
            line,
            format!("time: {s:?} is not between 0 and {MAX_TIME_S} seconds"),
        ));
    }
    if let Some(prev) = prev
        && t < prev
    {
        return Err(err(line, format!("time goes backwards: {t} after {prev}")));
    }
    Ok(t)
}

/// A field without surrounding whitespace and double quotes (quoted commas are not supported).
fn unquote(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(s)
}

/// Parses a recording in either format.
///
/// - A UTF-8 byte order mark is ignored, fields may be quoted with `"`.
/// - The first row is a header if it names the columns `time` and `length`, otherwise it
///   must be data.
/// - Times must be finite, between 0 and [`MAX_TIME_S`], and must not go backwards
///   (equal times are allowed: the board's buffer can deliver several reports at once).
///   A recording that breaks this is rejected as a whole, not repaired.
///
/// # Errors
/// A [`ReplayError`] naming the line of the first malformed row, or line 0 if there is no data.
pub fn parse_csv(text: &str) -> Result<Vec<Sample>, ReplayError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut header: Option<Vec<&str>> = None;
    let mut first = true;
    let mut out: Vec<Sample> = Vec::new();
    for (idx, row) in text.lines().enumerate() {
        let line = idx + 1;
        if row.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = row.split(',').map(unquote).collect();
        if std::mem::take(&mut first) && cols[0].parse::<f64>().is_err() {
            if cols.contains(&"time") && cols.contains(&"length") {
                header = Some(cols);
                continue;
            }
            return Err(err(
                line,
                format!(
                    "neither a header (with columns time and length) nor data: time: not a number: {:?}",
                    cols[0]
                ),
            ));
        }
        let prev = out.last().map(|s| s.time_s);
        let sample = if let Some(h) = &header {
            let pos = |name: &str| h.iter().position(|c| *c == name);
            let len: usize = number(field(&cols, pos("length"), line, "length")?, line, "length")?;
            let report = (0..len)
                .map(|k| {
                    let name = format!("b{k}");
                    number(field(&cols, pos(&name), line, &name)?, line, &name)
                })
                .collect::<Result<Vec<u8>, _>>()?;
            Sample {
                time_s: time(field(&cols, pos("time"), line, "time")?, line, prev)?,
                phase: pos("phase")
                    .and_then(|i| cols.get(i))
                    .map(|s| (*s).to_owned()),
                report,
            }
        } else {
            let len: usize = number(field(&cols, Some(1), line, "length")?, line, "length")?;
            let bytes = 2usize
                .checked_add(len)
                .and_then(|end| cols.get(2..end))
                .ok_or_else(|| {
                    err(
                        line,
                        format!("row has {} bytes, its length says {len}", cols.len() - 2),
                    )
                })?;
            Sample {
                time_s: time(cols[0], line, prev)?,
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

/// Extracts the report bytes from one JSON line of `sensor stream --raw` (`tools/sensor/`):
/// the hex string of the top-level `"report"` key. Returns `None` for lines without a
/// valid report: no such key, not a string, empty, odd length or not hex.
#[must_use]
pub fn parse_sensor_line(line: &str) -> Option<Vec<u8>> {
    let hex = top_level_string(line.trim(), "report")?;
    if hex.is_empty() || hex.len() % 2 != 0 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Index of the `"` that ends the JSON string starting at `start`.
fn string_end(b: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'"' => return Some(i),
            _ => i += 1,
        }
    }
    None
}

/// The raw text of the string value of `key` in a one-line JSON object, ignoring keys of
/// nested objects and anything inside strings. Escapes are not decoded.
fn top_level_string<'a>(obj: &'a str, key: &str) -> Option<&'a str> {
    let b = obj.as_bytes();
    if b.first() != Some(&b'{') {
        return None;
    }
    let (mut i, mut depth, mut expect_key) = (1, 1usize, true);
    let mut current: Option<&str> = None;
    while i < b.len() {
        match b[i] {
            b'"' => {
                let end = string_end(b, i)?;
                let s = &obj[i + 1..end];
                if depth == 1 {
                    if expect_key {
                        current = Some(s);
                    } else if current == Some(key) {
                        return Some(s);
                    }
                }
                i = end;
            }
            b':' if depth == 1 => expect_key = false,
            b',' if depth == 1 => {
                expect_key = true;
                current = None;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return None;
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensor_line() {
        let line = r#"{"ts": "x", "value": {"x": 1.0}, "raw": {"a": 1}, "report": "0115ff00"}"#;
        assert_eq!(parse_sensor_line(line), Some(vec![0x01, 0x15, 0xff, 0x00]));
        assert_eq!(parse_sensor_line(r#"{"report": "0g"}"#), None);
        assert_eq!(parse_sensor_line("{}"), None);
    }

    #[test]
    fn sensor_line_rejects_odd_values() {
        assert_eq!(parse_sensor_line(r#"{"report": ""}"#), None, "empty");
        assert_eq!(
            parse_sensor_line(r#"{"report": "+f+f"}"#),
            None,
            "sign is not hex"
        );
        assert_eq!(
            parse_sensor_line(r#"{"report": "012"}"#),
            None,
            "odd length"
        );
        assert_eq!(parse_sensor_line(r#"{"report": 12}"#), None, "not a string");
        assert_eq!(parse_sensor_line("not json"), None);
        assert_eq!(parse_sensor_line(r#"{"report": "01"#), None, "unterminated");
        // "report" inside a string value or a nested object is not the key
        assert_eq!(
            parse_sensor_line(r#"{"note": "\"report\": \"ff\"", "x": 1}"#),
            None
        );
        assert_eq!(parse_sensor_line(r#"{"raw": {"report": "ff"}}"#), None);
        assert_eq!(
            parse_sensor_line(r#"{"raw": {"report": "ff"}, "note": "report:", "report": "0a0B"}"#),
            Some(vec![0x0a, 0x0b])
        );
    }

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
        assert_eq!(parse_csv("\n  \n").unwrap_err().line, 0);
        assert_eq!(
            parse_csv("time,length,b0\n").unwrap_err().line,
            0,
            "header only"
        );
    }

    fn error(text: &str) -> String {
        parse_csv(text).unwrap_err().to_string()
    }

    #[test]
    fn rejects_bad_times() {
        for t in ["inf", "-inf", "NaN", "1e30", "-0.1", "1000001"] {
            let e = error(&format!("0.0,1,5\n{t},1,5\n"));
            assert!(e.starts_with("line 2: time:"), "{t}: {e}");
            assert!(e.contains("between 0 and"), "{t}: {e}");
        }
        let e = error("time,length,b0\n0.5,1,5\n0.4,1,5\n");
        assert_eq!(e, "line 3: time goes backwards: 0.4 after 0.5");
        // equal times are fine (several reports from the device buffer at once)
        assert_eq!(parse_csv("0.1,1,5\n0.1,1,6\n").unwrap().len(), 2);
    }

    #[test]
    fn rejects_huge_lengths_without_panicking() {
        let e = error(&format!("0.0,{},1,2\n", usize::MAX));
        assert!(
            e.starts_with("line 1: row has 2 bytes, its length says"),
            "{e}"
        );
        assert!(error("0.0,3,1,2\n").contains("row has 2 bytes"));
        let e = error(&format!("time,length,b0\n0.0,{},1\n", usize::MAX));
        assert_eq!(e, "line 2: missing column b1");
    }

    #[test]
    fn byte_order_mark_and_quotes() {
        let plain = parse_csv("\u{feff}0.5,2,1,2\n").unwrap();
        assert_eq!(plain[0].report, vec![1, 2]);
        let labelled =
            parse_csv("\u{feff}\"time\",\"phase\",\"length\",\"b0\"\n\"0.1\",\"rest\",1,9\n")
                .unwrap();
        assert_eq!(labelled[0].phase.as_deref(), Some("rest"));
        assert_eq!(labelled[0].report, vec![9]);
    }

    #[test]
    fn malformed_first_row_is_reported_as_such() {
        let e = error("x,2,1,2\n0.1,2,1,2\n");
        assert_eq!(
            e,
            "line 1: neither a header (with columns time and length) nor data: time: not a number: \"x\""
        );
    }

    #[test]
    fn short_labelled_row_names_the_missing_column() {
        let e = error("time,step,phase,length,b0,b1\n0.1,0,rest,2,7\n");
        assert_eq!(e, "line 2: missing column b1");
        let e = error("time,length,b0\n0.1,1,300\n");
        assert_eq!(e, "line 2: b0: not a number: \"300\"");
    }
}
