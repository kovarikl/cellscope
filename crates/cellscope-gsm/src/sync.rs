//! Synchronisation to the cells on a carrier.

use cellscope_dsp::Sample;

use crate::coding;
use crate::phy::{fcch, sch};
use crate::rr::sch::SchInformation;

/// Baseband samples per TDMA frame: 1250 symbols of 4 samples (TS 45.002
/// V19.0.0 §5.2.2).
pub const FRAME_SAMPLES: f64 = 5000.0;

/// A decoded synchronisation burst.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Synchronization {
    /// Identity code and frame number that the cell sent.
    pub information: SchInformation,
    /// Baseband position at which timeslot 0 of that frame starts.
    pub start: f64,
    /// Frequency of the carrier relative to where the receiver expected it,
    /// from the frequency correction burst one frame earlier.
    pub offset_hz: f64,
    /// How well the channel model explains the training sequence, 0 to 1. See
    /// [`sch::SynchronizationBurst::fit`].
    pub fit: f64,
}

/// Finds and decodes the synchronisation bursts in a baseband buffer (see
/// [`crate::phy`]), in order of the frequency correction bursts before them.
///
/// A cell sends five in every 51 frames (235 ms), at most 11 frames (51 ms)
/// apart; two cells on one channel give two interleaved sequences. Frame
/// numbers of one cell advance with [`Synchronization::start`], [`FRAME_SAMPLES`]
/// per frame ([`same_cell`]). Check that before trusting a single result: about one in 2000
/// undecodable bursts passes the parity check with allowed values.
#[must_use]
pub fn synchronise(baseband: &[Sample]) -> Vec<Synchronization> {
    let decode = |burst: &fcch::FrequencyBurst| {
        let received = sch::receive(baseband, burst)?;
        let information = coding::sch::decode(&received.coded_bits).ok()?;
        Some(Synchronization {
            information: SchInformation::parse(information).ok()?,
            start: received.start,
            offset_hz: burst.offset_hz,
            fit: received.fit,
        })
    };
    fcch::detect(baseband).iter().filter_map(decode).collect()
}

/// Whether two results from one baseband buffer are from the same cell: the
/// same identity code, and frame numbers that match the time between them.
///
/// Allows for a clock error of 100 ppm. That is unambiguous for results up to
/// 20 s apart.
#[must_use]
pub fn same_cell(a: &Synchronization, b: &Synchronization) -> bool {
    let elapsed = (b.start - a.start) / FRAME_SAMPLES;
    let frames = elapsed.round();
    // Two symbols for the scatter of the measured positions.
    let tolerance = 2.0 / 1250.0 + 1e-4 * elapsed.abs();
    // Buffer positions divided by 5000: far inside the range of i64.
    #[allow(clippy::cast_possible_truncation)]
    let expected = a.information.frame_number.offset(frames as i64);
    a.information.bsic == b.information.bsic
        && (elapsed - frames).abs() <= tolerance
        && expected == b.information.frame_number
}

/// Sorts results from one baseband buffer by cell ([`same_cell`]), in order of
/// first appearance.
///
/// A cell with a single burst may be a false one (see [`synchronise`]).
#[must_use]
pub fn cells(synchronizations: &[Synchronization]) -> Vec<Vec<Synchronization>> {
    let mut cells: Vec<Vec<Synchronization>> = Vec::new();
    for s in synchronizations {
        match cells.iter_mut().find(|cell| same_cell(&cell[0], s)) {
            Some(cell) => cell.push(*s),
            None => cells.push(vec![*s]),
        }
    }
    cells
}
