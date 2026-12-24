//! End-to-end tests of the `cellscope` binary.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "test helpers: a failure should abort the test"
)]

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

fn cellscope(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cellscope"))
        .args(args)
        .output()
        .expect("failed to run cellscope binary")
}

#[test]
fn arfcn_prints_downlink_frequency() {
    let out = cellscope(&["arfcn", "1", "--band", "pgsm900"]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("uplink:   890.200 MHz"), "{stdout}");
    assert!(stdout.contains("downlink: 935.200 MHz"), "{stdout}");
}

#[test]
fn arfcn_outside_band_fails() {
    let out = cellscope(&["arfcn", "0", "--band", "pgsm900"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not defined in P-GSM 900"));
}

#[test]
fn bands_lists_every_band() {
    let out = cellscope(&["bands"]);
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    for id in [
        "gsm450", "gsm850", "pgsm900", "egsm900", "rgsm900", "ergsm900", "dcs1800", "pcs1900",
    ] {
        assert!(stdout.contains(id), "missing {id} in:\n{stdout}");
    }
    assert!(stdout.contains("0-124, 975-1023"), "{stdout}");
}

/// Two invented cells (vector set CLI-REPLAY-1 in docs/testing/validation.md).
const TWO_CELLS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/synthetic/two-cells"
);

/// Runs a command that must succeed and returns its output.
fn stdout(args: &[&str]) -> String {
    let out = cellscope(args);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stderr: {stderr}");
    String::from_utf8(out.stdout).expect("output is UTF-8")
}

/// Runs a command that must fail without output and returns the complaint.
fn failure(args: &[&str]) -> String {
    let out = cellscope(args);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    String::from_utf8(out.stderr).expect("messages are UTF-8")
}

/// The fields, apart from levels and offsets, are the parameters of the
/// generator and what Wireshark reads in the messages.
#[test]
fn replay_prints_a_table_of_the_cells() {
    let table = stdout(&["replay", TWO_CELLS]);
    let rows: Vec<Vec<&str>> = table
        .lines()
        .map(|line| line.split_whitespace().collect())
        .collect();
    assert_eq!(rows.len(), 3, "{table}");
    // Without level and offset.
    let fixed = |row: &[&str]| [&row[..4], &row[6..]].concat().join(" ");
    assert_eq!(fixed(&rows[1]), "1 935.200 MHz 10 001 00 40501 57457 2/2 2");
    assert_eq!(
        fixed(&rows[2]),
        "4 935.800 MHz 53 001 011 27513 21158 2/2 1+"
    );
    // The generator puts the carriers 400 Hz above and 250 Hz below.
    for (row, offset) in [(&rows[1], 400), (&rows[2], -250)] {
        let measured: i32 = row[5].parse().expect("a number");
        assert!((measured - offset).abs() < 20, "{measured}");
    }
}

#[test]
fn replay_accepts_every_name_of_a_recording() {
    let expected = stdout(&["replay", TWO_CELLS]);
    let (meta, data) = (
        format!("{TWO_CELLS}.sigmf-meta"),
        format!("{TWO_CELLS}.sigmf-data"),
    );
    assert_eq!(stdout(&["replay", &meta]), expected);
    // As from a pattern that matches both files.
    assert_eq!(stdout(&["replay", &data, &meta]), expected);
}

#[test]
fn all_channels_can_be_decoded() {
    let out = cellscope(&["replay", "--all-channels", TWO_CELLS]);
    assert!(out.status.success());
    let progress = String::from_utf8_lossy(&out.stderr);
    assert!(
        progress.contains("2 cells on 4 decoded channels"),
        "{progress}"
    );
}

#[test]
fn what_cannot_be_scanned_is_explained() {
    let missing = failure(&["replay", "no-such-recording"]);
    assert!(
        missing.contains("no-such-recording.sigmf-meta"),
        "{missing}"
    );
    let band = failure(&["replay", "--band", "gsm850", TWO_CELLS]);
    assert!(band.contains("--band"), "{band}");
    let overlap = failure(&["replay", "--band", "pgsm900,egsm900", TWO_CELLS]);
    assert!(overlap.contains("overlap"), "{overlap}");
    // Usage errors have the status of clap.
    assert_eq!(cellscope(&["replay"]).status.code(), Some(2));
    assert_eq!(
        cellscope(&["scan", "--gain", "loud"]).status.code(),
        Some(2)
    );
}

#[cfg(not(feature = "rtlsdr"))]
#[test]
fn a_build_without_a_driver_says_so() {
    let message = failure(&["scan"]);
    assert!(message.contains("--features rtlsdr"), "{message}");
}

#[test]
fn damaged_recordings_are_rejected() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("damaged");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let copy = dir.join("copy");
    let mut data = fs::read(format!("{TWO_CELLS}.sigmf-data")).unwrap();
    data[1000] ^= 1;
    fs::write(copy.with_extension("sigmf-data"), data).unwrap();
    fs::copy(
        format!("{TWO_CELLS}.sigmf-meta"),
        copy.with_extension("sigmf-meta"),
    )
    .unwrap();
    let message = failure(&["replay", copy.to_str().unwrap()]);
    assert!(message.contains("core:sha512"), "{message}");
}
