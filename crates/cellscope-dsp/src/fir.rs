//! FIR low-pass filtering and decimation.

use core::f64::consts::{PI, TAU};

use crate::{ParameterError, Sample, narrow, real};

/// Designs a linear-phase low-pass filter: a sinc with a Blackman window, and
/// a gain of exactly 1 at 0 Hz.
///
/// `cutoff_norm` is the -6 dB frequency in cycles per sample. The transition
/// from passband to stopband is `6 / (taps - 1)` cycles per sample wide (the
/// main lobe of the window), centred on the cut-off. Outside it, the stopband
/// is at least 74 dB down and the passband ripple is below 0.002 dB, provided
/// that the transition fits between 0 and 0.5. The tests check these figures.
///
/// # Errors
///
/// If `taps` is even or below 3 (an odd length has a delay of a whole number
/// of samples), or if `cutoff_norm` is outside 0.0..0.5.
pub fn low_pass(taps: usize, cutoff_norm: f64) -> Result<Vec<f32>, ParameterError> {
    if taps < 3 || taps.is_multiple_of(2) {
        return Err(ParameterError("the number of taps must be odd, at least 3"));
    }
    if !(cutoff_norm > 0.0 && cutoff_norm < 0.5) {
        return Err(ParameterError("the cut-off must be between 0 and 0.5"));
    }
    let last = real(taps - 1);
    let ideal: Vec<f64> = (0..taps)
        .map(|n| {
            let t = real(n) - last / 2.0;
            let x = TAU * cutoff_norm * t;
            // Exactly 0 at the centre tap, because `last` is even.
            let sinc = if t.abs() < 0.25 { 1.0 } else { x.sin() / x };
            let phase = TAU * real(n) / last;
            sinc * (0.42 - 0.5 * phase.cos() + 0.08 * (2.0 * phase).cos())
        })
        .collect();
    let sum: f64 = ideal.iter().sum();
    Ok(ideal.into_iter().map(|h| narrow(h / sum)).collect())
}

/// The complex gain of `taps` at `frequency_norm` cycles per sample.
#[must_use]
pub fn response(taps: &[f32], frequency_norm: f64) -> num_complex::Complex<f64> {
    taps.iter()
        .enumerate()
        .map(|(n, &h)| {
            num_complex::Complex::from_polar(f64::from(h), -2.0 * PI * frequency_norm * real(n))
        })
        .sum()
}

/// Filters a stream with real taps and keeps every `decimation`-th output.
///
/// Output `m` is the sum over `k` of `taps[k] * x[m * decimation - k]`, where
/// samples before the start of the stream are zero. A symmetric filter
/// therefore delays by `(taps - 1) / 2` input samples, and the first
/// `taps - 1` input samples are a transient.
#[derive(Debug, Clone)]
pub struct FirDecimator {
    /// Taps in reverse order, aligned with ascending sample order.
    reversed: Vec<f32>,
    decimation: usize,
    /// The last `taps - 1` samples, followed by new ones while processing.
    buffer: Vec<Sample>,
    /// Input samples to skip before the next output.
    skip: usize,
}

impl FirDecimator {
    /// Creates a filter. `decimation` 1 keeps every sample.
    ///
    /// # Errors
    ///
    /// If `taps` is empty or `decimation` is 0.
    pub fn new(taps: &[f32], decimation: usize) -> Result<Self, ParameterError> {
        if taps.is_empty() {
            return Err(ParameterError("a filter needs at least one tap"));
        }
        if decimation == 0 {
            return Err(ParameterError("the decimation must be at least 1"));
        }
        let mut filter = Self {
            reversed: taps.iter().rev().copied().collect(),
            decimation,
            buffer: Vec::new(),
            skip: 0,
        };
        filter.reset();
        Ok(filter)
    }

    /// Forgets all past samples, as after a break in the stream.
    pub fn reset(&mut self) {
        self.buffer.clear();
        self.buffer
            .resize(self.reversed.len() - 1, Sample::default());
        self.skip = 0;
    }

    /// Filters `input` and appends the results to `output`.
    pub fn process(&mut self, input: &[Sample], output: &mut Vec<Sample>) {
        self.buffer.extend_from_slice(input);
        let kept = input.len().saturating_sub(self.skip);
        output.reserve(kept.div_ceil(self.decimation));
        let mut position = self.skip;
        while position < input.len() {
            let span = &self.buffer[position..position + self.reversed.len()];
            output.push(convolve(span, &self.reversed));
            position += self.decimation;
        }
        self.skip = position - input.len();
        self.buffer.drain(..input.len());
    }
}

fn convolve(samples: &[Sample], taps: &[f32]) -> Sample {
    samples.iter().zip(taps).map(|(x, h)| x * h).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FrequencyShifter, power_to_db};

    #[test]
    fn designed_filters_meet_the_stated_response() {
        for (taps, cutoff) in [(101, 0.1), (63, 0.2), (255, 0.05)] {
            let h = low_pass(taps, cutoff).unwrap();
            let half_transition = 3.0 / real(taps - 1);
            let gain_db = |f| power_to_db(response(&h, f).norm_sqr());
            // Unity gain at 0 Hz up to the f32 rounding of the taps.
            assert!(gain_db(0.0).abs() < 1e-4);
            // Half the amplitude at the cut-off, by symmetry.
            assert!((gain_db(cutoff) + 6.02).abs() < 0.05);
            for i in 0..=1000 {
                let f = f64::from(i) / 2000.0;
                let g = gain_db(f);
                if f <= cutoff - half_transition {
                    assert!(g.abs() < 0.002, "{taps} taps, passband {f}: {g} dB");
                } else if f >= cutoff + half_transition {
                    assert!(g < -74.0, "{taps} taps, stopband {f}: {g} dB");
                }
            }
            // Linear phase: symmetric taps.
            for (a, b) in h.iter().zip(h.iter().rev()) {
                assert!((a - b).abs() < 1e-7);
            }
        }
    }

    #[test]
    fn output_matches_a_hand_computed_convolution() {
        let x: Vec<Sample> = [1.0, 2.0, 3.0, 4.0, 5.0]
            .map(|v| Sample::new(v, -v))
            .to_vec();
        let mut out = Vec::new();
        FirDecimator::new(&[1.0, 10.0, 100.0], 1)
            .unwrap()
            .process(&x, &mut out);
        // y[n] = x[n] + 10 x[n-1] + 100 x[n-2]
        let expected = [1.0, 12.0, 123.0, 234.0, 345.0].map(|v| Sample::new(v, -v));
        assert_eq!(out, expected);

        out.clear();
        FirDecimator::new(&[1.0, 10.0, 100.0], 2)
            .unwrap()
            .process(&x, &mut out);
        assert_eq!(out, [expected[0], expected[2], expected[4]]);
    }

    #[test]
    fn output_does_not_depend_on_buffer_splits() {
        let x: Vec<Sample> = (0..500_u16)
            .map(|n| Sample::new(f32::from(n % 17), f32::from(n % 23)))
            .collect();
        let filter = FirDecimator::new(&low_pass(31, 0.05).unwrap(), 7).unwrap();
        let mut whole = Vec::new();
        filter.clone().process(&x, &mut whole);
        assert_eq!(whole.len(), 500_usize.div_ceil(7));
        for size in [1, 3, 7, 30, 499] {
            let mut split = Vec::new();
            let mut f = filter.clone();
            for chunk in x.chunks(size) {
                f.process(chunk, &mut split);
            }
            assert_eq!(whole, split, "chunks of {size}");
        }
    }

    #[test]
    fn tones_are_passed_or_rejected_by_the_running_filter() {
        // Filter to a quarter of the rate; a tone in the passband keeps its
        // power, one in the stopband is attenuated by the design's 74 dB.
        let h = low_pass(89, 0.09).unwrap();
        for (tone_norm, low, high) in [(0.02, -0.01, 0.01), (-0.3, -400.0, -74.0)] {
            let mut x = vec![Sample::new(1.0, 0.0); 4000];
            FrequencyShifter::new(tone_norm, 1.0)
                .unwrap()
                .process(&mut x);
            let mut out = Vec::new();
            FirDecimator::new(&h, 4).unwrap().process(&x, &mut out);
            // Skip the transient of 88 input samples.
            for y in &out[22..] {
                let db = power_to_db(f64::from(y.norm_sqr()));
                assert!((low..=high).contains(&db), "tone {tone_norm}: {db} dB");
            }
        }
    }

    #[test]
    fn reset_restores_the_initial_state() {
        let x = [Sample::new(1.0, 2.0); 10];
        let mut f = FirDecimator::new(&[0.5, 0.25, 0.25], 3).unwrap();
        let (mut first, mut second) = (Vec::new(), Vec::new());
        f.process(&x, &mut first);
        f.reset();
        f.process(&x, &mut second);
        assert_eq!(first, second);
    }

    #[test]
    fn invalid_parameters_are_rejected() {
        assert!(low_pass(10, 0.1).is_err());
        assert!(low_pass(1, 0.1).is_err());
        for cutoff in [0.0, 0.5, -0.1, f64::NAN] {
            assert!(low_pass(11, cutoff).is_err());
        }
        assert!(FirDecimator::new(&[], 1).is_err());
        assert!(FirDecimator::new(&[1.0], 0).is_err());
    }
}
