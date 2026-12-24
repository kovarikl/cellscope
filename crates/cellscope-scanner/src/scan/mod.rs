//! Running a scan: threads, commands, events and results (ADR 0005, 0007,
//! 0011).
//!
//! ```text
//!            jobs               captures                results
//! control ─────────► acquisition ─────────► processing ─────────► control
//!    ▲ commands       owns the source        DSP and decoding       │
//!  handle ◄──────────────── state, events, spectrum ◄───────────────┘
//! ```
//!
//! A job carries the memory for its samples. There are two such captures, so
//! one hop is received while the previous one is processed, and nothing else
//! piles up. A source is only ever waited for between hops, when its stream is
//! stopped. Slow processing therefore delays a scan but costs no samples.

mod control;
mod event;
mod worker;

use std::any::Any;
use std::fmt;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use cellscope_gsm::Band;
use cellscope_sdr::{IqSource, SourceError};

use crate::cells::CellObservation;
use crate::config::{CAPTURES, ScanPlan};
use crate::detect::Candidate;
use crate::plan::Channel;
use crate::survey::{SurveyError, Surveyor};
use control::Control;
use event::Shared;
pub use event::{
    Activity, Event, Events, FinishReason, Phase, Progress, RecvError, ScanEvent, ScanSnapshot,
    SpectrumSnapshot, Statistics, WarningKind,
};
use worker::{Done, acquire, process};

/// Why a scan failed.
#[derive(Debug)]
#[non_exhaustive]
pub enum ScanError {
    /// The source failed.
    Source(SourceError),
    /// The source delivered nothing for the stall timeout on several hops in a
    /// row.
    Stalled,
    /// Not one hop of a survey could be measured.
    NothingReceived,
    /// A hop could not be evaluated.
    Processing(SurveyError),
    /// A thread of the scan panicked. This is a bug, possibly in the source.
    Panicked {
        /// Name of the thread.
        thread: &'static str,
        /// The panic message.
        message: String,
    },
    /// The threads of the scan ended without a reason. This is a bug.
    WorkersGone,
}

impl fmt::Display for ScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source(error) => error.fmt(f),
            Self::Stalled => f.write_str("the source stopped delivering samples"),
            Self::NothingReceived => f.write_str("the source delivered too few samples"),
            Self::Processing(error) => error.fmt(f),
            Self::Panicked { thread, message } => {
                write!(f, "the {thread} thread panicked: {message}")
            }
            Self::WorkersGone => f.write_str("the threads of the scan ended unexpectedly"),
        }
    }
}

impl std::error::Error for ScanError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Source(error) => Some(error),
            Self::Processing(error) => Some(error),
            _ => None,
        }
    }
}

impl From<SurveyError> for ScanError {
    fn from(error: SurveyError) -> Self {
        match error {
            SurveyError::Source(error) => Self::Source(error),
            SurveyError::Stalled => Self::Stalled,
            error => Self::Processing(error),
        }
    }
}

/// The outcome of a scan. Also there, as far as it got, if the scan was
/// cancelled or failed.
#[derive(Debug, Clone)]
pub struct ScanResult {
    /// How it ended.
    pub reason: FinishReason,
    /// The bands that were to be scanned.
    pub bands: Vec<Band>,
    /// The cells in the order of discovery.
    pub cells: Vec<CellObservation>,
    /// Candidates of the last complete survey, strongest first in each band.
    pub candidates: Vec<(Band, Candidate)>,
    /// Channels that the source could not receive.
    pub untunable: Vec<(Band, Channel)>,
    /// Totals.
    pub statistics: Statistics,
    /// When the scan started. The times in the observations count from here.
    pub started: SystemTime,
    /// How long it took.
    pub duration: Duration,
}

impl ScanResult {
    /// The cells by ascending frequency, then identity code: an order that does
    /// not depend on how the scan went.
    #[must_use]
    pub fn cells_by_frequency(&self) -> Vec<&CellObservation> {
        let mut cells: Vec<_> = self.cells.iter().collect();
        cells.sort_by_key(|cell| {
            let key = cell.key;
            (cell.channel.frequency, key.bsic.get(), key.index)
        });
        cells
    }
}

/// Commands from the handle. Sequentially consistent, because the message that
/// announces a change is left out if others are waiting already.
#[derive(Debug, Default)]
struct Commands {
    cancel: AtomicBool,
    pause: AtomicBool,
}

/// To the control thread.
enum Message {
    /// A job is finished.
    Done(Box<Done>),
    /// A worker panicked.
    Panicked {
        thread: &'static str,
        message: String,
    },
    /// Look at the commands.
    Wake,
}

/// Controls a running scan. Dropping it cancels the scan and waits for its end.
#[derive(Debug)]
pub struct ScanHandle {
    shared: Arc<Shared>,
    commands: Arc<Commands>,
    wake: SyncSender<Message>,
    /// `None` only while being joined.
    control: Option<JoinHandle<()>>,
    plan: Arc<ScanPlan>,
    started: SystemTime,
}

/// Starts a scan on a source that `plan` was made for.
///
/// Returns at once. Two threads receive and process, a third coordinates them.
/// The source is dropped when the scan ends, before [`ScanEvent::Finished`].
///
/// ```
/// use cellscope_core::Frequency;
/// use cellscope_gsm::Band;
/// use cellscope_scanner::{ScanConfig, ScanEvent, scan};
/// use cellscope_sdr::synthetic::{Scene, Tone};
/// use cellscope_sdr::{IqSource, SyntheticSource};
/// use std::time::Duration;
///
/// // A carrier, but no cell.
/// let source = SyntheticSource::new(Scene {
///     tuning: Band::Gsm450.downlink_band(),
///     tones: vec![Tone { frequency: Frequency::from_hz(462_000_000), amplitude: 0.1 }],
///     noise_rms: 0.01,
///     seed: 1,
///     length: None,
/// });
/// let mut config = ScanConfig::new(vec![Band::Gsm450]);
/// config.survey.dwell = Duration::from_millis(5);
/// config.dwell = Duration::from_millis(20);
/// let plan = config.plan(source.capabilities())?;
/// let (handle, events) = scan::start(plan, Box::new(source))?;
/// for event in events {
///     if let ScanEvent::CarrierCandidate { candidate, .. } = event.event {
///         assert_eq!(candidate.channel.arfcn.get(), 266);
///     }
/// }
/// let result = handle.join();
/// assert_eq!(result.candidates.len(), 1);
/// assert!(result.cells.is_empty());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// If a thread cannot be started.
pub fn start(plan: ScanPlan, source: Box<dyn IqSource>) -> io::Result<(ScanHandle, Events)> {
    let plan = Arc::new(plan);
    let shared = Arc::new(Shared::new());
    let commands = Arc::new(Commands::default());
    // Room for every job that can be under way, so that the control thread
    // never blocks on a worker. Results wait for the control thread, which only
    // ever waits for them.
    let (jobs, jobs_in) = sync_channel(CAPTURES);
    let (received, received_in) = sync_channel(CAPTURES);
    let (results, results_in) = sync_channel(CAPTURES + 2);
    let clock = Instant::now();
    let started = SystemTime::now();

    // Created here, although used by another thread, to fail early. The plan
    // has already checked the parameters.
    let surveyor = Surveyor::new(plan.config().survey.clone()).map_err(io::Error::other)?;

    // If a later thread cannot be started, the earlier ones end by themselves,
    // because their channels are closed.
    let acquisition = {
        let (plan, commands) = (Arc::clone(&plan), Arc::clone(&commands));
        spawn("acquisition", results.clone(), move || {
            acquire(source, &plan, &commands.cancel, &jobs_in, &received);
        })?
    };
    let processing = {
        let (commands, out) = (Arc::clone(&commands), results.clone());
        spawn("processing", results.clone(), move || {
            process(surveyor, &commands.cancel, &received_in, &out);
        })?
    };
    let control = {
        let control = Control::new(
            Arc::clone(&plan),
            Arc::clone(&shared),
            Arc::clone(&commands),
            jobs,
            results_in,
            clock,
        );
        let (shared, commands) = (Arc::clone(&shared), Arc::clone(&commands));
        thread::Builder::new()
            .name("scan-control".to_owned())
            .spawn(move || {
                // Consumes the control, and with it the ends of the channels
                // that keep the workers alive.
                let run = catch_unwind(AssertUnwindSafe(|| control.run()));
                let reason = run.unwrap_or_else(|panic| {
                    FinishReason::Failed(Arc::new(ScanError::Panicked {
                        thread: "control",
                        message: panic_message(panic.as_ref()),
                    }))
                });
                // After a failure, the workers may still be busy with a hop.
                commands.cancel.store(true, Ordering::SeqCst);
                // Their panics have been caught inside.
                let _ = acquisition.join();
                let _ = processing.join();
                shared.finish(reason, clock.elapsed());
            })?
    };
    let handle = ScanHandle {
        shared: Arc::clone(&shared),
        commands,
        wake: results,
        control: Some(control),
        plan,
        started,
    };
    Ok((handle, Events { shared }))
}

/// Starts a worker that reports a panic instead of vanishing.
fn spawn(
    name: &'static str,
    results: SyncSender<Message>,
    body: impl FnOnce() + Send + 'static,
) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name(format!("scan-{name}"))
        .spawn(move || {
            if let Err(panic) = catch_unwind(AssertUnwindSafe(body)) {
                // Fails only if the control thread has ended already.
                let _ = results.send(Message::Panicked {
                    thread: name,
                    message: panic_message(panic.as_ref()),
                });
            }
        })
}

fn panic_message(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().copied();
    text.or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message")
        .to_owned()
}

impl ScanHandle {
    /// Ends the scan early. Returns at once; [`ScanEvent::Finished`] follows
    /// after a read timeout of 100 ms at most, the time the source needs to
    /// tune, start, stop and close, and one step of computing
    /// (`docs/testing/benchmarks.md`). Calling it again does nothing.
    pub fn cancel(&self) {
        self.commands.cancel.store(true, Ordering::SeqCst);
        self.wake();
    }

    /// Stops receiving after the hops under way, at most two, until
    /// [`Self::resume`]. The source is kept open with its stream stopped, as
    /// between any two hops, so this works with every source and loses nothing.
    /// [`ScanEvent::Paused`] tells when it has taken effect.
    pub fn pause(&self) {
        self.commands.pause.store(true, Ordering::SeqCst);
        self.wake();
    }

    /// Continues a paused scan.
    pub fn resume(&self) {
        self.commands.pause.store(false, Ordering::SeqCst);
        self.wake();
    }

    fn wake(&self) {
        // If the channel is full, the control thread is about to wake anyway.
        // If it is closed, the scan is over.
        let _ = self.wake.try_send(Message::Wake);
    }

    /// The current state, consistent in itself.
    #[must_use]
    pub fn state(&self) -> ScanSnapshot {
        self.shared.snapshot()
    }

    /// The spectrum of the hop surveyed last.
    #[must_use]
    pub fn latest_spectrum(&self) -> Option<SpectrumSnapshot> {
        self.shared.latest_spectrum()
    }

    /// Waits for the end of the scan. A continuous scan has to be cancelled
    /// first, and a paused one resumed or cancelled.
    #[must_use]
    pub fn join(mut self) -> ScanResult {
        self.wait();
        let state = self.shared.snapshot();
        let reason = match state.activity {
            Activity::Finished(reason) => reason,
            // The control thread finishes on every path.
            Activity::Running | Activity::Paused => {
                FinishReason::Failed(Arc::new(ScanError::WorkersGone))
            }
        };
        ScanResult {
            reason,
            bands: self.plan.config().bands.clone(),
            cells: state.cells,
            candidates: state.candidates,
            untunable: self.plan.untunable().collect(),
            statistics: state.statistics,
            started: self.started,
            duration: self.shared.duration(),
        }
    }

    fn wait(&mut self) {
        if let Some(control) = self.control.take() {
            // Its panics have been caught inside.
            let _ = control.join();
        }
    }
}

impl Drop for ScanHandle {
    fn drop(&mut self) {
        self.cancel();
        self.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ScanConfig;
    use cellscope_core::{Frequency, FrequencyRange};
    use cellscope_sdr::synthetic::Scene;
    use cellscope_sdr::{SourceCapabilities, SyntheticSource};

    fn capabilities() -> SourceCapabilities {
        let mhz = |v| Frequency::from_mhz(v).unwrap();
        let source = SyntheticSource::new(Scene {
            tuning: FrequencyRange::new(mhz(900), mhz(1000)).unwrap(),
            tones: Vec::new(),
            noise_rms: 0.01,
            seed: 1,
            length: None,
        });
        source.capabilities().clone()
    }

    /// Sources panic in `tests/scan.rs`. Processing has no known way to, so a
    /// worker that does takes its place here.
    #[test]
    fn a_panic_of_the_processing_thread_ends_the_scan() {
        let plan = ScanConfig::new(vec![Band::EGsm900]);
        let plan = Arc::new(plan.plan(&capabilities()).unwrap());
        let (jobs, jobs_in) = sync_channel(CAPTURES);
        let (results, results_in) = sync_channel(CAPTURES + 2);
        let worker = spawn("processing", results, move || {
            let job = jobs_in.recv();
            assert!(job.is_err(), "a {}", "bug");
        });
        let shared = Arc::new(Shared::new());
        let commands = Arc::default();
        let control = Control::new(plan, shared, commands, jobs, results_in, Instant::now());
        let FinishReason::Failed(error) = control.run() else {
            unreachable!("the worker panics")
        };
        let ScanError::Panicked { thread, message } = error.as_ref() else {
            unreachable!("{error}")
        };
        assert_eq!((*thread, message.as_str()), ("processing", "a bug"));
        worker.unwrap().join().unwrap();
    }
}
