//! Reception of the synchronisation burst (SCH).
//!
//! The position is searched around the one given by the frequency correction
//! burst, with the channel model of the `equaliser` module.

use cellscope_dsp::Sample;

use super::burst::{
    BURST_BITS, EXTENDED_TRAINING_SEQUENCE, FRAME_SYMBOLS, SCH_CODED_BITS, TRAINING_START,
    sch_coded_bit, sch_known_bit,
};
use super::equaliser::{ChannelEstimator, TAPS, derotate, equalise};
use super::fcch::FrequencyBurst;
use super::{SAMPLES_PER_SYMBOL, real};

/// Symbols searched on each side of the position expected from the frequency
/// correction burst.
const SEARCH_SYMBOLS: usize = 32;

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

    let estimator = ChannelEstimator::new(&EXTENDED_TRAINING_SEQUENCE, TRAINING_START);
    let candidates = 0..=2 * SEARCH_SYMBOLS * SAMPLES_PER_SYMBOL;
    let (position, channel) = candidates
        .map(|position| (position, estimator.estimate(&samples[position..])))
        .max_by(|a, b| a.1.fit().total_cmp(&b.1.fit()))?;
    let fit = channel.fit();
    if fit.is_nan() || fit < MIN_FIT {
        return None;
    }

    let received = samples[position..].iter().step_by(SAMPLES_PER_SYMBOL);
    let received: Vec<_> = received.copied().take(BURST_BITS + TAPS - 1).collect();
    let bits = equalise(&received, &channel, sch_known_bit);
    Some(SynchronizationBurst {
        start: real(first + position) + channel.delay_samples(),
        fit,
        coded_bits: core::array::from_fn(|k| bits[sch_coded_bit(k)]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
