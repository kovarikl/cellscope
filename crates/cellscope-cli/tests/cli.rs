//! End-to-end tests of the `cellscope` binary.

#![allow(
    clippy::expect_used,
    reason = "test helper: a failure to spawn should abort the test"
)]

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
