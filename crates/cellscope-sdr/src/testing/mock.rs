//! A scripted source for error injection.

use std::collections::VecDeque;
use std::thread;
use std::time::Duration;

use cellscope_core::Frequency;

use crate::capabilities::{GainCapabilities, SampleFormat, SourceCapabilities, TuningCapabilities};
use crate::config::{AppliedConfig, StreamConfig};
use crate::error::SourceError;
use crate::lifecycle::Lifecycle;
use crate::sample::Sample;
use crate::source::{Discontinuity, IqSource, ReadInfo};

/// One event in a [`MockSource`] script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MockStep {
    /// Deliver this many samples, over as many reads as needed.
    Samples(u64),
    /// Lose this many samples.
    Lose(u64),
    /// Lose an unknown number of samples.
    LoseUnknown,
    /// Deliver nothing for one read: it blocks for its whole timeout.
    Stall,
    /// Disconnect. Everything but `stop` fails from then on.
    Disconnect,
}

/// An [`IqSource`] that plays a script on every start and then reports the
/// end of the stream.
#[derive(Debug)]
pub struct MockSource {
    capabilities: SourceCapabilities,
    script: Vec<MockStep>,
    pending: VecDeque<MockStep>,
    gap: Option<Discontinuity>,
    lifecycle: Lifecycle,
    position: u64,
    lost: bool,
}

impl MockSource {
    /// The mock's only sample rate, unless changed by
    /// [`Self::with_sample_rate`].
    pub const SAMPLE_RATE_HZ: u32 = 1_000_000;

    /// Creates a source fixed at `center` that plays `script`.
    #[must_use]
    pub fn new(center: Frequency, script: Vec<MockStep>) -> Self {
        Self {
            capabilities: SourceCapabilities {
                tuning: TuningCapabilities::fixed(center),
                sample_rates_hz: vec![Self::SAMPLE_RATE_HZ..=Self::SAMPLE_RATE_HZ],
                gain: GainCapabilities::default(),
                native_format: SampleFormat::Cf32Le,
                correction_ppm: None,
            },
            script,
            pending: VecDeque::new(),
            gap: None,
            lifecycle: Lifecycle::default(),
            position: 0,
            lost: false,
        }
    }

    /// Replaces the only sample rate.
    #[must_use]
    pub fn with_sample_rate(mut self, sample_rate_hz: u32) -> Self {
        self.capabilities.sample_rates_hz = vec![sample_rate_hz..=sample_rate_hz];
        self
    }

    /// The value of the sample with this index: I counts up modulo 1024 in
    /// steps of 1/1024, Q is its negative. Lets tests detect misplaced data.
    #[must_use]
    pub fn sample_at(index: u64) -> Sample {
        // Below 1024, exact in f32.
        #[allow(clippy::cast_precision_loss)]
        let i = (index % 1024) as f32 / 1024.0;
        Sample::new(i, -i)
    }

    fn ensure_present(&self) -> Result<(), SourceError> {
        if self.lost {
            Err(SourceError::DeviceLost("mock disconnected".to_owned()))
        } else {
            Ok(())
        }
    }
}

impl IqSource for MockSource {
    fn capabilities(&self) -> &SourceCapabilities {
        &self.capabilities
    }

    fn configure(&mut self, config: &StreamConfig) -> Result<AppliedConfig, SourceError> {
        self.ensure_present()?;
        self.lifecycle.ensure_stopped()?;
        self.capabilities.check(config)?;
        let applied = AppliedConfig {
            center_frequency: config.center_frequency,
            sample_rate_hz: f64::from(config.sample_rate_hz),
            gain: None,
            correction_ppm: 0,
        };
        self.lifecycle.configured(applied.clone());
        Ok(applied)
    }

    fn start(&mut self) -> Result<(), SourceError> {
        self.ensure_present()?;
        self.lifecycle.start()?;
        self.pending = self.script.iter().copied().collect();
        self.gap = None;
        self.position = 0;
        Ok(())
    }

    fn read(&mut self, buf: &mut [Sample], timeout: Duration) -> Result<ReadInfo, SourceError> {
        self.ensure_present()?;
        self.lifecycle.ensure_running()?;
        let mut info = ReadInfo {
            samples: 0,
            first_sample: self.position,
            discontinuity: None,
        };
        while info.samples < buf.len() {
            let Some(step) = self.pending.front_mut() else {
                break;
            };
            match step {
                MockStep::Samples(left) => {
                    let room = buf.len() - info.samples;
                    let n = usize::try_from(*left).map_or(room, |left| left.min(room));
                    if n > 0 && info.samples == 0 {
                        info.first_sample = self.position;
                        info.discontinuity = self.gap.take();
                    }
                    for sample in &mut buf[info.samples..info.samples + n] {
                        *sample = Self::sample_at(self.position);
                        self.position += 1;
                    }
                    info.samples += n;
                    *left -= n as u64;
                    if *left == 0 {
                        self.pending.pop_front();
                    }
                }
                // Anything else ends a read that already has samples.
                _ if info.samples > 0 => break,
                MockStep::Lose(count) => {
                    self.position += *count;
                    let lost_samples = match self.gap {
                        None => Some(*count),
                        Some(gap) => gap.lost_samples.map(|before| before + *count),
                    };
                    self.gap = Some(Discontinuity { lost_samples });
                    self.pending.pop_front();
                }
                MockStep::LoseUnknown => {
                    self.gap = Some(Discontinuity { lost_samples: None });
                    self.pending.pop_front();
                }
                MockStep::Stall => {
                    self.pending.pop_front();
                    thread::sleep(timeout);
                    return Err(SourceError::Timeout);
                }
                MockStep::Disconnect => {
                    self.lost = true;
                    self.lifecycle.stop();
                    self.ensure_present()?;
                }
            }
        }
        if info.samples == 0 && !buf.is_empty() {
            return Err(SourceError::EndOfStream);
        }
        Ok(info)
    }

    fn stop(&mut self) -> Result<(), SourceError> {
        self.lifecycle.stop();
        Ok(())
    }
}
