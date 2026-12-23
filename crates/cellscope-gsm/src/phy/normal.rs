//! Reception of the four normal bursts of a BCCH block.
//!
//! Private: the crate demodulates normal bursts of the BCCH only
//! ([`crate::bcch`]).

use cellscope_dsp::Sample;

use super::burst::{
    BURST_BITS, FRAME_SYMBOLS, NORMAL_CODED_BITS, NORMAL_TRAINING_SEQUENCES, NORMAL_TRAINING_START,
    normal_coded_bit, normal_known_bit,
};
use super::equaliser::{ChannelEstimator, TAPS, derotate, equalise};
use super::{SAMPLES_PER_SYMBOL, real};

/// Bursts of a block, one per TDMA frame.
const BURSTS: usize = 4;

/// Where the channel response is centred, in samples after the position that
/// the estimator is given: the middle tap, less the half symbol of
/// `Channel::delay_samples`.
const CENTRE: f64 = (real(TAPS - 1) / 2.0 - 0.5) * real(SAMPLES_PER_SYMBOL);

/// The demodulated bursts of a block.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NormalBursts {
    /// Share of the training sequences' power that the channel models explain,
    /// 0 to 1.
    pub(crate) fit: f64,
    /// The interleaved bits i(B,0) to i(B,113) of TS 45.003 V19.0.0 §4.1.5 for
    /// each burst B. Positive means 0, negative means 1; the magnitude is the
    /// reliability in units of the noise power of the burst.
    pub(crate) coded_bits: [[f32; NORMAL_CODED_BITS]; BURSTS],
}

/// Demodulates four normal bursts in the same timeslot of successive TDMA
/// frames, with the training sequence of code `training_sequence_code` (0 to
/// 7). Bit 0 of the first burst is received at baseband position `start`.
///
/// The position is taken as it is, to the nearest sample. The 64 training bits
/// of the synchronisation burst give it better than the 26 here: a search
/// around it lost blocks, in simulation and in recordings
/// (`docs/testing/benchmarks.md`). The five taps of the channel model absorb an
/// error of about one symbol.
///
/// Returns `None` if the bursts are not completely inside the buffer, with a
/// margin of a few symbols. Whether there were such bursts at all is left to
/// the check of the block.
pub(crate) fn receive(
    baseband: &[Sample],
    start: f64,
    offset_hz: f64,
    training_sequence_code: u8,
) -> Option<NormalBursts> {
    let training = NORMAL_TRAINING_SEQUENCES.get(usize::from(training_sequence_code))?;
    let estimator = ChannelEstimator::new(training, NORMAL_TRAINING_START);
    let first = (start - CENTRE).round();
    if !(first >= 0.0 && first < real(baseband.len())) {
        return None;
    }
    // Between 0 and the length of the buffer.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let first = first as usize;
    let symbols = BURST_BITS + TAPS - 1;

    let (mut explained, mut energy) = (0.0, 0.0);
    let mut coded_bits = [[0.0; NORMAL_CODED_BITS]; BURSTS];
    for (frame, coded) in coded_bits.iter_mut().enumerate() {
        let begin = first + frame * FRAME_SYMBOLS * SAMPLES_PER_SYMBOL;
        let region = baseband.get(begin..begin + symbols * SAMPLES_PER_SYMBOL)?;
        let samples = derotate(region, offset_hz);
        let channel = estimator.estimate(&samples);
        if channel.energy <= 0.0 {
            // Silence says nothing about the bits: reliability 0. The other
            // bursts can still be enough.
            continue;
        }
        explained += channel.explained;
        energy += channel.energy;
        let received = samples.iter().step_by(SAMPLES_PER_SYMBOL);
        let received: Vec<_> = received.copied().collect();
        let bits = equalise(&received, &channel, |bit| normal_known_bit(bit, training));
        *coded = core::array::from_fn(|j| bits[normal_coded_bit(j)]);
    }
    Some(NormalBursts {
        fit: if energy > 0.0 {
            explained / energy
        } else {
            0.0
        },
        coded_bits,
    })
}
