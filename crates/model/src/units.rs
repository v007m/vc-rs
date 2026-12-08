use std::fmt;

use serde::{Deserialize, Serialize};

/// A length of time written in a definition file (`250ms`, `2s`, `1m`).
///
/// Plain data: the template crate parses the text; this type only carries the value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Duration(std::time::Duration);

impl Duration {
    /// Wraps a standard duration.
    #[must_use]
    pub const fn new(value: std::time::Duration) -> Self {
        Self(value)
    }

    /// The standard duration.
    #[must_use]
    pub const fn get(self) -> std::time::Duration {
        self.0
    }
}

/// The duration as a file writes it, in compound units from the largest: `300ms`, `1s`,
/// `1m30s`, `2m`, `1h30m` (D945). Under a second, or not a whole second, it is milliseconds; a
/// fraction of a millisecond reads as `1.50ms`.
impl fmt::Display for Duration {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.0.subsec_nanos().is_multiple_of(1_000_000) {
            return write!(out, "{:.2}ms", self.0.as_secs_f64() * 1000.0);
        }
        let millis = self.0.as_millis();
        if millis < 1000 || !millis.is_multiple_of(1000) {
            return write!(out, "{millis}ms");
        }
        let secs = millis / 1000;
        for (amount, unit) in [(secs / 3600, 'h'), (secs % 3600 / 60, 'm'), (secs % 60, 's')] {
            if amount > 0 {
                write!(out, "{amount}{unit}")?;
            }
        }
        Ok(())
    }
}

/// A number of bytes written in a definition file (`4kb`, `1mb`).
///
/// Plain data: the template crate parses the text; this type only carries the value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Size(u64);

impl Size {
    /// A size of `bytes` bytes.
    #[must_use]
    pub const fn from_bytes(bytes: u64) -> Self {
        Self(bytes)
    }

    /// The size in bytes.
    #[must_use]
    pub const fn bytes(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Size};

    #[test]
    fn units_carry_their_value() {
        let std = std::time::Duration::from_millis(250);
        assert_eq!(Duration::new(std).get(), std);
        assert_eq!(Size::from_bytes(4096).bytes(), 4096);
        assert!(Size::from_bytes(1) < Size::from_bytes(2));
    }

    #[test]
    fn a_duration_reads_in_compound_units() {
        let text = |millis: u64| Duration::new(std::time::Duration::from_millis(millis)).to_string();
        assert_eq!([90_000, 3_690_000, 5_400_000, 61_000].map(text), ["1m30s", "1h1m30s", "1h30m", "1m1s"]);
    }

    #[test]
    fn a_duration_reads_as_its_largest_whole_unit() {
        let text = |millis: u64| Duration::new(std::time::Duration::from_millis(millis)).to_string();
        assert_eq!(
            [0, 1, 300, 1000, 1500, 90_000, 120_000, 7_200_000].map(text),
            ["0ms", "1ms", "300ms", "1s", "1500ms", "1m30s", "2m", "2h"]
        );
        assert_eq!(Duration::new(std::time::Duration::from_micros(1500)).to_string(), "1.50ms");
    }
}
