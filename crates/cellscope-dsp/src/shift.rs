//! Frequency shifting with a numerically controlled oscillator.

use core::f64::consts::TAU;

use num_complex::Complex;

use crate::{ParameterError, Sample, narrow};

/// 2^64 as `f64` (exact).
const TWO_POW_64: f64 = 18_446_744_073_709_551_616.0;

/// Multiplies a stream by a rotating phasor, which moves every component up
/// by a fixed frequency.
///
/// The phase is a 64-bit fraction of a cycle that wraps exactly, so it does
/// not drift and does not depend on how the stream is split into buffers. The
/// frequency is rounded to `sample_rate / 2^53` or finer.
#[derive(Debug, Clone)]
pub struct FrequencyShifter {
    phase: u64,
    step: u64,
}

impl FrequencyShifter {
    /// Creates a shifter by `shift_hz` (negative moves down) for a stream at
    /// `sample_rate_hz`. The first sample is not rotated.
    ///
    /// # Errors
    ///
    /// If the sample rate is not positive and finite, or the shift exceeds
    /// half of it.
    pub fn new(shift_hz: f64, sample_rate_hz: f64) -> Result<Self, ParameterError> {
        if !(sample_rate_hz > 0.0 && sample_rate_hz.is_finite()) {
            return Err(ParameterError("sample rate must be positive"));
        }
        let shift_norm = shift_hz / sample_rate_hz;
        if !(-0.5..=0.5).contains(&shift_norm) {
            return Err(ParameterError("shift must be within half the sample rate"));
        }
        // In 0.0..=1.0, so the product is at most 2^64; the cast saturates at
        // 2^64 - 1, an error of 2^-64 cycles per sample.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let step = (shift_norm.rem_euclid(1.0) * TWO_POW_64) as u64;
        Ok(Self { phase: 0, step })
    }

    /// Shifts `samples` in place.
    pub fn process(&mut self, samples: &mut [Sample]) {
        for sample in samples {
            *sample *= self.next();
        }
    }

    fn next(&mut self) -> Complex<f32> {
        // Rounding the phase to 53 bits is far below f32 resolution.
        #[allow(clippy::cast_precision_loss)]
        let cycles = self.phase as f64 / TWO_POW_64;
        self.phase = self.phase.wrapping_add(self.step);
        let (sin, cos) = (TAU * cycles).sin_cos();
        Complex::new(narrow(cos), narrow(sin))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Sample, b: Sample) -> bool {
        (a - b).norm() < 1e-6
    }

    #[test]
    fn quarter_rate_shifts_rotate_by_right_angles() {
        let c = Sample::new;
        for (shift, expected) in [
            (250.0, [c(1., 0.), c(0., 1.), c(-1., 0.), c(0., -1.)]),
            (-250.0, [c(1., 0.), c(0., -1.), c(-1., 0.), c(0., 1.)]),
        ] {
            let mut x = [c(1.0, 0.0); 4];
            FrequencyShifter::new(shift, 1000.0)
                .unwrap()
                .process(&mut x);
            assert!(x.iter().zip(expected).all(|(a, b)| close(*a, b)), "{x:?}");
        }
    }

    #[test]
    fn phase_is_continuous_across_splits() {
        let mut whole = vec![Sample::new(0.5, -0.25); 1000];
        let mut split = whole.clone();
        let shifter = FrequencyShifter::new(-67_708.3, 2.4e6).unwrap();
        shifter.clone().process(&mut whole);
        let mut s = shifter;
        let (a, rest) = split.split_at_mut(1);
        let (b, c) = rest.split_at_mut(333);
        for part in [a, &mut [], b, c] {
            s.process(part);
        }
        assert_eq!(whole, split);
    }

    #[test]
    fn long_streams_do_not_drift() {
        // 1/3 cycle per sample: after 3_000_000 samples the phase is a whole
        // number of cycles. The step error is below 2^-53 cycles, i.e. below
        // 1e-9 cycles in total, far under f32 resolution.
        let mut s = FrequencyShifter::new(1.0, 3.0).unwrap();
        let mut block = vec![Sample::default(); 30_000];
        for _ in 0..100 {
            s.process(&mut block);
        }
        let mut x = [Sample::new(1.0, 0.0)];
        s.process(&mut x);
        assert!(close(x[0], Sample::new(1.0, 0.0)), "{}", x[0]);
    }

    #[test]
    fn invalid_parameters_are_rejected() {
        for (shift, rate) in [
            (0.0, 0.0),
            (0.0, f64::NAN),
            (0.0, f64::INFINITY),
            (501.0, 1000.0),
            (f64::NAN, 1000.0),
        ] {
            assert!(FrequencyShifter::new(shift, rate).is_err());
        }
    }
}
