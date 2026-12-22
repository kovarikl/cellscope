//! Synchronisation channel information (TS 44.018 V19.0.0 §9.1.30a).

use core::fmt;

use crate::frame::FrameNumber;

/// Base station identity code: 6 bits (TS 45.002 V19.0.0 §3.3.2.2.1).
///
/// It tells neighbouring cells on the same frequency apart. It does not
/// identify a cell by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Bsic(u8);

impl Bsic {
    /// Creates a BSIC; `None` if it is above 63.
    #[must_use]
    pub const fn new(value: u8) -> Option<Self> {
        if value < 64 { Some(Self(value)) } else { None }
    }

    /// The code as a number from 0 to 63, 8 NCC + BCC.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }

    /// PLMN colour code, 0 to 7.
    #[must_use]
    pub const fn ncc(self) -> u8 {
        self.0 >> 3
    }

    /// Base station colour code, 0 to 7. Also the training sequence code of
    /// the BCCH (TS 45.002 V19.0.0 §5.2.3).
    #[must_use]
    pub const fn bcc(self) -> u8 {
        self.0 & 7
    }
}

impl fmt::Display for Bsic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The message on the synchronisation channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchInformation {
    /// Base station identity code.
    pub bsic: Bsic,
    /// Number of the TDMA frame that carried the message.
    pub frame_number: FrameNumber,
}

/// A field of the message has a value that TS 45.002 V19.0.0 §3.3.2.2.1 does
/// not allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchInformationError {
    /// T2 is above 25.
    T2(u8),
    /// T3' is above 4.
    T3Prime(u8),
}

impl fmt::Display for SchInformationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::T2(value) => write!(f, "T2 is {value}, the maximum is 25"),
            Self::T3Prime(value) => write!(f, "T3' is {value}, the maximum is 4"),
        }
    }
}

impl core::error::Error for SchInformationError {}

impl SchInformation {
    /// Parses the information bits of a synchronisation block, d(k) of
    /// TS 45.003 V19.0.0 §4.7 in bit k. Bits above 24 are ignored.
    ///
    /// Layout (Figure 9.1.30a.1; bit 8 is the most significant of an octet):
    ///
    /// | Octet | 8 | 7 | 6 | 5 | 4 | 3 | 2 | 1 |
    /// |---|---|---|---|---|---|---|---|---|
    /// | 1 | BSIC | | | | | | T1 (high) | |
    /// | 2 | T1 (middle) | | | | | | | |
    /// | 3 | T1 (low) | T2 | | | | | T3' (high) | |
    /// | 4 | | | | | | | | T3' (low) |
    ///
    /// Bit 1 of each octet comes first: d(0) is bit 1 of octet 1, d(24) is
    /// bit 1 of octet 4. TS 44.018 refers to TS 44.004 for this order, which
    /// is not in our register, so it is **UNVERIFIED** in the text. Real
    /// networks confirm it: see GSM-RR-001 in `docs/standards/traceability.md`.
    ///
    /// # Errors
    ///
    /// If T2 or T3' is out of range.
    pub const fn parse(information: u32) -> Result<Self, SchInformationError> {
        let [octet1, octet2, octet3, octet4] = information.to_le_bytes();
        let t1 = (octet1 as u32 & 0b11) << 9 | (octet2 as u32) << 1 | octet3 as u32 >> 7;
        let t2 = octet3 >> 2 & 0b1_1111;
        let t3_prime = (octet3 & 0b11) << 1 | octet4 & 1;
        if t2 > 25 {
            return Err(SchInformationError::T2(t2));
        }
        if t3_prime > 4 {
            return Err(SchInformationError::T3Prime(t3_prime));
        }
        // TS 45.010 V19.0.0 §4 i): T3 = 10 T3' + 1 and
        // FN = 51 ((T3 - T2) mod 26) + T3 + 51 x 26 x T1.
        let t3 = 10 * t3_prime as u32 + 1;
        let number = 51 * ((t3 + 26 - t2 as u32) % 26) + t3 + 51 * 26 * t1;
        // At most 51 x 25 + 41 + 51 x 26 x 2047, below the maximum.
        match (Bsic::new(octet1 >> 2), FrameNumber::new(number)) {
            (Some(bsic), Some(frame_number)) => Ok(Self { bsic, frame_number }),
            _ => Err(SchInformationError::T2(t2)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_taken_from_the_figure() {
        // By hand from Figure 9.1.30a.1 (GSM-SCH-HAND-2): BSIC 101 011,
        // T1 = 10 01100110 1 (1229), T2 = 01101 (13), T3' = 01 1 (3).
        let octets = [0b1010_1110, 0b0110_0110, 0b1011_0101, 0b0000_0001];
        let message = SchInformation::parse(u32::from_le_bytes(octets)).unwrap();
        assert_eq!((message.bsic.ncc(), message.bsic.bcc()), (5, 3));
        let frame = message.frame_number;
        // T3 = 10 * 3 + 1.
        assert_eq!((frame.t1(), frame.t2(), frame.t3()), (1229, 13, 31));
        // 51 * ((31 - 13) mod 26) + 31 + 1326 * 1229
        assert_eq!(frame.get(), 1_630_603);
    }

    #[test]
    fn all_valid_frame_numbers_are_consistent() {
        // T1, T2 and T3 of the result must be those put in.
        for t2 in 0..26_u32 {
            for t3_prime in 0..5_u32 {
                let octet3 = t2 << 2 | t3_prime >> 1;
                let information = octet3 << 16 | (t3_prime & 1) << 24;
                let frame = SchInformation::parse(information).unwrap().frame_number;
                let fields = (frame.t1(), frame.t2(), frame.t3());
                assert_eq!(fields, (0, t2, 10 * t3_prime + 1));
            }
        }
    }

    #[test]
    fn impossible_fields_are_errors() {
        let t2_26 = 26 << 18;
        let t3_prime_5 = 0b10 << 16 | 1 << 24;
        let parse = SchInformation::parse;
        assert_eq!(parse(t2_26), Err(SchInformationError::T2(26)));
        assert_eq!(parse(t3_prime_5), Err(SchInformationError::T3Prime(5)));
        // Bits beyond the message do not matter.
        assert_eq!(parse(0xFE00_0000), parse(0));
        assert!(parse(u32::MAX).is_err());
    }
}
