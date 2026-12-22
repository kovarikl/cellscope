//! Error taxonomy of IQ sources (ADR 0002).

use core::fmt;
use std::error::Error;
use std::io;

use cellscope_core::Frequency;

use crate::config::GainSetting;

/// A requested setting that the source's capabilities exclude.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConfigError {
    /// The centre frequency is not tunable.
    Frequency(Frequency),
    /// The sample rate (Hz) is not available.
    SampleRate(u32),
    /// The gain mode or value is not available.
    Gain(GainSetting),
    /// The frequency correction (ppm) is not available.
    Correction(i32),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Frequency(frequency) => write!(f, "cannot tune to {frequency}"),
            Self::SampleRate(rate) => write!(f, "sample rate {rate} Hz is not supported"),
            Self::Gain(gain) => write!(f, "{gain} is not supported"),
            Self::Correction(ppm) => {
                write!(f, "frequency correction of {ppm} ppm is not supported")
            }
        }
    }
}

impl Error for ConfigError {}

/// Why a source operation failed.
///
/// Lost samples are not an error: they are reported with the data as a
/// [`crate::Discontinuity`].
#[derive(Debug)]
#[non_exhaustive]
pub enum SourceError {
    /// The request does not fit the source's capabilities. Nothing changed.
    Config(ConfigError),
    /// The operation is not allowed in the source's current state, e.g.
    /// reading a stopped stream. A caller bug.
    InvalidState(&'static str),
    /// No sample arrived in time. The stream is still running: read again.
    Timeout,
    /// A finite source has delivered everything.
    EndOfStream,
    /// The source cannot be opened: absent, in use, or access denied.
    Unavailable(String),
    /// The device disappeared. Fatal: this source object cannot recover.
    DeviceLost(String),
    /// Reading a recording failed.
    Io(io::Error),
    /// The driver failed for another reason. The stream is not running.
    Backend(String),
}

impl SourceError {
    /// Whether reading again may succeed without restarting the stream.
    #[must_use]
    pub const fn is_transient(&self) -> bool {
        matches!(self, Self::Timeout)
    }
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(error) => write!(f, "invalid configuration: {error}"),
            Self::InvalidState(what) => write!(f, "invalid source state: {what}"),
            Self::Timeout => f.write_str("no samples within the timeout"),
            Self::EndOfStream => f.write_str("end of stream"),
            Self::Unavailable(why) => write!(f, "source unavailable: {why}"),
            Self::DeviceLost(why) => write!(f, "device lost: {why}"),
            Self::Io(error) => write!(f, "reading samples failed: {error}"),
            Self::Backend(why) => write!(f, "driver error: {why}"),
        }
    }
}

impl Error for SourceError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Config(error) => Some(error),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<ConfigError> for SourceError {
    fn from(error: ConfigError) -> Self {
        Self::Config(error)
    }
}

impl From<io::Error> for SourceError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
