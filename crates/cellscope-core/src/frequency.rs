//! Radio frequencies and frequency ranges.
//!
//! Frequencies are stored as integer hertz. Every GSM channel centre defined
//! in 3GPP TS 45.005 §2 lies on a 200 kHz raster with a 100 kHz or 200 kHz
//! origin, so integer hertz represents all of them exactly. Floating-point
//! values appear only at the boundary to DSP code, where tuning offsets are
//! computed.

use core::fmt;

/// A non-negative radio frequency, in integer hertz.
///
/// The maximum representable value is `u64::MAX` Hz, far above any frequency
/// this project deals with. Arithmetic is checked: operations that would
/// overflow or go below zero return `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Frequency(u64);

impl Frequency {
    /// Creates a frequency from hertz.
    #[must_use]
    pub const fn from_hz(hz: u64) -> Self {
        Self(hz)
    }

    /// Creates a frequency from kilohertz. Returns `None` on overflow.
    #[must_use]
    pub const fn from_khz(khz: u64) -> Option<Self> {
        match khz.checked_mul(1_000) {
            Some(hz) => Some(Self(hz)),
            None => None,
        }
    }

    /// Creates a frequency from megahertz. Returns `None` on overflow.
    #[must_use]
    pub const fn from_mhz(mhz: u64) -> Option<Self> {
        match mhz.checked_mul(1_000_000) {
            Some(hz) => Some(Self(hz)),
            None => None,
        }
    }

    /// Returns the frequency in hertz.
    #[must_use]
    pub const fn as_hz(self) -> u64 {
        self.0
    }

    /// Returns this frequency shifted by a signed offset in hertz, or `None`
    /// if the result would be negative or overflow.
    #[must_use]
    pub const fn checked_offset(self, offset_hz: i64) -> Option<Self> {
        match self.0.checked_add_signed(offset_hz) {
            Some(hz) => Some(Self(hz)),
            None => None,
        }
    }

    /// Returns the signed difference `self - other` in hertz, or `None` if it
    /// does not fit in an `i64`.
    #[must_use]
    pub fn offset_from(self, other: Self) -> Option<i64> {
        let diff = i128::from(self.0) - i128::from(other.0);
        i64::try_from(diff).ok()
    }
}

impl fmt::Display for Frequency {
    /// Formats in megahertz without rounding: `935.200 MHz` when the value is
    /// a whole number of kilohertz, otherwise with full hertz resolution, e.g.
    /// `935.200125 MHz`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mhz = self.0 / 1_000_000;
        let rem_hz = self.0 % 1_000_000;
        if rem_hz.is_multiple_of(1_000) {
            write!(f, "{mhz}.{:03} MHz", rem_hz / 1_000)
        } else {
            write!(f, "{mhz}.{rem_hz:06} MHz")
        }
    }
}

/// A closed (inclusive) frequency interval `[start, end]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrequencyRange {
    start: Frequency,
    end: Frequency,
}

/// Error returned when constructing an invalid [`FrequencyRange`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvertedRangeError {
    /// Requested lower bound.
    pub start: Frequency,
    /// Requested upper bound, which was below `start`.
    pub end: Frequency,
}

impl fmt::Display for InvertedRangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "frequency range start {} is above its end {}",
            self.start, self.end
        )
    }
}

impl std::error::Error for InvertedRangeError {}

impl FrequencyRange {
    /// Creates the inclusive range `[start, end]`.
    ///
    /// # Errors
    ///
    /// Returns [`InvertedRangeError`] if `start > end`. A single-frequency
    /// range (`start == end`) is valid.
    pub const fn new(start: Frequency, end: Frequency) -> Result<Self, InvertedRangeError> {
        if start.0 > end.0 {
            Err(InvertedRangeError { start, end })
        } else {
            Ok(Self { start, end })
        }
    }

    /// Lower bound (inclusive).
    #[must_use]
    pub const fn start(&self) -> Frequency {
        self.start
    }

    /// Upper bound (inclusive).
    #[must_use]
    pub const fn end(&self) -> Frequency {
        self.end
    }

    /// Width `end - start` in hertz.
    #[must_use]
    pub const fn width_hz(&self) -> u64 {
        self.end.0 - self.start.0
    }

    /// Whether `frequency` lies within the range, bounds included.
    #[must_use]
    pub const fn contains(&self, frequency: Frequency) -> bool {
        self.start.0 <= frequency.0 && frequency.0 <= self.end.0
    }

    /// Whether `other` lies entirely within this range.
    #[must_use]
    pub const fn contains_range(&self, other: &Self) -> bool {
        self.start.0 <= other.start.0 && other.end.0 <= self.end.0
    }

    /// The overlap of two ranges, or `None` if they are disjoint.
    #[must_use]
    pub fn intersection(&self, other: &Self) -> Option<Self> {
        let start = self.start.max(other.start);
        let end = self.end.min(other.end);
        Self::new(start, end).ok()
    }
}

impl fmt::Display for FrequencyRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} - {}", self.start, self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mhz(v: u64) -> Frequency {
        Frequency::from_mhz(v).unwrap()
    }

    #[test]
    fn unit_constructors_agree() {
        assert_eq!(
            Frequency::from_khz(935_200),
            Some(Frequency::from_hz(935_200_000))
        );
        assert_eq!(mhz(935), Frequency::from_hz(935_000_000));
    }

    #[test]
    fn unit_constructors_detect_overflow() {
        assert_eq!(Frequency::from_khz(u64::MAX), None);
        assert_eq!(Frequency::from_mhz(u64::MAX / 1_000), None);
    }

    #[test]
    fn offsets_are_checked() {
        let f = Frequency::from_hz(100);
        assert_eq!(f.checked_offset(-100), Some(Frequency::from_hz(0)));
        assert_eq!(f.checked_offset(-101), None);
        assert_eq!(Frequency::from_hz(u64::MAX).checked_offset(1), None);
        assert_eq!(mhz(935).offset_from(mhz(936)), Some(-1_000_000));
        assert_eq!(
            Frequency::from_hz(u64::MAX).offset_from(Frequency::from_hz(0)),
            None
        );
    }

    #[test]
    fn display_is_exact() {
        assert_eq!(Frequency::from_hz(935_200_000).to_string(), "935.200 MHz");
        assert_eq!(
            Frequency::from_hz(1_805_200_000).to_string(),
            "1805.200 MHz"
        );
        assert_eq!(
            Frequency::from_hz(935_200_125).to_string(),
            "935.200125 MHz"
        );
        assert_eq!(Frequency::from_hz(0).to_string(), "0.000 MHz");
    }

    #[test]
    fn range_rejects_inverted_bounds() {
        let err = FrequencyRange::new(mhz(960), mhz(935)).unwrap_err();
        assert_eq!(err.start, mhz(960));
        assert!(FrequencyRange::new(mhz(935), mhz(935)).is_ok());
    }

    #[test]
    fn range_containment_includes_bounds() {
        let r = FrequencyRange::new(mhz(935), mhz(960)).unwrap();
        assert!(r.contains(mhz(935)));
        assert!(r.contains(mhz(960)));
        assert!(!r.contains(Frequency::from_hz(960_000_001)));
        assert_eq!(r.width_hz(), 25_000_000);
    }

    #[test]
    fn range_intersection() {
        let a = FrequencyRange::new(mhz(900), mhz(950)).unwrap();
        let b = FrequencyRange::new(mhz(925), mhz(960)).unwrap();
        let c = FrequencyRange::new(mhz(951), mhz(960)).unwrap();
        assert_eq!(
            a.intersection(&b),
            Some(FrequencyRange::new(mhz(925), mhz(950)).unwrap())
        );
        assert_eq!(a.intersection(&c), None);
        assert!(b.contains_range(&c));
        assert!(!c.contains_range(&b));
    }
}
