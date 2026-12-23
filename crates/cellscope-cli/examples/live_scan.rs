//! Scans a band for GSM cells with a live RTL-SDR.
//!
//! ```sh
//! cargo run --release -p cellscope-cli --features rtlsdr --example live_scan -- \
//!     egsm900 <gain dB> [--all] [--cancel <seconds>] > fixtures/local/cells.txt
//! ```
//!
//! `--all` decodes every channel instead of the candidates; `--cancel` ends the
//! scan early and measures how long that takes. The cells go to stdout. They
//! reveal the place of reception, so never commit or publish them. Progress and
//! totals go to stderr. A development tool until `cellscope scan` exists (M7).

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "command-line tool"
)]

use std::error::Error;
use std::time::{Duration, Instant};

use cellscope_gsm::Band;
use cellscope_rtlsdr::{RtlSdrSource, devices};
use cellscope_scanner::{ChannelSelection, ScanConfig, ScanEvent, scan};
use cellscope_sdr::{Gain, GainSetting, IqSource};

fn main() -> Result<(), Box<dyn Error>> {
    let usage = "usage: live_scan <band> <gain dB> [--all] [--cancel <seconds>]";
    let mut args = std::env::args().skip(1);
    let band = Band::from_id(&args.next().ok_or(usage)?).ok_or("unknown band")?;
    let gain_db: f64 = args.next().ok_or(usage)?.parse()?;
    let mut config = ScanConfig::new(vec![band]);
    let mut cancel_after = None;
    while let Some(option) = args.next() {
        match option.as_str() {
            "--all" => config.channels = ChannelSelection::All,
            "--cancel" => {
                let seconds = args.next().ok_or(usage)?.parse()?;
                cancel_after = Some(Duration::try_from_secs_f64(seconds)?);
            }
            _ => return Err(usage.into()),
        }
    }
    // Out-of-range values saturate and are then rejected by the plan.
    #[allow(clippy::cast_possible_truncation)]
    let tenths = (gain_db * 10.0).round() as i32;
    config.survey.gain = Some(GainSetting::Manual(Gain::from_tenths_db(tenths)));

    let device = devices()?.into_iter().next().ok_or("no RTL-SDR found")?;
    let source = RtlSdrSource::open(device.index)?;
    let plan = config.plan(source.capabilities())?;
    let clock = Instant::now();
    let (handle, events) = scan::start(plan, Box::new(source))?;
    if let Some(delay) = cancel_after {
        std::thread::sleep(delay);
        handle.cancel();
    }
    let asked = Instant::now();
    for event in events {
        let at = clock.elapsed().as_secs_f64();
        match event.event {
            ScanEvent::Progress(p) => {
                eprintln!(
                    "{at:6.2} s  {:?}: {} of {} hops",
                    p.phase, p.hops_done, p.hops
                );
            }
            ScanEvent::Warning {
                kind,
                center,
                count,
            } => eprintln!("{at:6.2} s  {center}: {kind} ({count})"),
            _ => {}
        }
    }
    if cancel_after.is_some() {
        eprintln!("cancelled in {:.1} ms", asked.elapsed().as_secs_f64() * 1e3);
    }
    let result = handle.join();
    println!("ARFCN BSIC  dBFS  offset Hz  bursts  blocks  LAI  CI  neighbours");
    for cell in &result.cells {
        let area = cell
            .location_area()
            .map_or_else(|| "-".into(), |a| format!("{}-{}-{}", a.mcc, a.mnc, a.lac));
        let identity = cell
            .cell_identity()
            .map_or_else(|| "-".into(), |ci| ci.to_string());
        let neighbours = cell
            .neighbours()
            .map_or_else(|| "-".into(), |list| list.arfcns.len().to_string());
        println!(
            "{:>5} {:>4} {:5.1} {:>10.0} {:>7} {:>3}/{:<3}  {area}  {identity}  {neighbours}",
            cell.key.arfcn,
            cell.key.bsic,
            cell.level.map_or(f64::NAN, |level| level.dbfs),
            cell.offset_hz,
            cell.quality.sync_bursts,
            cell.quality.blocks_decoded,
            cell.quality.blocks,
        );
    }
    eprintln!(
        "{:?} after {:.1} s: {} cells ({} with identity), {} candidates, {:?}",
        result.reason,
        result.duration.as_secs_f64(),
        result.cells.len(),
        result
            .cells
            .iter()
            .filter(|cell| cell.cell_identity().is_some())
            .count(),
        result.candidates.len(),
        result.statistics
    );
    Ok(())
}
