//! Low-pass filtering and conversion to another sample rate in one step.

use crate::fir::low_pass;
use crate::{ParameterError, Sample, real};

/// Filter phases per input sample.
const PHASES: usize = 256;

/// Filters a stream and evaluates the result at the instants of a lower
/// sample rate. The ratio of the rates can be any real number.
///
/// Output `m` is the filtered input at time `m * input_rate / output_rate`,
/// in input samples: the delay of the filter is compensated, and the time is
/// computed from `m`, so it does not drift. Samples before the start of the
/// stream count as zero. An output appears once `taps / 2` input samples after
/// its instant are known; the last ones of a stream are therefore missing.
///
/// The filter is [`low_pass`], tabulated in 256 phases per input sample. The
/// nearest one is used, which displaces an output by up to 1/512 input
/// samples. For a component at `f` cycles per input sample, that is an error
/// of at most `2 pi f / 512` of its amplitude (-64 dB at 0.05).
#[derive(Debug, Clone)]
pub struct Resampler {
    /// One filter of `taps` coefficients per phase, for ascending samples.
    phases: Vec<Vec<f32>>,
    taps: usize,
    /// Input samples per output sample.
    step: f64,
    /// Index of the next output.
    next_output: u64,
    /// Samples still needed; the first one is number `first - taps / 2` of
    /// the stream.
    buffer: Vec<Sample>,
    first: u64,
}

impl Resampler {
    /// Creates a resampler whose filter spans `taps` input samples and has its
    /// -6 dB point at `cutoff_hz`. See [`low_pass`] for the transition width,
    /// `6 * input_rate_hz / taps`.
    ///
    /// # Errors
    ///
    /// If a rate is not positive and finite, the output rate exceeds the input
    /// rate, `taps` is odd or 0, or the cut-off is outside 0 to half the
    /// *input* rate. Whether the filter prevents aliasing at the output rate
    /// is up to the caller.
    pub fn new(
        input_rate_hz: f64,
        output_rate_hz: f64,
        cutoff_hz: f64,
        taps: usize,
    ) -> Result<Self, ParameterError> {
        if !(input_rate_hz.is_finite() && output_rate_hz > 0.0) {
            return Err(ParameterError("sample rates must be positive"));
        }
        if output_rate_hz > input_rate_hz {
            return Err(ParameterError("cannot resample to a higher rate"));
        }
        if taps == 0 || !taps.is_multiple_of(2) {
            return Err(ParameterError("the number of taps must be even"));
        }
        let cutoff_norm = cutoff_hz / input_rate_hz;
        if !(cutoff_norm > 0.0 && cutoff_norm < 0.5) {
            return Err(ParameterError("the cut-off must be between 0 and 0.5"));
        }
        let prototype = low_pass(taps * PHASES + 1, cutoff_norm / real(PHASES))?;
        // Tap k of phase p weighs the sample `k + p / PHASES - taps / 2` before
        // the output instant. The last tap of the prototype is zero.
        let phases = (0..PHASES)
            .map(|p| {
                let taps = prototype[p..].iter().step_by(PHASES).take(taps);
                let mut phase: Vec<f32> = taps.copied().collect();
                phase.reverse();
                // Unity gain at 0 Hz for every phase.
                let sum: f32 = phase.iter().sum();
                phase.iter_mut().for_each(|h| *h /= sum);
                phase
            })
            .collect();
        let mut resampler = Self {
            phases,
            taps,
            step: input_rate_hz / output_rate_hz,
            next_output: 0,
            buffer: Vec::new(),
            first: 0,
        };
        resampler.reset();
        Ok(resampler)
    }

    /// Forgets all past samples; the next input sample has time 0 again.
    pub fn reset(&mut self) {
        self.next_output = 0;
        self.first = 0;
        self.buffer.clear();
        self.buffer.resize(self.taps / 2, Sample::default());
    }

    /// Filters `input` and appends the available outputs to `output`.
    pub fn process(&mut self, input: &[Sample], output: &mut Vec<Sample>) {
        self.buffer.extend_from_slice(input);
        loop {
            let (whole, phase) = self.instant();
            // The filter covers samples whole - taps/2 + 1 ..= whole + taps/2.
            // The buffer starts at sample first - taps/2.
            let start = usize::try_from(whole - self.first).unwrap_or(usize::MAX / 2) + 1;
            let Some(span) = self.buffer.get(start..start + self.taps) else {
                break;
            };
            output.push(convolve(span, &self.phases[phase]));
            self.next_output += 1;
        }
        // Drop what no later output needs.
        let unused = usize::try_from(self.instant().0 - self.first).unwrap_or(usize::MAX);
        let unused = unused.min(self.buffer.len());
        self.buffer.drain(..unused);
        self.first += unused as u64;
    }

    /// Time of the next output: whole input samples and filter phase.
    fn instant(&self) -> (u64, usize) {
        // Exact enough: f64 resolves 1e-6 samples up to 2^33 (an hour at
        // 2.4 MS/s). Positive and far below 2^63.
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss
        )]
        let ticks = (self.next_output as f64 * self.step * real(PHASES)).round() as u64;
        let phases = PHASES as u64;
        // Below PHASES, so it fits any usize.
        #[allow(clippy::cast_possible_truncation)]
        let phase = (ticks % phases) as usize;
        (ticks / phases, phase)
    }
}

fn convolve(samples: &[Sample], taps: &[f32]) -> Sample {
    samples.iter().zip(taps).map(|(x, h)| x * h).sum()
}

#[cfg(test)]
mod tests {
    use core::f64::consts::TAU;

    use super::*;
    use crate::{narrow, power_to_db};

    /// A tone of amplitude 1 at `f` cycles per sample.
    fn tone(f: f64, len: usize) -> Vec<Sample> {
        (0..len).map(|n| phasor(f * real(n))).collect()
    }

    fn phasor(cycles: f64) -> Sample {
        let (sin, cos) = (TAU * cycles).sin_cos();
        Sample::new(narrow(cos), narrow(sin))
    }

    #[test]
    fn outputs_are_the_input_at_the_stated_instants() {
        // Rates as used for GSM, one that is almost 1:1, and 1:1.
        for (input, output) in [(2.4e6, 6.5e6 / 6.0), (1.1e6, 6.5e6 / 6.0), (1e6, 1e6)] {
            for f_hz in [0.0, 30e3, -50e3] {
                let x = tone(f_hz / input, 5000);
                let mut r = Resampler::new(input, output, 0.2 * input, 60).unwrap();
                let mut y = Vec::new();
                r.process(&x, &mut y);
                // All instants up to taps/2 samples before the end.
                let expected = (4970.0 * output / input).floor();
                assert!((real(y.len()) - expected).abs() <= 1.0);
                // Phase quantisation as documented, passband ripple 0.002 dB
                // (2.3e-4) and f32 rounding.
                let bound = TAU * f_hz.abs() / input / 512.0 + 3e-4;
                for (m, y) in y.iter().enumerate().skip(60) {
                    let error = (y - phasor(f_hz * real(m) / output)).norm();
                    assert!(f64::from(error) < bound, "{f_hz} Hz, output {m}: {error}");
                }
            }
        }
    }

    #[test]
    fn stopband_is_rejected() {
        // Cut-off 0.05, transition 6/120: the stopband starts at 0.075.
        let mut r = Resampler::new(1.0, 0.4, 0.05, 120).unwrap();
        let mut y = Vec::new();
        r.process(&tone(0.08, 4000), &mut y);
        for y in &y[60..] {
            // Phase quantisation does not matter where nothing passes; the
            // filter is designed for 74 dB.
            assert!(power_to_db(f64::from(y.norm_sqr())) < -70.0);
        }
    }

    #[test]
    fn output_does_not_depend_on_buffer_splits() {
        let x = tone(0.03, 3000);
        let resampler = Resampler::new(2.4e6, 6.5e6 / 6.0, 2e5, 34).unwrap();
        let mut whole = Vec::new();
        resampler.clone().process(&x, &mut whole);
        for size in [1, 2, 7, 33, 1001] {
            let (mut r, mut split) = (resampler.clone(), Vec::new());
            for chunk in x.chunks(size) {
                r.process(chunk, &mut split);
            }
            assert_eq!(whole, split, "chunks of {size}");
        }
    }

    #[test]
    fn reset_restores_the_initial_state() {
        let x = tone(0.03, 500);
        let mut r = Resampler::new(3.0, 2.0, 0.6, 20).unwrap();
        let (mut first, mut second) = (Vec::new(), Vec::new());
        r.process(&x, &mut first);
        r.reset();
        r.process(&x, &mut second);
        assert_eq!(first, second);
    }

    #[test]
    fn invalid_parameters_are_rejected() {
        for (input, output, cutoff, taps) in [
            (0.0, 1.0, 0.1, 10),
            (f64::INFINITY, 1.0, 0.1, 10),
            (1.0, 0.0, 0.1, 10),
            (1.0, f64::NAN, 0.1, 10),
            (1.0, 1.1, 0.1, 10),
            (1.0, 0.5, 0.5, 10),
            (1.0, 0.5, 0.0, 10),
            (1.0, 0.5, 0.1, 11),
            (1.0, 0.5, 0.1, 0),
        ] {
            assert!(Resampler::new(input, output, cutoff, taps).is_err());
        }
    }
}
