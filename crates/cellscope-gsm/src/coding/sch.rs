//! Decoding of the synchronisation channel (TS 45.003 V19.0.0 §4.7).
//!
//! 25 information bits d and 10 parity bits p, followed by 4 zero tail bits,
//! form u(0) to u(38). A convolutional code of rate 1/2 turns them into the 78
//! coded bits e.

use core::fmt;

/// Coded bits per block, e(0) to e(77).
pub const CODED_BITS: usize = 78;

/// Information bits per block, d(0) to d(24).
pub const INFORMATION_BITS: usize = 25;

/// Parity bits p(0) to p(9).
const PARITY_BITS: usize = 10;

/// Information and parity bits.
const BLOCK_BITS: usize = INFORMATION_BITS + PARITY_BITS;

/// States of the encoder: the last four bits, u(k-1) in bit 0.
const STATES: usize = 16;

/// G0 = 1 + D^3 + D^4 as a mask over u(k) (bit 0) to u(k-4) (bit 4).
const G0: usize = 0b11001;
/// G1 = 1 + D + D^3 + D^4.
const G1: usize = 0b11011;

/// Parity generator D^10 + D^8 + D^6 + D^5 + D^4 + D^2 + 1.
const PARITY_GENERATOR: u16 = 0b101_0111_0101;

/// Remainder of a correct block: D^9 + ... + 1.
const PARITY_REMAINDER: u16 = 0b11_1111_1111;

/// The parity check failed: the block was received with too many errors, or
/// was not a synchronisation block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParityError;

impl fmt::Display for ParityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("parity check of the synchronisation block failed")
    }
}

impl core::error::Error for ParityError {}

/// Decodes one block from the reliabilities of e(0) to e(77): positive means
/// 0, negative means 1. The scale does not matter.
///
/// Returns the information bits, d(k) in bit k.
///
/// The ten parity bits let about one in a thousand random blocks pass. Check
/// the result for plausibility, for example against other blocks.
///
/// # Errors
///
/// [`ParityError`] if the most likely block fails the parity check.
pub fn decode(coded: &[f32; CODED_BITS]) -> Result<u32, ParityError> {
    let block = most_likely_block(coded);
    if remainder(block) != PARITY_REMAINDER {
        return Err(ParityError);
    }
    // The low 25 bits always fit.
    #[allow(clippy::cast_possible_truncation)]
    Ok((block & ((1 << INFORMATION_BITS) - 1)) as u32)
}

/// Viterbi decoding. Returns u(k) in bit k, without the tail.
fn most_likely_block(coded: &[f32; CODED_BITS]) -> u64 {
    // Best metric per state, and the path to it. The encoder starts with
    // zeros (u(k) = 0 for k < 0).
    let mut paths = [(f64::NEG_INFINITY, 0_u64); STATES];
    paths[0].0 = 0.0;
    for (k, pair) in coded.as_chunks::<2>().0.iter().enumerate() {
        let mut next = [(f64::NEG_INFINITY, 0); STATES];
        // The tail bits are zero.
        let inputs = if k < BLOCK_BITS { 0..2 } else { 0..1 };
        for (state, &(metric, path)) in paths.iter().enumerate() {
            for input in inputs.clone() {
                let window = state << 1 | input;
                let agree = |generator: usize, soft: f32| {
                    let one = (window & generator).count_ones() % 2 == 1;
                    f64::from(if one { -soft } else { soft })
                };
                let metric = metric + agree(G0, pair[0]) + agree(G1, pair[1]);
                let target = &mut next[window % STATES];
                if metric > target.0 {
                    *target = (metric, path | (input as u64) << k);
                }
            }
        }
        paths = next;
    }
    // The tail returns the encoder to state 0.
    paths[0].1
}

/// Remainder of u(0) D^34 + ... + u(34) divided by the parity generator.
fn remainder(block: u64) -> u16 {
    (0..BLOCK_BITS).fold(0, |remainder, k| {
        let shifted = remainder << 1 | u16::from(block >> k & 1 == 1);
        if shifted >> PARITY_BITS & 1 == 1 {
            shifted ^ PARITY_GENERATOR
        } else {
            shifted
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rr::sch::SchInformation;

    /// Vector set GSM-SCH-AIR-1 (docs/testing/validation.md): blocks sent by
    /// a real base station, as received and decoded by `scripts/decode-sch.py`
    /// (numpy). Coded bits e(0) to e(77), BSIC, frame number.
    const FROM_THE_AIR: [(&str, u8, u32); 3] = [
        (
            "000000001101110101100011011010110100010110000000011110001000101111111101001111",
            52,
            492_599,
        ),
        (
            "111001111110110110111110110110000111110010010001110010110110000111111100000000",
            52,
            2_514_352,
        ),
        (
            "110100110001110110110011000000001101111011001000000110100011100000011010000011",
            52,
            680_065,
        ),
    ];

    fn soft(bits: &str) -> [f32; CODED_BITS] {
        let mut values = bits.chars().map(|c| if c == '0' { 1.0 } else { -1.0 });
        core::array::from_fn(|_| values.next().unwrap())
    }

    /// The encoder, as the formulas in §4.7 are printed. `u` holds u(0) to
    /// u(38).
    fn encode(u: &[u8; 39]) -> [f32; CODED_BITS] {
        let u = |k: usize, delay: usize| k.checked_sub(delay).map_or(0, |i| u[i]);
        core::array::from_fn(|i| {
            let k = i / 2;
            let mut e = u(k, 0) ^ u(k, 3) ^ u(k, 4);
            if i % 2 == 1 {
                e ^= u(k, 1);
            }
            if e == 0 { 1.0 } else { -1.0 }
        })
    }

    #[test]
    fn blocks_from_real_base_stations_are_decoded() {
        for (bits, bsic, frame_number) in FROM_THE_AIR {
            let information = decode(&soft(bits)).unwrap();
            let message = SchInformation::parse(information).unwrap();
            assert_eq!(message.bsic.get(), bsic);
            assert_eq!(message.frame_number.get(), frame_number);
        }
    }

    /// Vector GSM-SCH-HAND-1 (docs/testing/validation.md): d(24) = 1, all
    /// other information bits 0.
    #[test]
    fn a_hand_computed_block_is_decoded() {
        // D^10 mod g = D^8+D^6+D^5+D^4+D^2+1. Adding the required remainder
        // (all ones) gives the parity D^9+D^7+D^3+D, sent highest power first.
        let parity = [1, 0, 1, 0, 0, 0, 1, 0, 1, 0];
        let mut u = [0; 39];
        u[24] = 1;
        u[25..35].copy_from_slice(&parity);
        assert_eq!(decode(&encode(&u)), Ok(1 << 24));
        // The same with a wrong parity bit.
        u[34] ^= 1;
        assert_eq!(decode(&encode(&u)), Err(ParityError));
    }

    #[test]
    fn any_two_wrong_bits_are_corrected() {
        // The free distance of the code is 7, so three errors would also be.
        let reference = soft(FROM_THE_AIR[0].0);
        let expected = decode(&reference);
        for a in 0..CODED_BITS {
            for b in 0..a {
                let mut damaged = reference;
                damaged[a] = -damaged[a];
                damaged[b] = -damaged[b];
                assert_eq!(decode(&damaged), expected, "errors at {b} and {a}");
            }
        }
    }

    #[test]
    fn reliabilities_are_used() {
        // Eight neighbouring errors are too many, unless marked as doubtful.
        let mut damaged = soft(FROM_THE_AIR[1].0);
        let expected = decode(&damaged);
        for e in &mut damaged[30..38] {
            *e = -*e;
        }
        assert_ne!(decode(&damaged), expected);
        for e in &mut damaged[30..38] {
            *e *= 0.1;
        }
        assert_eq!(decode(&damaged), expected);
    }

    #[test]
    fn blocks_without_information_are_rejected() {
        // Erased, all zeros, and not a number: no panic, no message.
        for value in [0.0, 1.0, f32::NAN] {
            assert_eq!(decode(&[value; CODED_BITS]), Err(ParityError));
        }
    }
}
