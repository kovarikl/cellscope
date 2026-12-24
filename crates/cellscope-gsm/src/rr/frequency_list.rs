//! Lists of radio channels in 16 octets (TS 44.018 V19.0.0 §10.5.2.1b,
//! §10.5.2.13, §10.5.2.22 and §10.5.2.22a).
//!
//! Three information elements share this coding: Cell Channel Description,
//! Neighbour Cell Description and Neighbour Cell Description 2. They differ in
//! bits 5 to 7 of the first octet only.
//!
//! The figures number the bits from 128, bit 8 of the first octet, to 1, bit 1
//! of the last. In a big-endian `u128`, bit N of the figures is bit N - 1.

use core::fmt;

use crate::band::Arfcn;

/// Coding of a frequency list (table 10.5.2.1b.1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum FrequencyListFormat {
    /// One bit for each of ARFCN 1 to 124.
    BitMap0,
    /// Up to 16 channels, and ARFCN 0, anywhere.
    Range1024,
    /// Up to 18 channels within 512.
    Range512,
    /// Up to 22 channels within 256.
    Range256,
    /// Up to 29 channels within 128.
    Range128,
    /// One bit for each of the 111 channels after the first.
    VariableBitMap,
}

/// A decoded list of radio channels.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct FrequencyList {
    format: FrequencyListFormat,
    arfcns: Vec<Arfcn>,
}

/// The octets are not a frequency list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrequencyListError {
    /// The format identifier starts with these reserved bits, 01 or 11.
    ReservedFormat(u8),
    /// W(k) for this k is not null although an earlier one is.
    ValueAfterNull(u32),
}

impl fmt::Display for FrequencyListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReservedFormat(bits) => {
                write!(f, "frequency list format {bits:02b} is reserved")
            }
            Self::ValueAfterNull(k) => {
                write!(f, "frequency list value W({k}) follows a null value")
            }
        }
    }
}

impl core::error::Error for FrequencyListError {}

/// Which bits of the first octet identify the format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FormatBits {
    /// Bits 128, 127 and 124 to 122 (table 10.5.2.1b.1.1).
    WithBit127,
    /// Without bit 127, which has another meaning in Neighbour Cell
    /// Description 2 (table 10.5.2.22a.1).
    WithoutBit127,
}

impl FrequencyList {
    /// How the list was coded.
    #[must_use]
    pub const fn format(&self) -> FrequencyListFormat {
        self.format
    }

    /// The channels, in ascending order, each once.
    ///
    /// Any ARFCN from 0 to 1023 can occur, also outside the bands Cellscope
    /// knows. Which band 512 to 810 belong to is not part of the list.
    #[must_use]
    pub fn arfcns(&self) -> &[Arfcn] {
        &self.arfcns
    }

    pub(super) fn parse(
        octets: [u8; 16],
        format_bits: FormatBits,
    ) -> Result<Self, FrequencyListError> {
        use FrequencyListFormat::{
            BitMap0, Range128, Range256, Range512, Range1024, VariableBitMap,
        };
        let [first, ..] = octets;
        let bits = u128::from_be_bytes(octets);
        if format_bits == FormatBits::WithBit127 && first & 0x40 != 0 {
            return Err(FrequencyListError::ReservedFormat(first >> 6));
        }
        // Bits 128 and 124 to 122.
        let format = match (first >> 7, first >> 1 & 0b111) {
            (0, _) => BitMap0,
            (_, 0b000..=0b011) => Range1024,
            (_, 0b100) => Range512,
            (_, 0b101) => Range256,
            (_, 0b110) => Range128,
            _ => VariableBitMap,
        };
        let mut channels = match format {
            // Bit N is ARFCN N, 1 to 124.
            BitMap0 => (1..=124).filter(|&n| field(bits, n, 1) == 1).collect(),
            Range1024 => {
                let mut channels = range(bits, 122, 10)?;
                // F0, bit 123.
                if field(bits, 123, 1) == 1 {
                    channels.push(0);
                }
                channels
            }
            Range512 => with_origin(bits, range(bits, 111, 9)?),
            Range256 => with_origin(bits, range(bits, 111, 8)?),
            Range128 => with_origin(bits, range(bits, 111, 7)?),
            // RRFCN 1 is bit 111, RRFCN 111 is bit 1.
            VariableBitMap => {
                let present = (1..=111).filter(|&n| field(bits, 112 - n, 1) == 1);
                with_origin(bits, present.collect())
            }
        };
        channels.sort_unstable();
        // A correct list has no channel twice.
        channels.dedup();
        let arfcn = |n: u32| u16::try_from(n).ok().and_then(Arfcn::new);
        Ok(Self {
            format,
            // All are below 1024.
            arfcns: channels.into_iter().filter_map(arfcn).collect(),
        })
    }
}

/// The field of `width` bits, at most 32, whose most significant bit has number
/// `top` in the figures.
fn field(bits: u128, top: u32, width: u32) -> u32 {
    let field = bits >> (top - width) & ((1 << width) - 1);
    // Masked to the width.
    #[allow(clippy::cast_possible_truncation)]
    let field = field as u32;
    field
}

/// ORIG-ARFCN (bits 121 to 112), and the channels at these distances from it,
/// modulo 1024.
fn with_origin(bits: u128, distances: Vec<u32>) -> Vec<u32> {
    let origin = field(bits, 121, 10);
    let others = distances.into_iter().map(|n| (origin + n) % 1024);
    core::iter::once(origin).chain(others).collect()
}

/// Decodes the values W(1), W(2), ... that start at bit `top` and fill the
/// element. W(1) has `width` bits; W(2^k) to W(2^(k+1) - 1) have k bits less
/// (figures 10.5.2.13.3.1 to 10.5.2.13.6.1).
///
/// Returns F(1), F(2), ... before the origin is added.
fn range(bits: u128, mut top: u32, width: u32) -> Result<Vec<u32>, FrequencyListError> {
    let mut values = Vec::new();
    let mut ended = false;
    for k in 1_u32.. {
        let bits_of_k = width - k.ilog2();
        if bits_of_k > top {
            break;
        }
        let value = field(bits, top, bits_of_k);
        top -= bits_of_k;
        match (value, ended) {
            (0, _) => ended = true,
            (_, true) => return Err(FrequencyListError::ValueAfterNull(k)),
            (_, false) => values.push(value),
        }
    }
    Ok((1..=values.len())
        .map(|k| node(&values, k, width))
        .collect())
}

/// F(k) from the values W(1), W(2), ..., all of them non-null: the program in
/// tables 10.5.2.13.3.1 to 10.5.2.13.6.1.
///
/// The values form a binary tree. Each is relative to its parent, in half the
/// range of the parent; the way up to the root gives the absolute value.
fn node(values: &[u32], k: usize, width: u32) -> u32 {
    let value = |index: usize| values.get(index - 1).copied().unwrap_or_default();
    let mut index = k;
    let mut n = value(index);
    while index > 1 {
        // J of the program: the greatest power of two up to the index.
        let level = index.ilog2();
        let power = 1 << level;
        // 1024 / J in the 1024 range format, 512 / J in the next, and so on.
        let half = 1 << (width - level);
        let modulus = 2 * half - 1;
        let offset = if 2 * index < 3 * power {
            index -= power / 2;
            half
        } else {
            index -= power;
            2 * half
        };
        // Both values are at least 1, so this does not fall below 0.
        n = (n + value(index) + offset - 2) % modulus + 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(octets: [u8; 16]) -> Result<Vec<u16>, FrequencyListError> {
        let list = FrequencyList::parse(octets, FormatBits::WithBit127)?;
        Ok(list.arfcns().iter().map(|a| a.get()).collect())
    }

    /// The octets with these fields, given as value and width, from bit 128 on.
    fn pack(fields: &[(u128, u32)]) -> [u8; 16] {
        assert_eq!(fields.iter().map(|f| f.1).sum::<u32>(), 128);
        let bits = fields
            .iter()
            .fold(0, |bits, (value, width)| bits << width | value);
        bits.to_be_bytes()
    }

    /// Vector set GSM-RANGE-J6 (docs/testing/validation.md): the example in
    /// TS 44.018 V19.0.0 §J.6. Values, widths and channels are printed there.
    #[test]
    fn the_example_of_the_specification() {
        // Format 10, two spare bits, format 0, F0 = 0; W(1) to W(16).
        let octets = pack(&[
            (0b10_0000, 6),
            (122, 10),
            (2, 9),
            (69, 9),
            (204, 8),
            (75, 8),
            (66, 8),
            (60, 8),
            (70, 7),
            (83, 7),
            (3, 7),
            (24, 7),
            (67, 7),
            (54, 7),
            (64, 7),
            (70, 7),
            (9, 6),
        ]);
        let expected = [
            13, 71, 122, 191, 251, 321, 402, 476, 521, 575, 635, 701, 765, 831, 906, 981,
        ];
        assert_eq!(parse(octets), Ok(expected.to_vec()));
        // With F0, ARFCN 0 as well.
        let mut with_zero = octets;
        with_zero[0] |= 0b100;
        assert_eq!(parse(with_zero).unwrap()[..3], [0, 13, 71]);
    }

    /// The last formulas printed in tables 10.5.2.13.4.1 to 10.5.2.13.6.1, with
    /// all W(k) = 1 and ORIG-ARFCN = 1000, evaluated by hand.
    #[test]
    fn all_values_of_the_shorter_ranges_are_used() {
        // Each step to a left child subtracts half of the range (F2 of range
        // 512: (1 - 256 + 1) smod 511 = 257); a step to the right adds 1.
        let ones = |format: u128, first: u32, count: u32| {
            let mut fields = vec![(format, 7), (1000, 10)];
            fields.extend((1..=count).map(|k: u32| (1, first - k.ilog2())));
            let used: u32 = fields.iter().map(|f| f.1).sum();
            if used < 128 {
                fields.push((0, 128 - used));
            }
            parse(pack(&fields)).unwrap()
        };
        for (format, first, count) in [
            (0b100_0100, 9, 17),
            (0b100_0101, 8, 21),
            (0b100_0110, 7, 28),
        ] {
            let channels = ones(format, first, count);
            assert_eq!(channels.len(), usize::try_from(count).unwrap() + 1);
            // The origin, F(1) = origin + 1, F(3) = origin + 2, F(7), F(15), and
            // F(2) = origin + 1 + half of the range, modulo 1024.
            for distance in [0, 1, 2, 3, 4, 1 + (1 << (first - 1))] {
                let arfcn = (1000 + distance) % 1024;
                assert!(channels.contains(&arfcn), "{first}: {arfcn}");
            }
        }
    }

    #[test]
    fn bit_maps_cover_their_ends() {
        // Bit 124 is ARFCN 124, bit 1 is ARFCN 1. Bits 126 and 125 are spare.
        let bits = (0b11 << 124 | 1 << 123 | 1_u128).to_be_bytes();
        assert_eq!(parse(bits), Ok(vec![1, 124]));
        assert_eq!(parse([0; 16]), Ok(vec![]));
        // ORIG-ARFCN 1020; RRFCN 1 and 111 are bits 111 and 1.
        let bits = pack(&[(0b100_0111, 7), (1020, 10), (1, 1), (0, 109), (1, 1)]);
        assert_eq!(parse(bits), Ok(vec![107, 1020, 1021]));
    }

    #[test]
    fn reserved_formats_are_errors() {
        for (first, bits) in [(0x40, 0b01), (0xC0, 0b11)] {
            let mut octets = [0; 16];
            octets[0] = first;
            let error = FrequencyListError::ReservedFormat(bits);
            assert_eq!(parse(octets), Err(error));
            // In Neighbour Cell Description 2 the bit means something else.
            assert!(FrequencyList::parse(octets, FormatBits::WithoutBit127).is_ok());
        }
    }

    #[test]
    fn values_after_a_null_value_are_errors() {
        // Range 1024: W(1) = 0, W(2) = 1; and W(1) = 1, W(2) = 0, W(16) = 1.
        let early = pack(&[(0b10_0000, 6), (0, 10), (1, 9), (0, 103)]);
        assert_eq!(parse(early), Err(FrequencyListError::ValueAfterNull(2)));
        let late = pack(&[(0b10_0000, 6), (1, 10), (0, 106), (1, 6)]);
        assert_eq!(parse(late), Err(FrequencyListError::ValueAfterNull(16)));
        // No value at all: only the origin. Range 512.
        let none = pack(&[(0b100_0100, 7), (512, 10), (0, 111)]);
        assert_eq!(parse(none), Ok(vec![512]));
    }
}
