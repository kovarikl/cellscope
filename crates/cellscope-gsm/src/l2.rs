//! Data link layer frames of the broadcast channel (TS 44.006 V19.0.0).
//!
//! A BCCH block is one frame of format Bbis. It has no address, control or
//! length field: all 23 octets (N201, §8.8.3) are the information field (§5.1
//! figure 1, §5.2). The first of them is the L2 pseudo length, which TS 44.018
//! V19.0.0 §10.5.2.19 defines as part of the layer 3 message. It is separated
//! here so that the message starts with its protocol discriminator, as on other
//! channels.

use core::fmt;

use crate::coding::bcch::OCTETS;

/// A Bbis frame, split behind the L2 pseudo length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BbisFrame<'a> {
    /// Number of octets of `message` in front of the rest octets, 0 to 63 as
    /// received.
    ///
    /// It tells nothing that the message type does not: a receiver "should
    /// ignore the contents" of this field in System Information on the BCCH
    /// (TS 44.018 V19.0.0 §10.5.2.19). So its value is not checked.
    pub pseudo_length: u8,
    /// The layer 3 message, rest octets included.
    pub message: &'a [u8],
}

/// The octets are not a Bbis frame with an L2 pseudo length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BbisFrameError {
    /// The frame has this many octets instead of 23.
    Length(usize),
    /// Bits 2 and 1 of the first octet, given here, are not 01.
    PseudoLength(u8),
}

impl fmt::Display for BbisFrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length(octets) => write!(f, "the frame has {octets} octets instead of {OCTETS}"),
            Self::PseudoLength(octet) => {
                write!(f, "the first octet, {octet:#04x}, is no L2 pseudo length")
            }
        }
    }
}

impl core::error::Error for BbisFrameError {}

impl<'a> BbisFrame<'a> {
    /// Splits a decoded block ([`crate::bcch::Block::octets`]). Bit 8 is the
    /// most significant bit of each octet.
    ///
    /// # Errors
    ///
    /// If the block does not have 23 octets or does not start with an L2 pseudo
    /// length: bits 8 to 3 the value, bits 2 and 1 "01" (TS 44.018 V19.0.0
    /// figure 10.5.2.19.1).
    pub const fn parse(block: &'a [u8]) -> Result<Self, BbisFrameError> {
        match block {
            [first, message @ ..] if block.len() == OCTETS => {
                if *first & 0b11 != 0b01 {
                    return Err(BbisFrameError::PseudoLength(*first));
                }
                Ok(Self {
                    pseudo_length: *first >> 2,
                    message,
                })
            }
            _ => Err(BbisFrameError::Length(block.len())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pseudo_length_is_split_off() {
        // System Information 3 has a pseudo length of 18 (TS 44.018 §9.1.35):
        // 010010 01.
        let mut block = [0x2b; 23];
        block[0] = 0b0100_1001;
        block[1] = 0x06;
        let frame = BbisFrame::parse(&block).unwrap();
        assert_eq!(frame.pseudo_length, 18);
        assert_eq!((frame.message.len(), frame.message[0]), (22, 0x06));
    }

    #[test]
    fn other_octets_are_errors() {
        for len in (0..64).filter(|&len| len != 23) {
            let block = vec![0x49; len];
            assert_eq!(BbisFrame::parse(&block), Err(BbisFrameError::Length(len)));
        }
        for first in 0..=u8::MAX {
            let mut block = [0; 23];
            block[0] = first;
            assert_eq!(BbisFrame::parse(&block).is_ok(), first % 4 == 1);
        }
    }
}
