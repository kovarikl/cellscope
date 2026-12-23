//! What to scan, and checking that against a source.

use core::fmt;
use std::time::Duration;

use cellscope_gsm::Band;
use cellscope_gsm::phy::BASEBAND_RATE_HZ;
use cellscope_sdr::{ConfigError as SourceConfigError, Sample, SourceCapabilities};

use crate::capture::sample_count;
use crate::detect::DetectionConfig;
use crate::plan::{Channel, PlanError, SurveyPlan};
use crate::survey::{SurveyConfig, Surveyor};

/// Longest dwell time. Up to here, the frame counts of two cells cannot be
/// confused ([`cellscope_gsm::sync::same_cell`]).
pub const MAX_DWELL: Duration = Duration::from_secs(20);

/// Captures in memory at any time: one being received, one being processed.
pub(crate) const CAPTURES: usize = 2;

/// When a scan ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanMode {
    /// After one pass over the bands.
    SinglePass,
    /// When it is cancelled. Every pass surveys all channels, but a channel
    /// that was decoded less than `revisit` ago is not decoded again.
    Continuous {
        /// Least time between two attempts to decode a channel. Zero: every
        /// pass.
        revisit: Duration,
    },
}

/// Which channels to decode after the survey.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelSelection {
    /// Those that stand out from the noise floor ([`crate::detect`]). Misses
    /// weak cells.
    Candidates,
    /// All that the source can receive.
    All,
}

/// How to scan.
#[derive(Debug, Clone, PartialEq)]
pub struct ScanConfig {
    /// The bands, in this order. They must not overlap.
    pub bands: Vec<Band>,
    /// When to end.
    pub mode: ScanMode,
    /// Which channels to decode.
    pub channels: ChannelSelection,
    /// Reception (sample rate, gain, correction) and the survey.
    pub survey: SurveyConfig,
    /// Limits for candidates.
    pub detection: DetectionConfig,
    /// Signal time to receive for decoding, for all channels of a hop at once.
    ///
    /// The default, 2 s, holds eight consecutive BCCH blocks and so every
    /// message of types 1, 2, 3, 4 and either 2bis or 2ter that the cell sends
    /// (TS 45.002 V19.0.0 §6.3.1.3). If a cell sends both 2bis and 2ter, 8 s are
    /// needed for the latter.
    pub dwell: Duration,
}

impl ScanConfig {
    /// A single pass over `bands` that decodes the candidates.
    #[must_use]
    pub fn new(bands: Vec<Band>) -> Self {
        Self {
            bands,
            mode: ScanMode::SinglePass,
            channels: ChannelSelection::Candidates,
            survey: SurveyConfig::default(),
            detection: DetectionConfig::default(),
            dwell: Duration::from_secs(2),
        }
    }

    /// Checks everything against a source and plans the hops. Channels that the
    /// source cannot receive are not an error as long as there are others; see
    /// [`ScanPlan::untunable`].
    ///
    /// # Errors
    ///
    /// The first problem found.
    pub fn plan(&self, capabilities: &SourceCapabilities) -> Result<ScanPlan, ConfigError> {
        if self.bands.is_empty() {
            return Err(ConfigError::NoBands);
        }
        for (i, &a) in self.bands.iter().enumerate() {
            for &b in self.bands.iter().skip(i + 1) {
                let (first, second) = (a.downlink_band(), b.downlink_band());
                if first.intersection(&second).is_some() {
                    return Err(ConfigError::OverlappingBands(a, b));
                }
            }
        }
        let rate_hz = self.survey.sample_rate_hz;
        if f64::from(rate_hz) < BASEBAND_RATE_HZ {
            return Err(ConfigError::SampleRateTooLow(rate_hz));
        }
        for dwell in [self.dwell, self.survey.dwell] {
            if dwell < Duration::from_millis(1) || dwell > MAX_DWELL {
                return Err(ConfigError::Dwell(dwell));
            }
        }
        if self.survey.stall_timeout.is_zero() {
            return Err(ConfigError::StallTimeout);
        }
        let fft_size = self.survey.fft_size;
        if Surveyor::new(self.survey.clone()).is_err()
            || sample_count(self.survey.dwell, rate_hz) < fft_size as u64
        {
            return Err(ConfigError::FftSize(fft_size));
        }
        let surveys = self
            .bands
            .iter()
            .map(|&band| SurveyPlan::new(band, capabilities, rate_hz))
            .collect::<Result<Vec<_>, _>>()?;
        let hops = || surveys.iter().flat_map(|survey| &survey.hops);
        if hops().next().is_none() {
            return Err(ConfigError::NothingTunable);
        }
        for hop in hops() {
            capabilities.check(&self.survey.request(hop.center, self.dwell).stream)?;
        }
        Ok(ScanPlan {
            config: self.clone(),
            surveys,
        })
    }
}

/// A checked [`ScanConfig`] with its hops.
#[derive(Debug, Clone, PartialEq)]
pub struct ScanPlan {
    config: ScanConfig,
    surveys: Vec<SurveyPlan>,
}

impl ScanPlan {
    /// The configuration.
    #[must_use]
    pub const fn config(&self) -> &ScanConfig {
        &self.config
    }

    /// The hops, for each band.
    #[must_use]
    pub fn surveys(&self) -> &[SurveyPlan] {
        &self.surveys
    }

    /// Number of hops over all bands.
    #[must_use]
    pub fn hop_count(&self) -> usize {
        self.surveys.iter().map(|survey| survey.hops.len()).sum()
    }

    /// Channels that the source cannot receive.
    pub fn untunable(&self) -> impl Iterator<Item = (Band, Channel)> {
        self.surveys
            .iter()
            .flat_map(|survey| survey.untunable.iter().map(|&c| (survey.band, c)))
    }

    /// Memory for received samples, in bytes. It does not grow during the scan.
    /// Decoding needs the baseband of one channel in addition, less than one
    /// capture.
    #[must_use]
    pub fn capture_bytes(&self) -> u64 {
        let survey = &self.config.survey;
        let longest = self.config.dwell.max(survey.dwell);
        sample_count(longest, survey.sample_rate_hz)
            * (CAPTURES as u64)
            * (size_of::<Sample>() as u64)
    }
}

/// A configuration that cannot be used, or not with this source.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConfigError {
    /// No band is given.
    NoBands,
    /// Two bands share frequencies.
    OverlappingBands(Band, Band),
    /// The sample rate (Hz) is below what decoding needs, 1.0833 MHz.
    SampleRateTooLow(u32),
    /// A dwell time is below 1 ms or above [`MAX_DWELL`].
    Dwell(Duration),
    /// The stall timeout is zero.
    StallTimeout,
    /// The transform size is invalid, too small to resolve a channel, or longer
    /// than the survey's dwell time.
    FftSize(usize),
    /// The source cannot be planned for.
    Plan(PlanError),
    /// The source does not offer a requested setting.
    Source(SourceConfigError),
    /// The source can receive none of the channels.
    NothingTunable,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoBands => f.write_str("no band to scan"),
            Self::OverlappingBands(a, b) => {
                write!(f, "{} and {} overlap", a.name(), b.name())
            }
            Self::SampleRateTooLow(rate) => {
                write!(f, "sample rate {rate} Hz is too low to decode GSM carriers")
            }
            Self::Dwell(dwell) => write!(
                f,
                "a dwell time of {dwell:?} is not between 1 ms and {MAX_DWELL:?}"
            ),
            Self::StallTimeout => f.write_str("the stall timeout is zero"),
            Self::FftSize(size) => write!(f, "a transform size of {size} is not usable"),
            Self::Plan(error) => error.fmt(f),
            Self::Source(error) => error.fmt(f),
            Self::NothingTunable => f.write_str("the source can receive none of the channels"),
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Plan(error) => Some(error),
            Self::Source(error) => Some(error),
            _ => None,
        }
    }
}

impl From<PlanError> for ConfigError {
    fn from(error: PlanError) -> Self {
        Self::Plan(error)
    }
}

impl From<SourceConfigError> for ConfigError {
    fn from(error: SourceConfigError) -> Self {
        Self::Source(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cellscope_core::{Frequency, FrequencyRange};
    use cellscope_sdr::{Gain, GainCapabilities, GainSetting, SampleFormat, TuningCapabilities};

    fn capabilities(low_mhz: u64, high_mhz: u64) -> SourceCapabilities {
        let mhz = |v| Frequency::from_mhz(v).unwrap();
        let range = FrequencyRange::new(mhz(low_mhz), mhz(high_mhz)).unwrap();
        SourceCapabilities {
            tuning: TuningCapabilities::new(vec![range]),
            sample_rates_hz: vec![225_001..=300_000, 900_001..=3_200_000],
            gain: GainCapabilities::new(vec![Gain::from_tenths_db(402)], false),
            native_format: SampleFormat::Cu8,
            correction_ppm: Some(-100..=100),
        }
    }

    #[test]
    fn a_plan_covers_the_bands() {
        let caps = capabilities(24, 1766);
        let config = ScanConfig::new(vec![Band::EGsm900, Band::Gsm850]);
        let plan = config.plan(&caps).unwrap();
        assert_eq!(plan.config(), &config);
        // 174 and 124 channels, ten per hop.
        assert_eq!(plan.hop_count(), 18 + 13);
        assert_eq!(plan.untunable().count(), 0);
        // Two captures of 2 s, 2.4 MS/s, 8 bytes per sample.
        assert_eq!(plan.capture_bytes(), 2 * 2 * 2_400_000 * 8);

        // One of the bands may be out of reach, but not all.
        let mixed = ScanConfig::new(vec![Band::EGsm900, Band::Pcs1900]);
        assert_eq!(mixed.plan(&caps).unwrap().untunable().count(), 299);
        let none = ScanConfig::new(vec![Band::Pcs1900]).plan(&caps);
        assert_eq!(none, Err(ConfigError::NothingTunable));
    }

    #[test]
    fn unusable_settings_are_rejected() {
        let caps = capabilities(24, 1766);
        let check = |change: &dyn Fn(&mut ScanConfig)| {
            let mut config = ScanConfig::new(vec![Band::EGsm900]);
            change(&mut config);
            config.plan(&caps).unwrap_err()
        };
        assert_eq!(check(&|c| c.bands.clear()), ConfigError::NoBands);
        assert_eq!(
            check(&|c| c.bands.push(Band::PGsm900)),
            ConfigError::OverlappingBands(Band::EGsm900, Band::PGsm900)
        );
        assert_eq!(
            check(&|c| c.survey.sample_rate_hz = 1_083_333),
            ConfigError::SampleRateTooLow(1_083_333)
        );
        assert_eq!(
            check(&|c| c.survey.sample_rate_hz = 4_000_000),
            ConfigError::Plan(PlanError::SampleRate(4_000_000))
        );
        for dwell in [Duration::ZERO, Duration::from_secs(21)] {
            assert_eq!(check(&|c| c.dwell = dwell), ConfigError::Dwell(dwell));
            assert_eq!(
                check(&|c| c.survey.dwell = dwell),
                ConfigError::Dwell(dwell)
            );
        }
        assert_eq!(
            check(&|c| c.survey.stall_timeout = Duration::ZERO),
            ConfigError::StallTimeout
        );
        for size in [0, 128, 1 << 20] {
            assert_eq!(
                check(&|c| c.survey.fft_size = size),
                ConfigError::FftSize(size)
            );
        }
        let gain = GainSetting::Automatic;
        assert_eq!(
            check(&|c| c.survey.gain = Some(gain)),
            ConfigError::Source(SourceConfigError::Gain(gain))
        );
        assert_eq!(
            check(&|c| c.survey.correction_ppm = 101),
            ConfigError::Source(SourceConfigError::Correction(101))
        );
    }
}
