//! Selection of one carrier from a wideband capture.

use cellscope_dsp::{FrequencyShifter, ParameterError, Resampler, Sample};

use super::BASEBAND_RATE_HZ;

/// -6 dB point of the channel filter. Our choice: of 80 to 120 kHz, this
/// decoded the most bursts in real recordings, where neighbours at 200 kHz
/// limit reception (`docs/testing/benchmarks.md`).
const CUTOFF_HZ: f64 = 90e3;

/// Room that a carrier needs on each side to be received.
const HALF_CHANNEL_HZ: f64 = 100e3;

/// Width of the transition from passband to stopband, centred on the cut-off:
/// flat to 50 kHz, at least 74 dB down from 130 kHz.
const TRANSITION_HZ: f64 = 80e3;

/// Extracts one carrier from a wideband stream: shifts it to 0 Hz, filters
/// it, and resamples to [`BASEBAND_RATE_HZ`].
///
/// Baseband sample `m` is the capture at time `m / BASEBAND_RATE_HZ`; the
/// filter delay is compensated. The output does not depend on how the stream
/// is split into buffers.
#[derive(Debug, Clone)]
pub struct ChannelSelector {
    shifter: FrequencyShifter,
    initial_shifter: FrequencyShifter,
    resampler: Resampler,
    scratch: Vec<Sample>,
}

impl ChannelSelector {
    /// Selects the carrier `offset_hz` above the centre of a capture at
    /// `sample_rate_hz`.
    ///
    /// # Errors
    ///
    /// If the sample rate is below [`BASEBAND_RATE_HZ`] or not finite, or if
    /// the carrier (with 100 kHz on each side) is not inside the captured
    /// bandwidth.
    pub fn new(offset_hz: f64, sample_rate_hz: f64) -> Result<Self, ParameterError> {
        // Half of the taps on each side of an instant; at least 82 taps.
        // The rate check in `Resampler::new` rejects NaN and infinity, which
        // the saturating cast maps to 0 and usize::MAX.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let half = (3.0 * sample_rate_hz.min(1e9) / TRANSITION_HZ).ceil() as usize;
        let resampler = Resampler::new(sample_rate_hz, BASEBAND_RATE_HZ, CUTOFF_HZ, 2 * half)?;
        // Out of range on purpose if the carrier is not inside the capture.
        let inside = offset_hz.abs() + HALF_CHANNEL_HZ <= sample_rate_hz / 2.0;
        let shift_hz = if inside { -offset_hz } else { f64::NAN };
        let shifter = FrequencyShifter::new(shift_hz, sample_rate_hz)?;
        Ok(Self {
            initial_shifter: shifter.clone(),
            shifter,
            resampler,
            scratch: Vec::new(),
        })
    }

    /// Processes the next part of the capture and appends baseband samples to
    /// `output`.
    pub fn process(&mut self, input: &[Sample], output: &mut Vec<Sample>) {
        self.scratch.clear();
        self.scratch.extend_from_slice(input);
        self.shifter.process(&mut self.scratch);
        self.resampler.process(&self.scratch, output);
    }

    /// Starts over, as after lost samples: the next input sample has time 0.
    pub fn reset(&mut self) {
        self.shifter = self.initial_shifter.clone();
        self.resampler.reset();
    }
}

#[cfg(test)]
mod tests {
    use core::f64::consts::TAU;

    use cellscope_dsp::power_to_db;

    use super::*;
    use crate::phy::real;

    #[allow(clippy::cast_possible_truncation)]
    fn phasor(cycles: f64) -> Sample {
        let (sin, cos) = (TAU * cycles).sin_cos();
        Sample::new(cos as f32, sin as f32)
    }

    /// Baseband power and samples of a unit tone at `tone_hz`, with the
    /// selector at `offset_hz`.
    fn select(tone_hz: f64, offset_hz: f64, rate_hz: f64) -> Vec<Sample> {
        let x: Vec<Sample> = (0..20_000)
            .map(|n| phasor((tone_hz / rate_hz * real(n)).fract()))
            .collect();
        let mut y = Vec::new();
        let mut selector = ChannelSelector::new(offset_hz, rate_hz).unwrap();
        for chunk in x.chunks(777) {
            selector.process(chunk, &mut y);
        }
        y
    }

    #[test]
    fn the_carrier_is_centred_and_its_neighbours_removed() {
        for rate_hz in [BASEBAND_RATE_HZ, 2.4e6, 2.56e6] {
            let offset_hz = -400e3;
            for (relative_hz, low_db, high_db) in [
                // Passband: ripple below 0.01 dB.
                (0.0, -0.01, 0.01),
                (50e3, -0.01, 0.01),
                // Neighbours, including one frequency error away: limited by
                // the filter (74 dB) and the f32 taps.
                (200e3 - 10e3, -200.0, -70.0),
                (-200e3 + 10e3, -200.0, -70.0),
            ] {
                let tone_hz: f64 = offset_hz + relative_hz;
                if tone_hz.abs() > rate_hz / 2.0 {
                    continue;
                }
                let y = select(tone_hz, offset_hz, rate_hz);
                for (m, y) in y.iter().enumerate().skip(200) {
                    let db = power_to_db(f64::from(y.norm_sqr()));
                    assert!((low_db..=high_db).contains(&db), "{relative_hz}: {db} dB");
                    if low_db > -1.0 {
                        // Right frequency and no delay. The error is the phase
                        // quantisation at the capture rate, where the tone is
                        // at up to 50/1083 cycles per sample (6e-4), the
                        // ripple (2.3e-4) and f32 rounding.
                        let expected = phasor(relative_hz / BASEBAND_RATE_HZ * real(m));
                        assert!((y - expected).norm() < 1.2e-3);
                    }
                }
            }
        }
    }

    #[test]
    fn reset_starts_over() {
        let mut selector = ChannelSelector::new(300e3, 2.4e6).unwrap();
        let x: Vec<Sample> = (0..5000).map(|n| phasor(0.1 * real(n))).collect();
        let (mut first, mut second) = (Vec::new(), Vec::new());
        selector.process(&x, &mut first);
        selector.reset();
        selector.process(&x, &mut second);
        assert_eq!(first, second);
    }

    #[test]
    fn carriers_outside_the_capture_are_rejected() {
        assert!(ChannelSelector::new(1.1e6, 2.4e6).is_ok());
        for (offset, rate) in [
            (1.11e6, 2.4e6),
            (-1.11e6, 2.4e6),
            (0.0, 1.0e6),
            (0.0, f64::NAN),
            (0.0, f64::INFINITY),
            (f64::NAN, 2.4e6),
        ] {
            assert!(ChannelSelector::new(offset, rate).is_err());
        }
    }
}
