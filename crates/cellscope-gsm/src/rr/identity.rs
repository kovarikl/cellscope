//! Identity of a cell: country, network, location area and cell
//! (TS 24.008 V19.5.0 §10.5.1.1 and §10.5.1.3).

use core::fmt;

/// Mobile country code: three decimal digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Mcc(u16);

impl Mcc {
    /// The code as a number from 0 to 999.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

impl fmt::Display for Mcc {
    /// Always three digits.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:03}", self.0)
    }
}

/// Mobile network code: two or three decimal digits.
///
/// "01" and "001" are different codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Mnc {
    value: u16,
    digits: u8,
}

impl Mnc {
    /// The code as a number. Does not tell "01" from "001".
    #[must_use]
    pub const fn get(self) -> u16 {
        self.value
    }

    /// Number of digits, 2 or 3.
    #[must_use]
    pub const fn digits(self) -> u8 {
        self.digits
    }
}

impl fmt::Display for Mnc {
    /// Two or three digits, as broadcast.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:0width$}",
            self.value,
            width = usize::from(self.digits)
        )
    }
}

/// As text, because leading zeros count.
#[cfg(feature = "serde")]
mod as_text {
    use serde::{Serialize, Serializer};

    impl Serialize for super::Mcc {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_str(self)
        }
    }

    impl Serialize for super::Mnc {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_str(self)
        }
    }
}

/// Location area identification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct LocationArea {
    /// Mobile country code.
    pub mcc: Mcc,
    /// Mobile network code.
    pub mnc: Mnc,
    /// Location area code. The values 0 and 0xFFFE mark a deleted location area
    /// in a mobile station; as a broadcast value they are passed on unchanged.
    pub lac: u16,
}

/// A digit of the country or network code is not decimal. TS 24.008 V19.5.0
/// table 10.5.3 has a location area with such a code treated as deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationAreaError {
    /// The country code contains a digit above 9.
    CountryCode,
    /// Digit 1 or 2 of the network code is above 9, or digit 3 is neither
    /// decimal nor the mark for a code of two digits.
    NetworkCode,
}

impl fmt::Display for LocationAreaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::CountryCode => "the country code is not decimal",
            Self::NetworkCode => "the network code is not decimal",
        })
    }
}

impl core::error::Error for LocationAreaError {}

impl LocationArea {
    /// Parses the value of the information element, octets 2 to 6 of
    /// TS 24.008 V19.5.0 figure 10.5.3 (bit 8 is the most significant):
    ///
    /// | Bits 8 to 5 | Bits 4 to 1 |
    /// |---|---|
    /// | MCC digit 2 | MCC digit 1 |
    /// | MNC digit 3, or 1111 | MCC digit 3 |
    /// | MNC digit 2 | MNC digit 1 |
    /// | LAC, two octets | |
    ///
    /// # Errors
    ///
    /// If a digit is not decimal.
    pub fn parse(octets: [u8; 5]) -> Result<Self, LocationAreaError> {
        let [first, second, third, lac @ ..] = octets;
        let mcc = decimal(&[first & 0xF, first >> 4, second & 0xF]);
        let mnc = [third & 0xF, third >> 4, second >> 4];
        let (mnc, digits) = match mnc {
            [one, two, 0xF] => (decimal(&[one, two]), 2),
            three => (decimal(&three), 3),
        };
        Ok(Self {
            mcc: Mcc(mcc.ok_or(LocationAreaError::CountryCode)?),
            mnc: Mnc {
                value: mnc.ok_or(LocationAreaError::NetworkCode)?,
                digits,
            },
            lac: u16::from_be_bytes(lac),
        })
    }
}

/// The number with these digits, `None` if one is above 9.
fn decimal(digits: &[u8]) -> Option<u16> {
    digits.iter().try_fold(0, |number, &digit| {
        (digit <= 9).then(|| 10 * number + u16::from(digit))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(area: LocationArea) -> (String, String) {
        (area.mcc.to_string(), area.mnc.to_string())
    }

    /// By hand from figure 10.5.3 (GSM-LAI-HAND-1). 001 is the country code of
    /// test networks; 123 stands for no country.
    #[test]
    fn digits_are_taken_from_the_figure() {
        // MCC 001, MNC 01: 0|0, F|1, 1|0.
        let two = LocationArea::parse([0x00, 0xF1, 0x10, 0x12, 0x34]).unwrap();
        assert_eq!(codes(two), ("001".into(), "01".into()));
        assert_eq!((two.mnc.get(), two.mnc.digits(), two.lac), (1, 2, 0x1234));
        // MCC 001, MNC 001: 0|0, 1|1, 0|0. Not the same network.
        let three = LocationArea::parse([0x00, 0x11, 0x00, 0x12, 0x34]).unwrap();
        assert_eq!(codes(three), ("001".into(), "001".into()));
        assert_ne!(two.mnc, three.mnc);
        // MCC 123, MNC 456: 2|1, 6|3, 5|4. Every digit differs.
        let all = LocationArea::parse([0x21, 0x63, 0x54, 0xFF, 0xFE]).unwrap();
        assert_eq!(codes(all), ("123".into(), "456".into()));
        assert_eq!((all.mcc.get(), all.lac), (123, 0xFFFE));
    }

    #[test]
    fn digits_above_nine_are_errors() {
        use LocationAreaError::{CountryCode, NetworkCode};
        for digit in 0xA..=0xF_u8 {
            let high = digit << 4;
            let parse = |a, b, c| LocationArea::parse([a, b, c, 0, 1]).map(|l| l.mnc.digits());
            assert_eq!(parse(digit, 0, 0), Err(CountryCode));
            assert_eq!(parse(high, 0, 0), Err(CountryCode));
            assert_eq!(parse(0, digit, 0), Err(CountryCode));
            assert_eq!(parse(0, 0, digit), Err(NetworkCode));
            assert_eq!(parse(0, 0, high), Err(NetworkCode));
            let third = if digit == 0xF {
                Ok(2)
            } else {
                Err(NetworkCode)
            };
            assert_eq!(parse(0, high, 0), third);
        }
    }
}
