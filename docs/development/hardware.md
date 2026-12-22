# Hardware

## Target receiver: RTL-SDR Blog V4

Facts below were read on 2026-12-21 from the sources named. Items marked
UNVERIFIED were not found in an official source.

| Property | Value | Source |
|---|---|---|
| Tuner | Rafael Micro R828D | rtlsdrblog/rtl-sdr-blog release notes ("based on the R828D") |
| Coverage | HF from about 500 kHz via a built-in upconverter (+28.8 MHz below 28.8 MHz); VHF/UHF up to about 1.766 GHz | rtl-sdr.com V4 initial-release post; Osmocom `tuner_r82xx.c`; rtl-sdr-rs README (24–1766 MHz tuner range) |
| Input switching | Driver switches HF / VHF (28.8–250 MHz) / UHF (> 250 MHz) inputs | Osmocom `tuner_r82xx.c` |
| Notch filters | Broadcast AM, FM and DAB notches; driver enables them outside those bands | rtl-sdr.com initial-release post; `tuner_r82xx.c` (`open_d` condition) |
| Reference oscillator | 1 PPM TCXO; buy page: "2 PPM max. initial offset, 0.5-1 PPM temperature drift" | rtl-sdr.com buy page |
| Direct sampling | Not used on V4 ("will yield no results") | rtl-sdr.com/V4 |
| Bias tee | 4.5 V, software switchable (`rtl_biast -b 1`) | rtl-sdr.com/V4 |
| Sample format | Interleaved unsigned 8-bit I/Q (RTL2832U) | Confirmed by observation (below) |
| Max / stable sample rate | 2.4 MS/s without loss for 60 s; 3.2 MS/s loses samples | Measured (below); not stated on the official pages read |
| Gain steps | 29, 0 to 49.6 dB | rtl-sdr-rs 0.4.5 table. Note: IF AGC "does not work correctly on the V4" (rtl-sdr.com/V4, in the context of HDSDR/SDRUno). |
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
- Cellscope needs none of these: it uses the pure-Rust `rtl-sdr-rs` (ADR
  0009), which needs only USB access. The Linux notes above on the kernel
  driver and udev still apply.

## Running hardware tests

Hardware tests are **opt-in** and never run in CI.

1. Attach the V4 with a suitable antenna for 900 MHz.
2. macOS: nothing to install. Linux: check `lsusb` shows the Realtek device and you have permission.
3. Run:

   ```sh
   CELLSCOPE_HW_TESTS=1 cargo test --release -p cellscope-rtlsdr --features hardware-tests -- --ignored --test-threads=1 --nocapture
   ```

   Close other SDR programs first. Takes about 90 seconds. Options:
   `CELLSCOPE_HW_RATE` (Hz) and `CELLSCOPE_HW_SECONDS` for the recording test.
   The unplug test only runs on its own, because it needs a person:

   ```sh
   CELLSCOPE_HW_TESTS=1 CELLSCOPE_HW_UNPLUG=1 cargo test --release -p cellscope-rtlsdr --features hardware-tests -- --ignored --nocapture unplugging
   ```

4. Record results (host OS, driver version, observed values) under
   "Observations" below. Never paste results you did not observe.

## Legal and ethical notes

Receive-only operation on public broadcast channels. Users are responsible
for compliance with local law on radio reception. Cellscope does not and will
not decode subscriber-related or private content (see `AGENTS.md`).

## Observations

RTL-SDR Blog V4 (serial 00000001) of the owner, on macOS 27.2 (arm64) behind a
USB hub, `rtl-sdr-rs` 0.4.5, 2026-12-22. Run by the coding agent on the
owner's machine; antenna type and location not recorded.

| Check | Observed |
|---|---|
| Enumeration | `RTLSDRBlog` / `Blog V4`. A second open fails with "could not open interface for exclusive access" and is reported as `Unavailable`. |
| Gain table | 29 steps, 0 to 49.6 dB (the driver's R82xx table, not read from the device) |
| Gain setting | At 947 MHz: 0.0 dB gives -43.6 to -44.5 dBFS (converter noise floor), 25.4 dB -43.0 dBFS, 49.6 dB -37.5 to -39.3 dBFS |
| Conformance suite | pass at 2.4 MS/s, in release and debug builds |
| Loss at 2.4 MS/s | **None in 60 s**: 144 048 128 samples recorded to SigMF, no queue overrun, no break in the RTL2832U test pattern |
| Loss at higher rates | 12 s each: 2.56 and 2.88 MS/s none; **3.2 MS/s loses samples** (1 and 2 breaks in two runs), invisibly to the driver |
| Host overrun | A reader pause of 1.5 s at 2.4 MS/s gives one gap of 1 507 328 samples; the test pattern confirms the size (modulo 128) |
| Stream start | The first 1624 samples of a stream were stale (from before the start). The backend now discards the first transfer; 24 restarts at 0.25, 1 and 2.4 MS/s are then clean |
| Retune (stop, configure, start, first samples) | 209 to 234 ms, median 212 ms (20 hops; 225 ms median in an earlier run) |
| Zero level | mean code 127.4 for I and Q |
| Disconnect while streaming | Owner-run: the stream ends promptly with USB error 0xe00002ed (macOS "not responding"), which was wrongly reported as `Backend`. The backend now probes the device after such errors; **the fix has not been retested by unplugging** |

**Tuning accuracy.** 2 s captures at 2.4 MS/s from 936 to 958 MHz every 2 MHz,
gain 40.2 dB, analysed outside Cellscope with SigMF Python 1.16.1 and numpy.
GSM carriers were identified by their frequency correction bursts: tones
67.708 kHz (a quarter of the symbol rate) above the carrier, because all bits
are zero (TS 45.002 V19.0.0 §5.2.4), sent 10 or 11 TDMA frames (46.15 or
50.77 ms) apart (clause 7: frames 0, 10, 20, 30, 40 of 51). All intervals fitted for these three:

| Carrier | ARFCN | Tones in 2 s | Measured minus nominal |
|---|---|---|---|
| 940.2 MHz | 26 | 42 | -195 Hz (-0.2 ppm) |
| 948.6 MHz | 68 | 42 | -928 Hz (-1.0 ppm) |
| 951.0 MHz | 80 | 43 | -439 Hz (-0.5 ppm) |

Tolerance: ±3.4 kHz at 950 MHz, from the 2 ppm initial offset stated by the
manufacturer (1.9 kHz) plus about 1.5 kHz for the driver's synthesiser
arithmetic (whole kilohertz and a 0.9 kHz step, both before the division by
two). The spread between carriers shows the latter. With a correction of -10,
0 and +10 ppm the 948.6 MHz carrier appeared at -9644, -879 and +9668 Hz.

Which operators' cells these are was not determined, nor compared with another
receiver.

### Chosen sample rate

**2.4 MS/s** is the default for captures: the highest common rate that was
tested for 60 s without loss.

### Still open

Linux; retest of the disconnect; runs longer than 60 s; other receivers; HF and VHF inputs.
