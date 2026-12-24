//! The acquisition and the processing thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender};
use std::time::Instant;

use cellscope_dsp::ParameterError;
use cellscope_gsm::phy::ChannelSelector;
use cellscope_sdr::{AppliedConfig, IqSource, Sample};

use super::Message;
use crate::capture::Capture;
use crate::config::ScanPlan;
use crate::decode::{Reception, receive};
use crate::plan::{Channel, Hop};
use crate::survey::{HopMeasurement, SurveyError, Surveyor};

/// Samples of the capture filtered between two looks at the cancel flag: 4 ms
/// of computing on the reference machine.
const CHUNK_SAMPLES: usize = 1 << 16;

/// What to do at a hop.
#[derive(Debug, Clone)]
pub(super) enum Work {
    /// Measure all channels of the hop.
    Survey,
    /// Decode these.
    Decode(Vec<Channel>),
}

/// One hop to visit.
#[derive(Debug, Clone)]
pub(super) struct Task {
    /// Index into [`ScanPlan::surveys`].
    pub(super) band: usize,
    pub(super) hop: Hop,
    pub(super) work: Work,
}

/// A task on its way through the threads, with the memory for its samples. The
/// number of captures limits the number of jobs under way.
#[derive(Debug)]
pub(super) struct Job {
    pub(super) task: Task,
    pub(super) capture: Capture,
}

/// A received job.
pub(super) struct Received {
    job: Job,
    result: Result<AppliedConfig, SurveyError>,
}

/// The receptions on one channel, for each uninterrupted piece of the capture.
pub(super) type ChannelReceptions = (Channel, Vec<Vec<Reception>>);

/// What came out of a task.
pub(super) enum Output {
    Survey(Box<HopMeasurement>),
    /// The channels that were searched: all, unless cancelled.
    Decode(Vec<ChannelReceptions>),
}

/// A finished job.
pub(super) struct Done {
    pub(super) job: Job,
    pub(super) result: Result<Output, SurveyError>,
}

/// Receives jobs in order until the other side hangs up. Owns the source, which
/// is therefore released at the end of this thread.
pub(super) fn acquire(
    mut source: Box<dyn IqSource>,
    plan: &ScanPlan,
    cancelled: &AtomicBool,
    jobs: &Receiver<Job>,
    received: &SyncSender<Received>,
) {
    let survey = &plan.config().survey;
    for mut job in jobs {
        let duration = match job.task.work {
            Work::Survey => survey.dwell,
            Work::Decode(_) => plan.config().dwell,
        };
        let request = survey.request(job.task.hop.center, duration);
        let result = job.capture.record(source.as_mut(), &request, cancelled);
        if received.send(Received { job, result }).is_err() {
            return;
        }
    }
}

/// Evaluates received jobs in order until the other side hangs up.
pub(super) fn process(
    mut surveyor: Surveyor,
    cancelled: &AtomicBool,
    received: &Receiver<Received>,
    results: &SyncSender<Message>,
) {
    let mut baseband = Vec::new();
    for Received { job, result } in received {
        let result = result.and_then(|applied| match &job.task.work {
            Work::Survey => surveyor
                .analyse(&job.task.hop, applied, &job.capture)
                .map(|measurement| Output::Survey(Box::new(measurement))),
            Work::Decode(channels) => {
                decode(channels, &applied, &job.capture, cancelled, &mut baseband)
                    .map(Output::Decode)
                    .map_err(SurveyError::from)
            }
        });
        let done = Message::Done(Box::new(Done { job, result }));
        if results.send(done).is_err() {
            return;
        }
    }
}

/// Decodes channel by channel. A cancelled one is left out.
fn decode(
    channels: &[Channel],
    applied: &AppliedConfig,
    capture: &Capture,
    cancelled: &AtomicBool,
    baseband: &mut Vec<Sample>,
) -> Result<Vec<ChannelReceptions>, ParameterError> {
    let mut decoded = Vec::with_capacity(channels.len());
    for &channel in channels {
        // Within the capture, so exact. An offset that does not fit would be
        // rejected as outside.
        let offset = channel.frequency.offset_from(applied.center_frequency);
        #[allow(clippy::cast_precision_loss)]
        let offset_hz = offset.map_or(f64::NAN, |hz| hz as f64);
        let selector = ChannelSelector::new(offset_hz, applied.sample_rate_hz)?;
        let mut pieces = Vec::new();
        for piece in capture.pieces() {
            // Nothing of the signal before a break may reach the piece after it.
            let mut selector = selector.clone();
            baseband.clear();
            for chunk in piece.chunks(CHUNK_SAMPLES) {
                if cancelled.load(Ordering::Relaxed) {
                    return Ok(decoded);
                }
                selector.process(chunk, baseband);
            }
            pieces.push(receive(baseband));
        }
        decoded.push((channel, pieces));
    }
    Ok(decoded)
}

impl Job {
    /// When its stream was started.
    pub(super) const fn started(&self) -> Option<Instant> {
        self.capture.started
    }
}
