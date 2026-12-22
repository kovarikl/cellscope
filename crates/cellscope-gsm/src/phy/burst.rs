//! Timing and structure of the bursts on the broadcast carrier.
//!
//! Bits are numbered as in TS 45.002: bit 0 is the first one transmitted.

/// Useful bits of a frequency correction or synchronisation burst, numbered
/// 0 to 147 (TS 45.002 V19.0.0 §5.2.4, §5.2.5).
pub const BURST_BITS: usize = 148;

/// Symbol periods per TDMA frame: eight timeslots of 156.25 (TS 45.002
/// V19.0.0 §5.2.2). Also exact with the option of 157 and 156 whole periods.
pub const FRAME_SYMBOLS: usize = 1250;

/// Tail bits at each end of a burst, all 0 (TS 45.002 V19.0.0 §5.2.5
/// Table 5.2.5-2).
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
    if bit < TAIL_BITS || (BURST_BITS - TAIL_BITS..BURST_BITS).contains(&bit) {
        return Some(0);
    }
    let i = bit.checked_sub(TRAINING_START)?;
    EXTENDED_TRAINING_SEQUENCE.get(i).copied()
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
}
