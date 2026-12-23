//! Reception of the broadcast control channel (BCCH) of a cell.
//!
//! The BCCH occupies timeslot 0 in frames 2 to 5 of each 51-multiframe ("BCCH
//! Norm", TS 45.002 V19.0.0 clause 7 Table 3). Only these frames are looked
//! at. The frames after them, "BCCH Ext" included, can carry paging and access
//! grant messages, which are out of scope.

use cellscope_dsp::Sample;

use crate::coding::bcch::{FireCodeError, OCTETS, decode};
use crate::frame::FrameNumber;
use crate::phy::normal;
use crate::sync::{FRAME_SAMPLES, Synchronization};

/// T3 of the first frame of a block (TS 45.002 V19.0.0 clause 7 Table 3).
const FIRST_T3: i64 = 2;

/// Frames from one block to the next.
const MULTIFRAME: i64 = 51;

/// One block of the BCCH: received, but not necessarily without errors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    /// Number of the first of the four frames that carried the block; T3 is 2.
    pub frame_number: FrameNumber,
    /// Baseband position at which timeslot 0 of that frame is expected.
    pub start: f64,
    /// How well the channel model explains the training sequences, 0 to 1.
    pub fit: f64,
    /// The 23 octets of the block, or the failed check.
    pub octets: Result<[u8; OCTETS], FireCodeError>,
}

/// Receives every BCCH block of one cell that lies completely inside the
/// baseband buffer (see [`crate::phy`]), in order.
///
/// `cell` are synchronisation bursts of one cell in that buffer
/// ([`crate::sync::cells`]). They give the training sequence, the frame numbers
/// and, for each block, the timing and frequency. One burst is enough. Bursts
/// that do not fit the first one ([`crate::sync::same_cell`]) are ignored.
///
/// Blocks that fail the check are reported too, so that a decode rate can be
/// computed. Of random blocks, one in 2^40 passes the 40 bit check.
#[must_use]
pub fn receive(baseband: &[Sample], cell: &[Synchronization]) -> Vec<Block> {
    let Some(anchor) = cell.first() else {
        return Vec::new();
    };
    // No buffer is that long. Keeps the frame arithmetic within its range for
    // any input.
    if anchor.start.is_nan() || anchor.start.abs() > 1e15 {
        return Vec::new();
    }
    let cell: Vec<&Synchronization> = cell
        .iter()
        .filter(|s| crate::sync::same_cell(anchor, s))
        .collect();
    // The offset changes little within seconds; the mean has less noise.
    let sum: f64 = cell.iter().map(|s| s.offset_hz).sum();
    let count: f64 = cell.iter().map(|_| 1.0).sum();
    let offset_hz = sum / count;

    block_frames(anchor, baseband.len())
        .filter_map(|frames| {
            let expected = anchor.start + FRAME_SAMPLES * real(frames);
            // The nearest burst has the least clock drift: 16 ppm, the largest
            // error that synchronisation tolerates at 940 MHz, moves the
            // position by one symbol per multiframe.
            let distance = |s: &Synchronization| (s.start - expected).abs();
            let nearest = cell
                .iter()
                .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
            let start = nearest.start
                + FRAME_SAMPLES * ((expected - nearest.start) / FRAME_SAMPLES).round();
            let bsic = anchor.information.bsic;
            let bursts = normal::receive(baseband, start, offset_hz, bsic.bcc())?;
            Some(Block {
                frame_number: anchor.information.frame_number.offset(frames),
                start,
                fit: bursts.fit,
                octets: decode(&bursts.coded_bits),
            })
        })
        .collect()
}

/// Distances in frames from a synchronisation burst to the first frames of the
/// BCCH blocks around a buffer of `len` samples. The first and last may lie
/// partly outside.
fn block_frames(anchor: &Synchronization, len: usize) -> impl Iterator<Item = i64> {
    // Positions divided by 5000: far inside the range of i64 and f64.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    let (before, after) = (
        (anchor.start / FRAME_SAMPLES).ceil() as i64,
        ((len as f64 - anchor.start) / FRAME_SAMPLES).ceil() as i64,
    );
    let next = FIRST_T3 - i64::from(anchor.information.frame_number.t3());
    let multiframes = -(before + next).div_euclid(MULTIFRAME)..=(after - next) / MULTIFRAME;
    multiframes.map(move |n| next + MULTIFRAME * n)
}

/// A frame count as `f64`. Exact below 2^53.
#[allow(clippy::cast_precision_loss)]
const fn real(frames: i64) -> f64 {
    frames as f64
}
