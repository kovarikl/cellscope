//! The internal sample type and conversions from and to wire formats.
//!
//! # Convention for `cu8`
//!
//! An unsigned 8-bit component `b` maps to `(b - 127.5) / 127.5`, so `0` is
//! exactly -1.0 and `255` exactly +1.0.
//!
//! 127.5 is the midpoint of the code range 0..=255. It is the only offset for
//! which the mapping is symmetric (`255 - b` maps to the negated value) and
//! full scale is ±1.0 on both sides. The alternative, 128, treats the codes as
//! offset binary; it differs by a constant half step (1/255 of full scale,
//! about -48 dBFS), i.e. only by a small DC term. `SigMF` Python uses 128, so
//! its floats differ from ours by that constant. A real receiver has a DC
//! offset of its own, which is a property of the device and is not corrected
//! here.
//!
//! The mapping is exactly invertible: [`to_cu8`] returns the original byte for
//! every converted value, so recording a `cu8` source as `cu8` is lossless.

use num_complex::Complex;

/// One complex baseband sample: I is the real part, Q the imaginary part.
/// Full scale is ±1.0 per component.
pub type Sample = Complex<f32>;

/// Zero level and full-scale span of unsigned 8-bit components.
const CU8_ZERO: f32 = 127.5;

/// Converts one interleaved unsigned 8-bit (I, Q) pair.
#[must_use]
pub fn from_cu8(iq: [u8; 2]) -> Sample {
    let [i, q] = iq.map(|b| (f32::from(b) - CU8_ZERO) / CU8_ZERO);
    Sample::new(i, q)
}

/// Converts a sample to an unsigned 8-bit (I, Q) pair, rounding to the
/// nearest code and saturating outside ±1.0. NaN becomes code 0.
#[must_use]
pub fn to_cu8(sample: Sample) -> [u8; 2] {
    // The clamp keeps the value inside 0..=255, so the cast cannot truncate.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    [sample.re, sample.im].map(|x| (x * CU8_ZERO + CU8_ZERO).round().clamp(0.0, 255.0) as u8)
}

/// Decodes interleaved `cu8` bytes into `out` and returns the number of
/// samples written: the smaller of `out.len()` and the whole (I, Q) pairs in
/// `bytes`. A trailing odd byte is ignored.
pub fn decode_cu8(bytes: &[u8], out: &mut [Sample]) -> usize {
    let (pairs, _) = bytes.as_chunks::<2>();
    for (sample, pair) in out.iter_mut().zip(pairs) {
        *sample = from_cu8(*pair);
    }
    pairs.len().min(out.len())
}

/// Decodes interleaved little-endian `f32` bytes (`SigMF` `cf32_le`) into
/// `out`. Counting works as in [`decode_cu8`]; values are not range checked.
pub fn decode_cf32_le(bytes: &[u8], out: &mut [Sample]) -> usize {
    let (chunks, _) = bytes.as_chunks::<8>();
    for (sample, &[a, b, c, d, e, f, g, h]) in out.iter_mut().zip(chunks) {
        *sample = Sample::new(
            f32::from_le_bytes([a, b, c, d]),
            f32::from_le_bytes([e, f, g, h]),
        );
    }
    chunks.len().min(out.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vector set SDR-CU8-1 (docs/testing/validation.md), computed by hand:
    /// (b - 127.5) / 127.5 = (2b - 255) / 255.
    const CU8_VECTORS: [(u8, f64); 8] = [
        (0, -1.0),
        (255, 1.0),
        (127, -0.003_921_568_627), // -1/255
        (128, 0.003_921_568_627),  // 1/255
        (63, -0.505_882_352_941),  // -129/255
        (192, 0.505_882_352_941),  // 129/255
        (1, -0.992_156_862_745),   // -253/255
        (170, 0.333_333_333_333),  // 85/255
    ];

    #[test]
    fn cu8_matches_hand_computed_values() {
        // Tolerance: one f32 rounding step at 1.0 (2^-24 = 6e-8).
        for (byte, expected) in CU8_VECTORS {
            let s = from_cu8([byte, 255 - byte]);
            assert!((f64::from(s.re) - expected).abs() < 6e-8, "I of {byte}");
            // The mapping is symmetric, so Q must be the negated value.
            assert!((f64::from(s.im) + expected).abs() < 6e-8, "Q of {byte}");
        }
    }

    #[test]
    fn every_cu8_code_survives_the_round_trip() {
        for b in 0..=255_u8 {
            assert_eq!(to_cu8(from_cu8([b, 255 - b])), [b, 255 - b]);
        }
    }

    #[test]
    fn encoding_saturates() {
        assert_eq!(to_cu8(Sample::new(1.5, -7.0)), [255, 0]);
        assert_eq!(to_cu8(Sample::new(f32::INFINITY, f32::NAN)), [255, 0]);
    }

    #[test]
    fn decoding_stops_at_the_shorter_side() {
        let mut out = [Sample::default(); 3];
        assert_eq!(decode_cu8(&[255, 0, 255], &mut out), 1);
        assert_eq!(
            out,
            [Sample::new(1.0, -1.0), Sample::default(), Sample::default()]
        );
        assert_eq!(decode_cu8(&[0; 10], &mut out), 3);
        assert_eq!(decode_cu8(&[], &mut out), 0);
    }

    #[test]
    fn cf32_matches_ieee_754_encodings() {
        // 1.0 = 0x3F800000, -2.5 = 0xC0200000, stored little-endian.
        let bytes = [0, 0, 0x80, 0x3F, 0, 0, 0x20, 0xC0, 0xAA];
        let mut out = [Sample::default(); 2];
        assert_eq!(decode_cf32_le(&bytes, &mut out), 1);
        assert_eq!(out[0], Sample::new(1.0, -2.5));
    }
}
