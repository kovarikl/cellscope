//! Receiving one hop into memory.

use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cellscope_sdr::{AppliedConfig, IqSource, Sample, SourceError, StreamConfig};

use crate::survey::SurveyError;

/// Longest single wait for samples. Bounds the reaction to a cancellation.
pub(crate) const READ_TIMEOUT: Duration = Duration::from_millis(100);
/// Samples per read: 27 ms at 2.4 MS/s.
const READ_SAMPLES: usize = 1 << 16;

/// Samples in `duration`, rounded down to whole milliseconds.
pub(crate) fn sample_count(duration: Duration, sample_rate_hz: u32) -> u64 {
    // More milliseconds than u64 holds would be 500 million years.
    let ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
    ms.saturating_mul(u64::from(sample_rate_hz)) / 1000
}

/// What to receive.
#[derive(Debug, Clone)]
pub(crate) struct Request {
    pub(crate) stream: StreamConfig,
    /// Signal time. A finite source may deliver less.
    pub(crate) duration: Duration,
    /// Give up if the source delivers nothing for this long.
    pub(crate) stall_timeout: Duration,
}

/// The samples of one hop. Meant to be reused: the memory stays allocated.
#[derive(Debug, Default)]
pub(crate) struct Capture {
    samples: Vec<Sample>,
    /// Uninterrupted parts of `samples`, never empty.
    pieces: Vec<Range<usize>>,
    /// Breaks in the stream.
    pub(crate) breaks: u32,
    /// Samples lost in the breaks, as far as the source knows.
    pub(crate) lost_samples: u64,
    /// When the stream was started.
    pub(crate) started: Option<Instant>,
}

impl Capture {
    /// Samples received.
    pub(crate) fn len(&self) -> u64 {
        self.samples.len() as u64
    }

    /// The uninterrupted pieces in order.
    pub(crate) fn pieces(&self) -> impl Iterator<Item = &[Sample]> {
        self.pieces.iter().map(|range| &self.samples[range.clone()])
    }

    /// Replaces the content by a new stream of a stopped source, and stops it
    /// again in any case. Returns early, with what there is, once `cancelled`
    /// is set.
    pub(crate) fn record(
        &mut self,
        source: &mut dyn IqSource,
        request: &Request,
        cancelled: &AtomicBool,
    ) -> Result<AppliedConfig, SurveyError> {
        self.samples.clear();
        self.pieces.clear();
        self.breaks = 0;
        self.lost_samples = 0;
        self.started = None;
        let applied = source.configure(&request.stream)?;
        source.start()?;
        self.started = Some(Instant::now());
        let received = self.receive(source, request, cancelled);
        let stopped = source.stop();
        received?;
        stopped?;
        Ok(applied)
    }

    fn receive(
        &mut self,
        source: &mut dyn IqSource,
        request: &Request,
        cancelled: &AtomicBool,
    ) -> Result<(), SurveyError> {
        let wanted = sample_count(request.duration, request.stream.sample_rate_hz);
        let wanted = usize::try_from(wanted).unwrap_or(usize::MAX);
        let timeout = READ_TIMEOUT.min(request.stall_timeout);
        let mut last_data = Instant::now();
        while self.samples.len() < wanted && !cancelled.load(Ordering::Relaxed) {
            let start = self.samples.len();
            let end = wanted.min(start.saturating_add(READ_SAMPLES));
            self.samples.resize(end, Sample::default());
            let result = source.read(&mut self.samples[start..], timeout);
            let count = result.as_ref().map_or(0, |info| info.samples);
            self.samples.truncate(start + count);
            match result {
                Ok(info) => {
                    if let Some(gap) = info.discontinuity {
                        self.breaks += 1;
                        self.lost_samples += gap.lost_samples.unwrap_or(0);
                    }
                    let end = self.samples.len();
                    match self.pieces.last_mut() {
                        Some(piece) if info.discontinuity.is_none() => piece.end = end,
                        _ if end > start => self.pieces.push(start..end),
                        _ => {}
                    }
                    last_data = Instant::now();
                }
                Err(SourceError::EndOfStream) => break,
                Err(error) if error.is_transient() => {
                    if last_data.elapsed() >= request.stall_timeout {
                        return Err(SurveyError::Stalled);
                    }
                }
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cellscope_core::Frequency;
    use cellscope_sdr::testing::MockSource;
    use cellscope_sdr::testing::MockStep::{self, Disconnect, Lose, LoseUnknown, Samples, Stall};

    fn record(script: Vec<MockStep>, ms: u64) -> (Capture, Result<AppliedConfig, SurveyError>) {
        let center = Frequency::from_mhz(947).unwrap();
        let mut source = MockSource::new(center, script);
        let request = Request {
            stream: StreamConfig::new(center, MockSource::SAMPLE_RATE_HZ),
            duration: Duration::from_millis(ms),
            stall_timeout: Duration::from_millis(5),
        };
        let mut capture = Capture::default();
        let result = capture.record(&mut source, &request, &AtomicBool::new(false));
        // Stopped, whatever happened.
        let mut one = [Sample::default()];
        let after = source.read(&mut one, Duration::ZERO);
        assert!(matches!(
            after,
            Err(SourceError::InvalidState(_) | SourceError::DeviceLost(_))
        ));
        (capture, result)
    }

    #[test]
    fn breaks_separate_the_pieces() {
        let script = vec![
            Lose(5),
            Samples(100_000),
            Lose(1000),
            Samples(10),
            LoseUnknown,
            Samples(200_000),
        ];
        let (capture, result) = record(script, 150);
        result.unwrap();
        let lengths: Vec<usize> = capture.pieces().map(<[Sample]>::len).collect();
        // One millisecond is 1000 samples; only received ones count.
        assert_eq!(lengths, [100_000, 10, 49_990]);
        assert_eq!((capture.breaks, capture.lost_samples), (3, 1005));
        let starts = [5, 101_005, 101_015];
        for (piece, start) in capture.pieces().zip(starts) {
            for (i, sample) in (start..).zip(piece) {
                assert_eq!(*sample, MockSource::sample_at(i));
            }
        }
    }

    #[test]
    fn the_end_of_a_stream_is_not_an_error_but_silence_and_loss_are() {
        let (capture, result) = record(vec![Samples(500)], 10);
        assert!(result.is_ok());
        assert_eq!(capture.len(), 500);
        let (_, result) = record(vec![Stall; 10], 10);
        assert!(matches!(result, Err(SurveyError::Stalled)));
        let (_, result) = record(vec![Samples(500), Disconnect], 10);
        assert!(matches!(
            result,
            Err(SurveyError::Source(SourceError::DeviceLost(_)))
        ));
    }
}
