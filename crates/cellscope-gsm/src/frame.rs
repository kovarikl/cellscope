//! TDMA frame numbers.

use core::fmt;

/// Number of a TDMA frame, 0 to 2 715 647 (TS 45.002 V19.0.0 §4.3.3). Frame
/// numbers are cyclic with the hyperframe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrameNumber(u32);

impl FrameNumber {
    /// Frames in a hyperframe, 26 x 51 x 2048 (TS 45.002 V19.0.0 §4.3.3).
    pub const COUNT: u32 = 26 * 51 * 2048;

    /// Creates a frame number; `None` if it is not below [`Self::COUNT`].
    #[must_use]
    pub const fn new(number: u32) -> Option<Self> {
        if number < Self::COUNT {
            Some(Self(number))
        } else {
            None
        }
    }

    /// The number, 0 to 2 715 647.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// The frame `frames` later (or earlier), across the end of the
    /// hyperframe if necessary.
    #[must_use]
    pub const fn offset(self, frames: i64) -> Self {
        // The sum fits, because the remainder is below 2^22; the result is in
        // 0..COUNT, so the casts are exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            let count = Self::COUNT as i64;
            Self((self.0 as i64 + frames % count).rem_euclid(count) as u32)
        }
    }

    /// T1, the superframe: FN div (26 x 51) (TS 45.002 V19.0.0 §3.3.2.2.1).
    #[must_use]
    pub const fn t1(self) -> u32 {
        self.0 / (26 * 51)
    }

    /// T2, the position in the 26-multiframe: FN mod 26.
    #[must_use]
    pub const fn t2(self) -> u32 {
        self.0 % 26
    }

    /// T3, the position in the 51-multiframe: FN mod 51.
    #[must_use]
    pub const fn t3(self) -> u32 {
        self.0 % 51
    }
}

impl fmt::Display for FrameNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_and_wrap_around() {
        // FN_MAX as printed in TS 45.002 §4.3.3.
        let last = FrameNumber::new(2_715_647).unwrap();
        assert_eq!(FrameNumber::new(2_715_648), None);
        let zero = FrameNumber::new(0).unwrap();
        assert_eq!(last.offset(1), zero);
        assert_eq!(zero.offset(-1), last);
        assert_eq!(zero.offset(i64::MIN).offset(i64::MAX).offset(1), zero);
        // Last frame of the last superframe.
        assert_eq!((last.t1(), last.t2(), last.t3()), (2047, 25, 50));
    }
}
