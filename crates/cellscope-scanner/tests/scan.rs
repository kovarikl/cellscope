//! Whole scans of synthetic cells and of sources that misbehave.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::single_range_in_vec_init,
    reason = "test code; casts of small counts and of deliberate f32 samples"
)]

/// The generator of the GSM crate: written without its code or constants.
#[path = "../../cellscope-gsm/tests/support/mod.rs"]
#[allow(dead_code, reason = "not everything is needed here")]
mod gsm_signal;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use cellscope_core::{Frequency, FrequencyRange};
use cellscope_gsm::{Arfcn, Band};
use cellscope_scanner::scan::{Activity, Phase, RecvError, WarningKind};
use cellscope_scanner::{
    ChannelSelection, FinishReason, ScanConfig, ScanError, ScanEvent, ScanMode, ScanResult, scan,
};
use cellscope_sdr::testing::{MockSource, MockStep};
use cellscope_sdr::{
    AppliedConfig, Discontinuity, GainCapabilities, IqSource, READ_OVERHEAD, ReadInfo, Sample,
    SampleFormat, SourceCapabilities, SourceError, StreamConfig, TuningCapabilities,
};
use gsm_signal::{SYMBOL_RATE_HZ, Scene};

const BAND: Band = Band::EGsm900;
const RATE: u32 = 1_200_000;
/// 108 frames: the BCCH blocks in frames 2, 53 and 104.
const DWELL: Duration = Duration::from_millis(500);

// Invented messages of GSM-SI-WS-1 (docs/testing/validation.md) with the fields
// that Wireshark shows.
/// Cell 57457 in 001-00, area 40501.
const TYPE_3: [u8; 23] = [
    0x49, 0x06, 0x1b, 0xe0, 0x71, 0x00, 0xf1, 0x00, 0x9e, 0x35, 0xab, 0x3c, 0x0a, 0xc6, 0x29, 0x37,
    0x5e, 0x11, 0x9e, 0x2b, 0x2b, 0x2b, 0x2b,
];
/// The whole list: ARFCN 922 and 943.
const TYPE_2: [u8; 23] = [
    0x59, 0x06, 0x1a, 0x8d, 0xcd, 0x15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x5f, 0xea, 0xc1,
    0x3f,
];

fn mhz(tenths: u64) -> Frequency {
    Frequency::from_hz(tenths * 100_000)
}

/// Two centres, 940.1 and 941.1 MHz, with a cell each and nothing else.
/// ARFCN 25 is at 940.0 MHz, ARFCN 31 at 941.2 MHz.
fn two_cells() -> Vec<(Frequency, Scene)> {
    let scene = |bsic, seed| Scene {
        bsic,
        seed,
        sample_rate_hz: f64::from(RATE),
        messages: &[TYPE_3, TYPE_2],
        ..Scene::default()
    };
    vec![(mhz(9400), scene(43, 1)), (mhz(9412), scene(12, 2))]
}

/// Receives synthetic cells at some centre frequencies.
struct Air {
    capabilities: SourceCapabilities,
    /// Samples received at each centre.
    streams: Vec<(Frequency, Arc<Vec<Sample>>)>,
    /// Loses this many samples after that many.
    loss: Option<(usize, usize)>,
    /// Selects streams, counted from 1, in which every read waits in vain.
    silent: fn(u32) -> bool,
    /// Reports an impossible sample rate for the first stream.
    lies: bool,
    starts: u32,
    tuned: usize,
    position: Option<usize>,
}

impl Air {
    fn new(loss: Option<(usize, usize)>) -> Self {
        // Rendering takes longer than decoding: once for all tests.
        static STREAMS: OnceLock<Vec<(Frequency, Arc<Vec<Sample>>)>> = OnceLock::new();
        let streams = STREAMS.get_or_init(|| {
            let render = |(center, (carrier, scene)): (Frequency, (Frequency, Scene))| {
                let carrier_hz = carrier.offset_from(center).unwrap() as f64;
                let symbols = SYMBOL_RATE_HZ * DWELL.as_secs_f64() + 10.0;
                let samples = Scene {
                    carrier_hz,
                    ..scene
                }
                .render(symbols);
                (center, Arc::new(samples))
            };
            std::thread::scope(|scope| {
                let centers = [mhz(9401), mhz(9411)];
                let threads: Vec<_> = centers
                    .into_iter()
                    .zip(two_cells())
                    .map(|cell| scope.spawn(move || render(cell)))
                    .collect();
                threads.into_iter().map(|t| t.join().unwrap()).collect()
            })
        });
        let points = streams.iter().map(|&(f, _)| FrequencyRange::new(f, f));
        Self {
            capabilities: SourceCapabilities {
                tuning: TuningCapabilities::new(points.map(Result::unwrap).collect()),
                sample_rates_hz: vec![RATE..=RATE],
                gain: GainCapabilities::default(),
                native_format: SampleFormat::Cf32Le,
                correction_ppm: None,
            },
            streams: streams.clone(),
            loss,
            silent: |_| false,
            lies: false,
            starts: 0,
            tuned: 0,
            position: None,
        }
    }
}

impl IqSource for Air {
    fn capabilities(&self) -> &SourceCapabilities {
        &self.capabilities
    }

    fn configure(&mut self, config: &StreamConfig) -> Result<AppliedConfig, SourceError> {
        assert_eq!(self.position, None, "configured while running");
        let center = config.center_frequency;
        self.tuned = self.streams.iter().position(|s| s.0 == center).unwrap();
        Ok(AppliedConfig {
            center_frequency: center,
            sample_rate_hz: if self.lies && self.starts == 0 {
                1.0
            } else {
                f64::from(config.sample_rate_hz)
            },
            gain: None,
            correction_ppm: 0,
        })
    }

    fn start(&mut self) -> Result<(), SourceError> {
        self.position = Some(0);
        self.starts += 1;
        Ok(())
    }

    fn read(&mut self, buf: &mut [Sample], timeout: Duration) -> Result<ReadInfo, SourceError> {
        let mut position = self.position.unwrap();
        if (self.silent)(self.starts) {
            std::thread::sleep(timeout);
            return Err(SourceError::Timeout);
        }
        let mut end = self.streams[self.tuned].1.len();
        let mut discontinuity = None;
        if let Some((after, lost)) = self.loss {
            if position == after {
                position += lost;
                discontinuity = Some(Discontinuity {
                    lost_samples: Some(lost as u64),
                });
            } else if position < after {
                end = after;
            }
        }
        let samples = buf.len().min(end.saturating_sub(position));
        if samples == 0 {
            return Err(SourceError::EndOfStream);
        }
        buf[..samples].copy_from_slice(&self.streams[self.tuned].1[position..position + samples]);
        self.position = Some(position + samples);
        Ok(ReadInfo {
            samples,
            first_sample: position as u64,
            discontinuity,
        })
    }

    fn stop(&mut self) -> Result<(), SourceError> {
        self.position = None;
        Ok(())
    }
}

/// Calls a function before every start of a stream, which may fail or panic.
struct Hooked<S, F> {
    source: S,
    before_start: F,
    dropped: Arc<AtomicBool>,
}

impl<S, F> Hooked<S, F> {
    fn new(source: S, before_start: F) -> Self {
        Self {
            source,
            before_start,
            dropped: Arc::default(),
        }
    }
}

impl<S: IqSource, F: FnMut() -> Result<(), SourceError> + Send> IqSource for Hooked<S, F> {
    fn capabilities(&self) -> &SourceCapabilities {
        self.source.capabilities()
    }
    fn configure(&mut self, config: &StreamConfig) -> Result<AppliedConfig, SourceError> {
        self.source.configure(config)
    }
    fn start(&mut self) -> Result<(), SourceError> {
        (self.before_start)()?;
        self.source.start()
    }
    fn read(&mut self, buf: &mut [Sample], timeout: Duration) -> Result<ReadInfo, SourceError> {
        self.source.read(buf, timeout)
    }
    fn stop(&mut self) -> Result<(), SourceError> {
        self.source.stop()
    }
}

impl<S, F> Drop for Hooked<S, F> {
    fn drop(&mut self) {
        // Closing a device takes time.
        std::thread::sleep(Duration::from_millis(30));
        self.dropped.store(true, Ordering::SeqCst);
    }
}

fn config() -> ScanConfig {
    let mut config = ScanConfig::new(vec![BAND]);
    config.survey.sample_rate_hz = RATE;
    config.survey.dwell = Duration::from_millis(40);
    config.dwell = DWELL;
    config
}

fn start(config: &ScanConfig, source: impl IqSource + 'static) -> (scan::ScanHandle, scan::Events) {
    let plan = config.plan(source.capabilities()).unwrap();
    scan::start(plan, Box::new(source)).unwrap()
}

/// Channel and identity code of all cells, ascending.
fn found(result: &ScanResult) -> Vec<(u16, u8)> {
    let mut cells: Vec<_> = result
        .cells
        .iter()
        .map(|cell| (cell.key.arfcn.get(), cell.key.bsic.get()))
        .collect();
    cells.sort_unstable();
    cells
}

const BOTH: [(u16, u8); 2] = [(25, 43), (31, 12)];

#[test]
fn a_scan_reports_the_cells_with_their_identity() {
    let (handle, events) = start(&config(), Air::new(None));
    let events: Vec<_> = events.collect();
    let state = handle.state();
    let result = handle.join();
    assert!(matches!(result.reason, FinishReason::Completed));
    assert_eq!(found(&result), BOTH);
    for cell in &result.cells {
        // As decoded by Wireshark.
        let area = cell.location_area().unwrap();
        assert_eq!(area.mcc.to_string(), "001");
        assert_eq!(area.mnc.to_string(), "00");
        assert_eq!((area.lac, cell.cell_identity()), (40501, Some(57457)));
        let neighbours = cell.neighbours().unwrap();
        let arfcns: Vec<u16> = neighbours.arfcns.iter().map(|a| a.get()).collect();
        assert_eq!((arfcns, neighbours.complete), (vec![922, 943], true));
        assert_eq!(cell.quality.blocks, 3);
        assert_eq!(cell.quality.blocks_decoded, 3);
        assert_eq!(cell.quality.messages_rejected, 0);
        // No noise to speak of: the frequency is right within some 10 Hz.
        assert!(cell.offset_hz.abs() < 50.0, "{} Hz", cell.offset_hz);
        assert!(cell.level.unwrap().above_floor_db > 10.0);
    }
    assert_eq!(result.untunable.len(), BAND.channel_count() - 8);
    assert_eq!(result.statistics.lost_samples, 0);
    assert!(result.duration > Duration::ZERO);

    // The events tell the same, in a sensible order.
    let sequence: Vec<u64> = events.iter().map(|e| e.sequence).collect();
    assert!(sequence.is_sorted_by(|a, b| a < b));
    assert!(matches!(
        events[0].event,
        ScanEvent::Started { hops: 2, .. }
    ));
    let last = events.last().unwrap();
    assert!(matches!(
        last.event,
        ScanEvent::Finished(FinishReason::Completed)
    ));
    assert_eq!(state.sequence, last.sequence);
    assert!(matches!(state.activity, Activity::Finished(_)));
    let position =
        |wanted: &dyn Fn(&ScanEvent) -> bool| events.iter().position(|e| wanted(&e.event)).unwrap();
    for (arfcn, _) in BOTH {
        let candidate = position(&|e| {
            matches!(e, ScanEvent::CarrierCandidate { candidate, .. }
                if candidate.channel.arfcn.get() == arfcn)
        });
        let cell = position(&|e| e.cell().is_some_and(|key| key.arfcn.get() == arfcn));
        assert!(candidate < cell);
    }
}

#[test]
fn every_channel_can_be_decoded() {
    let mut config = config();
    config.channels = ChannelSelection::All;
    // Nothing is a candidate.
    config.detection.threshold_db = 100.0;
    let (handle, _events) = start(&config, Air::new(None));
    let result = handle.join();
    assert!(result.candidates.is_empty());
    assert_eq!(found(&result), BOTH);
    assert_eq!(result.statistics.channels_decoded, 8);
    assert!(result.cells.iter().all(|cell| cell.level.is_some()));
}

/// The loss falls into the second of three BCCH blocks. The bursts before and
/// after it keep their own timing, and nothing false comes out.
#[test]
fn cells_survive_lost_samples() {
    let frame = 1250.0 / SYMBOL_RATE_HZ * f64::from(RATE);
    let start_of_block = Scene::default().delay_symbols / 1250.0 + 51.0 + 2.0;
    let after = (frame * (start_of_block + 2.0)) as usize;
    let (handle, events) = start(&config(), Air::new(Some((after, 777))));
    let warnings: Vec<_> = events
        .filter_map(|e| match e.event {
            ScanEvent::Warning { kind, count, .. } => Some((kind, count)),
            _ => None,
        })
        .collect();
    let result = handle.join();
    // The survey ends before the loss.
    assert_eq!(warnings, [(WarningKind::SamplesLost, 1); 2]);
    assert_eq!(result.statistics.breaks, 2);
    assert_eq!(result.statistics.lost_samples, 2 * 777);
    assert_eq!(found(&result), BOTH);
    for cell in &result.cells {
        assert_eq!(cell.quality.receptions, 2);
        assert_eq!((cell.quality.blocks, cell.quality.blocks_decoded), (2, 2));
    }
}

/// The worst case for a source that keeps its promises: every read blocks for
/// its whole timeout.
#[test]
fn a_blocked_source_can_be_cancelled() {
    let mut config = config();
    config.survey.stall_timeout = Duration::from_secs(60);
    let source = MockSource::new(mhz(9401), vec![MockStep::Stall; 600]).with_sample_rate(RATE);
    let source = Hooked::new(source, || Ok(()));
    let dropped = Arc::clone(&source.dropped);
    let (handle, mut events) = start(&config, source);
    assert!(matches!(
        events.recv().unwrap().event,
        ScanEvent::Started { .. }
    ));
    std::thread::sleep(Duration::from_millis(150));
    let asked = Instant::now();
    handle.cancel();
    handle.cancel();
    let last = events.by_ref().last().unwrap();
    let latency = asked.elapsed();
    // The source has been released by then.
    assert!(dropped.load(Ordering::SeqCst));
    assert!(matches!(
        last.event,
        ScanEvent::Finished(FinishReason::Cancelled)
    ));
    // A read of 100 ms, and twice the allowance for a loaded machine.
    let bound = Duration::from_millis(100) + 2 * READ_OVERHEAD;
    assert!(latency < bound, "{latency:?}");
    let ended = events.recv_timeout(Duration::ZERO);
    assert_eq!(ended.unwrap_err(), RecvError::Finished);
}

#[test]
fn dropping_the_handle_ends_the_scan() {
    let mut config = config();
    config.mode = ScanMode::Continuous {
        revisit: Duration::ZERO,
    };
    let source = Hooked::new(Air::new(None), || Ok(()));
    let dropped = Arc::clone(&source.dropped);
    let (handle, events) = start(&config, source);
    drop(events);
    drop(handle);
    assert!(dropped.load(Ordering::SeqCst));
}

/// Nobody reads for many passes. What waits stays bounded, and no cell and no
/// milestone is lost.
#[test]
fn a_slow_consumer_neither_blocks_nor_loses_cells() {
    let mut config = config();
    config.mode = ScanMode::Continuous {
        revisit: Duration::ZERO,
    };
    let (handle, mut events) = start(&config, Air::new(Some((300_000, 10))));
    while handle.state().progress.is_none_or(|p| p.pass < 6) {
        std::thread::sleep(Duration::from_millis(5));
    }
    handle.cancel();
    while !matches!(handle.state().activity, Activity::Finished(_)) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let waiting: Vec<_> = events.try_iter().collect();
    assert!(events.recv().is_none());
    let result = handle.join();
    assert_eq!(found(&result), BOTH);

    let mut kinds = HashMap::new();
    for event in &waiting {
        *kinds
            .entry(std::mem::discriminant(&event.event))
            .or_insert(0) += 1;
    }
    let count =
        |wanted: fn(&ScanEvent) -> bool| waiting.iter().filter(|e| wanted(&e.event)).count();
    assert_eq!(count(|e| matches!(e, ScanEvent::Started { .. })), 1);
    assert_eq!(count(|e| matches!(e, ScanEvent::Progress(_))), 1);
    assert_eq!(count(|e| matches!(e, ScanEvent::PassFinished { .. })), 1);
    assert_eq!(count(|e| matches!(e, ScanEvent::CellDiscovered(_))), 2);
    assert_eq!(count(|e| matches!(e, ScanEvent::CellUpdated(_))), 2);
    assert_eq!(count(|e| matches!(e, ScanEvent::Finished(_))), 1);
    // One per channel and one per hop, however many passes there were.
    let candidates = count(|e| matches!(e, ScanEvent::CarrierCandidate { .. }));
    assert!((2..=8).contains(&candidates));
    assert_eq!(count(|e| matches!(e, ScanEvent::Warning { .. })), 2);
    assert!(waiting.len() <= 18, "{kinds:?}");
    // The counts of the warnings were added up.
    let warnings: u64 = waiting
        .iter()
        .filter_map(|e| match e.event {
            ScanEvent::Warning { count, .. } => Some(count),
            _ => None,
        })
        .sum();
    assert_eq!(warnings, result.statistics.breaks);
    assert!(warnings >= 10);
    // A cell is discovered before it is updated, and the update is the latest.
    let channels: HashSet<_> = result.candidates.iter().map(|c| c.1.channel).collect();
    assert_eq!(channels.len(), result.candidates.len());
    let mut discovered = HashSet::new();
    for event in &waiting {
        match &event.event {
            ScanEvent::CellDiscovered(cell) => assert!(discovered.insert(cell.key)),
            ScanEvent::CellUpdated(cell) => {
                assert!(discovered.contains(&cell.key));
                assert!(result.cells.contains(cell));
            }
            _ => {}
        }
    }
}

#[test]
fn channels_are_not_decoded_again_too_soon() {
    let mut config = config();
    config.mode = ScanMode::Continuous {
        revisit: Duration::from_secs(3600),
    };
    let (handle, events) = start(&config, Air::new(None));
    let mut passes = 0;
    for event in events {
        if let ScanEvent::PassFinished { pass } = event.event {
            passes = pass;
            if pass == 3 {
                handle.cancel();
            }
        }
    }
    let result = handle.join();
    assert!(passes >= 3);
    assert!(result.cells.iter().all(|c| c.quality.receptions == 1));
}

#[test]
fn a_paused_scan_stops_the_source_and_goes_on() {
    let starts = Arc::new(AtomicU32::new(0));
    let counter = Arc::clone(&starts);
    let source = Hooked::new(Air::new(None), move || {
        counter.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let mut config = config();
    config.mode = ScanMode::Continuous {
        revisit: Duration::ZERO,
    };
    let (handle, mut events) = start(&config, source);
    let mut wait = |wanted: fn(&ScanEvent) -> bool| {
        events.by_ref().find(|e| wanted(&e.event)).unwrap();
    };
    wait(|e| matches!(e, ScanEvent::CellDiscovered(_)));
    handle.pause();
    wait(|e| matches!(e, ScanEvent::Paused));
    assert!(matches!(handle.state().activity, Activity::Paused));
    let before = starts.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(starts.load(Ordering::SeqCst), before);
    assert!(!handle.state().cells.is_empty());
    handle.resume();
    wait(|e| matches!(e, ScanEvent::Resumed));
    wait(|e| matches!(e, ScanEvent::PassFinished { .. }));
    assert!(starts.load(Ordering::SeqCst) > before);
    // A paused scan can be cancelled.
    handle.pause();
    wait(|e| matches!(e, ScanEvent::Paused));
    handle.cancel();
    let result = handle.join();
    assert!(matches!(result.reason, FinishReason::Cancelled));
    assert_eq!(found(&result), BOTH);
    assert!(!events.any(|e| matches!(e.event, ScanEvent::Resumed)));
}

fn failure(result: &ScanResult) -> &ScanError {
    match &result.reason {
        FinishReason::Failed(error) => error,
        other => panic!("{other:?}"),
    }
}

/// The fourth stream is the second one for decoding: one cell is known.
#[test]
fn a_lost_device_ends_the_scan_with_what_was_found() {
    let mut starts = 0;
    let source = Hooked::new(Air::new(None), move || {
        starts += 1;
        if starts == 4 {
            return Err(SourceError::DeviceLost("unplugged".into()));
        }
        Ok(())
    });
    let (handle, _events) = start(&config(), source);
    let result = handle.join();
    assert!(matches!(
        failure(&result),
        ScanError::Source(SourceError::DeviceLost(_))
    ));
    assert_eq!(result.cells.len(), 1);
}

#[test]
fn a_panicking_worker_ends_the_scan_with_what_was_found() {
    let mut starts = 0;
    let source = Hooked::new(Air::new(None), move || {
        starts += 1;
        // The panic can overtake the result of the hop before.
        if starts == 5 {
            panic!("broken driver");
        }
        Ok(())
    });
    let mut config = config();
    config.mode = ScanMode::Continuous {
        revisit: Duration::ZERO,
    };
    let (handle, events) = start(&config, source);
    let last = events.last().unwrap();
    assert!(matches!(
        last.event,
        ScanEvent::Finished(FinishReason::Failed(_))
    ));
    let result = handle.join();
    let ScanError::Panicked { thread, message } = failure(&result) else {
        panic!("{:?}", result.reason);
    };
    assert_eq!(
        (*thread, message.as_str()),
        ("acquisition", "broken driver")
    );
    assert_eq!(found(&result), BOTH);
}

#[test]
fn a_stalled_hop_is_left_out_but_a_silent_source_fails() {
    let stalls = |result: &ScanResult, events: scan::Events| {
        let stalled = |e: &scan::Event| matches!(e.event, ScanEvent::Warning { kind, .. } if kind == WarningKind::Stalled);
        assert_eq!(
            events.filter(stalled).count(),
            2.min(result.statistics.failed_hops) as usize
        );
        result.statistics.failed_hops
    };
    let mut config = config();
    config.survey.stall_timeout = Duration::from_millis(10);

    // The survey of the first hop: its cell is missed, the other one is not.
    let mut source = Air::new(None);
    source.silent = |n| n == 1;
    let (handle, events) = start(&config, source);
    let result = handle.join();
    assert!(matches!(result.reason, FinishReason::Completed));
    assert_eq!(found(&result), BOTH[1..]);
    assert_eq!(stalls(&result, events), 1);

    // Silence from the last hop of the first pass on: given up at the third
    // stall in a row, before the second survey is over.
    config.mode = ScanMode::Continuous {
        revisit: Duration::ZERO,
    };
    let mut source = Air::new(None);
    source.silent = |n| n >= 4;
    let (handle, events) = start(&config, source);
    let result = handle.join();
    assert!(matches!(failure(&result), ScanError::Stalled));
    assert_eq!(result.cells.len(), 1);
    assert_eq!(stalls(&result, events), 3);

    // One hop of every pass: never three in a row.
    let mut source = Air::new(None);
    source.silent = |n| n % 3 == 1;
    let (handle, mut events) = start(&config, source);
    let fifth = |e: &scan::Event| matches!(e.event, ScanEvent::PassFinished { pass } if pass >= 5);
    assert!(events.any(|e| fifth(&e)));
    handle.cancel();
    let result = handle.join();
    assert!(matches!(result.reason, FinishReason::Cancelled));
    assert!(result.statistics.failed_hops >= 5);

    // Never a sample.
    config.mode = ScanMode::SinglePass;
    let mut source = Air::new(None);
    source.silent = |_| true;
    let (handle, _events) = start(&config, source);
    assert!(matches!(
        failure(&handle.join()),
        ScanError::NothingReceived
    ));
}

/// While one hop fails in processing, the next one is being received. It must
/// not be waited for, which would take a minute here.
#[test]
fn a_failure_ends_the_reception_under_way() {
    let mut config = config();
    config.survey.stall_timeout = Duration::from_secs(60);
    let mut source = Air::new(None);
    source.lies = true;
    source.silent = |n| n == 2;
    let begun = Instant::now();
    let (handle, _events) = start(&config, source);
    assert!(matches!(failure(&handle.join()), ScanError::Processing(_)));
    assert!(begun.elapsed() < Duration::from_secs(10));
}

#[test]
fn an_empty_recording_fails() {
    let empty = MockSource::new(mhz(9401), vec![MockStep::Samples(100)]).with_sample_rate(RATE);
    let (handle, events) = start(&config(), empty);
    let short = |e: &scan::Event| matches!(e.event, ScanEvent::Warning { kind, .. } if kind == WarningKind::TooShort);
    assert_eq!(events.filter(short).count(), 1);
    assert!(matches!(
        failure(&handle.join()),
        ScanError::NothingReceived
    ));
}

#[test]
fn spectra_and_progress_are_available_while_scanning() {
    let (handle, events) = start(&config(), Air::new(None));
    let mut phases = Vec::new();
    for event in events {
        if let ScanEvent::Progress(progress) = event.event {
            assert!(progress.hops_done <= progress.hops);
            phases.push(progress.phase);
            if progress.hops_done == progress.hops && progress.phase == Phase::Survey {
                let spectrum = handle.latest_spectrum().unwrap();
                assert_eq!(spectrum.sequence, 2);
                assert_eq!(spectrum.spectrum.center, mhz(9411));
            }
        }
    }
    assert!(phases.is_sorted_by_key(|&phase| phase == Phase::Decode));
    assert!(phases.contains(&Phase::Decode));
    let known = Arfcn::new(25).unwrap();
    let state = handle.state();
    assert!(state.candidates.iter().any(|c| c.1.channel.arfcn == known));
}
