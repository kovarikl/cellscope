//! Generates `fixtures/synthetic/two-cells`: a recording of two invented cells.
//!
//! ```sh
//! cargo run --release -p cellscope-scanner --example generate_two_cells -- <output base name> [seconds]
//! ```
//!
//! The signal comes from the generator of the GSM crate's tests, which shares no
//! code with the receiver. The messages are invented ones of GSM-SI-WS-1
//! (`docs/testing/validation.md`), whose fields Wireshark has decoded. Country
//! code 001 is that of test networks: no real cell is described.
//!
//! Sines differ in the last bit between platforms, and with them a few samples.
//! The committed file is therefore the reference, not the output of this program.

#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "development tool with constant parameters"
)]

#[path = "../../cellscope-gsm/tests/support/mod.rs"]
#[allow(dead_code, reason = "not everything is needed here")]
mod gsm_signal;

use std::error::Error;
use std::time::SystemTime;

use cellscope_core::Frequency;
use cellscope_sdr::sigmf::{Description, SigMfWriter};
use cellscope_sdr::{AppliedConfig, ReadInfo, Sample, SampleFormat};
use gsm_signal::{SYMBOL_RATE_HZ, Scene};

/// The lowest round rate that decoding accepts, to keep the file small.
const RATE_HZ: f64 = 1_100_000.0;
/// Between ARFCN 2 and 3.
const CENTER_HZ: u64 = 935_500_000;
/// 61 TDMA frames: the BCCH blocks of two 51-multiframes.
const SECONDS: f64 = 0.28;

/// Type 3: cell 57457 in 001-00, area 40501. Type 2: the whole list, ARFCN 922
/// and 943.
const FIRST: [[u8; 23]; 2] = [
    [
        0x49, 0x06, 0x1b, 0xe0, 0x71, 0x00, 0xf1, 0x00, 0x9e, 0x35, 0xab, 0x3c, 0x0a, 0xc6, 0x29,
        0x37, 0x5e, 0x11, 0x9e, 0x2b, 0x2b, 0x2b, 0x2b,
    ],
    [
        0x59, 0x06, 0x1a, 0x8d, 0xcd, 0x15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x5f, 0xea,
        0xc1, 0x3f,
    ],
];
/// Type 3: cell 21158 in 001-011, area 27513. Type 2: a part of the list, ARFCN
/// 610.
const SECOND: [[u8; 23]; 2] = [
    [
        0x49, 0x06, 0x1b, 0x52, 0xa6, 0x00, 0x11, 0x10, 0x6b, 0x79, 0x5b, 0x98, 0x07, 0x8c, 0x12,
        0xc6, 0x0c, 0x0f, 0x57, 0x2b, 0x2b, 0x2b, 0x2b,
    ],
    [
        0x59, 0x06, 0x1a, 0xab, 0x31, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xb5, 0x6a, 0x65,
        0x9a,
    ],
];

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .ok_or("usage: generate_two_cells <output> [seconds]")?;
    let seconds = args.next().map_or(Ok(SECONDS), |text| text.parse())?;
    let scene = Scene {
        sample_rate_hz: RATE_HZ,
        ..Scene::default()
    };
    // ARFCN 1, 935.2 MHz.
    let first = Scene {
        carrier_hz: -300e3,
        error_hz: 400.0,
        bsic: 10,
        first_frame: 51 * 26,
        seed: 1,
        messages: &FIRST,
        ..scene
    };
    // ARFCN 4, 935.8 MHz.
    let second = Scene {
        carrier_hz: 300e3,
        error_hz: -250.0,
        delay_symbols: 700.0,
        bsic: 53,
        first_frame: 51 * 1000,
        seed: 2,
        messages: &SECOND,
        ..scene
    };
    // The second is 6 dB weaker; the sum stays within full scale.
    let (first, second) = (
        first.render(seconds * SYMBOL_RATE_HZ),
        second.render(seconds * SYMBOL_RATE_HZ),
    );
    let samples: Vec<Sample> = first
        .iter()
        .zip(&second)
        .map(|(a, b)| a * 0.24 + b * 0.12)
        .collect();

    let expected = serde_json::json!({
        "cells": [
            { "arfcn": 1, "bsic": 10, "offset_hz": 400, "mcc": "001", "mnc": "00",
              "lac": 40501, "ci": 57457, "neighbours": [922, 943] },
            { "arfcn": 4, "bsic": 53, "offset_hz": -250, "mcc": "001", "mnc": "011",
              "lac": 27513, "ci": 21158, "neighbours": [610] },
        ],
        "established_by": "parameters of the generator; message fields by Wireshark (GSM-SI-WS-1)",
    });
    let applied = AppliedConfig {
        center_frequency: Frequency::from_hz(CENTER_HZ),
        sample_rate_hz: RATE_HZ,
        gain: None,
        correction_ppm: 0,
    };
    let description = Description {
        description: Some("Two invented GSM cells, Es/N0 20 dB. Not a reception.".to_owned()),
        provenance: Some(
            "Synthetic: cellscope-scanner/examples/generate_two_cells.rs, seeds 1 and 2".to_owned(),
        ),
        license: Some("https://spdx.org/licenses/MIT.html".to_owned()),
        expected: Some(expected),
        ..Description::default()
    };
    let start = SystemTime::UNIX_EPOCH;
    let mut writer = SigMfWriter::create(path, SampleFormat::Cu8, applied, start, description)?;
    let info = ReadInfo {
        samples: samples.len(),
        first_sample: 0,
        discontinuity: None,
    };
    writer.write(&info, &samples)?;
    writer.finish()?;
    Ok(())
}
