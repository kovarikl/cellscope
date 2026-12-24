//! What a scan tells its frontend, and the state shared with it.

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use cellscope_core::Frequency;
use cellscope_gsm::Band;

use crate::cells::{CellKey, CellObservation, Cells, Change, Circumstances};
use crate::decode::Reception;
use crate::detect::Candidate;
use crate::survey::Snapshot;

use super::ScanError;

/// Part of a pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Phase {
    /// Measuring the level of every channel.
    Survey,
    /// Receiving and decoding the selected channels.
    Decode,
}

/// How far a pass is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// The pass, from 1.
    pub pass: u64,
    /// The phase.
    pub phase: Phase,
    /// Hops finished in this phase.
    pub hops_done: usize,
    /// Hops in this phase.
    pub hops: usize,
    /// Centre frequency of the hop finished last, if any.
    pub center: Option<Frequency>,
}

/// A problem that does not end the scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WarningKind {
    /// Samples were lost. The signal before and after was decoded separately.
    SamplesLost,
    /// The source delivered nothing for the stall timeout. The hop was left out.
    Stalled,
    /// The stream ended before the level could be measured. The hop was left
    /// out.
    TooShort,
}

impl fmt::Display for WarningKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::SamplesLost => "samples were lost",
            Self::Stalled => "the source stopped delivering samples",
            Self::TooShort => "too few samples to measure levels",
        })
    }
}

/// How a scan ended.
#[derive(Debug, Clone)]
pub enum FinishReason {
    /// All passes are done.
    Completed,
    /// [`ScanHandle::cancel`](super::ScanHandle::cancel) was called, or the
    /// handle was dropped.
    Cancelled,
    /// The scan could not go on.
    Failed(Arc<ScanError>),
}

/// Something that happened during a scan.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum ScanEvent {
    /// Always the first event.
    Started {
        /// Hops of a complete survey.
        hops: usize,
        /// Channels that the source cannot receive.
        untunable: usize,
    },
    /// The scan went on. Only the latest one is kept.
    Progress(Progress),
    /// The survey found a possible carrier. Only the latest one per channel is
    /// kept.
    CarrierCandidate {
        /// The band.
        band: Band,
        /// The channel and its level.
        candidate: Candidate,
    },
    /// A new cell. Never lost, and comes before any update of the cell.
    CellDiscovered(Box<CellObservation>),
    /// A known cell was received again. Only the latest one per cell is kept.
    CellUpdated(Box<CellObservation>),
    /// Something went wrong. Warnings of one kind at one frequency are counted
    /// together.
    Warning {
        /// What.
        kind: WarningKind,
        /// Centre frequency of the hop.
        center: Frequency,
        /// How often since the last event of this kind and frequency.
        count: u64,
    },
    /// A pass is complete. Only the latest one is kept.
    PassFinished {
        /// The pass, from 1.
        pass: u64,
    },
    /// The source is stopped until the scan is resumed. Of this and `Resumed`,
    /// only the latest is kept.
    Paused,
    /// The scan goes on.
    Resumed,
    /// Always the last event. The source has been released.
    Finished(FinishReason),
}

impl ScanEvent {
    /// The cell that the event is about, if any.
    #[must_use]
    pub fn cell(&self) -> Option<CellKey> {
        match self {
            Self::CellDiscovered(cell) | Self::CellUpdated(cell) => Some(cell.key),
            _ => None,
        }
    }

    /// Whether this event makes a waiting `older` one obsolete.
    fn replaces(&self, older: &Self) -> bool {
        match (self, older) {
            (Self::Progress(_), Self::Progress(_))
            | (Self::PassFinished { .. }, Self::PassFinished { .. })
            | (Self::Paused | Self::Resumed, Self::Paused | Self::Resumed) => true,
            (
                Self::CarrierCandidate { band, candidate },
                Self::CarrierCandidate {
                    band: old_band,
                    candidate: old,
                },
            ) => band == old_band && candidate.channel == old.channel,
            (Self::CellUpdated(new), Self::CellUpdated(old)) => new.key == old.key,
            (
                Self::Warning { kind, center, .. },
                Self::Warning {
                    kind: old_kind,
                    center: old_center,
                    ..
                },
            ) => kind == old_kind && center == old_center,
            _ => false,
        }
    }
}

/// An event with its number.
#[derive(Debug, Clone)]
pub struct Event {
    /// Counts all events of the scan from 1. Numbers are missing where a later
    /// event replaced one that was not read in time.
    pub sequence: u64,
    /// What happened.
    pub event: ScanEvent,
}

/// Totals of a scan.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Statistics {
    /// Hops received, for survey or decoding.
    pub captures: u64,
    /// Samples received.
    pub samples: u64,
    /// Interruptions of streams.
    pub breaks: u64,
    /// Samples known to be lost in them.
    pub lost_samples: u64,
    /// Hops left out because of a stalled or too short stream.
    pub failed_hops: u64,
    /// Channels searched for cells.
    pub channels_decoded: u64,
}

/// What a scan is doing.
#[derive(Debug, Clone)]
pub enum Activity {
    /// Receiving or decoding.
    Running,
    /// Waiting for [`ScanHandle::resume`](super::ScanHandle::resume).
    Paused,
    /// Done.
    Finished(FinishReason),
}

/// The state of a scan at one moment.
#[derive(Debug, Clone)]
pub struct ScanSnapshot {
    /// Number of the last event that this state includes. Events up to here
    /// bring nothing new.
    pub sequence: u64,
    /// What the scan is doing.
    pub activity: Activity,
    /// How far it is. `None` before the first pass.
    pub progress: Option<Progress>,
    /// Candidates of the last complete survey, strongest first in each band.
    pub candidates: Vec<(Band, Candidate)>,
    /// All cells in the order of discovery.
    pub cells: Vec<CellObservation>,
    /// Totals.
    pub statistics: Statistics,
}

/// The spectrum of one hop, for display.
#[derive(Debug, Clone, PartialEq)]
pub struct SpectrumSnapshot {
    /// Counts the spectra of the scan from 1.
    pub sequence: u64,
    /// The spectrum.
    pub spectrum: Snapshot,
}

/// Shared by the control thread, the handle and the event receiver. No code of
/// the frontend runs while it is locked.
#[derive(Debug)]
pub(super) struct Shared {
    inner: Mutex<Inner>,
    changed: Condvar,
}

#[derive(Debug)]
struct Inner {
    /// Waiting events. Bounded without a limit: whatever repeats replaces its
    /// predecessor, so there are at most two per cell, one per channel, one per
    /// hop and kind of warning, and five others.
    queue: VecDeque<Event>,
    sequence: u64,
    receiver_gone: bool,
    activity: Activity,
    progress: Option<Progress>,
    candidates: Vec<(Band, Candidate)>,
    cells: Cells,
    statistics: Statistics,
    spectrum: Option<SpectrumSnapshot>,
    duration: Duration,
}

impl Inner {
    fn emit(&mut self, mut event: ScanEvent) {
        self.sequence += 1;
        if self.receiver_gone {
            return;
        }
        if let Some(i) = self.queue.iter().position(|old| event.replaces(&old.event)) {
            let old = self.queue.remove(i);
            if let ScanEvent::Warning { count, .. } = &mut event
                && let Some(ScanEvent::Warning { count: before, .. }) = old.map(|old| old.event)
            {
                *count += before;
            }
        }
        self.queue.push_back(Event {
            sequence: self.sequence,
            event,
        });
    }
}

impl Shared {
    pub(super) fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                queue: VecDeque::new(),
                sequence: 0,
                receiver_gone: false,
                activity: Activity::Running,
                progress: None,
                candidates: Vec::new(),
                cells: Cells::new(),
                statistics: Statistics::default(),
                spectrum: None,
                duration: Duration::ZERO,
            }),
            changed: Condvar::new(),
        }
    }

    /// The state stays usable if a thread panicked: every change is complete
    /// before anything that could fail.
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change<T>(&self, change: impl FnOnce(&mut Inner) -> T) -> T {
        let result = change(&mut self.lock());
        self.changed.notify_all();
        result
    }

    pub(super) fn emit(&self, event: ScanEvent) {
        self.change(|inner| inner.emit(event));
    }

    pub(super) fn progress(&self, progress: Progress) {
        self.change(|inner| {
            inner.progress = Some(progress);
            inner.emit(ScanEvent::Progress(progress));
        });
    }

    pub(super) fn paused(&self, paused: bool) {
        self.change(|inner| {
            let (activity, event) = if paused {
                (Activity::Paused, ScanEvent::Paused)
            } else {
                (Activity::Running, ScanEvent::Resumed)
            };
            inner.activity = activity;
            inner.emit(event);
        });
    }

    pub(super) fn candidates(&self, candidates: Vec<(Band, Candidate)>) {
        self.change(|inner| {
            for &(band, candidate) in &candidates {
                inner.emit(ScanEvent::CarrierCandidate { band, candidate });
            }
            inner.candidates = candidates;
        });
    }

    pub(super) fn receptions(&self, at: &Circumstances, receptions: Vec<Reception>) {
        self.change(|inner| {
            for change in inner.cells.observe(at, receptions) {
                let Some(cell) = inner.cells.get(change.key()).cloned().map(Box::new) else {
                    continue;
                };
                inner.emit(match change {
                    Change::Discovered(_) => ScanEvent::CellDiscovered(cell),
                    Change::Updated(_) => ScanEvent::CellUpdated(cell),
                });
            }
        });
    }

    pub(super) fn count(&self, count: impl FnOnce(&mut Statistics)) {
        self.change(|inner| count(&mut inner.statistics));
    }

    pub(super) fn spectrum(&self, spectrum: Snapshot) {
        self.change(|inner| {
            let sequence = inner.spectrum.as_ref().map_or(1, |old| old.sequence + 1);
            inner.spectrum = Some(SpectrumSnapshot { sequence, spectrum });
        });
    }

    pub(super) fn latest_spectrum(&self) -> Option<SpectrumSnapshot> {
        self.lock().spectrum.clone()
    }

    pub(super) fn finish(&self, reason: FinishReason, duration: Duration) {
        self.change(|inner| {
            inner.duration = duration;
            inner.activity = Activity::Finished(reason.clone());
            inner.emit(ScanEvent::Finished(reason));
        });
    }

    /// Zero until the scan is finished.
    pub(super) fn duration(&self) -> Duration {
        self.lock().duration
    }

    pub(super) fn snapshot(&self) -> ScanSnapshot {
        let inner = self.lock();
        ScanSnapshot {
            sequence: inner.sequence,
            activity: inner.activity.clone(),
            progress: inner.progress,
            candidates: inner.candidates.clone(),
            cells: inner.cells.list().to_vec(),
            statistics: inner.statistics,
        }
    }
}

/// Why no event was returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecvError {
    /// None arrived in time. There will be more.
    Timeout,
    /// The scan is over and all events have been read.
    Finished,
}

impl fmt::Display for RecvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Timeout => "no event within the timeout",
            Self::Finished => "the scan is over",
        })
    }
}

impl std::error::Error for RecvError {}

/// The events of a scan, in order.
///
/// Reading slowly, or not at all, neither delays the scan nor loses cells: the
/// events that wait are thinned out as described at [`ScanEvent`].
///
/// As an iterator, it blocks for each event and ends with the scan.
#[derive(Debug)]
pub struct Events {
    pub(super) shared: Arc<Shared>,
}

impl Events {
    /// Waits for the next event. `None` once the scan is over and all events
    /// have been read.
    pub fn recv(&mut self) -> Option<Event> {
        self.wait(None).ok()
    }

    /// Waits for the next event for at most `timeout`; zero only looks.
    ///
    /// # Errors
    ///
    /// [`RecvError`] if there is none.
    pub fn recv_timeout(&mut self, timeout: Duration) -> Result<Event, RecvError> {
        // A deadline beyond the range of the clock is none.
        self.wait(Instant::now().checked_add(timeout))
    }

    /// The events that are waiting now, without blocking.
    pub fn try_iter(&mut self) -> impl Iterator<Item = Event> {
        std::mem::take(&mut self.shared.lock().queue).into_iter()
    }

    fn wait(&mut self, deadline: Option<Instant>) -> Result<Event, RecvError> {
        let mut inner = self.shared.lock();
        loop {
            if let Some(event) = inner.queue.pop_front() {
                return Ok(event);
            }
            if matches!(inner.activity, Activity::Finished(_)) {
                return Err(RecvError::Finished);
            }
            let changed = &self.shared.changed;
            inner = if let Some(deadline) = deadline {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(RecvError::Timeout);
                }
                let result = changed.wait_timeout(inner, left);
                result.unwrap_or_else(PoisonError::into_inner).0
            } else {
                changed.wait(inner).unwrap_or_else(PoisonError::into_inner)
            };
        }
    }
}

impl Iterator for Events {
    type Item = Event;

    fn next(&mut self) -> Option<Event> {
        self.recv()
    }
}

impl Drop for Events {
    fn drop(&mut self) {
        let mut inner = self.shared.lock();
        inner.receiver_gone = true;
        inner.queue.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn warning(kind: WarningKind, mhz: u64) -> ScanEvent {
        ScanEvent::Warning {
            kind,
            center: Frequency::from_mhz(mhz).unwrap(),
            count: 1,
        }
    }

    #[test]
    fn repeated_warnings_are_added_up_and_others_kept() {
        let shared = Arc::new(Shared::new());
        let mut events = Events {
            shared: Arc::clone(&shared),
        };
        for (kind, mhz) in [
            (WarningKind::Stalled, 930),
            (WarningKind::SamplesLost, 930),
            (WarningKind::Stalled, 940),
            (WarningKind::Stalled, 930),
            (WarningKind::Stalled, 930),
        ] {
            shared.emit(warning(kind, mhz));
        }
        let waiting: Vec<_> = events
            .try_iter()
            .map(|e| match e.event {
                ScanEvent::Warning { count, .. } => (e.sequence, count),
                _ => unreachable!("only warnings were sent"),
            })
            .collect();
        assert_eq!(waiting, [(2, 1), (3, 1), (5, 3)]);
        // Once read, counting starts over.
        shared.emit(warning(WarningKind::Stalled, 930));
        let event = events.recv().unwrap().event;
        assert!(matches!(event, ScanEvent::Warning { count: 1, .. }));
    }

    #[test]
    fn waiting_ends_with_an_event_the_timeout_or_the_scan() {
        let shared = Arc::new(Shared::new());
        let mut events = Events {
            shared: Arc::clone(&shared),
        };
        let short = Duration::from_millis(1);
        assert_eq!(events.recv_timeout(short).unwrap_err(), RecvError::Timeout);
        std::thread::scope(|scope| {
            let reader = scope.spawn(|| (events.recv(), events.recv(), events.recv()));
            shared.paused(true);
            shared.finish(FinishReason::Completed, short);
            let (first, last, none) = reader.join().unwrap();
            assert!(matches!(first.unwrap().event, ScanEvent::Paused));
            assert!(matches!(last.unwrap().event, ScanEvent::Finished(_)));
            assert!(none.is_none());
        });
        // Even an endless timeout does not wait for a finished scan.
        let result = events.recv_timeout(Duration::MAX);
        assert_eq!(result.unwrap_err(), RecvError::Finished);
    }

    #[test]
    fn nothing_is_stored_for_a_receiver_that_is_gone() {
        let shared = Arc::new(Shared::new());
        drop(Events {
            shared: Arc::clone(&shared),
        });
        shared.paused(true);
        assert!(shared.lock().queue.is_empty());
        assert_eq!(shared.snapshot().sequence, 1);
    }
}
