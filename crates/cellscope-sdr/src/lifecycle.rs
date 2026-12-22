//! Configured/running bookkeeping shared by the sources in this crate.

use crate::config::AppliedConfig;
use crate::error::SourceError;

/// The state every [`crate::IqSource`] has to track.
#[derive(Debug, Default)]
pub(crate) struct Lifecycle {
    applied: Option<AppliedConfig>,
    running: bool,
}

impl Lifecycle {
    /// Fails if the source is running, i.e. must not be reconfigured.
    pub(crate) const fn ensure_stopped(&self) -> Result<(), SourceError> {
        if self.running {
            Err(SourceError::InvalidState("the stream is running"))
        } else {
            Ok(())
        }
    }

    pub(crate) const fn ensure_running(&self) -> Result<(), SourceError> {
        if self.running {
            Ok(())
        } else {
            Err(SourceError::InvalidState("the stream is not running"))
        }
    }

    pub(crate) fn configured(&mut self, applied: AppliedConfig) {
        self.applied = Some(applied);
    }

    pub(crate) fn start(&mut self) -> Result<(), SourceError> {
        self.ensure_stopped()?;
        if self.applied.is_none() {
            return Err(SourceError::InvalidState("the source is not configured"));
        }
        self.running = true;
        Ok(())
    }

    pub(crate) const fn stop(&mut self) {
        self.running = false;
    }
}
