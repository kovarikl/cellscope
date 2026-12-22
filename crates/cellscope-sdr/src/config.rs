//! Stream configuration: what a caller requests and what the source applied.

use core::fmt;

use cellscope_core::Frequency;

use crate::capabilities::Gain;

/// Requested gain control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GainSetting {
    /// The device controls its gain itself. Levels are then not comparable
    /// between captures.
    Automatic,
    /// A fixed gain; the source applies its nearest step.
    Manual(Gain),
}

impl fmt::Display for GainSetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Automatic => f.write_str("automatic gain"),
            Self::Manual(gain) => gain.fmt(f),
        }
    }
}

/// A stream request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamConfig {
    /// Centre frequency.
    pub center_frequency: Frequency,
    /// Complex samples per second.
    pub sample_rate_hz: u32,
    /// Gain, or `None` for the source's default (the only choice for sources
    /// without gain control).
    pub gain: Option<GainSetting>,
    /// Correction of the source's reference oscillator in parts per million.
    /// Positive means that the oscillator runs fast. Zero: no correction.
    pub correction_ppm: i32,
}

impl StreamConfig {
    /// A request with the source's default gain and no frequency correction.
    #[must_use]
    pub const fn new(center_frequency: Frequency, sample_rate_hz: u32) -> Self {
        Self {
            center_frequency,
            sample_rate_hz,
            gain: None,
            correction_ppm: 0,
        }
    }
}

/// What the source reports after configuration. Use these values, not the
/// request, for all processing.
#[derive(Debug, Clone, PartialEq)]
pub struct AppliedConfig {
    /// Centre frequency as reported by the source. Synthesiser quantisation
    /// that a driver does not report is documented by the backend.
    pub center_frequency: Frequency,
    /// Sample rate in hertz. Not an integer in general: devices derive it
    /// from a reference clock with a fractional divider.
    pub sample_rate_hz: f64,
    /// Gain in effect, or `None` if unknown or not applicable. A recording
    /// reports the gain it was made with.
    pub gain: Option<GainSetting>,
    /// Correction in effect, in parts per million.
    pub correction_ppm: i32,
}
