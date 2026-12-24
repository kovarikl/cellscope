//! Several recordings as one source.

use std::time::Duration;

use cellscope_core::Frequency;

use super::{SigMfError, SigMfSource};
use crate::capabilities::{SourceCapabilities, TuningCapabilities};
use crate::config::{AppliedConfig, StreamConfig};
use crate::error::{ConfigError, SourceError};
use crate::sample::Sample;
use crate::source::{IqSource, ReadInfo};

/// Recordings at different centre frequencies as one [`IqSource`] that can be
/// tuned to each of them, like the receiver that made them.
///
/// ```no_run
/// use cellscope_sdr::sigmf::{Recordings, SigMfSource};
///
/// let recordings = Recordings::new(vec![
///     SigMfSource::open("band-936100")?,
///     SigMfSource::open("band-938100")?,
/// ])?;
/// # Ok::<(), cellscope_sdr::sigmf::SigMfError>(())
/// ```
#[derive(Debug)]
pub struct Recordings {
    sources: Vec<SigMfSource>,
    capabilities: SourceCapabilities,
    /// Index of the recording tuned to. Valid, because there is at least one.
    tuned: usize,
}

impl Recordings {
    /// Joins recordings with the same nominal sample rate.
    ///
    /// # Errors
    ///
    /// [`SigMfError::Invalid`] if there are none, if their sample rates differ,
    /// or if two have a centre frequency in common, because only one of them
    /// could be played.
    pub fn new(sources: Vec<SigMfSource>) -> Result<Self, SigMfError> {
        let Some(first) = sources.first() else {
            return Err(SigMfError::Invalid("no recordings".to_owned()));
        };
        let mut capabilities = first.capabilities().clone();
        let mut centers: Vec<Frequency> = Vec::new();
        for source in &sources {
            if source.capabilities().sample_rates_hz != capabilities.sample_rates_hz {
                return Err(SigMfError::Invalid(
                    "the recordings have different sample rates".to_owned(),
                ));
            }
            let own = source.center_frequencies();
            if let Some(center) = own.iter().find(|center| centers.contains(center)) {
                return Err(SigMfError::Invalid(format!(
                    "more than one recording at {center}"
                )));
            }
            centers.extend(own);
        }
        let ranges = sources
            .iter()
            .flat_map(|source| source.capabilities().tuning.ranges().to_vec());
        capabilities.tuning = TuningCapabilities::new(ranges.collect());
        Ok(Self {
            sources,
            capabilities,
            tuned: 0,
        })
    }

    fn tuned(&mut self) -> Result<&mut SigMfSource, SourceError> {
        self.sources
            .get_mut(self.tuned)
            .ok_or(SourceError::InvalidState("there is no recording"))
    }
}

impl IqSource for Recordings {
    fn capabilities(&self) -> &SourceCapabilities {
        &self.capabilities
    }

    fn configure(&mut self, config: &StreamConfig) -> Result<AppliedConfig, SourceError> {
        // Another recording must not be selected while this one is playing.
        self.tuned()?.ensure_stopped()?;
        let center = config.center_frequency;
        let has = |source: &SigMfSource| source.capabilities().tuning.can_tune(center);
        let found = self.sources.iter().position(has);
        let found = found.ok_or(ConfigError::Frequency(center))?;
        let applied = self
            .sources
            .get_mut(found)
            .ok_or(ConfigError::Frequency(center))?
            .configure(config)?;
        self.tuned = found;
        Ok(applied)
    }

    fn start(&mut self) -> Result<(), SourceError> {
        self.tuned()?.start()
    }

    fn read(&mut self, buf: &mut [Sample], timeout: Duration) -> Result<ReadInfo, SourceError> {
        self.tuned()?.read(buf, timeout)
    }

    fn stop(&mut self) -> Result<(), SourceError> {
        self.tuned()?.stop()
    }
}
