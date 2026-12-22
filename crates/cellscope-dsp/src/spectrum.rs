//! Averaged power spectra (Welch's method).

use core::f64::consts::TAU;
use core::fmt;
use std::sync::Arc;

use rustfft::{Fft, FftPlanner};

use crate::{ParameterError, Sample, narrow, real};

/// The weighting of each segment before its Fourier transform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    /// No weighting. Resolves best, but a strong signal leaks far: only 13 dB
    /// down next to it.
    Rectangular,
    /// Raised cosine, the usual choice: leakage falls off by 18 dB per octave
    /// and a tone occupies three bins.
    Hann,
}

impl Window {
    /// Periodic window coefficients for a transform of `size` points.
    fn coefficients(self, size: usize) -> Vec<f32> {
        (0..size)
            .map(|n| match self {
                Self::Rectangular => 1.0,
                Self::Hann => narrow(0.5 - 0.5 * (TAU * real(n) / real(size)).cos()),
            })
            .collect()
    }
}

/// Averages the power spectra of overlapping stream segments.
///
/// Only whole segments count: the latest samples wait for the next
/// [`push`](Self::push). Nothing is allocated while pushing.
pub struct SpectrumEstimator {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// `size * sum(window^2)`: makes the bins add up to the mean power.
    normalisation: f64,
    overlap: usize,
    pending: Vec<Sample>,
    work: Vec<Sample>,
    scratch: Vec<Sample>,
    /// Summed `|X[k]|^2` in transform order (0 Hz first).
    sums: Vec<f64>,
    segments: u32,
}

impl fmt::Debug for SpectrumEstimator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SpectrumEstimator")
            .field("size", &self.sums.len())
            .field("overlap", &self.overlap)
            .field("segments", &self.segments)
            .finish_non_exhaustive()
    }
}

impl SpectrumEstimator {
    /// Creates an estimator with transforms of `size` points (any size; powers
    /// of two are fastest), each sharing `overlap` samples with the previous
    /// one. Half the size suits [`Window::Hann`], zero
    /// [`Window::Rectangular`].
    ///
    /// # Errors
    ///
    /// If `size` is below 2 or `overlap` is not below `size`.
    pub fn new(size: usize, window: Window, overlap: usize) -> Result<Self, ParameterError> {
        if size < 2 {
            return Err(ParameterError("a transform needs at least 2 points"));
        }
        if overlap >= size {
            return Err(ParameterError(
                "the overlap must be below the transform size",
            ));
        }
        let fft = FftPlanner::new().plan_fft_forward(size);
        let window = window.coefficients(size);
        let energy: f64 = window.iter().map(|&w| f64::from(w).powi(2)).sum();
        Ok(Self {
            scratch: vec![Sample::default(); fft.get_inplace_scratch_len()],
            fft,
            window,
            normalisation: real(size) * energy,
            overlap,
            pending: Vec::with_capacity(size),
            work: vec![Sample::default(); size],
            sums: vec![0.0; size],
            segments: 0,
        })
    }

    /// Adds contiguous samples.
    pub fn push(&mut self, mut samples: &[Sample]) {
        let size = self.sums.len();
        while !samples.is_empty() {
            let (now, later) = samples.split_at(samples.len().min(size - self.pending.len()));
            self.pending.extend_from_slice(now);
            samples = later;
            if self.pending.len() == size {
                self.transform();
                self.pending.drain(..size - self.overlap);
            }
        }
    }

    /// Marks a break in the stream: no segment will span it. The average is
    /// kept.
    pub fn gap(&mut self) {
        self.pending.clear();
    }

    /// Discards everything.
    pub fn reset(&mut self) {
        self.gap();
        self.sums.fill(0.0);
        self.segments = 0;
    }

    /// Number of segments averaged so far.
    #[must_use]
    pub const fn segments(&self) -> u32 {
        self.segments
    }

    /// The average so far for a stream at `sample_rate_hz`, or `None` without
    /// a whole segment or with a sample rate that is not positive.
    #[must_use]
    pub fn spectrum(&self, sample_rate_hz: f64) -> Option<Spectrum> {
        if self.segments == 0 || !(sample_rate_hz > 0.0 && sample_rate_hz.is_finite()) {
            return None;
        }
        let scale = 1.0 / (self.normalisation * f64::from(self.segments));
        // Negative frequencies are the upper half of the transform.
        let (positive, negative) = self.sums.split_at(self.sums.len().div_ceil(2));
        let powers = negative
            .iter()
            .chain(positive)
            .map(|sum| sum * scale)
            .collect();
        Some(Spectrum {
            sample_rate_hz,
            powers,
        })
    }

    fn transform(&mut self) {
        for ((out, x), w) in self.work.iter_mut().zip(&self.pending).zip(&self.window) {
            *out = x * w;
        }
        self.fft
            .process_with_scratch(&mut self.work, &mut self.scratch);
        for (sum, x) in self.sums.iter_mut().zip(&self.work) {
            *sum += f64::from(x.norm_sqr());
        }
        self.segments = self.segments.saturating_add(1);
    }
}

/// A two-sided power spectrum around 0 Hz.
///
/// Each bin holds the mean power around its centre frequency, scaled so that
/// all bins add up to the mean power of the (windowed) signal. The power of a
/// signal is thus the sum over the bins it occupies, for any window.
#[derive(Debug, Clone, PartialEq)]
pub struct Spectrum {
    sample_rate_hz: f64,
    powers: Vec<f64>,
}

impl Spectrum {
    /// Linear power per bin, by ascending frequency.
    #[must_use]
    pub fn powers(&self) -> &[f64] {
        &self.powers
    }

    /// Distance between bins.
    #[must_use]
    pub fn bin_width_hz(&self) -> f64 {
        self.sample_rate_hz / real(self.powers.len())
    }

    /// Centre frequency of bin `index`. The first bin is at minus half the
    /// sample rate (half a bin above, for odd sizes), and 0 Hz is a bin.
    #[must_use]
    pub fn frequency_hz(&self, index: usize) -> f64 {
        (real(index) - real(self.powers.len() / 2)) * self.bin_width_hz()
    }

    /// Sum of the power between two frequencies, counting bins at the borders
    /// by the fraction inside. `None` unless
    /// `-sample_rate / 2 <= low < high <= sample_rate / 2`.
    #[must_use]
    pub fn band_power(&self, low_hz: f64, high_hz: f64) -> Option<f64> {
        Some(
            self.overlaps(low_hz, high_hz)?
                .map(|(share, power)| share * power)
                .sum(),
        )
    }

    /// The largest share of [`band_power`](Self::band_power) that any three
    /// neighbouring bins hold, from 0 to 1. Close to 1 for a tone seen through
    /// a Hann window, small for a signal that fills the band.
    #[must_use]
    pub fn band_peak_share(&self, low_hz: f64, high_hz: f64) -> Option<f64> {
        let total = self.band_power(low_hz, high_hz)?;
        let parts: Vec<f64> = self
            .overlaps(low_hz, high_hz)?
            .map(|(share, power)| share * power)
            .collect();
        let peak = parts
            .windows(3.min(parts.len()))
            .map(|w| w.iter().sum())
            .fold(0.0, f64::max);
        Some(if total > 0.0 { peak / total } else { 0.0 })
    }

    /// Replaces the bins within `half_width_hz` of 0 Hz by the mean of as many
    /// bins next to them, half on each side. Removes the DC offset of a
    /// receiver at the cost of any real signal that narrow.
    pub fn interpolate_dc(&mut self, half_width_hz: f64) {
        let center = self.powers.len() / 2;
        let bins = half_width_hz / self.bin_width_hz();
        if !(0.0..real(center) / 2.0).contains(&bins) {
            return;
        }
        // In range by the check above.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let half = bins as usize;
        let width = half + 1;
        let (first, last) = (center - half, center + half);
        let Some(right) = self.powers.get(last + 1..=last + width) else {
            return;
        };
        let left = &self.powers[first - width..first];
        let mean = left.iter().chain(right).sum::<f64>() / real(2 * width);
        self.powers[first..=last].fill(mean);
    }

    /// The part of each bin inside the band, and the bin's power.
    fn overlaps(&self, low_hz: f64, high_hz: f64) -> Option<impl Iterator<Item = (f64, f64)>> {
        let nyquist_hz = self.sample_rate_hz / 2.0;
        if !(-nyquist_hz <= low_hz && low_hz < high_hz && high_hz <= nyquist_hz) {
            return None;
        }
        // Band limits in bins, where bin i covers i - 0.5 to i + 0.5.
        let center = real(self.powers.len() / 2);
        let low = low_hz / self.bin_width_hz() + center;
        let high = high_hz / self.bin_width_hz() + center;
        // Non-negative after max; the casts drop the fraction.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (first, last) = ((low + 0.5).max(0.0) as usize, (high + 0.5) as usize);
        let bins = first..(last + 1).min(self.powers.len());
        Some(bins.map(move |i| {
            let share = (high.min(real(i) + 0.5) - low.max(real(i) - 0.5)).max(0.0);
            (share, self.powers[i])
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FrequencyShifter, power_to_db};

    const RATE: f64 = 2.4e6;

    fn tone(frequency_hz: f64, amplitude: f32, len: usize) -> Vec<Sample> {
        let mut x = vec![Sample::new(amplitude, 0.0); len];
        FrequencyShifter::new(frequency_hz, RATE)
            .unwrap()
            .process(&mut x);
        x
    }

    /// White noise of power 2/3 (each component uniform in -1..1 has mean
    /// square 1/3) from a 64-bit linear congruential generator with Knuth's
    /// MMIX constants.
    fn noise(len: usize) -> Vec<Sample> {
        let mut state = 1_u64;
        let mut next = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let [a, b, ..] = state.to_be_bytes();
            f32::from(i16::from_be_bytes([a, b])) / 32_768.0
        };
        (0..len).map(|_| Sample::new(next(), next())).collect()
    }

    fn estimate(size: usize, window: Window, overlap: usize, x: &[Sample]) -> Spectrum {
        let mut e = SpectrumEstimator::new(size, window, overlap).unwrap();
        e.push(x);
        e.spectrum(RATE).unwrap()
    }

    fn peak_bin(s: &Spectrum) -> usize {
        (0..s.powers().len())
            .max_by(|&a, &b| s.powers()[a].total_cmp(&s.powers()[b]))
            .unwrap()
    }

    #[test]
    fn bins_map_to_signed_frequencies() {
        for size in [16, 15] {
            let width = RATE / real(size);
            for (k, bin) in [(-7.0, 1), (-1.0, 7), (0.0, 8), (3.0, 11), (7.0, 15)] {
                // For size 15 the centre is bin 7 and the range -7..=7.
                let bin = if size == 15 { bin - 1 } else { bin };
                let s = estimate(size, Window::Rectangular, 0, &tone(k * width, 1.0, size));
                assert_eq!(peak_bin(&s), bin, "size {size}, k {k}");
                assert!((s.frequency_hz(bin) - k * width).abs() < 1e-6);
                // On a bin centre, a tone without window is in one bin only.
                assert!((s.powers()[bin] - 1.0).abs() < 1e-5);
            }
        }
        // Exactly minus half the sample rate is the first bin for even sizes.
        let s = estimate(16, Window::Rectangular, 0, &tone(-RATE / 2.0, 1.0, 16));
        assert_eq!(peak_bin(&s), 0);
    }

    #[test]
    fn hann_window_spreads_a_tone_as_computed() {
        // Bin-centred tone, periodic Hann window: X = (1/2, -1/4, -1/4) N, and
        // the normalisation is N * (3/8) N. Powers: 2/3, 1/6, 1/6.
        let s = estimate(64, Window::Hann, 32, &tone(RATE / 8.0, 1.0, 640));
        let p = &s.powers()[39..=41];
        for (got, expected) in p.iter().zip([1.0 / 6.0, 2.0 / 3.0, 1.0 / 6.0]) {
            assert!((got - expected).abs() < 1e-5, "{p:?}");
        }
    }

    #[test]
    fn bins_add_up_to_the_signal_power() {
        // Parseval, exact for a tone at any frequency because |x| is constant.
        for window in [Window::Rectangular, Window::Hann] {
            let s = estimate(256, window, 128, &tone(123_456.7, 0.5, 4096));
            let total: f64 = s.powers().iter().sum();
            assert!((total - 0.25).abs() < 1e-5, "{window:?}: {total}");
        }
    }

    #[test]
    fn noise_has_the_expected_level_in_every_band() {
        // 2^20 samples, 256 bins, no overlap: 4096 segments. The power in a
        // bin is 2/3/256 on average with a relative standard error of 1/64
        // (exponential distribution).
        let s = estimate(256, Window::Rectangular, 0, &noise(1 << 20));
        let expected = 2.0 / 3.0 / 256.0;
        for (i, p) in s.powers().iter().enumerate() {
            // Six standard errors: 256 bins stay inside practically always.
            assert!((p / expected - 1.0).abs() < 6.0 / 64.0, "bin {i}: {p}");
        }
        // 1/12 of the bandwidth, about 21 bins: standard error 1/64/sqrt(21).
        let band = s.band_power(-300_000.0, -100_000.0).unwrap();
        assert!((band / (2.0 / 3.0 / 12.0) - 1.0).abs() < 5.0 * 0.0035);
        // White noise has no peak: three of 21 bins hold 1/7, each within 6
        // standard errors.
        let share = s.band_peak_share(-300_000.0, -100_000.0).unwrap();
        assert!((0.14..0.16).contains(&share), "{share}");
    }

    #[test]
    fn hann_and_overlap_do_not_bias_noise() {
        let s = estimate(256, Window::Hann, 128, &noise(1 << 20));
        let total: f64 = s.powers().iter().sum();
        // Sample power has relative standard deviation < 1; over 2^20 samples
        // with window weighting its standard error is below 0.15 %.
        assert!((total / (2.0 / 3.0) - 1.0).abs() < 0.0075, "{total}");
    }

    #[test]
    fn band_power_counts_partial_bins() {
        let s = Spectrum {
            sample_rate_hz: 8.0,
            powers: vec![1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0],
        };
        // Bin 4 is 0 Hz, bins are 1 Hz wide.
        let close = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-12;
        assert!(close(s.band_power(-0.5, 0.5), 16.0));
        assert!(close(s.band_power(0.0, 1.0), 8.0 + 16.0));
        assert!(close(s.band_power(-0.25, 0.25), 8.0));
        assert!(close(s.band_power(-1.5, 2.0), 8.0 + 16.0 + 32.0 + 32.0));
        assert!(close(s.band_power(3.0, 4.0), 64.0));
        assert_eq!(s.band_power(3.0, 4.1), None);
        assert_eq!(s.band_power(-4.1, 0.0), None);
        assert_eq!(s.band_power(1.0, 1.0), None);
        assert_eq!(s.band_power(f64::NAN, 1.0), None);
        // Bins 4 to 7 (7 by half): 16, 32, 64, 64; three hold at most 160.
        assert!(close(s.band_peak_share(-0.5, 3.0), 160.0 / 176.0));
    }

    #[test]
    fn dc_is_replaced_by_its_neighbourhood() {
        let mut x = tone(0.0, 1.0, 8192);
        for (x, n) in x.iter_mut().zip(noise(8192)) {
            *x += n * 0.01;
        }
        let mut s = estimate(256, Window::Hann, 128, &x);
        let width = s.bin_width_hz();
        assert!(s.powers()[128] > 0.6);
        let before = s.clone();
        s.interpolate_dc(2.0 * width);
        let neighbours: f64 = [123, 124, 125, 131, 132, 133]
            .iter()
            .map(|&i: &usize| before.powers()[i])
            .sum::<f64>()
            / 6.0;
        for i in 0..256 {
            let expected = if (126..=130).contains(&i) {
                neighbours
            } else {
                before.powers()[i]
            };
            assert!((s.powers()[i] - expected).abs() < 1e-15, "bin {i}");
        }
        // Widths that leave no neighbours, or are not a width, do nothing.
        for hz in [RATE, -1.0, f64::NAN] {
            let same = s.clone();
            s.interpolate_dc(hz);
            assert_eq!(s, same);
        }
    }

    #[test]
    fn result_does_not_depend_on_buffer_splits() {
        let x = noise(5000);
        let whole = estimate(128, Window::Hann, 64, &x);
        for size in [1, 63, 129, 4999] {
            let mut e = SpectrumEstimator::new(128, Window::Hann, 64).unwrap();
            for chunk in x.chunks(size) {
                e.push(chunk);
            }
            // 1 + (5000 - 128) / 64 = 77.1
            assert_eq!(e.segments(), 77);
            assert_eq!(e.spectrum(RATE).unwrap(), whole, "chunks of {size}");
        }
    }

    #[test]
    fn segments_never_span_a_gap() {
        // The tone jumps in phase by half a turn at the gap. A segment across
        // it would smear the tone; segments on each side do not.
        let mut x = tone(0.0, 1.0, 100);
        x[50..].iter_mut().for_each(|s| *s = -*s);
        let mut e = SpectrumEstimator::new(20, Window::Rectangular, 0).unwrap();
        e.push(&x[..50]);
        e.gap();
        e.push(&x[50..]);
        // Ten samples before the gap and ten at the end are left over.
        assert_eq!(e.segments(), 4);
        let s = e.spectrum(RATE).unwrap();
        assert!((s.powers()[10] - 1.0).abs() < 1e-6);
        e.reset();
        assert_eq!(e.spectrum(RATE), None);
    }

    #[test]
    fn silence_is_minus_infinity_not_nan() {
        let s = estimate(8, Window::Hann, 4, &[Sample::default(); 8]);
        let power = s.band_power(-1e5, 1e5).unwrap();
        assert!(power_to_db(power).is_infinite());
        assert!(s.band_peak_share(-1e5, 1e5).unwrap().abs() < 1e-15);
    }

    #[test]
    fn invalid_parameters_are_rejected() {
        assert!(SpectrumEstimator::new(1, Window::Hann, 0).is_err());
        assert!(SpectrumEstimator::new(8, Window::Hann, 8).is_err());
        let mut e = SpectrumEstimator::new(8, Window::Hann, 0).unwrap();
        e.push(&[Sample::default(); 8]);
        for rate in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(e.spectrum(rate), None);
        }
    }
}
