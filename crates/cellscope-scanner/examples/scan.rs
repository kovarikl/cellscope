//! Scans E-GSM 900 in recordings with one library call.
//!
//! ```sh
//! cargo run --release -p cellscope-scanner --example scan -- [-a] <recording>...
//! ```
//!
//! The recordings, one per centre frequency, stand for a receiver that can be
//! tuned to each. `-a` decodes every channel instead of the candidates. The
//! output identifies cells: never commit it. Progress and totals go to stderr.
//! A development tool until `cellscope scan` exists (M7).

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "command-line tool"
)]

use std::error::Error;
use std::time::Duration;

use cellscope_gsm::Band;
use cellscope_scanner::{ChannelSelection, ScanConfig, ScanEvent, scan};
use cellscope_sdr::IqSource;
use cellscope_sdr::sigmf::{Recordings, SigMfSource};

fn main() -> Result<(), Box<dyn Error>> {
    let (options, paths): (Vec<String>, Vec<String>) =
        std::env::args().skip(1).partition(|a| a.starts_with('-'));
    if paths.is_empty() || options.iter().any(|a| a != "-a") {
        return Err("usage: scan [-a] <recording>...".into());
    }
    let sources = paths.iter().map(SigMfSource::open);
    let source = Recordings::new(sources.collect::<Result<_, _>>()?)?;
    let mut config = ScanConfig::new(vec![Band::EGsm900]);
    if let Some(rate) = source.capabilities().sample_rates_hz.first() {
        config.survey.sample_rate_hz = *rate.start();
    }
    // Up to the end of the recordings.
    config.dwell = Duration::from_secs(5);
    if !options.is_empty() {
        config.channels = ChannelSelection::All;
    }
    let plan = config.plan(source.capabilities())?;
    let (handle, events) = scan::start(plan, Box::new(source))?;
    for event in events {
        match event.event {
            ScanEvent::Progress(p) => {
                eprintln!("{:?}: {} of {} hops", p.phase, p.hops_done, p.hops);
            }
            ScanEvent::Warning {
                kind,
                center,
                count,
            } => eprintln!("{center}: {kind} ({count})"),
            _ => {}
        }
    }
    let result = handle.join();
    println!("ARFCN BSIC  dBFS  bursts  blocks  MCC MNC   LAC    CI  neighbours");
    for cell in &result.cells {
        let area = cell.location_area();
        let area = area.map_or_else(
            || "  -   -     -".into(),
            |a| format!("{} {:>3} {:>5}", a.mcc, a.mnc.to_string(), a.lac),
        );
        let identity = cell
            .cell_identity()
            .map_or_else(|| "-".into(), |ci| ci.to_string());
        let neighbours = cell
            .neighbours()
            .map_or_else(|| "-".into(), |list| list.arfcns.len().to_string());
        println!(
            "{:>5} {:>4} {:5.1} {:>7} {:>3}/{:<3}  {area} {identity:>5}  {neighbours}",
            cell.key.arfcn,
            cell.key.bsic,
            cell.level.map_or(f64::NAN, |level| level.dbfs),
            cell.quality.sync_bursts,
            cell.quality.blocks_decoded,
            cell.quality.blocks,
        );
    }
    eprintln!(
        "{:?} after {:.1} s: {} cells, {} candidates, {:?}",
        result.reason,
        result.duration.as_secs_f64(),
        result.cells.len(),
        result.candidates.len(),
        result.statistics
    );
    Ok(())
}
