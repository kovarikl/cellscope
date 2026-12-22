//! The [`IqSource`] trait: one pull interface for devices, recordings and
//! generators (ADR 0002).

use std::time::Duration;

use crate::capabilities::SourceCapabilities;
use crate::config::{AppliedConfig, StreamConfig};
use crate::error::SourceError;
use crate::sample::Sample;

/// A break in the sample sequence immediately before a read's first sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Discontinuity {
    /// How many samples are missing, or `None` if the source cannot tell. A
    /// known loss is included in the sample index; an unknown one is not.
    pub lost_samples: Option<u64>,
}

/// Metadata of one successful read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadInfo {
    /// Samples written to the front of the buffer. They are contiguous.
    pub samples: usize,
    /// Sample-clock index of the first one. The stream starts at 0 on every
    /// [`IqSource::start`], and known losses advance the index.
    pub first_sample: u64,
    /// Set if samples are missing between the previous read (or the start of
    /// the stream) and this one.
    pub discontinuity: Option<Discontinuity>,
}

impl ReadInfo {
    /// The index following this read's last sample.
    #[must_use]
    pub const fn end_sample(&self) -> u64 {
        // usize is at most 64 bits wide on every supported target.
        self.first_sample + self.samples as u64
    }
}

/// A source of complex baseband samples.
///
/// # Lifecycle
///
/// `configure` → `start` → `read`… → `stop`, then `configure` or `start`
/// again. Every `start` begins a new stream at sample index 0; a recording
/// rewinds. To retune, stop, configure and start. Calls out of order return
/// [`SourceError::InvalidState`] and change nothing. Dropping a source stops
/// it and releases the device.
///
/// The reusable checks in [`crate::testing::conformance`] define this contract
/// in executable form; every implementation must pass them.
///
/// # Cancellation
///
/// There is no cancel method. The caller checks its own cancel flag between
/// reads, so the latency is bounded by the `timeout` it passes plus the
/// source's overhead (at most [`READ_OVERHEAD`]).
pub trait IqSource: Send {
    /// What this source supports. Constant for the life of the source.
    fn capabilities(&self) -> &SourceCapabilities;

    /// Applies `config` to a stopped source and returns what was applied.
    ///
    /// # Errors
    ///
    /// [`SourceError::Config`] if the capabilities exclude the request; a
    /// previous configuration then stays in effect. After any other error the
    /// source counts as not configured.
    fn configure(&mut self, config: &StreamConfig) -> Result<AppliedConfig, SourceError>;

    /// Starts streaming with the applied configuration.
    ///
    /// # Errors
    ///
    /// [`SourceError::InvalidState`] if not configured or already running.
    fn start(&mut self) -> Result<(), SourceError>;

    /// Fills the front of `buf` with contiguous samples.
    ///
    /// Blocks until `buf` is full, `timeout` expires, the stream breaks or it
    /// ends, and returns what it has if that is at least one sample. A break
    /// therefore always falls between two reads. An empty `buf` yields zero
    /// samples and leaves the stream untouched.
    ///
    /// # Errors
    ///
    /// [`SourceError::Timeout`] if no sample arrived in time;
    /// [`SourceError::EndOfStream`], repeatedly, once a finite source is
    /// exhausted; [`SourceError::InvalidState`] if the stream is not running.
    fn read(&mut self, buf: &mut [Sample], timeout: Duration) -> Result<ReadInfo, SourceError>;

    /// Stops streaming and discards undelivered samples. Does nothing if the
    /// source is not running. The configuration stays in effect.
    ///
    /// # Errors
    ///
    /// Only if the device fails; the source is then stopped regardless.
    fn stop(&mut self) -> Result<(), SourceError>;
}

/// Longest time a read may take beyond its timeout. An allowance for thread
/// scheduling on a loaded machine, not a measured value.
pub const READ_OVERHEAD: Duration = Duration::from_millis(100);
