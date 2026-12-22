//! Integrity check of the committed CI sample `fixtures/synthetic/ci-tone`.
//!
//! This only proves the fixture reaches CI unmodified (e.g. no line-ending
//! conversion) and matches its description. Reading it through a `SigMF` source
//! arrives with M1.

use cellscope_sdr::SampleFormat;

const DATA: &[u8] = include_bytes!("../../../fixtures/synthetic/ci-tone.sigmf-data");
const META: &str = include_str!("../../../fixtures/synthetic/ci-tone.sigmf-meta");

#[test]
fn data_is_a_quarter_sample_rate_tone() {
    assert_eq!(DATA.len(), 4096 * SampleFormat::Cu8.bytes_per_sample());
    // Phases 45, 135, 225, 315 degrees: +90 degrees per sample is a tone at
    // +sample_rate/4. Vector set SDR-TONE-1 in docs/testing/validation.md.
    let expected: [u8; 8] = [192, 192, 63, 192, 63, 63, 192, 63];
    for (i, cycle) in DATA.chunks(8).enumerate() {
        assert_eq!(cycle, expected, "tone cycle {i}");
    }
}

#[test]
fn metadata_declares_the_sample_format() {
    let datatype = format!(
        "\"core:datatype\": \"{}\"",
        SampleFormat::Cu8.sigmf_datatype()
    );
    assert!(META.contains(&datatype), "{META}");
}
