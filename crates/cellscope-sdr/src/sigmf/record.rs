//! Recording a source to a file.

use core::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use super::{Description, SigMfError, SigMfWriter};
use crate::config::{AppliedConfig, StreamConfig};
use crate::error::SourceError;
use crate::sample::Sample;
use crate::source::IqSource;

/// Samples per read: 27 ms at 2.4 MS/s.
const READ_SAMPLES: usize = 1 << 16;
/// Longest single wait for samples. Bounds the reaction to a cancellation.
const READ_TIMEOUT: Duration = Duration::from_millis(100);
/// Give up if the source delivers nothing for this long.
const STALL_TIMEOUT: Duration = Duration::from_secs(2);

/// What was recorded.
#[derive(Debug, Clone, PartialEq)]
pub struct Recorded {
    /// The configuration that the source applied.
    pub applied: AppliedConfig,
    /// Samples in the file.
    pub samples: u64,
    /// Interruptions of the stream.
    pub breaks: u64,
    /// Samples known to be lost in them. Not in the file.
    pub lost_samples: u64,
}

/// Why a recording failed or is shorter than requested.
#[derive(Debug)]
#[non_exhaustive]
pub enum RecordError {
    /// The source failed. If it had delivered samples before, there is a valid
    /// recording of them.
    Source(SourceError),
    /// The recording could not be written.
    File(SigMfError),
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source(error) => error.fmt(f),
            Self::File(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for RecordError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Source(error) => Some(error),
            Self::File(error) => Some(error),
        }
    }
}

impl From<SourceError> for RecordError {
    fn from(error: SourceError) -> Self {
        Self::Source(error)
    }
}

impl From<SigMfError> for RecordError {
    fn from(error: SigMfError) -> Self {
        Self::File(error)
    }
}

/// Records `duration` of signal from a stopped source into a new recording in the
/// native format of the source, without loss of precision.
///
/// Ends early, with a valid recording, once `cancelled` is set or when a finite
/// source ends. Lost samples do not count for the duration. The source is stopped
/// again in any case.
///
/// # Errors
///
/// [`RecordError`]. Existing files are never overwritten. If no sample was
/// received, no file is left behind.
pub fn record(
    source: &mut dyn IqSource,
    config: &StreamConfig,
    duration: Duration,
    path: impl AsRef<Path>,
    description: Description,
    cancelled: &AtomicBool,
) -> Result<Recorded, RecordError> {
    let format = source.capabilities().native_format;
    let applied = source.configure(config)?;
    source.start()?;
    let started = SystemTime::now();
    let result = SigMfWriter::create(path, format, applied.clone(), started, description)
        .map_err(RecordError::from)
        .and_then(|writer| {
            let mut recorded = Recorded {
                applied,
                samples: 0,
                breaks: 0,
                lost_samples: 0,
            };
            let wanted = sample_count(duration, config.sample_rate_hz);
            stream(source, writer, wanted, cancelled, &mut recorded)?;
            Ok(recorded)
        });
    let stopped = source.stop();
    let recorded = result?;
    stopped?;
    Ok(recorded)
}

/// Samples in `duration`, rounded down to whole milliseconds.
fn sample_count(duration: Duration, sample_rate_hz: u32) -> u64 {
    // More milliseconds than u64 holds would be 500 million years.
    let ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
    ms.saturating_mul(u64::from(sample_rate_hz)) / 1000
}

fn stream(
    source: &mut dyn IqSource,
    mut writer: SigMfWriter,
    wanted: u64,
    cancelled: &AtomicBool,
    recorded: &mut Recorded,
) -> Result<(), RecordError> {
    let mut buf = vec![Sample::default(); READ_SAMPLES];
    let mut last_data = Instant::now();
    let mut failure = None;
    while recorded.samples < wanted && !cancelled.load(Ordering::Relaxed) {
        let left = usize::try_from(wanted - recorded.samples).unwrap_or(usize::MAX);
        let size = left.min(buf.len());
        match source.read(&mut buf[..size], READ_TIMEOUT) {
            Ok(info) => {
                if let Some(gap) = info.discontinuity {
                    recorded.breaks += 1;
                    recorded.lost_samples += gap.lost_samples.unwrap_or(0);
                }
                writer.write(&info, &buf)?;
                recorded.samples += info.samples as u64;
                last_data = Instant::now();
            }
            Err(SourceError::EndOfStream) => break,
            Err(error) if error.is_transient() && last_data.elapsed() < STALL_TIMEOUT => {}
            Err(error) => {
                failure = Some(error);
                break;
            }
        }
    }
    // Keeps what there is. A failure of the source is the cause of an empty
    // recording, so it goes first.
    let finished = writer.finish();
    if let Some(error) = failure {
        return Err(error.into());
    }
    finished?;
    Ok(())
}
