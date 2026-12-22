//! Measuring the level of every channel of a plan.

use core::fmt;
use std::time::{Duration, Instant};

use cellscope_core::Frequency;
use cellscope_dsp::{ParameterError, Spectrum, SpectrumEstimator, Window, power_to_db};
use cellscope_gsm::CHANNEL_SPACING_HZ;
use cellscope_gsm::modulation::{BOUNDARY_WINDOW_HZ, MEASUREMENT_BANDWIDTH_HZ};
use cellscope_sdr::{AppliedConfig, GainSetting, IqSource, Sample, SourceError, StreamConfig};

use crate::plan::{Channel, Hop, SurveyPlan, usable_half_width_hz};

/// Coarsest spectrum that still resolves the parts of a channel.
const MAX_BIN_WIDTH_HZ: f64 = 10_000.0;
/// Bins replaced on each side of 0 Hz: a DC offset seen through a Hann window
/// occupies one, the second is a margin.
const DC_BINS: f64 = 2.0;
const READ_SAMPLES: usize = 16_384;
/// Longest single wait for samples.
const READ_TIMEOUT: Duration = Duration::from_millis(250);

/// How to receive and analyse each hop.
#[derive(Debug, Clone, PartialEq)]
pub struct SurveyConfig {
    /// Sample rate; must be the one of the plan.
    pub sample_rate_hz: u32,
    /// Receiver gain. Use a fixed one: with automatic gain, levels from
    /// different hops are not comparable.
    pub gain: Option<GainSetting>,
    /// Correction of the receiver's reference oscillator.
    pub correction_ppm: i32,
    /// Signal time to average per hop. The default, 100 ms, is about 22 TDMA
    /// frames, so that carriers active in only some timeslots are averaged
    /// evenly.
    pub dwell: Duration,
    /// Fourier transform size. The default of 2048 gives 1.2 kHz per bin at
    /// 2.4 MS/s.
    pub fft_size: usize,
    /// Give up if the source delivers nothing for this long.
    pub stall_timeout: Duration,
}

impl Default for SurveyConfig {
    fn default() -> Self {
        Self {
            sample_rate_hz: 2_400_000,
            gain: None,
            correction_ppm: 0,
            dwell: Duration::from_millis(100),
            fft_size: 2048,
            stall_timeout: Duration::from_secs(2),
        }
    }
}

/// Why a survey failed.
#[derive(Debug)]
#[non_exhaustive]
pub enum SurveyError {
    /// The source failed.
    Source(SourceError),
    /// The source delivered nothing for the stall timeout.
    Stalled,
    /// The stream at this frequency ended before one spectrum was complete.
    TooShort(Frequency),
    /// Unusable transform size.
    Parameter(ParameterError),
    /// The spectrum cannot resolve a channel: transform size too small, or a
    /// hop outside the received bandwidth.
    Resolution,
}

impl fmt::Display for SurveyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source(error) => error.fmt(f),
            Self::Stalled => f.write_str("the source stopped delivering samples"),
            Self::TooShort(center) => write!(f, "too few samples at {center}"),
            Self::Parameter(error) => error.fmt(f),
            Self::Resolution => f.write_str("the spectrum does not resolve the channels"),
        }
    }
}

impl std::error::Error for SurveyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Source(error) => Some(error),
            Self::Parameter(error) => Some(error),
            _ => None,
        }
    }
}

impl From<SourceError> for SurveyError {
    fn from(error: SourceError) -> Self {
        Self::Source(error)
    }
}

impl From<ParameterError> for SurveyError {
    fn from(error: ParameterError) -> Self {
        Self::Parameter(error)
    }
}

/// What was measured on one channel. Powers are linear, relative to full
/// scale, in [`MEASUREMENT_BANDWIDTH_HZ`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChannelLevel {
    /// The channel.
    pub channel: Channel,
    /// Power around the carrier frequency, noise included.
    pub power: f64,
    /// Power density around the lower and upper channel boundary, scaled to
    /// the measurement bandwidth: equal to `power` for a flat spectrum.
    pub boundary_powers: [f64; 2],
    /// Share of `power` in the strongest three neighbouring bins.
    pub peak_share: f64,
    /// The frequency outside the received bandwidth that aliases onto this
    /// channel with the least attenuation.
    pub alias: Option<Frequency>,
}

impl ChannelLevel {
    /// `power` in decibels relative to full scale.
    #[must_use]
    pub fn dbfs(&self) -> f64 {
        power_to_db(self.power)
    }
}

/// The usable part of one hop's spectrum, for display or export.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// Centre frequency of the hop.
    pub center: Frequency,
    /// Offset of the first level from the centre, in hertz.
    pub first_offset_hz: f64,
    /// Distance between levels, in hertz.
    pub step_hz: f64,
    /// Power per step in dBFS, by ascending frequency. The bins at the centre
    /// are interpolated.
    pub levels_dbfs: Vec<f64>,
}

/// The measurement of one hop.
#[derive(Debug, Clone, PartialEq)]
pub struct HopMeasurement {
    /// What the source applied.
    pub applied: AppliedConfig,
    /// Levels of the hop's channels.
    pub levels: Vec<ChannelLevel>,
    /// The spectrum they were taken from.
    pub snapshot: Snapshot,
    /// Samples received.
    pub samples: u64,
    /// Breaks in the stream. The spectrum excludes them, so they cost
    /// averaging time but do not distort it.
    pub discontinuities: u32,
}

/// The result of a survey.
#[derive(Debug, Clone, PartialEq)]
pub struct Survey {
    /// All measured channels by ascending frequency.
    pub levels: Vec<ChannelLevel>,
    /// The hops in the order of the plan.
    pub hops: Vec<HopMeasurement>,
}

/// Runs a whole plan. To cancel between hops, use [`Surveyor`] instead.
///
/// # Errors
///
/// The first [`SurveyError`]. The source is stopped in any case.
pub fn survey(
    source: &mut dyn IqSource,
    plan: &SurveyPlan,
    config: &SurveyConfig,
) -> Result<Survey, SurveyError> {
    let mut surveyor = Surveyor::new(config.clone())?;
    let hops = plan
        .hops
        .iter()
        .map(|hop| surveyor.measure(source, hop))
        .collect::<Result<Vec<_>, _>>()?;
    let levels = hops.iter().flat_map(|h| h.levels.iter().copied()).collect();
    Ok(Survey { levels, hops })
}

/// Measures hops one at a time, reusing its buffers.
#[derive(Debug)]
pub struct Surveyor {
    config: SurveyConfig,
    estimator: SpectrumEstimator,
    buffer: Vec<Sample>,
}

impl Surveyor {
    /// Prepares for surveys with `config`.
    ///
    /// # Errors
    ///
    /// [`SurveyError::Parameter`] or [`SurveyError::Resolution`] if the
    /// transform size is unusable.
    pub fn new(config: SurveyConfig) -> Result<Self, SurveyError> {
        let estimator = SpectrumEstimator::new(config.fft_size, Window::Hann, config.fft_size / 2)?;
        // Exact: transform sizes are far below 2^53.
        #[allow(clippy::cast_precision_loss)]
        let bin_width_hz = f64::from(config.sample_rate_hz) / config.fft_size as f64;
        if bin_width_hz > MAX_BIN_WIDTH_HZ {
            return Err(SurveyError::Resolution);
        }
        Ok(Self {
            config,
            estimator,
            buffer: vec![Sample::default(); READ_SAMPLES],
        })
    }

    /// Tunes a stopped source to `hop`, receives for the dwell time, stops the
    /// source and evaluates. A finite source may deliver less than the dwell
    /// time; see [`HopMeasurement::samples`].
    ///
    /// Blocks for the dwell time plus the source's time to start. No settling
    /// time is discarded: on the RTL-SDR Blog V4 none is visible
    /// (`docs/development/hardware.md`).
    ///
    /// # Errors
    ///
    /// Any [`SurveyError`]. The source is stopped in any case.
    pub fn measure(
        &mut self,
        source: &mut dyn IqSource,
        hop: &Hop,
    ) -> Result<HopMeasurement, SurveyError> {
        let applied = source.configure(&StreamConfig {
            center_frequency: hop.center,
            sample_rate_hz: self.config.sample_rate_hz,
            gain: self.config.gain,
            correction_ppm: self.config.correction_ppm,
        })?;
        self.estimator.reset();
        source.start()?;
        let received = self.receive(source);
        let stopped = source.stop();
        let (samples, discontinuities) = received?;
        stopped?;

        let mut spectrum = self
            .estimator
            .spectrum(applied.sample_rate_hz)
            .ok_or(SurveyError::TooShort(hop.center))?;
        spectrum.interpolate_dc(DC_BINS * spectrum.bin_width_hz());
        let levels = hop
            .channels
            .iter()
            .map(|&channel| level(&spectrum, &applied, channel))
            .collect::<Option<_>>()
            .ok_or(SurveyError::Resolution)?;
        Ok(HopMeasurement {
            levels,
            snapshot: self.snapshot(&spectrum, applied.center_frequency),
            applied,
            samples,
            discontinuities,
        })
    }

    /// Feeds the dwell time into the estimator. Returns the number of samples
    /// and of discontinuities.
    fn receive(&mut self, source: &mut dyn IqSource) -> Result<(u64, u32), SurveyError> {
        // Whole milliseconds; more than u64 holds would be 500 million years.
        let dwell_ms = u64::try_from(self.config.dwell.as_millis()).unwrap_or(u64::MAX);
        let wanted = dwell_ms.saturating_mul(u64::from(self.config.sample_rate_hz)) / 1000;
        let timeout = READ_TIMEOUT.min(self.config.stall_timeout);
        let (mut samples, mut discontinuities) = (0, 0);
        let mut last_data = Instant::now();
        while samples < wanted {
            let size = usize::try_from(wanted - samples)
                .map_or(self.buffer.len(), |left| left.min(self.buffer.len()));
            match source.read(&mut self.buffer[..size], timeout) {
                Ok(info) => {
                    if info.discontinuity.is_some() {
                        self.estimator.gap();
                        discontinuities += 1;
                    }
                    self.estimator.push(&self.buffer[..info.samples]);
                    samples += info.samples as u64;
                    last_data = Instant::now();
                }
                Err(SourceError::EndOfStream) => break,
                Err(error) if error.is_transient() => {
                    if last_data.elapsed() >= self.config.stall_timeout {
                        return Err(SurveyError::Stalled);
                    }
                }
                Err(error) => return Err(error.into()),
            }
        }
        Ok((samples, discontinuities))
    }

    fn snapshot(&self, spectrum: &Spectrum, center: Frequency) -> Snapshot {
        // At most 5/12 of u32::MAX: exact in f64.
        #[allow(clippy::cast_precision_loss)]
        let half_width_hz = usable_half_width_hz(self.config.sample_rate_hz) as f64;
        let usable = |i: &usize| spectrum.frequency_hz(*i).abs() <= half_width_hz;
        let bins: Vec<usize> = (0..spectrum.powers().len()).filter(usable).collect();
        Snapshot {
            center,
            first_offset_hz: bins.first().map_or(0.0, |&i| spectrum.frequency_hz(i)),
            step_hz: spectrum.bin_width_hz(),
            levels_dbfs: bins
                .iter()
                .map(|&i| power_to_db(spectrum.powers()[i]))
                .collect(),
        }
    }
}

/// Evaluates one channel, or `None` if it is not wholly inside the spectrum.
fn level(spectrum: &Spectrum, applied: &AppliedConfig, channel: Channel) -> Option<ChannelLevel> {
    let center = applied.center_frequency;
    // Offsets are within the sample rate, so exact in f64.
    #[allow(clippy::cast_precision_loss)]
    let offset_hz = channel.frequency.offset_from(center)? as f64;
    #[allow(clippy::cast_precision_loss)]
    let half_channel_hz = CHANNEL_SPACING_HZ as f64 / 2.0;
    let bandwidth_hz = f64::from(MEASUREMENT_BANDWIDTH_HZ);
    let window_hz = f64::from(BOUNDARY_WINDOW_HZ);
    let around = |hz: f64, width: f64| (hz - width / 2.0, hz + width / 2.0);

    let (low, high) = around(offset_hz, bandwidth_hz);
    let boundary = |hz| {
        let (low, high) = around(hz, window_hz);
        Some(spectrum.band_power(low, high)? * bandwidth_hz / window_hz)
    };
    // The nearest frequency outside the band that folds onto the channel.
    // Rounding to whole hertz is far below the channel width.
    #[allow(clippy::cast_possible_truncation)]
    let fold = applied.sample_rate_hz.round() as i64;
    Some(ChannelLevel {
        channel,
        power: spectrum.band_power(low, high)?,
        boundary_powers: [
            boundary(offset_hz - half_channel_hz)?,
            boundary(offset_hz + half_channel_hz)?,
        ],
        peak_share: spectrum.band_peak_share(low, high)?,
        alias: channel
            .frequency
            .checked_offset(if offset_hz < 0.0 { fold } else { -fold }),
    })
}
