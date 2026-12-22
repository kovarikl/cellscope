//! Detection of frequency correction bursts (FCCH).
//!
//! A frequency correction burst consists of 148 zero bits. After differential
//! encoding and GMSK this is a pure tone 1625/24 kHz above the carrier
//! (TS 45.002 V19.0.0 §5.2.4 and its note). Data and dummy bursts turn the
//! phase both ways and never look like a tone for that long.
//!
//! The detector measures how much of the power in a sliding window one tone
//! near that frequency explains, from products of samples a fixed lag apart.
//! This needs no search over frequencies.

use core::f64::consts::TAU;

use cellscope_dsp::Sample;
use num_complex::Complex;

use super::burst::BURST_BITS;
use super::{BASEBAND_RATE_HZ, SAMPLES_PER_SYMBOL, SYMBOL_RATE_HZ, real};

/// Frequency of the burst relative to its carrier, 1625/24 kHz (TS 45.002
/// V19.0.0 §5.2.4, note).
pub const TONE_HZ: f64 = SYMBOL_RATE_HZ / 4.0;

/// Largest frequency offset of a carrier that is searched for.
///
/// Our choice: 21 ppm at 950 MHz, far more than the ±3.4 kHz expected of an
/// RTL-SDR Blog V4 (`docs/development/hardware.md`) and the 0.1 ppm allowed to
/// a base station (TS 45.010 V19.0.0 §5.1). Near the limit bursts are missed;
/// up to 15 kHz they are found as well as without an offset.
pub const MAX_OFFSET_HZ: f64 = 20e3;

/// Smallest share of the power in the window that the tone must explain.
///
/// Our choice. The share is about S / (S + N) in the channel bandwidth. Random
/// data gives 0.09 rms, so 0.5 is five to six times that.
const MIN_PURITY: f64 = 0.5;

/// Samples in the window: 140 of the 148 symbols, to stay clear of the edges.
const WINDOW: usize = 140 * SAMPLES_PER_SYMBOL;

/// Lag of the products for detection: about the first zero of the noise
/// autocorrelation behind the channel filter (200 kHz wide).
const LAG: usize = 5;

/// Lags for refining the frequency. Each estimate is ambiguous by
/// `BASEBAND_RATE_HZ / lag`; the one before it resolves that.
const FINE_LAGS: [usize; 2] = [8 * SAMPLES_PER_SYMBOL, 64 * SAMPLES_PER_SYMBOL];

/// A detected frequency correction burst.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrequencyBurst {
    /// Baseband sample at which bit 0 starts, accurate to a few symbols.
    pub start: usize,
    /// Frequency of the carrier relative to where the receiver expected it.
    pub offset_hz: f64,
    /// Share of the power that the tone explains, 0 to 1.
    pub purity: f64,
}

/// Finds the frequency correction bursts in a baseband buffer, in order.
///
/// Bursts must be completely inside the buffer. A tone that lasts longer than
/// a burst, such as a spurious carrier, is not reported. Samples must be
/// finite: a NaN hides all bursts after it.
#[must_use]
pub fn detect(baseband: &[Sample]) -> Vec<FrequencyBurst> {
    let purity = purity(baseband);
    let mut bursts = Vec::new();
    let mut peak: Option<usize> = None;
    for (n, &p) in purity.iter().enumerate() {
        if let Some(best) = peak
            && n - best > WINDOW
        {
            bursts.extend(examine(baseband, &purity, best));
            peak = None;
        }
        if p >= MIN_PURITY && peak.is_none_or(|best| p > purity[best]) {
            peak = Some(n);
        }
    }
    bursts.extend(peak.and_then(|best| examine(baseband, &purity, best)));
    bursts
}

/// Share of the power explained by a tone, for the window starting at each
/// sample. 0 if the tone is too far from the expected frequency.
fn purity(baseband: &[Sample]) -> Vec<f64> {
    let product = |n: usize| {
        let (a, b) = (wide(baseband[n]), wide(baseband[n + LAG]));
        (b * a.conj(), (a.norm_sqr() + b.norm_sqr()) / 2.0)
    };
    let products = WINDOW - LAG;
    let Some(last_window) = baseband.len().checked_sub(WINDOW) else {
        return Vec::new();
    };
    let (mut sum, mut energy) = (Complex::default(), 0.0);
    // Running sums in f64: the error of adding and removing the same f32
    // products stays near 1e-16 of the largest power that passed through.
    for n in 0..products {
        let (c, e) = product(n);
        sum += c;
        energy += e;
    }
    let mut result = Vec::with_capacity(last_window + 1);
    let mut strongest = 0.0_f64;
    for start in 0..=last_window {
        // In digital silence after a signal only rounding errors are left.
        strongest = strongest.max(energy);
        let audible = energy > 1e-12 * strongest;
        let offset_hz = frequency_hz(sum, LAG) - TONE_HZ;
        let plausible = audible && offset_hz.abs() <= MAX_OFFSET_HZ;
        result.push(if plausible { sum.norm() / energy } else { 0.0 });
        if start < last_window {
            let (old, new) = (product(start), product(start + products));
            sum += new.0 - old.0;
            energy += new.1 - old.1;
        }
    }
    result
}

/// Measures the burst whose window starts at `window`, unless the tone goes on
/// before or after it.
fn examine(baseband: &[Sample], purity: &[f64], window: usize) -> Option<FrequencyBurst> {
    // The neighbouring timeslots.
    let slot = 156 * SAMPLES_PER_SYMBOL;
    let is_tone = |n: Option<usize>| {
        n.and_then(|n| purity.get(n))
            .is_some_and(|&p| p >= MIN_PURITY)
    };
    if is_tone(window.checked_sub(slot)) || is_tone(window.checked_add(slot)) {
        return None;
    }
    let samples = &baseband[window..window + WINDOW];
    let correlate = |lag: usize| -> Complex<f64> {
        let pairs = samples.iter().zip(&samples[lag..]);
        pairs.map(|(&a, &b)| wide(b) * wide(a).conj()).sum()
    };
    let mut tone_hz = frequency_hz(correlate(LAG), LAG);
    for lag in FINE_LAGS {
        let ambiguity_hz = BASEBAND_RATE_HZ / real(lag);
        let fine_hz = frequency_hz(correlate(lag), lag);
        tone_hz = fine_hz + ((tone_hz - fine_hz) / ambiguity_hz).round() * ambiguity_hz;
    }
    // The coarse estimate is pulled towards the expected frequency by whatever
    // else is in the window; this one is not.
    let offset_hz = tone_hz - TONE_HZ;
    if offset_hz.abs() > MAX_OFFSET_HZ {
        return None;
    }
    // The window sits in the middle of the burst.
    let margin = (BURST_BITS * SAMPLES_PER_SYMBOL - WINDOW) / 2;
    Some(FrequencyBurst {
        start: window.checked_sub(margin)?,
        offset_hz,
        purity: purity[window],
    })
}

/// Frequency of a tone from the phase of its products at `lag`.
fn frequency_hz(correlation: Complex<f64>, lag: usize) -> f64 {
    correlation.arg() / TAU * BASEBAND_RATE_HZ / real(lag)
}

fn wide(x: Sample) -> Complex<f64> {
    Complex::new(f64::from(x.re), f64::from(x.im))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unit noise-free tone at `hz` from sample `start` for `len` samples,
    /// in a buffer of small alternating values.
    #[allow(clippy::cast_possible_truncation)]
    fn tone_burst(hz: f64, start: usize, len: usize, total: usize) -> Vec<Sample> {
        (0..total)
            .map(|n| {
                if (start..start + len).contains(&n) {
                    let (sin, cos) = (TAU * hz * real(n) / BASEBAND_RATE_HZ).sin_cos();
                    Sample::new(cos as f32, sin as f32)
                } else {
                    Sample::new(if n % 2 == 0 { 0.1 } else { -0.1 }, 0.0)
                }
            })
            .collect()
    }

    #[test]
    fn a_tone_of_burst_length_is_found_with_its_frequency() {
        let len = BURST_BITS * SAMPLES_PER_SYMBOL;
        for offset in [-19e3, -1234.0, 0.0, 777.0, 19e3] {
            let x = tone_burst(TONE_HZ + offset, 3000, len, 8000);
            let found = detect(&x);
            assert_eq!(found.len(), 1, "offset {offset}");
            // Without noise only f32 rounding remains.
            assert!((found[0].offset_hz - offset).abs() < 0.1);
            assert!(found[0].purity > 0.999);
            // The window may lie anywhere inside the burst: 4 symbols.
            assert!(found[0].start.abs_diff(3000) <= 16);
        }
    }

    #[test]
    fn other_tones_are_not_bursts() {
        let len = BURST_BITS * SAMPLES_PER_SYMBOL;
        // Too far off: the unmodulated carrier, the COMPACT burst (below the
        // carrier), and an offset beyond the limit.
        for hz in [0.0, -TONE_HZ, TONE_HZ + 25e3, TONE_HZ - 25e3] {
            assert_eq!(detect(&tone_burst(hz, 3000, len, 8000)), []);
        }
        // A tone that goes on for several timeslots, inside the buffer and
        // over its whole length.
        assert_eq!(detect(&tone_burst(TONE_HZ, 1000, 5 * len, 8000)), []);
        assert_eq!(detect(&tone_burst(TONE_HZ, 0, 8000, 8000)), []);
    }

    #[test]
    fn short_and_silent_buffers_are_harmless() {
        for len in [0, 1, LAG, WINDOW - 1, WINDOW, WINDOW + 1, 5000] {
            assert_eq!(detect(&vec![Sample::default(); len]), []);
        }
        // Silence after a signal leaves only rounding errors in the sums.
        let mut x = tone_burst(-TONE_HZ, 0, 3000, 3000);
        x.resize(20_000, Sample::default());
        assert_eq!(detect(&x), []);
        // A burst cut off at the start of the buffer has no valid position.
        let len = BURST_BITS * SAMPLES_PER_SYMBOL;
        for (start, total) in [(0, len - 20), (0, WINDOW)] {
            assert!(detect(&tone_burst(TONE_HZ, start, len, total)).len() <= 1);
        }
    }
}
