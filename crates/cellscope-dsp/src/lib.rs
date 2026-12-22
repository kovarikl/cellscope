//! Generic signal processing on complex baseband buffers.
//!
//! Everything here works on slices of [`Sample`] at a sample rate that the
//! caller states. The crate knows nothing about GSM, channel rasters or
//! devices.
//!
//! - [`spectrum`]: averaged power spectra ([`SpectrumEstimator`],
//!   [`Spectrum`]).
//! - [`shift`]: frequency shifting ([`FrequencyShifter`]).
//! - [`fir`]: low-pass design, filtering and decimation ([`FirDecimator`]).
//! - [`resample`]: conversion between arbitrary rates ([`Resampler`]).
//!
//! Frequencies are `f64` hertz (`*_hz`) or cycles per sample (`*_norm`).
//! Powers are linear mean squares (`*_power`), so a complex tone of magnitude
//! 1.0 (full scale) has power 1.0, which is 0 dBFS.
//!
//! Stateful blocks give the same output however a stream is split into
//! buffers. After lost samples, tell them ([`SpectrumEstimator::gap`],
//! [`FirDecimator::reset`],
//! [`Resampler::reset`]).

use core::fmt;

pub mod fir;
pub mod resample;
pub mod shift;
pub mod spectrum;

pub use fir::FirDecimator;
pub use resample::Resampler;
pub use shift::FrequencyShifter;
pub use spectrum::{Spectrum, SpectrumEstimator, Window};

/// One complex baseband sample: I is the real part, Q the imaginary part.
pub type Sample = num_complex::Complex<f32>;

/// A processing parameter outside its documented range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParameterError(&'static str);

impl fmt::Display for ParameterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid parameter: {}", self.0)
    }
}

impl std::error::Error for ParameterError {}

/// A power ratio in decibels. Zero gives negative infinity.
#[must_use]
pub fn power_to_db(power: f64) -> f64 {
    10.0 * power.log10()
}

/// The power ratio of a level in decibels.
#[must_use]
pub fn db_to_power(db: f64) -> f64 {
    10.0_f64.powf(db / 10.0)
}

/// Converts a length or index to `f64`. Exact below 2^53, which no buffer
/// reaches.
#[allow(clippy::cast_precision_loss)]
const fn real(n: usize) -> f64 {
    n as f64
}

/// Rounds to `f32`; the precision loss is intended.
#[allow(clippy::cast_possible_truncation)]
const fn narrow(x: f64) -> f32 {
    x as f32
}
