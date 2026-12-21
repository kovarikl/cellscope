//! Declared capabilities of an IQ source.
//!
//! Capabilities are data supplied by the backend (or by a recording's
//! metadata). Nothing here probes hardware.

use cellscope_core::{Frequency, FrequencyRange};

/// On-the-wire layout of complex baseband samples.
///
/// Names follow the SigMF `core:datatype` convention (`cu8`, `cf32_le`), which
/// is the candidate recording format (`docs/testing/fixtures.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SampleFormat {
    /// Interleaved I/Q, each an unsigned 8-bit integer (SigMF `cu8`).
    /// The native output format of RTL2832U-based receivers; the zero level
    /// convention (127.5 vs 128) is an M1 open question
    /// (`docs/development/project-state.md`).
    Cu8,
    /// Interleaved I/Q, each a little-endian IEEE 754 `f32` (SigMF
    /// `cf32_le`). The internal processing format.
    Cf32Le,
}

impl SampleFormat {
    /// Bytes per complex sample (I and Q together).
    #[must_use]
    pub const fn bytes_per_sample(self) -> usize {
        match self {
            Self::Cu8 => 2,
            Self::Cf32Le => 8,
        }
    }

    /// The SigMF `core:datatype` string for this format.
    #[must_use]
    pub const fn sigmf_datatype(self) -> &'static str {
        match self {
            Self::Cu8 => "cu8",
            Self::Cf32Le => "cf32_le",
        }
    }
}

/// The set of centre frequencies a source can tune to.
///
/// Expressed as a list of disjoint, possibly non-contiguous ranges, because
/// real tuners have gaps. A recording has a single fixed centre frequency,
/// expressed as a one-point range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TuningCapabilities {
    ranges: Vec<FrequencyRange>,
}

impl TuningCapabilities {
    /// Creates tuning capabilities from ranges. Ranges are sorted; overlapping
    /// or touching ranges are merged so that queries see a canonical form.
    #[must_use]
    pub fn new(mut ranges: Vec<FrequencyRange>) -> Self {
        ranges.sort_by_key(FrequencyRange::start);
        let mut merged: Vec<FrequencyRange> = Vec::with_capacity(ranges.len());
        for r in ranges {
            match merged.last_mut() {
                Some(last) if r.start().as_hz() <= last.end().as_hz().saturating_add(1) => {
                    if r.end() > last.end() {
                        // last.start <= r.start <= r.end: ordered, cannot fail.
                        if let Ok(joined) = FrequencyRange::new(last.start(), r.end()) {
                            *last = joined;
                        }
                    }
                }
                _ => merged.push(r),
            }
        }
        Self { ranges: merged }
    }

    /// A source fixed at one centre frequency (e.g. a recording).
    #[must_use]
    pub fn fixed(center: Frequency) -> Self {
        let point = FrequencyRange::new(center, center)
            .unwrap_or_else(|_| unreachable!("a one-point range is ordered"));
        Self {
            ranges: vec![point],
        }
    }

    /// The canonical (sorted, merged) tunable ranges.
    #[must_use]
    pub fn ranges(&self) -> &[FrequencyRange] {
        &self.ranges
    }

    /// Whether the source can tune its centre frequency to `frequency`.
    #[must_use]
    pub fn can_tune(&self, frequency: Frequency) -> bool {
        self.ranges.iter().any(|r| r.contains(frequency))
    }

    /// Whether every frequency of `range` is tunable.
    #[must_use]
    pub fn covers(&self, range: &FrequencyRange) -> bool {
        self.ranges.iter().any(|r| r.contains_range(range))
    }

    /// The parts of `range` that are tunable, in ascending order.
    #[must_use]
    pub fn tunable_parts(&self, range: &FrequencyRange) -> Vec<FrequencyRange> {
        self.ranges
            .iter()
            .filter_map(|r| r.intersection(range))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(lo_mhz: u64, hi_mhz: u64) -> FrequencyRange {
        FrequencyRange::new(
            Frequency::from_mhz(lo_mhz).unwrap(),
            Frequency::from_mhz(hi_mhz).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn sample_format_sizes() {
        assert_eq!(SampleFormat::Cu8.bytes_per_sample(), 2);
        assert_eq!(SampleFormat::Cf32Le.bytes_per_sample(), 8);
        assert_eq!(SampleFormat::Cu8.sigmf_datatype(), "cu8");
    }

    #[test]
    fn ranges_are_sorted_and_merged() {
        let caps =
            TuningCapabilities::new(vec![r(900, 1000), r(24, 100), r(950, 1200), r(1300, 1400)]);
        assert_eq!(caps.ranges(), &[r(24, 100), r(900, 1200), r(1300, 1400)]);
    }

    #[test]
    fn adjacent_ranges_merge() {
        let a = r(24, 100);
        let b = FrequencyRange::new(
            Frequency::from_hz(100_000_001),
            Frequency::from_mhz(200).unwrap(),
        )
        .unwrap();
        let caps = TuningCapabilities::new(vec![b, a]);
        assert_eq!(caps.ranges(), &[r(24, 200)]);
    }

    #[test]
    fn coverage_queries_respect_gaps() {
        let caps = TuningCapabilities::new(vec![r(24, 1000), r(1100, 1766)]);
        assert!(caps.can_tune(Frequency::from_mhz(947).unwrap()));
        assert!(!caps.can_tune(Frequency::from_mhz(1050).unwrap()));
        assert!(caps.covers(&r(925, 960)));
        assert!(!caps.covers(&r(990, 1110)));
        assert_eq!(
            caps.tunable_parts(&r(990, 1110)),
            vec![r(990, 1000), r(1100, 1110)]
        );
        assert!(caps.tunable_parts(&r(1800, 1900)).is_empty());
    }

    #[test]
    fn fixed_source_tunes_only_its_centre() {
        let f = Frequency::from_mhz(947).unwrap();
        let caps = TuningCapabilities::fixed(f);
        assert!(caps.can_tune(f));
        assert!(!caps.can_tune(Frequency::from_hz(f.as_hz() + 1)));
    }
}
