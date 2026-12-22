# Validation and vector provenance

Every independent reference used by a test is listed here. A vector set
without an entry is not accepted as validation.

| ID | Used by | Content | Provenance | Reproduce |
|---|---|---|---|---|
| GSM-FREQ-GOLDEN-1 | `cellscope-gsm` `band::tests::golden_uplink_downlink_pairs` | 18 (band, ARFCN, Fl, Fu) tuples at every band's first/last ARFCN plus P-GSM ARFCN 62 | Hand-computed on 2026-12-21 from the formulas in TS 45.005 V19.0.0 Table 2-2 (PDF page 18), entered as integer-Hz literals rather than computed by the code under test | Evaluate each formula by hand, e.g. E-GSM n = 975: 890 + 0.2·(975 − 1024) = 880.2 MHz; +45 MHz = 925.2 MHz |
| GSM-FREQ-EDGES-1 | `band::tests::every_carrier_lies_inside_its_band` | Downlink band edges for 9 bands | TS 45.005 V19.0.0 §2 band list (PDF pages 15–17), a different part of the spec from Table 2-2 | Read §2 items iii, iv, viii–xi, xiii–xv |
| SDR-TONE-1 | `cellscope-sdr` `tests/ci_tone_fixture.rs` | Repeating `cu8` (I, Q) pairs (192,192), (63,192), (63,63), (192,63) | By hand, 2026-12-22: phases 45°, 135°, 225°, 315° with components symmetric about 127.5; +90° per sample is +sample_rate/4 | `scripts/generate-ci-tone.py` |
| SDR-CU8-1 | `cellscope-sdr` `sample::tests::cu8_matches_hand_computed_values` | 8 (byte, value) pairs | By hand, 2026-12-22, from the convention in `sample.rs`: (2b - 255)/255 | Evaluate the fraction, e.g. 192: 129/255 = 0.505882 |
| SIGMF-PY-1 | `cellscope-sdr` `tests/sigmf.rs`, `tests/conformance.rs` | `fixtures/golden/sigmf-python-cu8` (3 segments, a loss, two frequencies) and `sigmf-python-cf32` (fractional sample rate) | Metadata written and schema-checked by SigMF Python 1.16.1 on 2026-12-22. Sample values are formulas, stated in the script and repeated in the tests | `scripts/generate-sigmf-python-fixtures.py` (byte-identical on a second run) |
| TIME-UTC-1 | `sigmf::metadata::tests::utc_formatting_matches_the_date_command` | 7 Unix times with UTC dates, incl. leap days and century rules | macOS `date -u -r <seconds>`, 2026-12-22 | Run the command |
| RNG-SPLITMIX-1 | `synthetic::tests::splitmix64_matches_published_sequence` | First 5 outputs for seed 1234567 | Published test values of the SplitMix64 task on Rosetta Code | Compare with the task page |
| RTL-RATE-1 | `cellscope-rtlsdr` `source::tests::sample_rates_match_hand_computed_dividers` | 4 (rate, divider) pairs | By hand, 2026-12-22, from the resampler formula in the rtl-sdr-rs 0.4.5 source: 28.8 MHz · 2²² / rate, lowest two bits cleared, bit 27 copied to bit 28 | Integer division |
| GSM-GMSK-1 | `cellscope-gsm` `modulation`; `cellscope-scanner` `tests/survey.rs` | Share of a GMSK carrier's power in 120 kHz, leakage into the adjacent channel, density at the channel boundary | Computed with numpy on 2026-12-22 from TS 45.004 V19.0.0 §2.1, §2.4–2.6. The Rust test generator is a separate implementation and agrees on the first within the averaging noise and on the leakage within 0.5 dB | `scripts/derive-gmsk-spectrum.py` |
| GSM-CARRIERS-1 | `cellscope-scanner` `tests/recordings.rs` (opt-in) | 12 ARFCNs with frequency correction bursts in the recordings `m2-egsm-*`: 977, 987, 992, 999, 1004, 1006, 24, 26, 29, 37, 68, 71 | numpy only, 2026-12-22, from the tone and frame spacing in TS 45.002 V19.0.0 §5.2.4 and clause 7. The script lists 20 hits. These 12 are at least 2.5 dB above the floor and appear again in captures at 2.56 MS/s (`m2-rate256-*`), so they are not aliases. Left out: 996, as strong but not seen again; 951.0 MHz, an alias; six weaker ones (983, 21, 43, 47, 52, 57). The owner saw 999, 26, 68 and 71 in SDR++ (below). **Not confirmed with a second receiver** | `scripts/find-fcch-carriers.py 2.4e6 fixtures/local/m2-egsm-*.sigmf-meta`, and `2.56e6` with `m2-rate256-*` |

## Checks with external tools

| Date | Check | Tool | Result |
|---|---|---|---|
| 2026-12-22 | SigMF files written by Cellscope: schema validation and checksum of 15 recordings from the V4 (`cu8`, 2.4 MS/s) | SigMF Python 1.16.1 (`fromfile`, `validate`, `calculate_hash`) | all valid |
| 2026-12-22 | Centre frequency and sample clock of V4 recordings, by the FCCH tones of two GSM carriers (a third was an alias) | SigMF Python 1.16.1 and numpy, no Cellscope code | within 1.0 ppm, see [hardware.md](../development/hardware.md) |
| 2026-12-22 | Channel levels of the survey on `m2-egsm-*` (first 100 ms of each), 38 candidates | numpy, own spectrum with the same window and size | within ±0.05 dB, the rounding of the output. With a different window (Blackman, 4096) within 0.6 dB, 0.13 dB rms: carriers active in few timeslots depend on the weighting |
| 2026-12-22 | Owner-run, from screenshots: spectrum and waterfall at 930.0, 940.2, 948.6 and 949.2 MHz, V4 at 2.4 MS/s, gain 29.7 dB | SDR++ 1.3.2 | a continuous hump about 200 kHz wide centred on each; 948.6 MHz strongest, 949.2 MHz weakest. At 950.1 MHz: a wideband signal from 950.5 MHz up, no separate carrier visible at 951.0 MHz. Confirms signals of GSM shape, not cells |

## Planned validation sources

| For | Candidate independent source | Notes |
|---|---|---|
| SCH parity/convolutional coding (M3) | Hand-worked example from TS 45.003 §4.7 polynomials; cross-check with gr-gsm decoding the same synthetic burst | gr-gsm used as an external program only |
| BCCH Fire code + decoding (M4) | Known-good BCCH blocks decoded by gr-gsm/Osmocom from a shared recording; their 23-byte L2 payloads become golden vectors | Record tool version and command line |
| SI parsing (M5) | Hex dumps of SI messages from a real recording decoded by Wireshark (GSMTAP) | Wireshark dissector is independent of our code |
| Live cell identity (M7) | Compare with an independent tool on the same capture, and/or the network's public information | Never use subscriber data |

## External tools policy

External tools (gr-gsm, Osmocom, Wireshark) run outside the build; their
output is stored as text vectors with tool name, version, command and input
recording ID. They are never build or test dependencies.
