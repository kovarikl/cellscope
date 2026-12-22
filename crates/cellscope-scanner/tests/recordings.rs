//! Detection on real recordings. Opt-in: the recordings are not in Git.
//!
//! ```sh
//! cargo test --release -p cellscope-scanner --test recordings -- --ignored
//! ```
//!
//! needs `fixtures/local/m2-egsm-*`, the 18 captures described in
//! `docs/testing/fixtures.md`.

#![allow(clippy::unwrap_used, reason = "test code")]

use std::path::Path;

use cellscope_gsm::Band;
use cellscope_scanner::{DetectionConfig, Shape, SurveyConfig, SurveyPlan, detect, survey};
use cellscope_sdr::IqSource;
use cellscope_sdr::sigmf::SigMfSource;

/// Vector set GSM-CARRIERS-1 (docs/testing/validation.md): carriers identified
/// by their frequency correction bursts with
/// `scripts/find-fcch-carriers.py`, at least 2.5 dB above the floor, and seen
/// again at another sample rate, which rules out aliases.
const BROADCAST_CARRIERS: [u16; 12] = [977, 987, 992, 999, 1004, 1006, 24, 26, 29, 37, 68, 71];
/// 951.0 MHz shows the bursts of ARFCN 68 as an alias, below a wideband signal.
const ALIAS: u16 = 80;

#[test]
#[ignore = "needs recordings in fixtures/local"]
fn known_broadcast_carriers_are_candidates() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/local");
    let config = SurveyConfig::default();
    let mut levels = Vec::new();
    for i in 0..18 {
        let path = directory.join(format!("m2-egsm-{}", 926_100 + 2000 * i));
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
