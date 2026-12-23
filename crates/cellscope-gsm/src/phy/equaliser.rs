//! Channel estimation and equalisation of a burst, for any training sequence.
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
//! phase. The training sequence gives `h` by least squares, for every
//! candidate position; the best fit gives the timing. A trellis over the four
//! remembered signs then gives a reliability for each bit (max-log MAP).
//! Nothing here assumes a particular pulse shape.

use core::f64::consts::TAU;

use cellscope_dsp::Sample;
use num_complex::Complex;

use super::burst::BURST_BITS;
use super::fcch::TONE_HZ;
use super::{BASEBAND_RATE_HZ, SAMPLES_PER_SYMBOL, real};

/// Taps of the channel model, in symbols. GMSK itself needs three to four; the
/// rest is for echoes up to about one symbol (3.7 µs, 1.1 km of detour).
pub(super) const TAPS: usize = 5;

/// States of the trellis: the last `TAPS - 1` signs.
const STATES: usize = 1 << (TAPS - 1);

/// Removes the frequency offset and the quarter turn per symbol.
pub(super) fn derotate(samples: &[Sample], offset_hz: f64) -> Vec<Complex<f64>> {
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
pub(super) struct Channel {
    taps: [Complex<f64>; TAPS],
    /// Power of the training symbols that the model explains, summed.
    pub(super) explained: f64,
    /// Power of the training symbols, summed.
    pub(super) energy: f64,
    /// Mean noise power per received symbol; positive.
    noise_power: f64,
}

impl Channel {
    /// Share of the training symbols' power that the model explains, 0 to 1.
    pub(super) fn fit(&self) -> f64 {
        if self.energy > 0.0 {
            self.explained / self.energy
        } else {
            0.0
        }
    }

    /// Start of bit 0 relative to the position the channel was measured at.
    ///
    /// The contribution of bit `n` peaks half a symbol after its start: its
    /// phase change is centred there (§2.5, t' = nT) and complete at
    /// nT + T/2, and that of the next bit begins to take over.
    pub(super) fn delay_samples(&self) -> f64 {
        let power: f64 = self.taps.iter().map(Complex::norm_sqr).sum();
        let moment = self.taps.iter().enumerate();
        let moment: f64 = moment.map(|(l, h)| real(l) * h.norm_sqr()).sum();
        (moment / power - 0.5) * real(SAMPLES_PER_SYMBOL)
    }
}

/// Least-squares fit of the channel to a training sequence.
pub(super) struct ChannelEstimator {
    /// Burst bit whose symbol is the first that depends on training bits only.
    first: usize,
    /// `signs[i][l]` multiplies tap `l` in observation `i`.
    signs: Vec<[f64; TAPS]>,
    /// Inverse of the matrix of normal equations.
    inverse: [[f64; TAPS]; TAPS],
}

impl ChannelEstimator {
    /// For the training sequence `training`, starting at burst bit `start`.
    /// It must have more than `2 * TAPS` bits.
    pub(super) fn new(training: &[u8], start: usize) -> Self {
        // Newest bit first.
        let row = |bits: &[u8]| core::array::from_fn(|l| sign(bits[TAPS - 1 - l]));
        let signs: Vec<[f64; TAPS]> = training.windows(TAPS).map(row).collect();
        let normal = core::array::from_fn(|a| {
            core::array::from_fn(|b| signs.iter().map(|row| row[a] * row[b]).sum())
        });
        Self {
            first: start + TAPS - 1,
            signs,
            inverse: invert(normal),
        }
    }

    /// Fits the channel, assuming that bit 0 is received at `samples[0]`.
    pub(super) fn estimate(&self, samples: &[Complex<f64>]) -> Channel {
        let first = self.first * SAMPLES_PER_SYMBOL;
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
            explained,
            energy,
            noise_power: residual / real(self.signs.len() - TAPS),
        }
    }
}

/// Inverts a symmetric positive definite matrix by Gauss-Jordan elimination.
/// The matrices of the training sequences are dominated by their diagonals, so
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
/// trellis. `known` gives the values of tail and training bits; those before and
/// after the burst are unknown.
///
/// A state holds the last `TAPS - 1` bits, the newest in bit 0.
pub(super) fn equalise(
    received: &[Complex<f64>],
    channel: &Channel,
    known: impl Fn(usize) -> Option<u8>,
) -> [f32; BURST_BITS] {
    // Noise-free value for each combination of `TAPS` bits, newest in bit 0.
    let expected: [Complex<f64>; 2 * STATES] = core::array::from_fn(|bits| {
        let taps = channel.taps.iter().enumerate();
        taps.map(|(l, h)| if bits >> l & 1 == 0 { *h } else { -h })
            .sum()
    });
    // Log-likelihood of a transition; impossible if it contradicts a known bit.
    let branch = |n: usize, bits: usize| {
        if known(n).is_some_and(|bit| usize::from(bit) != bits & 1) {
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
    use crate::phy::burst::{EXTENDED_TRAINING_SEQUENCE, TRAINING_START, sch_known_bit};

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
        let channel =
            ChannelEstimator::new(&EXTENDED_TRAINING_SEQUENCE, TRAINING_START).estimate(&samples);
        for (h, expected) in channel.taps.iter().zip(&taps) {
            assert!((h - expected).norm() < 1e-12);
        }
        assert!(channel.fit() > 1.0 - 1e-9);
        let soft = equalise(&received, &channel, sch_known_bit);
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
}
