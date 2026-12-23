//! Types of radio resource messages (TS 44.018 V19.0.0 §10.4).

use core::fmt;

macro_rules! message_types {
    ($($(#[$doc:meta])* $name:ident = $value:literal, $text:literal;)*) => {
        /// Type of a radio resource message.
        ///
        /// Names the System Information messages of TS 44.018 V19.0.0 table
        /// 10.4.1. All others, paging and assignments among them, are out of
        /// scope and stay a number.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum MessageType {
            $($(#[$doc])* $name,)*
            /// Not System Information, or unknown.
            Other(u8),
        }

        impl MessageType {
            /// The type for the value of the message type octet. Bit 8 is
            /// reserved; a value with it set is unknown.
            #[must_use]
            pub const fn from_octet(octet: u8) -> Self {
                match octet {
                    $($value => Self::$name,)*
                    other => Self::Other(other),
                }
            }
        }

        impl fmt::Display for MessageType {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match self {
                    $(Self::$name => f.pad(concat!("System Information ", $text)),)*
                    Self::Other(octet) => write!(f, "message type {octet:#04x}"),
                }
            }
        }
    };
}

// Table 10.4.1, PDF pages 346 and 347.
message_types! {
    /// System Information type 1.
    SystemInformation1 = 0b0001_1001, "1";
    /// System Information type 2.
    SystemInformation2 = 0b0001_1010, "2";
    /// System Information type 2bis.
    SystemInformation2bis = 0b0000_0010, "2bis";
    /// System Information type 2ter.
    SystemInformation2ter = 0b0000_0011, "2ter";
    /// System Information type 2quater.
    SystemInformation2quater = 0b0000_0111, "2quater";
    /// System Information type 2n.
    SystemInformation2n = 0b0100_0101, "2n";
    /// System Information type 3.
    SystemInformation3 = 0b0001_1011, "3";
    /// System Information type 4.
    SystemInformation4 = 0b0001_1100, "4";
    /// System Information type 5, not sent on the BCCH.
    SystemInformation5 = 0b0001_1101, "5";
    /// System Information type 5bis, not sent on the BCCH.
    SystemInformation5bis = 0b0000_0101, "5bis";
    /// System Information type 5ter, not sent on the BCCH.
    SystemInformation5ter = 0b0000_0110, "5ter";
    /// System Information type 6, not sent on the BCCH.
    SystemInformation6 = 0b0001_1110, "6";
    /// System Information type 7.
    SystemInformation7 = 0b0001_1111, "7";
    /// System Information type 8.
    SystemInformation8 = 0b0001_1000, "8";
    /// System Information type 9.
    SystemInformation9 = 0b0000_0100, "9";
    /// System Information type 13.
    SystemInformation13 = 0b0000_0000, "13";
    /// System Information type 13alt.
    SystemInformation13alt = 0b0100_0100, "13alt";
    /// System Information type 14.
    SystemInformation14 = 0b0000_0001, "14";
    /// System Information type 15.
    SystemInformation15 = 0b0100_0011, "15";
    /// System Information type 16.
    SystemInformation16 = 0b0011_1101, "16";
    /// System Information type 17.
    SystemInformation17 = 0b0011_1110, "17";
    /// System Information type 18.
    SystemInformation18 = 0b0100_0000, "18";
    /// System Information type 19.
    SystemInformation19 = 0b0100_0001, "19";
    /// System Information type 20.
    SystemInformation20 = 0b0100_0010, "20";
    /// System Information type 21.
    SystemInformation21 = 0b0100_0110, "21";
    /// System Information type 22.
    SystemInformation22 = 0b0100_0111, "22";
    /// System Information type 23.
    SystemInformation23 = 0b0100_1111, "23";
}

#[cfg(test)]
mod tests {
    use super::MessageType;

    /// The types that Wireshark 4.0 does not know, from TS 44.018 V19.0.0 table
    /// 10.4.1 (PDF page 347). The others are in GSM-SI-WS-1
    /// (docs/testing/validation.md).
    #[test]
    fn newer_types_have_the_values_of_the_table() {
        for (octet, name) in [
            (0x01, "14"),
            (0x43, "15"),
            (0x44, "13alt"),
            (0x45, "2n"),
            (0x47, "22"),
            (0x4F, "23"),
        ] {
            let text = MessageType::from_octet(octet).to_string();
            assert_eq!(text, format!("System Information {name}"));
        }
    }

    #[test]
    fn a_set_extension_bit_is_not_ignored() {
        assert_eq!(MessageType::from_octet(0x9B), MessageType::Other(0x9B));
    }
}
