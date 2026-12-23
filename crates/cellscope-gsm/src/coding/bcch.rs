//! Decoding of the broadcast control channel (TS 45.003 V19.0.0 §4.4, which
//! refers to §4.1).
//!
//! 184 information bits d and 40 parity bits p of a Fire code, followed by 4
//! zero tail bits, form u(0) to u(227). A convolutional code of rate 1/2 turns
//! them into the 456 coded bits c, which are spread over four bursts.
//!
//! Paging and access grant messages use the same coding. This crate only feeds
//! it bursts of the BCCH ([`crate::bcch`]).

use core::fmt;

use super::convolutional;
use crate::phy::burst::NORMAL_CODED_BITS;

/// Bursts that carry one block.
pub const BURSTS: usize = 4;

/// Octets in a block.
pub const OCTETS: usize = 23;

/// Coded bits per block, c(0) to c(455).
const CODED_BITS: usize = BURSTS * NORMAL_CODED_BITS;

/// Information bits per block, d(0) to d(183).
const INFORMATION_BITS: usize = 8 * OCTETS;

/// Parity bits p(0) to p(39).
const PARITY_BITS: usize = 40;

/// Fire code generator (D^23 + 1)(D^17 + D^3 + 1), multiplied out:
/// D^40 + D^26 + D^23 + D^17 + D^3 + 1 (§4.1.2).
const GENERATOR: u64 = 1 << 40 | 1 << 26 | 1 << 23 | 1 << 17 | 1 << 3 | 1;

/// Remainder of a correct block: D^39 + ... + 1 (§4.1.2).
const REMAINDER: u64 = (1 << PARITY_BITS) - 1;

/// The check of the Fire code failed: the block was received with too many
/// errors, or was none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FireCodeError;

impl fmt::Display for FireCodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Fire code check of the broadcast control block failed")
    }
}

impl core::error::Error for FireCodeError {}

/// Decodes one block from the reliabilities of the interleaved bits i(B,j) of
/// its four bursts: positive means 0, negative means 1. The scale does not
/// matter, but must be the same for all bursts.
///
/// Returns the octets of the message in order. Bit m of octet n (bit 1 is the
/// least significant) is d(8(n-1) + m-1) (TS 44.004 V19.0.0 §7.10).
///
/// The Fire code is only used to detect errors. It could also correct short
/// error bursts, but then more wrong blocks would pass.
///
/// # Errors
///
/// [`FireCodeError`] if the most likely block fails the check.
pub fn decode(
    interleaved: &[[f32; NORMAL_CODED_BITS]; BURSTS],
) -> Result<[u8; OCTETS], FireCodeError> {
    let coded: [f32; CODED_BITS] = core::array::from_fn(|k| {
        let (burst, j) = interleaved_position(k);
        interleaved[burst][j]
    });
    let mut u = [false; CODED_BITS / 2];
    convolutional::decode(&coded, &mut u);
    if remainder(&u[..INFORMATION_BITS + PARITY_BITS]) != REMAINDER {
        return Err(FireCodeError);
    }
    Ok(core::array::from_fn(|octet| {
        let bits = u[8 * octet..8 * octet + 8].iter().rev();
        bits.fold(0, |value, &bit| value << 1 | u8::from(bit))
    }))
}

/// Burst B (counted from the first of the block) and position j of coded bit
/// c(k) (§4.1.4).
const fn interleaved_position(k: usize) -> (usize, usize) {
    (k % 4, 2 * (49 * k % 57) + k % 8 / 4)
}

/// Remainder of the polynomial with the given coefficients, highest power
/// first, divided by the generator.
fn remainder(bits: &[bool]) -> u64 {
    bits.iter().fold(0, |remainder, &bit| {
        let shifted = remainder << 1 | u64::from(bit);
        if shifted >> PARITY_BITS & 1 == 1 {
            shifted ^ GENERATOR
        } else {
            shifted
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vector set GSM-BCCH-OSMO-1 (docs/testing/validation.md): invented
    /// payloads, encoded by libosmocoding (`scripts/generate-bcch-vectors.py`).
    /// Octets, then e(0) to e(115) of each burst.
    const FROM_OSMOCOM: [(&str, [&str; 4]); 2] = [
        (
            "0100000000000000000000000000000000000000000000",
            [
                "10000000000000000000010000100000000100001000000000000000111000000001000000000001000000000000000000001010000001000000",
                "00000000000000000000000010100000010000001000000101000000011000000100001000000000000000100000010000101000000000000000",
                "00000000000000000001000010000000000000000000010100001000011000000000100000000000000000000000000000000000000000100000",
                "01010000000000000000000000000100000000000000010000100000011000000000100000010000100000000100001010000001000010100000",
            ],
        ),
        (
            "0b30557a9fc4e90e33587da2c7ec11365b80a5caef1439",
            [
                "10101000101000010011110010000111110011101000001100001000111010110100100000110010010111110111010010101100111101110010",
                "10011100001001110101110011000000100111110111000110010011111000001100101000000011100110100010010110001010101011001000",
                "11101101010110100000001110101110000001011110000001100000011010111100001101000011110010101000010100000101011011010000",
                "11100101010000001011110101111000010100010011101001011111111001001111000100111110010111010100100101001011110111100111",
            ],
        ),
    ];

    fn octets(hex: &str) -> [u8; OCTETS] {
        core::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
    }

    fn soft(bursts: [&str; 4]) -> [[f32; NORMAL_CODED_BITS]; BURSTS] {
        bursts.map(|bits| {
            // Without the flags e(57) and e(58).
            let bits = [&bits[..57], &bits[59..]].concat();
            let mut values = bits.chars().map(|c| if c == '0' { 1.0 } else { -1.0 });
            core::array::from_fn(|_| values.next().unwrap())
        })
    }

    #[test]
    fn blocks_from_another_encoder_are_decoded() {
        for (payload, bursts) in FROM_OSMOCOM {
            assert_eq!(decode(&soft(bursts)), Ok(octets(payload)));
        }
    }

    /// Vector set GSM-INTERLEAVE-1 (docs/testing/validation.md): rows of
    /// TS 45.003 V19.0.0 Table 1, which lists k for each j. The code uses the
    /// formula in §4.1.4 instead.
    #[test]
    fn interleaving_matches_the_printed_table() {
        let rows = [
            (0, [0, 57, 114, 171]),
            (1, [228, 285, 342, 399]),
            (2, [64, 121, 178, 235]),
            (3, [292, 349, 406, 7]),
            (10, [320, 377, 434, 35]),
            (21, [412, 13, 70, 127]),
            (50, [232, 289, 346, 403]),
            (61, [324, 381, 438, 39]),
            (80, [280, 337, 394, 451]),
            (101, [236, 293, 350, 407]),
            (112, [392, 449, 50, 107]),
            (113, [164, 221, 278, 335]),
        ];
        for (j, row) in rows {
            for (burst, k) in row.into_iter().enumerate() {
                assert_eq!(interleaved_position(k), (burst, j), "k = {k}");
            }
        }
    }

    /// Vector GSM-FIRE-HAND-1 (docs/testing/validation.md).
    #[test]
    fn fire_code_remainders_match_hand_computation() {
        // D^40 mod g = g - D^40. D^43 = D^3 D^40 has degree 29, no reduction.
        let power = |n: usize| {
            let mut bits = vec![false; n + 1];
            bits[0] = true;
            remainder(&bits)
        };
        assert_eq!(power(39), 1 << 39);
        assert_eq!(power(40), 1 << 26 | 1 << 23 | 1 << 17 | 1 << 3 | 1);
        assert_eq!(power(43), 1 << 29 | 1 << 26 | 1 << 20 | 1 << 6 | 1 << 3);
        // D^17 + D^3 + 1 is a factor of g, and so is D^23 + 1. The second
        // factor times (D^17 + D^3 + 1) is g itself: remainder 0.
        let g: Vec<bool> = (0..=40).rev().map(|i| GENERATOR >> i & 1 == 1).collect();
        assert_eq!(remainder(&g), 0);
    }

    #[test]
    fn corrupted_blocks_are_rejected() {
        let reference = soft(FROM_OSMOCOM[1].1);
        let payload = decode(&reference).unwrap();
        // One lost burst is corrected: the others hold three quarters of the
        // bits.
        for lost in 0..BURSTS {
            let mut damaged = reference;
            damaged[lost] = [0.0; NORMAL_CODED_BITS];
            assert_eq!(decode(&damaged), Ok(payload));
        }
        // A burst of inverted bits is not, and is detected.
        for wrong in 0..BURSTS {
            let mut damaged = reference;
            damaged[wrong] = damaged[wrong].map(|e| -e);
            assert_eq!(decode(&damaged), Err(FireCodeError));
        }
        // Bursts in the wrong order.
        let mut damaged = reference;
        damaged.swap(1, 2);
        assert_eq!(decode(&damaged), Err(FireCodeError));
    }

    /// Valid code words of the convolutional code with one wrong bit in u:
    /// only the Fire code can notice them.
    #[test]
    fn the_fire_code_detects_every_wrong_bit() {
        let reference = soft(FROM_OSMOCOM[0].1);
        for place in 0..INFORMATION_BITS + PARITY_BITS {
            let mut damaged = reference;
            // Add the response of the encoder to a single 1.
            for (i, one) in [1, 1, 0, 1, 0, 0, 1, 1, 1, 1].into_iter().enumerate() {
                if one == 1 {
                    let (burst, j) = interleaved_position(2 * place + i);
                    damaged[burst][j] *= -1.0;
                }
            }
            assert_eq!(decode(&damaged), Err(FireCodeError), "u({place})");
        }
    }

    #[test]
    fn blocks_without_information_are_rejected() {
        for value in [0.0, 1.0, -1.0, f32::NAN, f32::INFINITY] {
            let block = [[value; NORMAL_CODED_BITS]; BURSTS];
            assert_eq!(decode(&block), Err(FireCodeError));
        }
    }
}
