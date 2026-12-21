# 0009 — RTL-SDR driver approach

- Status: Proposed — decide in M1 after a hardware spike.
- Date: 2026-12-21

## Context

The RTL-SDR Blog V4 (R828D tuner) needs V4-aware drivers: rtl-sdr.com says
updated drivers are necessary and that otherwise signals may appear at the
wrong frequency. Facts gathered on 2026-12-21:

- **Osmocom librtlsdr** has V4 support since 2.0.0 (`debian/changelog`:
  "add rtl-sdr blog v4 support"). Latest tag v2.0.3 (2026-08-11); Homebrew
  ships 2.0.3. V4 is detected by EEPROM strings "RTLSDRBlog"/"Blog V4"; HF
  below 28.8 MHz is upconverted by 28.8 MHz (`tuner_r82xx.c`). GPL-2.0, C.
- **rtl-sdr-rs** 0.4.5 (2026-12-19): pure Rust port of librtlsdr on `nusb`
  (no libusb, no C toolchain), README claims R828D/Blog V4 support with
  automatic detection, `rtl_sdr_blog` feature. MPL-2.0. ~27k downloads; one
  maintainer. Its 0.4.5 manifest lists `mockall` as a normal dependency, to
  check.
- `rtlsdr` (2016) and `rtlsdr_mt` (2022, GPL-2.0+) bindings are unmaintained.

## Proposed decision

Build `cellscope-rtlsdr` on **rtl-sdr-rs** if an M1 spike on a real V4
confirms: device opens on Linux (and macOS), tuning at E-GSM 900 frequencies
is correct (checked against a known carrier or signal generator), sample
rates up to the chosen rate run without loss, gain table and frequency
correction work. Otherwise fall back to an FFI backend on Osmocom librtlsdr
≥ 2.0.0 (`unsafe` isolated, `pkg-config` discovery).

## Consequences

Pure Rust keeps hardware-enabled CI simple (no native deps). Either way, the
backend sits behind `IqSource`, so swapping it does not affect other crates.
