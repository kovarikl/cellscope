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
| GSM-SCH-AIR-1 | `cellscope-gsm` `coding::sch::tests::blocks_from_real_base_stations_are_decoded` | 3 blocks of 78 coded bits with BSIC and frame number | Sent by one real base station, taken from three of the owner's recordings. The channel is left out on purpose. Received and decoded with numpy by another method than Cellscope's: sign decisions, and u(k-1) = e(2k) + e(2k+1) instead of a Viterbi decoder, accepting only blocks without a wrong bit. Same author as Cellscope, but the bits are not from any encoder of ours, and see the checks below | `scripts/decode-sch.py --bits <recording> <MHz>`. By hand: add each pair of bits to get u, then check the pairs against the formulas |
| GSM-SCH-REC-1 | `cellscope-scanner` `tests/recordings.rs::cells_match_the_independent_decoder` (opt-in) | BSIC, frame number, burst time and number of bursts for 9 pairs of recording and carrier | Same script. The values are in `fixtures/local/sch-expected.txt`, not in Git, because they reveal where the recordings were made | same, without `--bits` |
| GSM-SCH-HAND-1 | `coding::sch::tests::a_hand_computed_block_is_decoded` | Parity bits for d(24) = 1, others 0: 1010001010 | By hand from TS 45.003 V19.0.0 §4.7: D¹⁰ mod g = D⁸+D⁶+D⁵+D⁴+D²+1; adding the required remainder of all ones gives D⁹+D⁷+D³+D | Polynomial division |
| GSM-SCH-HAND-2 | `rr::sch::tests::fields_are_taken_from_the_figure` | 25 bits with BSIC 5/3, T1 1229, T2 13, T3' 3; FN 1 630 603 | By hand from TS 44.018 V19.0.0 Figure 9.1.30a.1 and the formula in TS 45.010 V19.0.0 §4 i) | 51·((31−13) mod 26) + 31 + 1326·1229 |
| GSM-BCCH-OSMO-1 | `cellscope-gsm` `coding::bcch::tests` | 2 BCCH blocks: 23 octets and the 4 × 116 coded bits | Encoded by `gsm0503_xcch_encode` of libosmocoding 1.7.0 on 2026-12-23. The octets are invented (one bit set; a counting pattern) and are no message of any cell | `scripts/generate-bcch-vectors.py` in the container below |
| GSM-INTERLEAVE-1 | `coding::bcch::tests::interleaving_matches_the_printed_table` | 12 of the 114 rows of the interleaving table | Copied from TS 45.003 V19.0.0 Table 1 (PDF page 315). The code uses the formula in §4.1.4 | Read the table |
| GSM-FIRE-HAND-1 | `coding::bcch::tests::fire_code_remainders_match_hand_computation` | D³⁹, D⁴⁰ and D⁴³ modulo the Fire code generator | By hand from TS 45.003 V19.0.0 §4.1.2: g = D⁴⁰+D²⁶+D²³+D¹⁷+D³+1, so D⁴⁰ = D²⁶+D²³+D¹⁷+D³+1 and D⁴³ is that times D³ | Multiply the two factors; shift by 3 |
| GSM-TSC-1 | `phy::burst::tests::training_sequences_are_cyclic` | The first ten bits of each training sequence equal the last ten | A property of the printed table (TS 45.002 V19.0.0 Table 5.2.3a), seen by comparing its columns; catches copying errors in 20 of 26 bits. The other six are checked against the separate copy in the test generator | Read the table |
| GSM-BCCH-REC-1 | `cellscope-scanner` `tests/recordings.rs::broadcast_blocks_match_the_independent_decoder` (opt-in) | 112 BCCH blocks from 22 pairs of recording and carrier | gr-gsm and libosmocoding, see "BCCH against gr-gsm and Osmocom" below. The blocks are in `fixtures/local/bcch-expected.txt`, not in Git, because they identify cells | `scripts/check-bcch-with-grgsm.py` |
| GSM-SI-WS-1 | `cellscope-gsm` `tests/system_information.rs::invented_messages_are_decoded_as_by_wireshark`; messages also sent by the synthetic cells of `cellscope-scanner` `tests/scan.rs` | 72 System Information messages, 12 of each parsed type, and one message without content for each of 122 other type values, with every field | The octets are **invented** (fixed seed, country codes 001 and 999) and describe no real cell. The fields were decoded by TShark 4.0.17 on 2026-12-23, see "System Information against Wireshark" below. All list formats and 2- and 3-digit MNCs occur | `scripts/check-si-with-tshark.py --invent 72` |
| GSM-SI-REC-1 | the same file, opt-in | All 50 different messages in the 249 blocks that Cellscope decoded from the 66 recordings; and 6000 more invented ones | Same tool. The expected values are in `fixtures/local/si-expected-*.txt`, not in Git, because the received ones identify cells | same script, blocks on standard input; `--invent 6000` |
| GSM-SI-HAND-1 | the same file, `fields_that_wireshark_omits` | SI22IND, DN-IND and BS-PA-MFRMS for 8 and 9 multiframes | By hand from TS 44.018 V19.0.0 figures 10.5.2.11.1 and 10.5.2.3.1 and their tables | Read the figures |
| GSM-LAI-HAND-1 | `rr::identity::tests` | Location areas with 2- and 3-digit MNC, and digits that are not decimal | By hand from TS 24.008 V19.5.0 figure 10.5.3 and §10.5.1.3 | Swap the digits of each octet |
| GSM-RANGE-J6 | `rr::frequency_list::tests` | A list in range 512 format | Worked example printed in TS 44.018 V19.0.0 Annex J.6 (PDF pages 586–587) | Read the annex |
| GSM-SCAN-REC-1 | `cellscope-scanner` `tests/scan_recordings.rs` (opt-in) | For each cell in 54 recordings (three sets of 18 hops): burst count, block counts and latest message of each type | **Not independent:** Cellscope's own output from M4, made by the `synchronise` example without the scanner. It shows that the scan loses and invents nothing; that the results are right rests on GSM-SCH-REC-1, GSM-BCCH-REC-1 and GSM-SI-REC-1. In `fixtures/local/m4-evidence`, not in Git, because it identifies cells | `synchronise -b <recording>` for each |
| CLI-REPLAY-1 | `cellscope-cli` `tests/cli.rs` | Table, JSON and CSV that `cellscope replay` prints for `fixtures/synthetic/two-cells` | Printed by Cellscope, 2026-12-23, and compared with the parameters of the generator; the signal also with gr-gsm, see below. Levels and fit rest on Cellscope alone | A regression test of the whole program, not of conformance |

## Checks with external tools

| Date | Check | Tool | Result |
|---|---|---|---|
| 2026-12-22 | SigMF files written by Cellscope: schema validation and checksum of 15 recordings from the V4 (`cu8`, 2.4 MS/s) | SigMF Python 1.16.1 (`fromfile`, `validate`, `calculate_hash`) | all valid |
| 2026-12-22 | Centre frequency and sample clock of V4 recordings, by the FCCH tones of two GSM carriers (a third was an alias) | SigMF Python 1.16.1 and numpy, no Cellscope code | within 1.0 ppm, see [hardware.md](../development/hardware.md) |
| 2026-12-22 | Channel levels of the survey on `m2-egsm-*` (first 100 ms of each), 38 candidates | numpy, own spectrum with the same window and size | within ±0.05 dB, the rounding of the output. With a different window (Blackman, 4096) within 0.6 dB, 0.13 dB rms: carriers active in few timeslots depend on the weighting |
| 2026-12-22 | Owner-run, from screenshots: spectrum and waterfall at 930.0, 940.2, 948.6 and 949.2 MHz, V4 at 2.4 MS/s, gain 29.7 dB | SDR++ 1.3.2 | a continuous hump about 200 kHz wide centred on each; 948.6 MHz strongest, 949.2 MHz weakest. At 950.1 MHz: a wideband signal from 950.5 MHz up, no separate carrier visible at 951.0 MHz. Confirms signals of GSM shape, not cells |
| 2026-12-22 | BSIC and frame numbers of five cells in seven recordings, against facts that no decoder of ours defines | `scripts/decode-sch.py` (numpy) | The BCC (four different values) equals the training sequence code of all 184 BCCH bursts looked at. The time of frame 0 that follows from a frame number and the capture time agrees within 1.5 ms for one cell in three recordings more than an hour apart, one of them before the end of the hyperframe. Cellscope gives the same BSICs and frame numbers |

### SCH against gr-gsm and Osmocom (2026-12-22)

gr-gsm 1.0.0~20220727 (GNU Radio 3.10.5.1) and libosmocoding 1.7.0, from Debian
bookworm in a container without network. gr-gsm demodulates the bursts and
counts frames; it does not output the BSIC, so `gsm0503_sch_decode` of
libosmocoding decodes gr-gsm's bits. Reading BSIC and frame number out of the
decoded octets follows TS 44.018 figure 9.1.30a.1 and is ours; every frame
number equals the one gr-gsm derived itself.

Run on the 37 pairs of recording and carrier where Cellscope reports a cell:

| Result | Pairs |
|---|---|
| Same BSIC; first and last frame number also in Cellscope's list | 15 (262 bursts) |
| Different BSIC or frame number | 0 |
| gr-gsm delivers no synchronisation burst | 22 |

Eight cells are confirmed this way. The other pairs are mostly weaker carriers;
gr-gsm also found nothing in one recording of a strong one (cause not
examined). They rest on Cellscope and, in part, the numpy script. The full lists
are in `fixtures/local/m3-evidence/`, not in Git.

The same check on the live captures of 2026-12-23 ([hardware.md](../development/hardware.md)),
20 pairs of capture and cell: 7 agree in BSIC and frame numbers (6 cells, 255
bursts), two of the cells not confirmed before. None differ. For 12 pairs gr-gsm
delivers nothing; in one it finds only the other of two cells on the channel.

```sh
printf 'FROM debian:bookworm-slim\nRUN apt-get update && apt-get install -y --no-install-recommends gr-gsm python3-numpy\n' | docker build -t cellscope-grgsm-check -
docker run -i --rm --network none -v "$PWD":/w:ro -w /w cellscope-grgsm-check \
    python3 scripts/check-sch-with-grgsm.py <recording.sigmf-meta> <MHz>
```

### BCCH against gr-gsm and Osmocom (2026-12-23)

Same container and versions. gr-gsm demodulates and counts frames, `gsm0503_xcch_decode`
of libosmocoding decodes. The script keeps the synchronisation bursts and frames
2 to 5 of 51 and drops all others, which may carry paging, on arrival. Run on the
22 pairs of recording and carrier in which gr-gsm had found synchronisation
bursts (15 of 2026-12-22, 7 of 2026-12-23; 10 cells). A block is identified by
recording, carrier, frame number and BSIC.

| Blocks | Count |
|---|---|
| Decoded by gr-gsm and Osmocom | 112 (27 different contents) |
| — same 23 octets in Cellscope | 112 |
| — different, or not decoded by Cellscope | 0 |
| Received by gr-gsm, but its bits fail the Fire code | 9; Cellscope decodes all 9 |

In all 66 recordings of the survey band Cellscope decodes 249 of 379 blocks, from
21 of the 27 pairs of channel and BSIC with at least two synchronisation bursts.
The 137 blocks beyond the 112 have no independent confirmation; they passed the
40 bit check of the Fire code.

```sh
docker run -i --rm --network none -v "$PWD":/w:ro -w /w cellscope-grgsm-check \
    python3 scripts/check-bcch-with-grgsm.py <recording.sigmf-meta> <MHz> > fixtures/local/reference.txt
cargo run --release -p cellscope-scanner --example synchronise -- -b <recording> > fixtures/local/cellscope.txt
python3 scripts/compare-bcch.py fixtures/local/reference.txt fixtures/local/cellscope.txt
```

The last command prints counts only. The two files identify cells.

### System Information against Wireshark (2026-12-23)

TShark 4.0.17 (Debian bookworm, 4.0.17-0+deb12u3) in a container without network.
The script wraps blocks in GSMTAP packets and prints the fields that TShark
dissects. No Cellscope code is involved.

| Messages | Count | Result |
|---|---|---|
| Invented, in Git (GSM-SI-WS-1) | 72, and 122 of other types | all fields and types equal |
| Invented, local | 6000 (1000 per type), and 122 of other types | all fields equal; 19 channel lists not compared |
| Received, local (GSM-SI-REC-1): types 1, 2, 2ter, 3, 4 and 13 | 50 different (5, 15, 3, 19, 7, 1) | all fields equal; type 13 is only recognised |

27 of the 50 received messages were also decoded from the signal by gr-gsm
(GSM-BCCH-REC-1). For the other 23, the octets rest on Cellscope alone.

What this does not cover:

- Wireshark cuts long texts, so lists of more than some 70 channels are
  incomplete there. These are the 19 lists.
- It does not show SI22IND, DN-IND and the highest bit of BS-PA-MFRMS
  (GSM-SI-HAND-1 instead), and has no names for the message types 0x01, 0x43,
  0x44, 0x45, 0x47 and 0x4f (unit test from Table 10.4.1 instead).
- No type 2bis was received, and no list in a range format.

```sh
printf 'FROM debian:bookworm-slim\nRUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends tshark python3\n' | docker build -t cellscope-tshark-check -
docker run -i --rm --network none -v "$PWD":/w:ro -w /w cellscope-tshark-check \
    python3 -I scripts/check-si-with-tshark.py --invent 72 > fixtures/golden/system-information-wireshark.txt
docker run -i --rm --network none -v "$PWD":/w:ro -w /w cellscope-tshark-check \
    python3 -I scripts/check-si-with-tshark.py < fixtures/local/cellscope.txt > fixtures/local/si-expected-recorded.txt
cargo test -p cellscope-gsm --test system_information -- --include-ignored
```

### The synthetic recording against gr-gsm (2026-12-23)

gr-gsm 1.0.0 in the container described above, on `two-cells` and on a version of 3 s
from the same generator (not in Git). Both programs see the same signal, so this
checks that generator and receiver do not share a mistake.

| Recording | Bursts of the SCH, per cell | BCCH blocks |
|---|---|---|
| `two-cells` | 5 of 5: BSIC and frame number as generated | 4 of 4: octets as generated |
| 3 s | 63 of 63 | 13 of 13 per cell |

With the second carrier 700 Hz off its frequency, gr-gsm decoded no blocks of it, while
Cellscope did; probably because the correction of the clock was not in use. The
committed recording has it at 250 Hz.

### Live scans against gr-gsm (M7, 2026-12-24)

Two live scans with the V4 (17 and 15 cells), and between them a recording of the band
with `cellscope record`, 4 s per centre frequency. gr-gsm decoded the channels that the
scans reported from these recordings. A cell counts as confirmed if gr-gsm decodes at
least two of its synchronisation bursts with correct parity.

| | First scan | Second scan |
|---|---|---|
| Cells | 17 | 15 |
| BSIC on this channel confirmed, usual settings | 6 | 6 |
| with `--sweep` | **11** | **10** |
| Cell identity, network and location area compared | 6, all equal | 6, all equal |
| Contradicted | 0 | 0 |

- gr-gsm found no cell on these channels that the scans had missed. Channels without a
  reported cell were not given to it, so this says nothing about missed cells.
- Identities were read from gr-gsm's octets by a separate script. All six belong to
  cells confirmed with the usual settings.
- `scripts/decode-sch.py` finds 5 cells, all among the 11.
- The five cells that needed the sweep have 57, 54, 21, 5 and 2 bursts decoded with
  the best setting. The last one is weak evidence.
- 6 cells of the first scan are **unconfirmed**. Two of them rest on four or five
  bursts per scan and no block, a third on many bursts but no block. The other three
  had decoded blocks. gr-gsm may simply need stronger signals: the usual settings
  confirmed only cells at least 6 dB above the noise floor, and five of the
  unconfirmed were below that. This was not examined further.
- The recordings and the scans were not made at the same moment.

```sh
target/release/cellscope scan --format json > fixtures/local/m7/scan-1.json
target/release/cellscope record fixtures/local/m7/band --band egsm900 --duration 4
docker run -i --rm --network none -v "$PWD":/w:ro -w /w cellscope-grgsm-check \
    python3 scripts/check-sch-with-grgsm.py --sweep <recording.sigmf-meta> <MHz>...
```

## External tools policy

External tools (gr-gsm, Osmocom, Wireshark) run outside the build; their
output is stored as text vectors with tool name, version, command and input
recording ID. They are never build or test dependencies.
