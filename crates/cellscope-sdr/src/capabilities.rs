//! Declared capabilities of an IQ source.
//!
//! Capabilities are data supplied by the backend (or by a recording's
//! metadata). Nothing here probes hardware.

use core::fmt;
use core::ops::RangeInclusive;

use cellscope_core::{Frequency, FrequencyRange};

use crate::config::{GainSetting, StreamConfig};
use crate::error::ConfigError;

/// On-the-wire layout of complex baseband samples.
///
/// Names follow the SigMF `core:datatype` convention (`cu8`, `cf32_le`), which
/// is the recording format (`docs/testing/fixtures.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SampleFormat {
    /// Interleaved I/Q, each an unsigned 8-bit integer (SigMF `cu8`).
    /// The native output format of RTL2832U-based receivers. Zero level and
    /// scale are defined in [`crate::sample`].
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

    /// The format for a SigMF `core:datatype` string, or `None` if Cellscope
    /// does not support it.
    #[must_use]
    pub fn from_sigmf_datatype(datatype: &str) -> Option<Self> {
        match datatype {
            "cu8" => Some(Self::Cu8),
            "cf32_le" => Some(Self::Cf32Le),
            _ => None,
        }
    }
}

/// A receiver gain in tenths of a decibel (the resolution RTL-SDR drivers
/// use). Uncalibrated: a nominal device setting, not a measured gain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Gain(i32);

impl Gain {
    /// Creates a gain from tenths of a decibel (`496` is 49.6 dB).
    #[must_use]
    pub const fn from_tenths_db(tenths: i32) -> Self {
        Self(tenths)
    }

    /// The gain in tenths of a decibel.
    #[must_use]
    pub const fn as_tenths_db(self) -> i32 {
        self.0
    }

    /// The gain in decibels.
    #[must_use]
    pub fn as_db(self) -> f64 {
        f64::from(self.0) / 10.0
    }
}

impl fmt::Display for Gain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.1} dB", self.as_db())
    }
}

/// How a source's gain can be controlled.
///
/// A source without gain control (a recording) has no manual steps and no
/// automatic mode, which is the `Default`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GainCapabilities {
    steps: Vec<Gain>,
    automatic: bool,
}

impl GainCapabilities {
    /// Creates gain capabilities from the selectable steps (any order,
    /// duplicates removed) and whether the device can control gain itself.
    #[must_use]
    pub fn new(mut steps: Vec<Gain>, automatic: bool) -> Self {
        steps.sort_unstable();
        steps.dedup();
        Self { steps, automatic }
    }

    /// Selectable manual gains, ascending.
    #[must_use]
    pub fn steps(&self) -> &[Gain] {
        &self.steps
    }

    /// Whether automatic gain is available.
    #[must_use]
    pub const fn automatic(&self) -> bool {
        self.automatic
    }

    /// The step closest to `gain` (the lower one on a tie), or `None` if
    /// `gain` lies outside the span of the steps.
    #[must_use]
    pub fn nearest_step(&self, gain: Gain) -> Option<Gain> {
        let (first, last) = (self.steps.first()?, self.steps.last()?);
        if gain < *first || gain > *last {
            return None;
        }
        self.steps
            .iter()
            .copied()
            .min_by_key(|step| step.0.abs_diff(gain.0))
    }
}

/// Everything a caller needs to know about a source before configuring it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCapabilities {
    /// Centre frequencies the source can tune to.
    pub tuning: TuningCapabilities,
    /// Selectable sample rates in hertz, as inclusive ranges. A discrete rate
    /// is a one-point range. "Selectable" does not mean sustainable: a device
    /// may lose samples at its highest rates.
    pub sample_rates_hz: Vec<RangeInclusive<u32>>,
    /// Gain control.
    pub gain: GainCapabilities,
    /// Format of the samples before conversion to [`crate::Sample`].
    /// Recording in this format loses nothing.
    pub native_format: SampleFormat,
    /// Supported reference oscillator correction in parts per million, or
    /// `None` if the source has no such control.
    pub correction_ppm: Option<RangeInclusive<i32>>,
}

impl SourceCapabilities {
    /// Checks a request against these capabilities.
    ///
    /// # Errors
    ///
    /// The first unsupported setting, as a [`ConfigError`].
    pub fn check(&self, config: &StreamConfig) -> Result<(), ConfigError> {
        if !self.tuning.can_tune(config.center_frequency) {
            return Err(ConfigError::Frequency(config.center_frequency));
        }
        let rate = config.sample_rate_hz;
        if rate == 0 || !self.sample_rates_hz.iter().any(|r| r.contains(&rate)) {
            return Err(ConfigError::SampleRate(rate));
        }
        match config.gain {
            None => {}
            Some(GainSetting::Automatic) if self.gain.automatic() => {}
            Some(GainSetting::Manual(gain)) if self.gain.nearest_step(gain).is_some() => {}
            Some(gain) => return Err(ConfigError::Gain(gain)),
        }
        let ppm = config.correction_ppm;
        let supported = match &self.correction_ppm {
            Some(range) => range.contains(&ppm),
            None => ppm == 0,
        };
        if !supported {
            return Err(ConfigError::Correction(ppm));
        }
        Ok(())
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
    }

    #[test]
    fn sigmf_datatypes_are_the_published_names() {
        for (format, name) in [
            (SampleFormat::Cu8, "cu8"),
            (SampleFormat::Cf32Le, "cf32_le"),
        ] {
            assert_eq!(format.sigmf_datatype(), name);
            assert_eq!(SampleFormat::from_sigmf_datatype(name), Some(format));
        }
        for unsupported in ["cf32_be", "ru8", "ci16_le", "CU8", ""] {
            assert_eq!(SampleFormat::from_sigmf_datatype(unsupported), None);
        }
    }

    fn gains(tenths: &[i32]) -> Vec<Gain> {
        tenths.iter().copied().map(Gain::from_tenths_db).collect()
    }

    #[test]
    fn nearest_gain_step() {
        let caps = GainCapabilities::new(gains(&[496, 0, 9, 14, 9]), true);
        assert_eq!(caps.steps(), gains(&[0, 9, 14, 496]));
        let nearest = |t| {
            caps.nearest_step(Gain::from_tenths_db(t))
                .map(Gain::as_tenths_db)
        };
        assert_eq!(nearest(9), Some(9));
        assert_eq!(nearest(12), Some(14));
        assert_eq!(nearest(255), Some(14)); // tie (241 each way): lower step
        assert_eq!(nearest(256), Some(496));
        assert_eq!(nearest(-1), None);
        assert_eq!(nearest(497), None);
        assert_eq!(
            GainCapabilities::default().nearest_step(Gain::from_tenths_db(0)),
            None
        );
        assert_eq!(Gain::from_tenths_db(496).to_string(), "49.6 dB");
        assert_eq!(Gain::from_tenths_db(-5).to_string(), "-0.5 dB");
    }

    #[test]
    fn check_reports_each_unsupported_setting() {
        let caps = SourceCapabilities {
            tuning: TuningCapabilities::new(vec![r(24, 1766)]),
            sample_rates_hz: vec![225_001..=300_000, 900_001..=3_200_000],
            gain: GainCapabilities::new(gains(&[0, 496]), false),
            native_format: SampleFormat::Cu8,
            correction_ppm: Some(-100..=100),
        };
        let good = StreamConfig::new(Frequency::from_mhz(947).unwrap(), 1_000_000);
        assert_eq!(caps.check(&good), Ok(()));

        let mut c = good.clone();
        c.center_frequency = Frequency::from_mhz(1800).unwrap();
        assert_eq!(
            caps.check(&c),
            Err(ConfigError::Frequency(c.center_frequency))
        );
        for rate in [0, 225_000, 300_001, 900_000, 3_200_001] {
            let mut c = good.clone();
            c.sample_rate_hz = rate;
            assert_eq!(caps.check(&c), Err(ConfigError::SampleRate(rate)));
        }
        for gain in [
            GainSetting::Automatic,
            GainSetting::Manual(Gain::from_tenths_db(500)),
        ] {
            let mut c = good.clone();
            c.gain = Some(gain);
            assert_eq!(caps.check(&c), Err(ConfigError::Gain(gain)));
        }
        let mut c = good.clone();
        c.correction_ppm = 101;
        assert_eq!(caps.check(&c), Err(ConfigError::Correction(101)));

        // Without correction support only "no correction" is acceptable.
        let fixed = SourceCapabilities {
            correction_ppm: None,
            ..caps
        };
        assert_eq!(fixed.check(&good), Ok(()));
        c.correction_ppm = 1;
        assert_eq!(fixed.check(&c), Err(ConfigError::Correction(1)));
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
