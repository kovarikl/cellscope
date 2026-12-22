//! Lists the cells whose synchronisation bursts can be decoded in recordings.
//!
//! ```sh
//! cargo run --release -p cellscope-scanner --example synchronise -- [-v] <recording>...
//! ```
//!
//! Tries every E-GSM 900 channel in the received part of each `SigMF`
//! recording, whatever its level. A line stands for all bursts that share a
//! channel, an identity code and one frame count; a cell sends 21 per second.
//! Single bursts are not shown: one in 2000 undecodable ones passes the parity
//! check by chance. `-v` lists every burst with its position in the capture.
//! A development tool until `cellscope scan` exists (M7).

#![allow(clippy::print_stdout, reason = "command-line tool")]

use std::error::Error;
use std::time::Duration;

use cellscope_gsm::Band;
use cellscope_gsm::phy::{ChannelSelector, SYMBOL_RATE_HZ};
use cellscope_gsm::sync::{Synchronization, same_cell, synchronise};
use cellscope_sdr::sigmf::SigMfSource;
use cellscope_sdr::{IqSource, Sample, SourceError};

fn main() -> Result<(), Box<dyn Error>> {
    let mut paths: Vec<String> = std::env::args().skip(1).collect();
    let verbose = paths.first().is_some_and(|a| a == "-v");
    if verbose {
        paths.remove(0);
    }
    if paths.is_empty() {
        return Err("usage: synchronise [-v] <recording>...".into());
    }
    println!("recording               MHz ARFCN BSIC (NCC BCC)  bursts  first FN  offset Hz   fit");
    for path in &paths {
        list(path, verbose)?;
    }
    Ok(())
}

fn list(path: &str, verbose: bool) -> Result<(), Box<dyn Error>> {
    let mut source = SigMfSource::open(path)?;
    let config = source.default_config();
    let applied = source.configure(&config)?;
    source.start()?;
    let mut samples = Vec::new();
    let mut buffer = vec![Sample::default(); 1 << 16];
    loop {
        let info = match source.read(&mut buffer, Duration::from_secs(1)) {
            Err(SourceError::EndOfStream) => break,
            result => result?,
        };
        if info.discontinuity.is_some() && !samples.is_empty() {
            return Err("recordings with losses are not supported".into());
        }
        samples.extend_from_slice(&buffer[..info.samples]);
    }

    let name = path.rsplit('/').next().unwrap_or(path);
    let name = name.trim_end_matches(".sigmf-meta");
    for arfcn in Band::EGsm900.arfcns() {
        let Some(carrier) = Band::EGsm900.downlink(arfcn) else {
            continue;
        };
        let offset_hz = i32::try_from(carrier.offset_from(applied.center_frequency).unwrap_or(0));
        let Ok(offset_hz) = offset_hz.map(f64::from) else {
            continue;
        };
        let Ok(mut selector) = ChannelSelector::new(offset_hz, applied.sample_rate_hz) else {
            continue;
        };
        let mut baseband = Vec::new();
        selector.process(&samples, &mut baseband);
        let mut cells: Vec<Vec<Synchronization>> = Vec::new();
        for s in synchronise(&baseband) {
            match cells.iter_mut().find(|cell| same_cell(&cell[0], &s)) {
                Some(cell) => cell.push(s),
                None => cells.push(vec![s]),
            }
        }
        for cell in cells.iter().filter(|cell| cell.len() > 1) {
            let count = f64::from(u32::try_from(cell.len())?);
            let mean = |f: fn(&Synchronization) -> f64| cell.iter().map(f).sum::<f64>() / count;
            let first = cell[0].information;
            println!(
                "{name:<20} {:6.1} {:>5} {:>4} ({} {})      {:>5} {:>9} {:>10.0} {:>5.2}",
                f64::from(u32::try_from(carrier.as_hz())?) / 1e6,
                arfcn.get(),
                first.bsic.get(),
                first.bsic.ncc(),
                first.bsic.bcc(),
                cell.len(),
                first.frame_number.get(),
                mean(|s| s.offset_hz),
                mean(|s| s.fit),
            );
            if verbose {
                for s in cell {
                    let ms = s.start / f64::from(4_u8) / SYMBOL_RATE_HZ * 1e3;
                    println!(
                        "    {ms:9.4} ms  FN {:>7}  T3 {:>2}  {:>7.0} Hz  fit {:.3}",
                        s.information.frame_number.get(),
                        s.information.frame_number.t3(),
                        s.offset_hz,
                        s.fit
                    );
                }
            }
        }
    }
    Ok(())
}
