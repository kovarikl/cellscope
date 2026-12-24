//! `scan` and `replay`: one library call, its progress and its result.

use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cellscope_scanner::config::MAX_DWELL;
use cellscope_scanner::scan::{Phase, RecvError};
use cellscope_scanner::{
    ChannelSelection, ConfigError, FinishReason, ScanConfig, ScanEvent, ScanResult, scan,
};
use cellscope_sdr::IqSource;
use cellscope_sdr::sigmf::{Recordings, SigMfSource};

use crate::args::{ReplayArgs, ScanArgs, SelectionArgs};
use crate::live;

/// How often to look for Ctrl-C while nothing happens.
const POLL: Duration = Duration::from_millis(50);

/// Scans with a receiver.
pub(crate) fn live(args: &ScanArgs, interrupted: &AtomicBool) -> Result<ScanResult, String> {
    let receiver = live::open(args.receiver.device)?;
    tracing::info!(receiver = receiver.name, "opened");
    run(&live_config(args), receiver.source, interrupted)
}

fn live_config(args: &ScanArgs) -> ScanConfig {
    let mut config = config(&args.selection);
    config.survey.gain = Some(args.receiver.gain);
    config.survey.correction_ppm = args.receiver.ppm;
    config.survey.sample_rate_hz = args.receiver.sample_rate;
    config.dwell = args.dwell;
    config
}

/// Scans recordings.
pub(crate) fn replay(args: &ReplayArgs, interrupted: &AtomicBool) -> Result<ScanResult, String> {
    let sources = base_names(&args.recordings);
    let sources = sources.iter().map(|path| open(path));
    let sources = sources.collect::<Result<Vec<_>, _>>()?;
    let source = Recordings::new(sources).map_err(|e| e.to_string())?;
    let mut config = config(&args.selection);
    if let Some(rate) = source.capabilities().sample_rates_hz.first() {
        config.survey.sample_rate_hz = *rate.start();
    }
    // Each ends by itself.
    config.dwell = MAX_DWELL;
    run(&config, Box::new(source), interrupted)
}

/// Each recording once, although `recording*` matches both of its files.
fn base_names(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut names: Vec<PathBuf> = Vec::new();
    for path in paths {
        let is_member = path
            .extension()
            .is_some_and(|e| e == "sigmf-meta" || e == "sigmf-data");
        let name = if is_member {
            path.with_extension("")
        } else {
            path.clone()
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

fn open(path: &Path) -> Result<SigMfSource, String> {
    let source = SigMfSource::open(path).map_err(|e| e.to_string())?;
    match source.verify_checksum() {
        Ok(true) => {}
        Ok(false) => tracing::info!(path = %path.display(), "the recording has no checksum"),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    }
    Ok(source)
}

fn config(selection: &SelectionArgs) -> ScanConfig {
    let mut config = ScanConfig::new(selection.band.iter().map(|&band| band.into()).collect());
    if selection.all_channels {
        config.channels = ChannelSelection::All;
    }
    config
}

/// Runs a scan to its end, or until `interrupted` is set, and reports its
/// progress on stderr.
fn run(
    config: &ScanConfig,
    source: Box<dyn IqSource>,
    interrupted: &AtomicBool,
) -> Result<ScanResult, String> {
    let plan = config
        .plan(source.capabilities())
        .map_err(|error| match error {
            ConfigError::NothingTunable => format!("{error} of the band; see --band"),
            error => error.to_string(),
        })?;
    let (handle, mut events) = scan::start(plan, source).map_err(|e| e.to_string())?;
    let progress = Progress::new();
    let mut cancelled = false;
    loop {
        if !cancelled && interrupted.load(Ordering::Relaxed) {
            cancelled = true;
            handle.cancel();
        }
        match events.recv_timeout(POLL) {
            Ok(event) => progress.show(&event.event),
            Err(RecvError::Timeout) => {}
            Err(RecvError::Finished) => break,
        }
    }
    let result = handle.join();
    progress.finish(&result);
    Ok(result)
}

/// Messages for the user on stderr. Failing to write them is not an error.
struct Progress {
    start: Instant,
    /// Whether a line can be replaced by the next one.
    terminal: bool,
}

impl Progress {
    fn new() -> Self {
        Self {
            start: Instant::now(),
            terminal: io::stderr().is_terminal(),
        }
    }

    /// A line that stays.
    fn line(&self, text: &str) {
        let clear = if self.terminal { "\r\x1b[K" } else { "" };
        let seconds = self.start.elapsed().as_secs_f64();
        let _ = writeln!(io::stderr(), "{clear}{seconds:6.1} s  {text}");
    }

    fn show(&self, event: &ScanEvent) {
        match event {
            ScanEvent::Started { hops, untunable } => {
                let skipped = match untunable {
                    0 => String::new(),
                    count => format!("; {count} channels cannot be received"),
                };
                self.line(&format!("scanning {hops} centre frequencies{skipped}"));
            }
            ScanEvent::Progress(p) if self.terminal => {
                let phase = match p.phase {
                    Phase::Survey => "measuring levels",
                    Phase::Decode => "decoding",
                };
                let _ = write!(
                    io::stderr(),
                    "\r\x1b[K{:6.1} s  {phase}: {} of {}",
                    self.start.elapsed().as_secs_f64(),
                    p.hops_done,
                    p.hops
                );
            }
            ScanEvent::CellDiscovered(cell) => self.line(&format!(
                "cell on ARFCN {} ({}), BSIC {}",
                cell.key.arfcn, cell.channel.frequency, cell.key.bsic
            )),
            ScanEvent::Warning {
                kind,
                center,
                count,
            } => self.line(&format!("warning: {kind} at {center} ({count})")),
            _ => {}
        }
    }

    fn finish(&self, result: &ScanResult) {
        let how = match &result.reason {
            FinishReason::Completed => "done",
            FinishReason::Cancelled => "interrupted",
            FinishReason::Failed(_) => "failed",
        };
        let mut text = format!(
            "{how}: {} cells on {} decoded channels",
            result.cells.len(),
            result.statistics.channels_decoded
        );
        if result.statistics.breaks > 0 {
            text += &format!(
                "; {} breaks, {} samples lost",
                result.statistics.breaks, result.statistics.lost_samples
            );
        }
        self.line(&text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::{Cli, Command};
    use cellscope_gsm::Band;
    use cellscope_sdr::{Gain, GainSetting};
    use clap::Parser;

    #[test]
    fn both_files_of_a_recording_are_one() {
        let paths = ["a.sigmf-data", "a.sigmf-meta", "b.1", "a"].map(PathBuf::from);
        assert_eq!(base_names(&paths), ["a", "b.1"].map(PathBuf::from));
    }

    #[test]
    fn the_options_reach_the_scan() {
        let config = |options: &str| {
            let cli = Cli::parse_from(["cellscope", "scan"].into_iter().chain(options.split(' ')));
            let Command::Scan(args) = cli.command else {
                unreachable!("scan")
            };
            live_config(&args)
        };
        let given = config(
            "--band gsm850 --all-channels --gain 20.7 --ppm -3 --sample-rate 1200000 --dwell 1.5",
        );
        assert_eq!(given.bands, [Band::Gsm850]);
        assert_eq!(given.channels, ChannelSelection::All);
        let gain = GainSetting::Manual(Gain::from_tenths_db(207));
        assert_eq!(given.survey.gain, Some(gain));
        assert_eq!(given.survey.correction_ppm, -3);
        assert_eq!(given.survey.sample_rate_hz, 1_200_000);
        assert_eq!(given.dwell, Duration::from_millis(1500));
        // The defaults are those of the library, with a gain.
        let default = config("--band egsm900");
        let library = ScanConfig::new(vec![Band::EGsm900]);
        assert_eq!(default.channels, library.channels);
        assert_eq!(default.dwell, library.dwell);
        assert_eq!(default.survey.sample_rate_hz, library.survey.sample_rate_hz);
        let gain = GainSetting::Manual(Gain::from_tenths_db(400));
        assert_eq!(default.survey.gain, Some(gain));
    }

    #[test]
    fn an_interrupted_scan_gives_a_result() {
        let recording = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/synthetic/two-cells"
        );
        let cli = Cli::parse_from(["cellscope", "replay", recording]);
        let Command::Replay(args) = cli.command else {
            unreachable!("replay")
        };
        let result = replay(&args, &AtomicBool::new(true)).unwrap();
        assert!(matches!(result.reason, FinishReason::Cancelled));
    }
}
