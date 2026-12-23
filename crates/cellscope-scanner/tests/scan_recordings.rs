//! Scans of real recordings against the results of milestones M3 to M5. Opt-in:
//! the recordings are not in Git.
//!
//! ```sh
//! cargo test --release -p cellscope-scanner --test scan_recordings -- --ignored --nocapture
//! ```
//!
//! needs the recordings described in `docs/testing/fixtures.md` and the lists
//! that `examples/synchronise.rs -b` made of them in
//! `fixtures/local/m4-evidence` (vector set GSM-SCAN-REC-1 in
//! `docs/testing/validation.md`). They identify cells, so they are not in Git,
//! and neither the output nor a failure shows anything but counts.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stdout,
    reason = "test code"
)]

#[path = "support/recordings.rs"]
mod recordings;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cellscope_gsm::Band;
use cellscope_gsm::l2::BbisFrame;
use cellscope_gsm::rr::SystemInformation;
use cellscope_scanner::decode::Messages;
use cellscope_scanner::{
    ChannelSelection, FinishReason, ScanConfig, ScanEvent, ScanPlan, ScanResult, scan,
};
use recordings::Recordings;

/// Sets of 18 recordings, one per hop of the band: name, directory, sample rate.
const SETS: [(&str, &str, u32); 3] = [
    ("m2-egsm", "", 2_400_000),
    ("m2-rate256", "", 2_560_000),
    ("m3-live", "live/", 2_400_000),
];

fn local(name: &str) -> PathBuf {
    let root = env!("CARGO_MANIFEST_DIR");
    PathBuf::from(format!("{root}/../../fixtures/local/{name}"))
}

fn centers_khz() -> impl Iterator<Item = u32> {
    (0..18).map(|i| 926_100 + 2000 * i)
}

fn source((name, directory, _): (&str, &str, u32)) -> Recordings {
    let paths: Vec<_> = centers_khz()
        .map(|khz| local(&format!("{directory}{name}-{khz}")))
        .collect();
    Recordings::open(&paths).unwrap().unwrap()
}

fn plan(set: (&str, &str, u32), channels: ChannelSelection, source: &Recordings) -> ScanPlan {
    let mut config = ScanConfig::new(vec![Band::EGsm900]);
    config.survey.sample_rate_hz = set.2;
    config.channels = channels;
    // Up to the end of the recordings.
    config.dwell = Duration::from_secs(3);
    let plan = config.plan(cellscope_sdr::IqSource::capabilities(source));
    let plan = plan.unwrap();
    assert_eq!((plan.hop_count(), plan.untunable().count()), (18, 0));
    plan
}

/// Bursts, blocks, decoded blocks and the latest messages of a cell.
type Summary = (u64, u64, u64, Messages);
/// By ARFCN and BSIC.
type Summaries = BTreeMap<(u16, u8), Summary>;

fn scanned(set: (&str, &str, u32), channels: ChannelSelection) -> (ScanResult, Summaries) {
    let source = source(set);
    let plan = plan(set, channels, &source);
    let (handle, _events) = scan::start(plan, Box::new(source)).unwrap();
    let result = handle.join();
    assert!(matches!(result.reason, FinishReason::Completed));
    let summaries: Summaries = result
        .cells
        .iter()
        .map(|cell| {
            let key = (cell.key.arfcn.get(), cell.key.bsic.get());
            let quality = &cell.quality;
            let counts = (quality.sync_bursts, quality.blocks, quality.blocks_decoded);
            let summary = (counts.0, counts.1, counts.2, cell.messages.clone());
            (key, summary)
        })
        .collect();
    assert_eq!(summaries.len(), result.cells.len());
    (result, summaries)
}

/// What the example found, each channel in the recording whose hop it is in.
/// The example also tried the channels just outside.
fn expected((name, _, _): (&str, &str, u32)) -> Summaries {
    let mut cells = Summaries::new();
    for khz in centers_khz() {
        let list = std::fs::read_to_string(local(&format!("m4-evidence/cs-{name}-{khz}.txt")));
        let list = list.unwrap();
        let inside = |mhz: &str| {
            let offset_khz = mhz.parse::<f64>().unwrap() * 1e3 - f64::from(khz);
            offset_khz.abs() < 950.0
        };
        // The blocks of a cell follow its line.
        let mut current = None;
        for line in list.lines() {
            let fields: Vec<&str> = line.split_whitespace().collect();
            match fields[..] {
                ["BCCH", _, _, _, octets, ..] => {
                    let Some(cell) = current.and_then(|key| cells.get_mut(&key)) else {
                        continue;
                    };
                    cell.1 += 1;
                    if octets == "-" {
                        continue;
                    }
                    cell.2 += 1;
                    let octet = |i| u8::from_str_radix(&octets[i..i + 2], 16).unwrap();
                    let block: Vec<u8> = (0..46).step_by(2).map(octet).collect();
                    let frame = BbisFrame::parse(&block).unwrap();
                    cell.3
                        .insert(SystemInformation::parse(frame.message).unwrap());
                }
                [first, mhz, arfcn, bsic, _, _, bursts, ..] if first.starts_with(name) => {
                    let key = (arfcn.parse().unwrap(), bsic.parse().unwrap());
                    current = inside(mhz).then_some(key);
                    if current.is_some() {
                        let summary = (bursts.parse().unwrap(), 0, 0, Messages::default());
                        assert!(cells.insert(key, summary).is_none());
                    }
                }
                _ => {}
            }
        }
    }
    assert!(!cells.is_empty());
    cells
}

/// One scan does not use more than two cores, so the sets can run side by side.
fn for_each_set(check: fn((&str, &str, u32))) {
    std::thread::scope(|scope| {
        for set in SETS {
            scope.spawn(move || check(set));
        }
    });
}

#[test]
#[ignore = "needs recordings and m4-evidence in fixtures/local"]
fn a_scan_of_all_channels_equals_the_earlier_results() {
    for_each_set(|set| {
        let expected = expected(set);
        let (result, found) = scanned(set, ChannelSelection::All);
        assert_eq!(result.statistics.channels_decoded, 174);
        let missing = expected.keys().filter(|key| !found.contains_key(key));
        assert_eq!(missing.count(), 0, "{}", set.0);
        // More than before: single bursts that a decoded block confirms.
        let extra: Vec<_> = found
            .iter()
            .filter(|(key, _)| !expected.contains_key(key))
            .map(|(_, summary)| summary)
            .collect();
        assert!(extra.iter().all(|s| s.0 == 1 && s.2 > 0), "{}", set.0);
        let different = expected
            .iter()
            .filter(|(key, summary)| found.get(key) != Some(summary));
        assert_eq!(different.count(), 0, "{}", set.0);
        println!(
            "{}: {} cells as before, {} more, {:.1} s",
            set.0,
            expected.len(),
            extra.len(),
            result.duration.as_secs_f64()
        );
    });
}

/// The candidates are a part of all channels, and nothing else differs.
#[test]
#[ignore = "needs recordings and m4-evidence in fixtures/local"]
fn a_scan_of_the_candidates_finds_the_stronger_cells() {
    for_each_set(|set| {
        let expected = expected(set);
        let (result, found) = scanned(set, ChannelSelection::Candidates);
        for (key, summary) in &found {
            let known = expected.get(key);
            assert!(known.is_none_or(|e| e == summary), "{}", set.0);
        }
        let missed: Vec<u64> = expected
            .iter()
            .filter(|(key, _)| !found.contains_key(key))
            .map(|(_, summary)| summary.2)
            .collect();
        println!(
            "{}: {} of {} cells in {} channels, {:.1} s; decoded blocks of the missed: {missed:?}",
            set.0,
            expected.len() - missed.len(),
            expected.len(),
            result.statistics.channels_decoded,
            result.duration.as_secs_f64()
        );
        assert!(missed.len() * 3 <= expected.len(), "{}", set.0);
    });
}

/// Cancels at different moments of the survey and of decoding.
#[test]
#[ignore = "needs recordings in fixtures/local; meaningful in release builds only"]
fn a_busy_scan_is_cancelled_promptly() {
    let set = SETS[2];
    let mut latencies = Vec::new();
    for i in 0..30 {
        let source = source(set);
        let plan = plan(set, ChannelSelection::All, &source);
        let (handle, events) = scan::start(plan, Box::new(source)).unwrap();
        std::thread::sleep(Duration::from_millis(20 + 47 * i));
        let asked = Instant::now();
        handle.cancel();
        let last = events.last().unwrap();
        latencies.push(asked.elapsed());
        assert!(matches!(
            last.event,
            ScanEvent::Finished(FinishReason::Cancelled)
        ));
    }
    latencies.sort();
    println!(
        "cancelled after {:?} (median), {:?} (longest of {})",
        latencies[latencies.len() / 2],
        latencies[latencies.len() - 1],
        latencies.len()
    );
    assert!(latencies[latencies.len() - 1] < Duration::from_millis(300));
}
