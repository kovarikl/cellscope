# Project state

Snapshot for resuming work without conversation history. Replace stale
content; do not append a log. Last updated: 2026-12-23 (after M6).

## Current milestone

**M6 — Scanner application layer: complete** on branch `m6-scanner`, not merged.
M7 must not start until the owner gives the go-ahead.

| M6 acceptance criterion | Status | Evidence |
|---|---|---|
| Full scan of a recording produces the expected cell set | met | `tests/scan_recordings.rs` (opt-in): scans of three sets of 18 recordings give all 16, 16 and 17 cells of M4 with equal bursts, blocks and messages. One more cell in the third: one burst and a decoded block |
| Cancellation latency within the documented bound | met | `a_blocked_source_can_be_cancelled`: below 300 ms with a source that blocks for its whole timeout. Recordings: 18 ms at most in 30 trials ([benchmarks](../testing/benchmarks.md)). RTL-SDR: 382 ms at most in 10 trials, mostly the uninterruptible 200 ms for tuning |
| Bounded memory under slow consumers | met | `a_slow_consumer_neither_blocks_nor_loses_cells`; two captures per scan; 127 MB resident for a whole band |
| No lifecycle or cell event loss | met | the same test, and the unit tests of `scan::event` |
| Worker panic becomes `Failed` | met | `a_panicking_worker_ends_the_scan_with_what_was_found`, `a_panic_of_the_processing_thread_ends_the_scan` |

## Completed

- M0: workspace, tooling, CI, docs; frequencies, GSM band/ARFCN tables.
- M1: IQ sources, SigMF, RTL-SDR backend.
- M2: spectra, survey, carrier candidates. Merged (pull request 2).
- M3, `cellscope-dsp`: resampler for any ratio (ADR 0010).
- M3 (pull requests 3 and 4), `cellscope-gsm`: `phy` (channel selection, FCCH detection with frequency
  estimate, SCH timing, channel estimate and soft demodulation),
  `coding::sch`, `rr::sch`, `FrameNumber`, `sync`.
- M3: `synchronise` example in `cellscope-scanner` lists the cells in
  recordings; `scripts/decode-sch.py` does so with numpy only.
- M4, `cellscope-gsm`: `bcch::receive` gives the BCCH blocks of a cell as octets
  or a failed check; `coding::bcch`, normal bursts, `sync::cells`. The example
  prints the blocks with `-b`.
- M5, `cellscope-gsm`: `l2::BbisFrame`, `rr::SystemInformation` (types 1, 2, 2bis,
  2ter, 3, 4; others by type only), `rr::identity`, `rr::frequency_list`.
- M6, `cellscope-scanner`: `scan::start` runs a `ScanPlan` on three threads and
  gives events, state, spectra and a `ScanResult`; single pass or continuous,
  pause, cancellation. `cells` combines receptions into observations. Decisions:
  [ADR 0011](../adr/0011-scan-pipeline.md). Examples: `scan`
  for recordings, `live_scan` in `cellscope-cli` for the RTL-SDR.
- M6, `cellscope-gsm`: `rr::neighbours` merges types 2, 2bis and 2ter.
- Public repository: security policy, issue forms, pull request template,
  monthly Dependabot updates, a README for new users. A code of
  conduct is missing: it needs a public contact address from the owner.

## Cells decoded in the recordings (observed 2026-12-22)

19 channels, one of them with two cells, including all 12 carriers of
GSM-CARRIERS-1. Three channels rest on three or four bursts only. gr-gsm
confirms eight cells. Which cell is on which channel is recorded in
`fixtures/local/m3-evidence/` on the owner's machine only: **channels with their
BSICs reveal where a recording was made, so never commit them** (owner
decision, 2026-12-22; the repository is public).

## Validation status (observed 2026-12-23, macOS 27.2 arm64, Rust 1.100.1)

| Check | Result |
|---|---|
| All steps of `scripts/check.sh` | pass — 214 tests, and 9 opt-in ones not run by it |
| Scans of recordings (M6) | equal to M4, see above. With candidates only: 14 of 16, 16 of 16 and 15 of 17 cells |
| Live scans (M6) | V4, whole E-GSM band: 14 cells in 32.7 s from the candidates, 15 in 68.9 s from all channels; no samples lost; all known from earlier recordings ([hardware.md](hardware.md)) |
| Scan tests repeated (M6) | 40 of 40 runs pass |
| Mutation checks (M6) | 22 deliberate defects: 17 found at once. Of the other 5, new tests find 4; a change of the code made the last impossible |
| System Information against Wireshark (M5) | 72 invented messages in Git, 6000 local, 50 received: no difference; 19 long lists not comparable |
| Mutation checks (M5) | 25 deliberate defects: 24 found at once; the other, in NCC Permitted, led to a new test that finds it |
| Opt-in tests on recordings | pass: 12 carriers detected, 9 pairs of recording and carrier synchronised as by numpy, 112 BCCH blocks as by gr-gsm, 50 System Information messages as by Wireshark |
| BCCH blocks from Osmocom's encoder (invented octets) | 2 of 2 decoded |
| BCCH in all 66 recordings | 249 of 379 blocks decoded; 137 of them have no independent confirmation |
| SCH against gr-gsm (M3), 57 pairs of recording and cell | 22 agree, 0 differ, 34 without a result from gr-gsm, 1 where it finds only the other cell |
| Mutation checks (M4) | 15 deliberate defects, all found. Two others first survived: one led to a better test, one to removing the timing search, which lost blocks |
| GitHub Actions CI | pass on Linux for M4 (pull request 6); not run for M6 yet. macOS runs on `main` only; its jobs failed there after M3 because GitHub had no runner free |
| Live reception (2026-12-23, M3) | V4, whole E-GSM band, 18 captures of 2 s: 17 cells synchronised, no samples dropped ([hardware.md](hardware.md)). M4 used these captures as files |

## Work in progress

None.

## Known blockers

None.

## Known limitations

- Scan: selecting candidates by power misses some weak cells, one of them with
  five decoded blocks. `ChannelSelection::All` finds them.
- Scan: two cells with the same channel and BSIC are told apart by their location
  area or cell identity, or if received at the same time. Without these they are
  counted as one.
- Scan: tuning and closing the source cannot be interrupted. Cancelling a scan on
  the RTL-SDR takes up to 0.4 s.
- Scan: cells are never removed from a continuous scan; see `last_seen`.
- Neighbour lists: whether a cell sends type 2ter is not known, because the rest
  octets of type 3 are not parsed. A list may be incomplete without saying so.
- An SCH burst is only found after its FCCH burst. A capture that starts
  between the two loses the first one.
- Frequency offsets beyond ±15 kHz are not handled (search limit 20 kHz).
- Echoes: tested up to 4 symbols (15 µs) at equal strength. One that cancels
  the FCCH tone hides the cell.
- Two cells on one channel are separated only if both can be decoded.
- BCCH: only blocks with all four bursts in the buffer. BCCH Ext (frames 6 to 9)
  is not received, because paging shares its frames; System Information sent only
  there is missed. The Fire code detects errors but is not used to correct them.
- Two cells on one channel with the same BCC and the same timing cannot be told
  apart; a block could be attributed to the wrong one. Not seen so far.
- System Information: rest octets (GPRS, 3G and LTE neighbours) and the cell
  broadcast channel of type 4 are not parsed.
- Reserved values of CCCH-CONF and DTX are passed on, although a mobile station
  would ignore the message.
- Fading was not simulated.
- About one undecodable burst in 2000 passes the parity check with allowed
  values. Use `same_cell` on several bursts before believing a cell.
- Capture rates below 1.0833 MS/s are rejected.
- From M2: detection by power misses weak carriers (2 dB threshold); M3 decodes
  some of them. Shape is a hint. Usable width and alias rejection were measured
  at 2.4 MS/s only. `RtlSdrSource` cannot see losses inside the receiver; use at
  most 2.88 MS/s. The driver does not report the synthesiser's error. SigMF: one
  channel, `cu8` and `cf32_le`.

## Unverified assumptions

- Live scans were made with one receiver, in one place and on one day. No
  independent tool confirmed their cells (M7). A receiver unplugged during a scan
  was not tried; `MockSource` stands in for it.
- The rule for merging neighbour lists rests on the text of TS 44.018 and invented
  messages; type 2bis was never received.
- `Continuous` mode was tested for a few passes only, not for hours (M8).
- Protocol discriminator 0110 for radio resource messages: TS 44.018 §10.2 refers
  to TS 24.007, which is not in the baseline. Wireshark and all received messages
  agree with it.
- System Information 2bis and lists in the range formats were never received; they
  rest on invented messages and Wireshark, range 512 also on Annex J.6.
- The backend works on Linux.
- The usable passband scales with the sample rate.
- One channel decodes as a cell in one capture but is absent minutes later; not
  explained.

## Open technical questions

1. Which channels the CLI decodes by default: candidates, or all — M7.
2. Parallel decoding or a channeliser for scans of all channels — M8.

Settled in M6: pause for live devices, one selector per carrier (ADR 0011).

## Next recommended task

**M7 — CLI and live validation** ([roadmap](roadmap.md)).
Context and a ready-to-use prompt: [handoff-m7.md](handoff-m7.md).

## Decisions requiring owner approval

1. Merge of M6 and go-ahead for M7.
2. Add TS 24.007 to the baseline (one more PDF from ETSI), to verify the protocol
   discriminator?
3. A public contact address for a code of conduct.
