//! Timing and structure of the bursts on the broadcast carrier.
//!
//! Bits are numbered as in TS 45.002: bit 0 is the first one transmitted.

/// Useful bits of a frequency correction, synchronisation or normal burst,
/// numbered 0 to 147 (TS 45.002 V19.0.0 §5.2.3.1, §5.2.4, §5.2.5).
pub const BURST_BITS: usize = 148;

/// Symbol periods per TDMA frame: eight timeslots of 156.25 (TS 45.002
/// V19.0.0 §5.2.2). Also exact with the option of 157 and 156 whole periods.
pub const FRAME_SYMBOLS: usize = 1250;

/// Tail bits at each end of a burst, all 0 (TS 45.002 V19.0.0 §5.2.3.1
/// Table 5.2.3-2, §5.2.5 Table 5.2.5-2).
pub const TAIL_BITS: usize = 3;

/// First bit of the extended training sequence (TS 45.002 V19.0.0 §5.2.5
/// Table 5.2.5-1).
pub const TRAINING_START: usize = 42;

/// Extended training sequence of the synchronisation burst, bits 42 to 105
/// (TS 45.002 V19.0.0 §5.2.5 Table 5.2.5-3, "unless otherwise stated").
#[rustfmt::skip]
pub const EXTENDED_TRAINING_SEQUENCE: [u8; 64] = [
    1, 0, 1, 1, 1, 0, 0, 1, 0, 1, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0,
    1, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 1, 0, 1, 1, 0, 1, 0, 1, 0,
    0, 0, 1, 0, 1, 0, 1, 1, 1, 0, 1, 1, 0, 0, 0, 0, 1, 1, 0, 1, 1,
];

/// Coded bits in a synchronisation burst.
pub const SCH_CODED_BITS: usize = 78;

/// Burst bit that carries coded bit `k`: e(0) to e(38) are bits 3 to 41,
/// e(39) to e(77) are bits 106 to 144 (TS 45.002 V19.0.0 §5.2.5
/// Table 5.2.5-1).
#[must_use]
pub const fn sch_coded_bit(k: usize) -> usize {
    if k < 39 { 3 + k } else { 106 + (k - 39) }
}

/// The value of a bit that is the same in every synchronisation burst.
#[must_use]
pub fn sch_known_bit(bit: usize) -> Option<u8> {
    known_bit(bit, TRAINING_START, &EXTENDED_TRAINING_SEQUENCE)
}

/// First bit of the training sequence of a normal burst (TS 45.002 V19.0.0
/// §5.2.3.1 Table 5.2.3-1).
pub const NORMAL_TRAINING_START: usize = 61;

/// Training sequences of the normal burst for GMSK, bits 61 to 86, by training
/// sequence code (TS 45.002 V19.0.0 §5.2.3.1 Table 5.2.3a, TSC set 1). The BCCH
/// uses the code that equals the BCC of the cell (same clause).
#[rustfmt::skip]
pub const NORMAL_TRAINING_SEQUENCES: [[u8; 26]; 8] = [
    [0, 0, 1, 0, 0, 1, 0, 1, 1, 1, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 1, 0, 1, 1, 1],
    [0, 0, 1, 0, 1, 1, 0, 1, 1, 1, 0, 1, 1, 1, 1, 0, 0, 0, 1, 0, 1, 1, 0, 1, 1, 1],
    [0, 1, 0, 0, 0, 0, 1, 1, 1, 0, 1, 1, 1, 0, 1, 0, 0, 1, 0, 0, 0, 0, 1, 1, 1, 0],
    [0, 1, 0, 0, 0, 1, 1, 1, 1, 0, 1, 1, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 1, 0],
    [0, 0, 0, 1, 1, 0, 1, 0, 1, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 1, 1, 0, 1, 0, 1, 1],
    [0, 1, 0, 0, 1, 1, 1, 0, 1, 0, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 1, 1, 1, 0, 1, 0],
    [1, 0, 1, 0, 0, 1, 1, 1, 1, 1, 0, 1, 1, 0, 0, 0, 1, 0, 1, 0, 0, 1, 1, 1, 1, 1],
    [1, 1, 1, 0, 1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 1, 0, 1, 1, 1, 0, 1, 1, 1, 1, 0, 0],
];

/// Interleaved bits i(B,0) to i(B,113) in a normal burst of a control channel.
pub const NORMAL_CODED_BITS: usize = 114;

/// Burst bit that carries interleaved bit i(B,j).
///
/// i(B,0) to i(B,56) are e(0) to e(56), i(B,57) to i(B,113) are e(59) to e(115)
/// (TS 45.003 V19.0.0 §4.1.5); e(0) to e(57) are bits 3 to 60, e(58) to e(115)
/// are bits 87 to 144 (TS 45.002 V19.0.0 §5.2.3.1 Table 5.2.3-1). The two bits
/// between, 60 and 87, are the flags hl and hu.
#[must_use]
pub const fn normal_coded_bit(j: usize) -> usize {
    if j < 57 { 3 + j } else { 88 + (j - 57) }
}

/// The value of a tail or training bit of a normal burst with the given
/// training sequence.
#[must_use]
pub fn normal_known_bit(bit: usize, training: &[u8; 26]) -> Option<u8> {
    known_bit(bit, NORMAL_TRAINING_START, training)
}

fn known_bit(bit: usize, training_start: usize, training: &[u8]) -> Option<u8> {
    if bit < TAIL_BITS || (BURST_BITS - TAIL_BITS..BURST_BITS).contains(&bit) {
        return Some(0);
    }
    training.get(bit.checked_sub(training_start)?).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_of_the_synchronisation_burst_cover_it_once() {
        let mut uses = [0; BURST_BITS];
        for k in 0..SCH_CODED_BITS {
            uses[sch_coded_bit(k)] += 1;
        }
        for (bit, count) in uses.iter_mut().enumerate() {
            *count += i32::from(sch_known_bit(bit).is_some());
        }
        assert_eq!(uses, [1; BURST_BITS]);
        assert_eq!(sch_known_bit(BURST_BITS), None);
        // Table 5.2.5-1: the fields next to the training sequence.
        assert_eq!(sch_coded_bit(38), 41);
        assert_eq!(sch_coded_bit(39), 106);
        assert_eq!(sch_coded_bit(77), 144);
    }

    #[test]
    fn fields_of_the_normal_burst_cover_it_once() {
        let training = &NORMAL_TRAINING_SEQUENCES[0];
        let mut uses = [0; BURST_BITS];
        for j in 0..NORMAL_CODED_BITS {
            uses[normal_coded_bit(j)] += 1;
        }
        for (bit, count) in uses.iter_mut().enumerate() {
            *count += i32::from(normal_known_bit(bit, training).is_some());
        }
        // Only the flags hl and hu are left, next to the training sequence.
        let flags = |bit| i32::from(bit != 60 && bit != 87);
        assert_eq!(uses, core::array::from_fn(flags));
        assert_eq!(normal_known_bit(BURST_BITS, training), None);
        assert_eq!(normal_coded_bit(56), 59);
        assert_eq!(normal_coded_bit(57), 88);
        assert_eq!(normal_coded_bit(113), 144);
    }

    /// Vector set GSM-TSC-1 (docs/testing/validation.md): every sequence is
    /// its middle 16 bits with the last five of them in front and the first
    /// five behind. The table does not say so; a wrong bit in the copy of
    /// the table breaks it, except in the six bits that occur once.
    #[test]
    fn training_sequences_are_cyclic() {
        for sequence in NORMAL_TRAINING_SEQUENCES {
            assert_eq!(sequence[..10], sequence[16..]);
        }
    }
}
