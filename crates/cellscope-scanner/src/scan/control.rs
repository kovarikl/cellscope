//! The control thread: decides what to receive next and collects the results.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, SyncSender};
use std::time::Instant;

use cellscope_gsm::{Arfcn, Band};

use super::event::{FinishReason, Phase, Progress, ScanEvent, Shared, WarningKind};
use super::worker::{Done, Job, Output, Task, Work};
use super::{Commands, Message, ScanError};
use crate::capture::Capture;
use crate::cells::{Circumstances, Level};
use crate::config::{CAPTURES, ChannelSelection, ScanMode, ScanPlan};
use crate::detect;
use crate::plan::Channel;
use crate::survey::{ChannelLevel, SurveyError};

/// This many stalled hops in a row are a broken source.
const MAX_STALLS: u32 = 3;

type ChannelId = (Band, Arfcn);

pub(super) struct Control {
    pub(super) plan: Arc<ScanPlan>,
    pub(super) shared: Arc<Shared>,
    pub(super) commands: Arc<Commands>,
    pub(super) jobs: SyncSender<Job>,
    pub(super) results: Receiver<Message>,
    /// Captures not in use.
    pub(super) idle: Vec<Capture>,
    pub(super) started: Instant,
    /// Levels measured in this pass, for each band.
    pub(super) measured: Vec<Vec<ChannelLevel>>,
    pub(super) levels: HashMap<ChannelId, Level>,
    pub(super) decoded: HashMap<ChannelId, Instant>,
    pub(super) stalls: u32,
}

/// Why the scan ends early.
struct Stop(FinishReason);

impl From<ScanError> for Stop {
    fn from(error: ScanError) -> Self {
        Self(FinishReason::Failed(Arc::new(error)))
    }
}

impl Control {
    pub(super) fn new(
        plan: Arc<ScanPlan>,
        shared: Arc<Shared>,
        commands: Arc<Commands>,
        jobs: SyncSender<Job>,
        results: Receiver<Message>,
        started: Instant,
    ) -> Self {
        Self {
            measured: vec![Vec::new(); plan.surveys().len()],
            plan,
            shared,
            commands,
            jobs,
            results,
            idle: (0..CAPTURES).map(|_| Capture::default()).collect(),
            started,
            levels: HashMap::new(),
            decoded: HashMap::new(),
            stalls: 0,
        }
    }

    /// Runs all passes.
    pub(super) fn run(mut self) -> FinishReason {
        self.shared.emit(ScanEvent::Started {
            hops: self.plan.hop_count(),
            untunable: self.plan.untunable().count(),
        });
        let mut pass = 1;
        loop {
            if let Err(Stop(reason)) = self.pass(pass) {
                return reason;
            }
            self.shared.emit(ScanEvent::PassFinished { pass });
            if self.plan.config().mode == ScanMode::SinglePass {
                return FinishReason::Completed;
            }
            pass += 1;
        }
    }

    fn pass(&mut self, pass: u64) -> Result<(), Stop> {
        for levels in &mut self.measured {
            levels.clear();
        }
        let tasks = self.tasks(|_, _| Some(Work::Survey));
        self.execute(pass, Phase::Survey, tasks)?;
        if self.measured.iter().all(Vec::is_empty) {
            return Err(ScanError::NothingReceived.into());
        }
        let selected = self.select();
        let mut tasks = self.tasks(|band, channels| {
            let wanted = |c: &&Channel| selected.contains_key(&(band, c.arfcn));
            let channels: Vec<Channel> = channels.iter().filter(wanted).copied().collect();
            (!channels.is_empty()).then_some(Work::Decode(channels))
        });
        // Strong carriers first: they are most likely to be cells.
        let strongest = |task: &Task| {
            let band = self.plan.surveys().get(task.band).map(|s| s.band);
            let channels = task.hop.channels.iter();
            channels
                .filter_map(|c| selected.get(&(band?, c.arfcn)))
                .fold(f64::NEG_INFINITY, |a, &b| a.max(b))
        };
        tasks.sort_by(|a, b| strongest(b).total_cmp(&strongest(a)));
        self.execute(pass, Phase::Decode, tasks)
    }

    /// One task for every hop for which there is work.
    fn tasks(&self, work: impl Fn(Band, &[Channel]) -> Option<Work>) -> Vec<Task> {
        let surveys = self.plan.surveys().iter().enumerate();
        surveys
            .flat_map(|(band, survey)| survey.hops.iter().map(move |hop| (band, survey.band, hop)))
            .filter_map(|(band, name, hop)| {
                Some(Task {
                    band,
                    hop: hop.clone(),
                    work: work(name, &hop.channels)?,
                })
            })
            .collect()
    }

    /// Evaluates the survey. Returns the channels to decode in this pass with
    /// their level in dBFS.
    fn select(&mut self) -> HashMap<ChannelId, f64> {
        let config = self.plan.config();
        let now = Instant::now();
        let due = |id: &ChannelId| match (config.mode, self.decoded.get(id)) {
            (ScanMode::Continuous { revisit }, Some(&last)) => {
                now.saturating_duration_since(last) >= revisit
            }
            _ => true,
        };
        let mut all_candidates = Vec::new();
        let mut selected = HashMap::new();
        for (survey, levels) in self.plan.surveys().iter().zip(&self.measured) {
            let band = survey.band;
            let above_floor = detect::above_floor_db(levels, &config.detection);
            for (level, above_floor_db) in levels.iter().zip(above_floor) {
                let id = (band, level.channel.arfcn);
                let dbfs = level.dbfs();
                self.levels.insert(
                    id,
                    Level {
                        dbfs,
                        above_floor_db,
                    },
                );
                if config.channels == ChannelSelection::All && due(&id) {
                    selected.insert(id, dbfs);
                }
            }
            let candidates = detect::detect(levels, &config.detection);
            if config.channels == ChannelSelection::Candidates {
                let ids = candidates
                    .iter()
                    .map(|c| ((band, c.channel.arfcn), c.level_dbfs));
                selected.extend(ids.filter(|(id, _)| due(id)));
            }
            all_candidates.extend(candidates.into_iter().map(|c| (band, c)));
        }
        self.shared.candidates(all_candidates);
        selected
    }

    /// Sends the tasks through the workers and handles the results. A cancelled
    /// scan still takes in what is under way.
    fn execute(&mut self, pass: u64, phase: Phase, tasks: Vec<Task>) -> Result<(), Stop> {
        let mut progress = Progress {
            pass,
            phase,
            hops_done: 0,
            hops: tasks.len(),
            center: None,
        };
        self.shared.progress(progress);
        let mut tasks = tasks.into_iter().peekable();
        let mut under_way = 0;
        loop {
            let cancelled = self.commands.cancel.load(Ordering::SeqCst);
            let paused = self.commands.pause.load(Ordering::SeqCst);
            while !cancelled
                && !paused
                && tasks.peek().is_some()
                && let Some(capture) = self.idle.pop()
            {
                if let Some(task) = tasks.next() {
                    // If the thread is gone, its last message says why.
                    let _ = self.jobs.send(Job { task, capture });
                    under_way += 1;
                }
            }
            if under_way == 0 {
                if cancelled {
                    return Err(Stop(FinishReason::Cancelled));
                }
                if tasks.peek().is_none() {
                    return Ok(());
                }
                self.wait_while_paused()?;
                continue;
            }
            match self.results.recv() {
                Ok(Message::Done(done)) => {
                    under_way -= 1;
                    progress.hops_done += 1;
                    progress.center = Some(done.job.task.hop.center);
                    self.handle(*done)?;
                    self.shared.progress(progress);
                }
                Ok(Message::Wake) => {}
                Ok(Message::Panicked { thread, message }) => {
                    return Err(ScanError::Panicked { thread, message }.into());
                }
                Err(_) => return Err(ScanError::WorkersGone.into()),
            }
        }
    }

    fn wait_while_paused(&self) -> Result<(), Stop> {
        self.shared.paused(true);
        while self.commands.pause.load(Ordering::SeqCst)
            && !self.commands.cancel.load(Ordering::SeqCst)
        {
            match self.results.recv() {
                Ok(Message::Panicked { thread, message }) => {
                    return Err(ScanError::Panicked { thread, message }.into());
                }
                Ok(_) => {}
                Err(_) => return Err(ScanError::WorkersGone.into()),
            }
        }
        if !self.commands.cancel.load(Ordering::SeqCst) {
            self.shared.paused(false);
        }
        Ok(())
    }

    fn handle(&mut self, done: Done) -> Result<(), Stop> {
        let Done { job, result } = done;
        let center = job.task.hop.center;
        let started = job.started();
        self.shared.count(|total| {
            total.captures += u64::from(started.is_some());
            total.samples += job.capture.len();
            total.breaks += u64::from(job.capture.breaks);
            total.lost_samples += job.capture.lost_samples;
        });
        let warn = |kind| {
            self.shared.emit(ScanEvent::Warning {
                kind,
                center,
                count: 1,
            });
        };
        if job.capture.breaks > 0 {
            warn(WarningKind::SamplesLost);
        }
        self.idle.push(job.capture);

        // A cancelled capture may be too short; that is no failure.
        let cancelled = self.commands.cancel.load(Ordering::SeqCst);
        let kind = match &result {
            Err(SurveyError::Stalled) => WarningKind::Stalled,
            Err(SurveyError::TooShort(_)) if cancelled => return Ok(()),
            Err(SurveyError::TooShort(_)) => WarningKind::TooShort,
            _ => {
                self.stalls = 0;
                match result.map_err(ScanError::from)? {
                    Output::Survey(hop) => {
                        self.shared.spectrum(hop.snapshot);
                        if let Some(levels) = self.measured.get_mut(job.task.band) {
                            levels.extend(hop.levels);
                        }
                    }
                    Output::Decode(channels) => {
                        self.collect(job.task.band, started.unwrap_or(self.started), channels);
                    }
                }
                return Ok(());
            }
        };
        warn(kind);
        self.shared.count(|total| total.failed_hops += 1);
        if kind == WarningKind::Stalled {
            self.stalls += 1;
            if self.stalls >= MAX_STALLS {
                return Err(ScanError::Stalled.into());
            }
        }
        Ok(())
    }

    fn collect(
        &mut self,
        band: usize,
        started: Instant,
        channels: Vec<super::worker::ChannelReceptions>,
    ) {
        let Some(band) = self.plan.surveys().get(band).map(|survey| survey.band) else {
            return;
        };
        let count = channels.len() as u64;
        self.shared.count(|total| total.channels_decoded += count);
        for (channel, pieces) in channels {
            let id = (band, channel.arfcn);
            self.decoded.insert(id, started);
            let at = Circumstances {
                band,
                channel,
                level: self.levels.get(&id).copied(),
                time: started.saturating_duration_since(self.started),
            };
            for receptions in pieces {
                if !receptions.is_empty() {
                    self.shared.receptions(&at, receptions);
                }
            }
        }
    }
}
