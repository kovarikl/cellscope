//! Several recordings as one source that can be tuned to each of them.

use std::path::Path;
use std::time::Duration;

use cellscope_sdr::sigmf::{SigMfError, SigMfSource};
use cellscope_sdr::{
    AppliedConfig, ConfigError, IqSource, ReadInfo, Sample, SourceCapabilities, SourceError,
    StreamConfig, TuningCapabilities,
};

/// Recordings with the same sample rate at different centre frequencies.
pub(crate) struct Recordings {
    sources: Vec<SigMfSource>,
    capabilities: SourceCapabilities,
    tuned: usize,
}

impl Recordings {
    /// Opens all; `None` if there are none.
    pub(crate) fn open(paths: &[impl AsRef<Path>]) -> Result<Option<Self>, SigMfError> {
        let sources = paths
            .iter()
            .map(SigMfSource::open)
            .collect::<Result<Vec<_>, _>>()?;
        let Some(first) = sources.first() else {
            return Ok(None);
        };
        let mut capabilities = first.capabilities().clone();
        let ranges = sources
            .iter()
            .flat_map(|source| source.capabilities().tuning.ranges().to_vec());
        capabilities.tuning = TuningCapabilities::new(ranges.collect());
        Ok(Some(Self {
            capabilities,
            sources,
            tuned: 0,
        }))
    }
}

impl IqSource for Recordings {
    fn capabilities(&self) -> &SourceCapabilities {
        &self.capabilities
    }

    fn configure(&mut self, config: &StreamConfig) -> Result<AppliedConfig, SourceError> {
        let center = config.center_frequency;
        let has = |source: &SigMfSource| source.capabilities().tuning.can_tune(center);
        let found = self.sources.iter().position(has);
        self.tuned = found.ok_or(ConfigError::Frequency(center))?;
        self.sources[self.tuned].configure(config)
    }

    fn start(&mut self) -> Result<(), SourceError> {
        self.sources[self.tuned].start()
    }

    fn read(&mut self, buf: &mut [Sample], timeout: Duration) -> Result<ReadInfo, SourceError> {
        self.sources[self.tuned].read(buf, timeout)
    }

    fn stop(&mut self) -> Result<(), SourceError> {
        self.sources[self.tuned].stop()
    }
}
