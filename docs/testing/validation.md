# Validation and vector provenance

Every independent reference used by a test is listed here. A vector set
without an entry is not accepted as validation.

| ID | Used by | Content | Provenance | Reproduce |
|---|---|---|---|---|
| GSM-FREQ-GOLDEN-1 | `cellscope-gsm` `band::tests::golden_uplink_downlink_pairs` | 18 (band, ARFCN, Fl, Fu) tuples at every band's first/last ARFCN plus P-GSM ARFCN 62 | Hand-computed on 2026-12-21 from the formulas in TS 45.005 V19.0.0 Table 2-2 (PDF page 18), entered as integer-Hz literals rather than computed by the code under test | Evaluate each formula by hand, e.g. E-GSM n = 975: 890 + 0.2·(975 − 1024) = 880.2 MHz; +45 MHz = 925.2 MHz |
| GSM-FREQ-EDGES-1 | `band::tests::every_carrier_lies_inside_its_band` | Downlink band edges for 9 bands | TS 45.005 V19.0.0 §2 band list (PDF pages 15–17), a different part of the spec from Table 2-2 | Read §2 items iii, iv, viii–xi, xiii–xv |
| SDR-TONE-1 | `cellscope-sdr` `tests/ci_tone_fixture.rs` | Repeating `cu8` (I, Q) pairs (192,192), (63,192), (63,63), (192,63) | By hand, 2026-12-22: phases 45°, 135°, 225°, 315° with components symmetric about 127.5; +90° per sample is +sample_rate/4 | `scripts/generate-ci-tone.py` |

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
