# Hardware

## Target receiver: RTL-SDR Blog V4

Facts below were read on 2026-12-21 from the sources named. Items marked
UNVERIFIED were not found in an official source; M1 must measure or confirm
them.

| Property | Value | Source |
|---|---|---|
| Tuner | Rafael Micro R828D | rtlsdrblog/rtl-sdr-blog release notes ("based on the R828D") |
| Coverage | HF from about 500 kHz via a built-in upconverter (+28.8 MHz below 28.8 MHz); VHF/UHF up to about 1.766 GHz | rtl-sdr.com V4 initial-release post; Osmocom `tuner_r82xx.c`; rtl-sdr-rs README (24–1766 MHz tuner range) |
| Input switching | Driver switches HF / VHF (28.8–250 MHz) / UHF (> 250 MHz) inputs | Osmocom `tuner_r82xx.c` |
| Notch filters | Broadcast AM, FM and DAB notches; driver enables them outside those bands | rtl-sdr.com initial-release post; `tuner_r82xx.c` (`open_d` condition) |
| Reference oscillator | 1 PPM TCXO; buy page: "2 PPM max. initial offset, 0.5-1 PPM temperature drift" | rtl-sdr.com buy page |
| Direct sampling | Not used on V4 ("will yield no results") | rtl-sdr.com/V4 |
| Bias tee | 4.5 V, software switchable (`rtl_biast -b 1`) | rtl-sdr.com/V4 |
| Sample format | Interleaved unsigned 8-bit I/Q (RTL2832U) | **UNVERIFIED** from an official V4 page (standard librtlsdr behaviour) |
| Max / stable sample rate | — | **UNVERIFIED**: not stated on the official pages read. Measure in M1. |
| Gain steps | — | **UNVERIFIED**: query the driver's gain table in M1. Note: IF AGC "does not work correctly on the V4" (rtl-sdr.com/V4, in the context of HDSDR/SDRUno). |
| Driver detection | EEPROM manufacturer "RTLSDRBlog", product "Blog V4" must be intact | rtl-sdr.com/V4; Osmocom `tuner_r82xx.c` |

GSM 900 downlink (925–960 MHz) lies in the UHF input range. Other GSM bands
are scanned only if the device's reported tuning range covers them; DCS 1800
(1805–1880 MHz) and PCS 1900 (1930–1990 MHz) are above the R828D's stated
range and therefore not expected to work with this receiver.

## Drivers

- **Osmocom librtlsdr ≥ 2.0.0** supports the V4 (changelog: "add rtl-sdr blog
  v4 support"). Latest: 2.0.3 (Homebrew: `brew install librtlsdr`; Linux:
  distribution packages may be older than 2.0.0 — check `rtl_test` output for
  "RTL-SDR Blog V4 Detected" or build from source).
- **rtlsdrblog/rtl-sdr-blog** fork (V1.4.1): the original V4 driver.
- Linux: the kernel DVB driver claims the dongle; blacklist
  `dvb_usb_rtl28xxu` (per the rtl-sdr-blog README) and install udev rules so
  a normal user can open the device.
- Whether a native driver is needed at all depends on ADR 0009 (the pure-Rust
  `rtl-sdr-rs` would need only USB permissions).

## Running hardware tests (from M1)

Hardware tests are **opt-in** and never run in CI.

1. Attach the V4 with a suitable antenna for 900 MHz.
2. Linux: check `lsusb` shows the Realtek device and you have permission.
3. Run:

   ```sh
   CELLSCOPE_HW_TESTS=1 cargo test -p cellscope-rtlsdr --features hardware-tests -- --ignored --test-threads=1
   ```

4. Record results (device serial, host OS, driver version, observed values)
   in project-state. Never paste results you did not observe.

Planned hardware checks (M1/M7): device enumeration and capability report;
tune to E-GSM 900 and confirm a known carrier appears at the right frequency
in the spectrum; sustained streaming at the chosen rate with zero dropped
buffers for N minutes; gain changes take effect; frequency correction moves
the spectrum as expected; disconnect during streaming gives `DeviceLost`.

## Legal and ethical notes

Receive-only operation on public broadcast channels. Users are responsible
for compliance with local law on radio reception. Cellscope does not and will
not decode subscriber-related or private content (see `AGENTS.md`).

## Current state

No SDR was attached to the development machine during M0, and no driver is
installed there. Nothing in this document has been verified on hardware.
