# 0009 — RTL-SDR driver approach

- Status: Accepted, after a spike on a Blog V4 (macOS). Linux is untested.
- Date: 2026-12-21, decided 2026-12-22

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

## Decision

Build `cellscope-rtlsdr` on **rtl-sdr-rs 0.4.5**. The conditions set for the
spike, and what was observed (details and numbers:
`docs/development/hardware.md`):

| Condition | Result |
|---|---|
| Opens on macOS | yes, without any driver installation |
| Opens on Linux | **not tested**: compiled in CI only |
| Tuning correct at GSM 900 | yes: three GSM carriers within 1.0 ppm of their nominal frequency |
| Chosen rate runs without loss | yes: 2.4 MS/s for 60 s, checked byte by byte with the RTL2832U test pattern |
| Gain table and gain setting | table reported, setting takes effect |
| Frequency correction | works: ±10 ppm moves a carrier by about ±9.5 kHz, in the right direction |

If Linux or longer use shows a blocking defect, the fallback is an FFI backend
on Osmocom librtlsdr ≥ 2.0.0 (`unsafe` isolated, `pkg-config` discovery).

## How the backend uses it

- `read_async` with a borrowed callback on a thread that owns the device, not
  the driver's own `into_async_reader`: that one counts dropped chunks without
  saying where they were, and does not give the device back for the next
  stream.
- The first USB transfer of each stream is discarded. It begins with 3248
  stale bytes from before the start, although the buffer was reset.
- Correction is limited to ±100 ppm; the driver's arithmetic overflows from
  128 ppm on.

## Consequences

- No native dependency; hardware-enabled CI only compiles Rust.
- MPL-2.0 joins the license allow-list, for this crate.
- The driver computes the synthesiser setting in whole kilohertz and reports
  neither the resulting error nor a failed lock. M3 estimates the frequency
  offset from the FCCH and must not assume that it is only the crystal's.
- The driver's synthesiser code can decrement an unsigned zero at GSM 900
  frequencies (`div_num` in `r82xx.rs`), which would panic in a debug build
  and wrap in a release build. Not observed in either; read from the source.
- The backend sits behind `IqSource`, so replacing the driver affects no
  other crate.

## Alternatives considered

- **FFI to Osmocom librtlsdr:** the most used driver, but a C toolchain and
  library for every user, `unsafe` code, and GPL-2.0 linking.
- **sdr-rtl 0.1.1:** pure Rust and permissive, but no R828D/V4 support stated.
