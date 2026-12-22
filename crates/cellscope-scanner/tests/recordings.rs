//! Detection and synchronisation on real recordings. Opt-in: the recordings are not in Git.
//!
//! ```sh
//! cargo test --release -p cellscope-scanner --test recordings -- --ignored
//! ```
//!
//! needs `fixtures/local/m2-egsm-*`, `m2-rate256-*` and `m1-survey-*`, the
//! captures described in `docs/testing/fixtures.md`.

#![allow(clippy::panic, clippy::unwrap_used, reason = "test code")]

use std::path::{Path, PathBuf};
use std::time::Duration;

use cellscope_gsm::Band;
use cellscope_gsm::phy::{BASEBAND_RATE_HZ, ChannelSelector};
use cellscope_gsm::sync::{same_cell, synchronise};
use cellscope_scanner::{DetectionConfig, Shape, SurveyConfig, SurveyPlan, detect, survey};
use cellscope_sdr::sigmf::SigMfSource;
use cellscope_sdr::{IqSource, Sample, SourceError};

/// Vector set GSM-CARRIERS-1 (docs/testing/validation.md): carriers identified
/// by their frequency correction bursts with
/// `scripts/find-fcch-carriers.py`, at least 2.5 dB above the floor, and seen
/// again at another sample rate, which rules out aliases.
const BROADCAST_CARRIERS: [u16; 12] = [977, 987, 992, 999, 1004, 1006, 24, 26, 29, 37, 68, 71];
/// 951.0 MHz shows the bursts of ARFCN 68 as an alias, below a wideband signal.
const ALIAS: u16 = 80;

fn recording(name: &str) -> PathBuf {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/local");
    directory.join(name)
}

#[test]
#[ignore = "needs recordings in fixtures/local"]
fn known_broadcast_carriers_are_candidates() {
    let config = SurveyConfig::default();
    let mut levels = Vec::new();
    for i in 0..18 {
        let path = recording(&format!("m2-egsm-{}", 926_100 + 2000 * i));
        let mut source = SigMfSource::open(path).unwrap();
        let plan =
            SurveyPlan::new(Band::EGsm900, source.capabilities(), config.sample_rate_hz).unwrap();
        assert_eq!(plan.hops.len(), 1);
        levels.extend(survey::survey(&mut source, &plan, &config).unwrap().levels);
    }
    assert_eq!(levels.len(), Band::EGsm900.channel_count());

    let candidates = detect::detect(&levels, &DetectionConfig::default());
    let shape = |n: u16| {
        let found = candidates.iter().find(|c| c.channel.arfcn.get() == n);
        found.map(|c| c.shape)
    };
    for n in BROADCAST_CARRIERS {
        assert_eq!(shape(n), Some(Shape::Carrier), "ARFCN {n}");
    }
    assert_ne!(shape(ALIAS), Some(Shape::Carrier));
}

/// Decodes the carrier at `offset_hz` from the centre of a recording and
/// compares with a burst that `scripts/decode-sch.py` (numpy, another method)
/// decoded: identity code, frame number, and start in milliseconds.
fn check_cell(name: &str, offset_hz: f64, bursts: usize, bsic: u8, frame: u32, start_ms: f64) {
    let mut source = SigMfSource::open(recording(name)).unwrap();
    let config = source.default_config();
    let applied = source.configure(&config).unwrap();
    source.start().unwrap();
    let mut selector = ChannelSelector::new(offset_hz, applied.sample_rate_hz).unwrap();
    let (mut buffer, mut baseband) = (vec![Sample::default(); 1 << 16], Vec::new());
    loop {
        match source.read(&mut buffer, Duration::from_secs(1)) {
            Ok(info) => selector.process(&buffer[..info.samples], &mut baseband),
            Err(SourceError::EndOfStream) => break,
            Err(e) => panic!("{name}: {e}"),
        }
    }
    let found = synchronise(&baseband);
    // The two need not start with the same burst: the script misses noisy ones,
    // and Cellscope the one whose frequency correction burst came before the
    // recording started. Frame numbers relate them.
    let first = found.first().unwrap_or_else(|| panic!("{name}: nothing"));
    assert_eq!(first.information.bsic.get(), bsic);
    let later = f64::from(first.information.frame_number.get()) - f64::from(frame);
    let expected_ms = start_ms + later * 120.0 / 26.0;
    // The script gives whole samples, and the centre of bit 0 (half a symbol)
    // instead of its start. Two symbols cover both.
    let error_ms = first.start / BASEBAND_RATE_HZ * 1e3 - expected_ms;
    assert!(error_ms.abs() < 0.0074, "{name}: {error_ms} ms");
    // As many bursts as the script (less one without its frequency
    // correction burst), or more, all from this cell.
    assert!(found.len() >= bursts, "{name}: {} bursts", found.len());
    assert!(found.iter().all(|s| same_cell(first, s)), "{name}");
}

/// Vector set GSM-SCH-REC-1 (docs/testing/validation.md).
///
/// The expected values are not in Git: channels and identity codes together
/// reveal where a recording was made. They are in
/// `fixtures/local/sch-expected.txt`, one carrier per line: recording, offset
/// from the centre in Hz, number of bursts, BSIC, frame number, start in ms.
#[test]
#[ignore = "needs recordings and sch-expected.txt in fixtures/local"]
fn cells_match_the_independent_decoder() {
    let list = std::fs::read_to_string(recording("sch-expected.txt")).unwrap();
    let lines: Vec<&str> = list.lines().filter(|l| !l.starts_with('#')).collect();
    assert!(!lines.is_empty());
    std::thread::scope(|scope| {
        for line in lines {
            scope.spawn(move || {
                let fields: Vec<&str> = line.split_whitespace().collect();
                let [name, offset_hz, bursts, bsic, frame, start_ms] = fields[..] else {
                    panic!("six fields expected: {line}");
                };
                check_cell(
                    name,
                    offset_hz.parse().unwrap(),
                    bursts.parse().unwrap(),
                    bsic.parse().unwrap(),
                    frame.parse().unwrap(),
                    start_ms.parse().unwrap(),
                );
            });
        }
    });
}
