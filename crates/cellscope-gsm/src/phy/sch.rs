//! Reception of the synchronisation burst (SCH).
//!
//! The differential encoding of TS 45.004 V19.0.0 §2.3 makes GMSK look simple
//! at the receiver: bit `d` adds a quarter turn to the phase and, apart from
//! that rotation, contributes the sign `1 - 2d`. With the rotation removed
//! (a shift by a quarter of the symbol rate), the received samples are close
//! to a linear combination of the last few signs,
//!
//! `y[n] = h[0] a[n] + h[1] a[n-1] + ... + h[4] a[n-4] + noise`,
//!
//! where `h` covers the modulator, the radio path, the channel filter and the
//! phase. The extended training sequence gives `h` by least squares, for every
//! candidate position; the best fit gives the timing. A trellis over the four
//! remembered signs then gives a reliability for each bit (max-log MAP).
//! Nothing here assumes a particular pulse shape.

use core::f64::consts::TAU;

use cellscope_dsp::Sample;
use num_complex::Complex;

use super::burst::{
    BURST_BITS, EXTENDED_TRAINING_SEQUENCE, FRAME_SYMBOLS, SCH_CODED_BITS, TRAINING_START,
    sch_coded_bit, sch_known_bit,
};
use super::fcch::{FrequencyBurst, TONE_HZ};
use super::{BASEBAND_RATE_HZ, SAMPLES_PER_SYMBOL, real};

/// Taps of the channel model, in symbols. GMSK itself needs three to four; the
/// rest is for echoes up to about one symbol (3.7 µs, 1.1 km of detour).
const TAPS: usize = 5;

/// States of the trellis: the last `TAPS - 1` signs.
const STATES: usize = 1 << (TAPS - 1);

/// Symbols searched on each side of the position expected from the frequency
/// correction burst.
const SEARCH_SYMBOLS: usize = 32;

/// Received symbols that depend on training bits only.
const OBSERVATIONS: usize = EXTENDED_TRAINING_SEQUENCE.len() - (TAPS - 1);

/// Smallest share of the training symbols' power that the channel model must
/// explain.
///
/// Our choice, from 300 simulated trials each: noise and other bursts reach
/// 0.38 at the best of all positions, and 0.2 typically. Synchronisation
/// bursts have 0.44 to 0.80 at an Es/N0 of 0 dB, where nine in ten decode.
const MIN_FIT: f64 = 0.4;

/// A demodulated synchronisation burst.
#[derive(Debug, Clone, PartialEq)]
pub struct SynchronizationBurst {
    /// Baseband position at which bit 0 starts (t' = 0 in TS 45.004 V19.0.0
    /// §2.5). The fraction comes from the centre of the channel response, so
    /// echoes shift it.
    pub start: f64,
    /// Share of the training sequence's power that the channel model explains,
    /// 0 to 1.
    pub fit: f64,
    /// The coded bits e(0) to e(77) of TS 45.003 V19.0.0 §4.7. Positive means
    /// 0, negative means 1; the magnitude is the reliability in units of the
    /// noise power.
    pub coded_bits: [f32; SCH_CODED_BITS],
}

/// Demodulates the synchronisation burst that follows a frequency correction
/// burst one TDMA frame later (TS 45.002 V19.0.0 clause 7 Table 3).
///
/// Returns `None` if there is none, or if it is not completely inside the
/// buffer (with a margin of a few symbols for the search and echoes).
#[must_use]
pub fn receive(baseband: &[Sample], burst: &FrequencyBurst) -> Option<SynchronizationBurst> {
    let expected = burst.start + FRAME_SYMBOLS * SAMPLES_PER_SYMBOL;
    let first = expected.checked_sub(SEARCH_SYMBOLS * SAMPLES_PER_SYMBOL)?;
    // The last symbols affected by the burst, at the latest position.
    let symbols = 2 * SEARCH_SYMBOLS + BURST_BITS + TAPS;
    let region = baseband.get(first..first + symbols * SAMPLES_PER_SYMBOL)?;
    let samples = derotate(region, burst.offset_hz);

    let estimator = ChannelEstimator::new();
    let candidates = 0..=2 * SEARCH_SYMBOLS * SAMPLES_PER_SYMBOL;
    let (position, channel) = candidates
        .map(|position| (position, estimator.estimate(&samples[position..])))
        .max_by(|a, b| a.1.fit.total_cmp(&b.1.fit))?;
    if channel.fit.is_nan() || channel.fit < MIN_FIT {
        return None;
    }

    let received = samples[position..].iter().step_by(SAMPLES_PER_SYMBOL);
    let received: Vec<_> = received.copied().take(BURST_BITS + TAPS - 1).collect();
    let bits = equalise(&received, &channel);
    Some(SynchronizationBurst {
        start: real(first + position) + channel.delay_samples(),
        fit: channel.fit,
        coded_bits: core::array::from_fn(|k| bits[sch_coded_bit(k)]),
    })
}

/// Removes the frequency offset and the quarter turn per symbol.
fn derotate(samples: &[Sample], offset_hz: f64) -> Vec<Complex<f64>> {
    let step = -(offset_hz + TONE_HZ) / BASEBAND_RATE_HZ;
    let rotated = samples.iter().enumerate().map(|(n, x)| {
        let x = Complex::new(f64::from(x.re), f64::from(x.im));
        x * Complex::from_polar(1.0, TAU * (step * real(n)).fract())
    });
    rotated.collect()
}

/// The sign that a bit contributes, 1 - 2d.
fn sign(bit: u8) -> f64 {
    1.0 - 2.0 * f64::from(bit)
}

/// The channel response in symbol steps and how well it was measured.
struct Channel {
    taps: [Complex<f64>; TAPS],
    fit: f64,
    /// Mean noise power per received symbol; positive.
    noise_power: f64,
}

impl Channel {
    /// Start of bit 0 relative to the position the channel was measured at.
    ///
    /// The contribution of bit `n` peaks half a symbol after its start: its
    /// phase change is centred there (§2.5, t' = nT) and complete at
    /// nT + T/2, and that of the next bit begins to take over.
    fn delay_samples(&self) -> f64 {
        let power: f64 = self.taps.iter().map(Complex::norm_sqr).sum();
        let moment = self.taps.iter().enumerate();
        let moment: f64 = moment.map(|(l, h)| real(l) * h.norm_sqr()).sum();
        (moment / power - 0.5) * real(SAMPLES_PER_SYMBOL)
    }
}

/// Least-squares fit of the channel to the training sequence.
struct ChannelEstimator {
    /// `signs[i][l]` multiplies tap `l` in observation `i`.
    signs: [[f64; TAPS]; OBSERVATIONS],
    /// Inverse of the matrix of normal equations.
    inverse: [[f64; TAPS]; TAPS],
}

impl ChannelEstimator {
    fn new() -> Self {
        let signs: [[f64; TAPS]; OBSERVATIONS] = core::array::from_fn(|i| {
            core::array::from_fn(|l| sign(EXTENDED_TRAINING_SEQUENCE[i + TAPS - 1 - l]))
        });
        let normal = core::array::from_fn(|a| {
            core::array::from_fn(|b| signs.iter().map(|row| row[a] * row[b]).sum())
        });
        Self {
            signs,
            inverse: invert(normal),
        }
    }

    /// Fits the channel, assuming that bit 0 is received at `samples[0]`.
    fn estimate(&self, samples: &[Complex<f64>]) -> Channel {
        let first = (TRAINING_START + TAPS - 1) * SAMPLES_PER_SYMBOL;
        let received = samples[first..].iter().step_by(SAMPLES_PER_SYMBOL);
        let mut projection = [Complex::default(); TAPS];
        let mut energy = 0.0;
        for (y, signs) in received.zip(&self.signs) {
            energy += y.norm_sqr();
            for (p, s) in projection.iter_mut().zip(signs) {
                *p += y * s;
            }
        }
        let taps: [Complex<f64>; TAPS] = core::array::from_fn(|a| {
            let row = self.inverse[a].iter().zip(&projection);
            row.map(|(g, p)| p * g).sum()
        });
        let explained = taps.iter().zip(&projection);
        let explained: f64 = explained.map(|(h, p)| (h.conj() * p).re).sum();
        // Not below the rounding error, so that dividing by it is safe.
        let residual = (energy - explained).max(1e-12 * energy);
        Channel {
            taps,
            fit: if energy > 0.0 {
                explained / energy
            } else {
                0.0
            },
            noise_power: residual / real(OBSERVATIONS - TAPS),
        }
    }
}

/// Inverts a symmetric positive definite matrix by Gauss-Jordan elimination.
/// The matrix of the training sequence is close to 60 times the identity, so
/// no pivoting is needed.
fn invert(mut m: [[f64; TAPS]; TAPS]) -> [[f64; TAPS]; TAPS] {
    let mut inverse: [[f64; TAPS]; TAPS] =
        core::array::from_fn(|a| core::array::from_fn(|b| if a == b { 1.0 } else { 0.0 }));
    for i in 0..TAPS {
        let pivot = m[i][i];
        for column in 0..TAPS {
            m[i][column] /= pivot;
            inverse[i][column] /= pivot;
        }
        for row in (0..TAPS).filter(|&row| row != i) {
            let factor = m[row][i];
            for column in 0..TAPS {
                m[row][column] -= factor * m[i][column];
                inverse[row][column] -= factor * inverse[i][column];
            }
        }
    }
    inverse
}

/// Reliability of each burst bit, given one received value per symbol from
/// bit 0 to `TAPS - 1` symbols after the last one. Max-log MAP over the
/// trellis; bits before and after the burst are unknown, tail and training
/// bits are known.
///
/// A state holds the last `TAPS - 1` bits, the newest in bit 0.
fn equalise(received: &[Complex<f64>], channel: &Channel) -> [f32; BURST_BITS] {
    // Noise-free value for each combination of `TAPS` bits, newest in bit 0.
    let expected: [Complex<f64>; 2 * STATES] = core::array::from_fn(|bits| {
        let taps = channel.taps.iter().enumerate();
        taps.map(|(l, h)| if bits >> l & 1 == 0 { *h } else { -h })
            .sum()
    });
    // Log-likelihood of a transition; impossible if it contradicts a known bit.
    let branch = |n: usize, bits: usize| {
        let known = if n < BURST_BITS {
            sch_known_bit(n)
        } else {
            None
        };
        if known.is_some_and(|bit| usize::from(bit) != bits & 1) {
            return f64::NEG_INFINITY;
        }
        -(received[n] - expected[bits]).norm_sqr() / channel.noise_power
    };
    let predecessors = |bits: usize| bits >> 1;
    let successor = |bits: usize| bits & (STATES - 1);

    // forward[n][s]: best path into state s before bit n.
    let mut forward = vec![[0.0; STATES]];
    for n in 0..received.len() {
        let mut next = [f64::NEG_INFINITY; STATES];
        for bits in 0..2 * STATES {
            let metric = forward[n][predecessors(bits)] + branch(n, bits);
            next[successor(bits)] = metric.max(next[successor(bits)]);
        }
        forward.push(next);
    }
    // backward[s]: best path from state s after bit n to the end.
    let mut backward = [0.0; STATES];
    let mut result = [0.0; BURST_BITS];
    for n in (0..received.len()).rev() {
        let mut previous = [f64::NEG_INFINITY; STATES];
        let mut best = [f64::NEG_INFINITY; 2];
        for bits in 0..2 * STATES {
            let onward = branch(n, bits) + backward[successor(bits)];
            let state = predecessors(bits);
            previous[state] = onward.max(previous[state]);
            best[bits & 1] = best[bits & 1].max(forward[n][state] + onward);
        }
        backward = previous;
        if let Some(result) = result.get_mut(n) {
            // Infinite for known bits, finite otherwise.
            #[allow(clippy::cast_possible_truncation)]
            {
                *result = (best[0] - best[1]) as f32;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A burst through the linear channel model, without noise.
    fn linear_burst(bits: &[u8; BURST_BITS], taps: [Complex<f64>; TAPS]) -> Vec<Complex<f64>> {
        // Ones before and after the burst (TS 45.004 §2.2).
        let bit = |i: isize| usize::try_from(i).ok().and_then(|i| bits.get(i)).copied();
        (0..BURST_BITS + TAPS - 1)
            .map(|n| {
                let terms = taps.iter().zip(0_isize..);
                let n = isize::try_from(n).unwrap();
                terms.map(|(h, l)| h * sign(bit(n - l).unwrap_or(1))).sum()
            })
            .collect()
    }

    fn example_bits() -> [u8; BURST_BITS] {
        core::array::from_fn(|i| sch_known_bit(i).unwrap_or(u8::from((i * i + i / 3) % 7 < 3)))
    }

    #[test]
    fn channel_and_bits_are_recovered_from_the_linear_model() {
        // Strong echoes: the eye is closed, so symbol decisions would fail.
        let taps = [(0.3, 0.1), (1.0, -0.2), (0.4, 0.8), (0.0, 0.5), (-0.2, 0.1)]
            .map(|(re, im)| Complex::new(re, im));
        let bits = example_bits();
        let received = linear_burst(&bits, taps);
        let mut samples = vec![Complex::default(); received.len() * SAMPLES_PER_SYMBOL];
        for (n, y) in received.iter().enumerate() {
            samples[n * SAMPLES_PER_SYMBOL] = *y;
        }
        let channel = ChannelEstimator::new().estimate(&samples);
        for (h, expected) in channel.taps.iter().zip(&taps) {
            assert!((h - expected).norm() < 1e-12);
        }
        assert!(channel.fit > 1.0 - 1e-9);
        let soft = equalise(&received, &channel);
        for (n, bit) in bits.iter().enumerate() {
            assert_eq!(u8::from(soft[n] < 0.0), *bit, "bit {n}");
            assert_eq!(soft[n].is_infinite(), sch_known_bit(n).is_some());
        }
    }

    #[test]
    fn matrix_inverse_is_an_inverse() {
        let m: [[f64; TAPS]; TAPS] = core::array::from_fn(|a| {
            core::array::from_fn(|b| if a == b { 10.0 } else { real(a + b) / 4.0 })
        });
        let inverse = invert(m);
        for (a, row) in m.iter().enumerate() {
            for b in 0..TAPS {
                let terms = row.iter().zip(&inverse);
                let product: f64 = terms.map(|(x, column)| x * column[b]).sum();
                assert!((product - f64::from(u8::from(a == b))).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn silence_and_short_buffers_give_nothing() {
        let burst = FrequencyBurst {
            start: 0,
            offset_hz: 0.0,
            purity: 1.0,
        };
        for len in [0, 5000, 6000, 20_000] {
            assert_eq!(receive(&vec![Sample::default(); len], &burst), None);
        }
    }
}
