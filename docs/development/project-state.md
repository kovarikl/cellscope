# Project state

Snapshot for resuming work without conversation history. Replace stale
content; do not append a log. Last updated: 2026-12-23 (after M4).

## Current milestone

**M4 — Broadcast channel decoding: complete**, merged (pull request 6).
M5 must not start until the owner gives the go-ahead.

| M4 acceptance criterion | Status | Evidence |
|---|---|---|
| 23-octet BCCH payloads from a real recording match an independent decoder byte for byte for all blocks that tool decodes | met | gr-gsm and Osmocom's decoder: 112 blocks, 10 cells, no difference, none missing ([validation.md](../testing/validation.md)) |
| Fire code rejects corrupted blocks | met | `coding::bcch::tests`: `corrupted_blocks_are_rejected`, `the_fire_code_detects_every_wrong_bit` |
| Decode rate vs SNR measured on synthetic data and recorded | met | [benchmarks.md](../testing/benchmarks.md): 95 % at 2 dB Es/N0, all of 400 blocks from 4 dB |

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
| All steps of `scripts/check.sh` | pass — 163 tests |
| Opt-in tests on recordings | pass: 12 carriers detected, 9 pairs of recording and carrier synchronised as by numpy, 112 BCCH blocks as by gr-gsm |
| BCCH blocks from Osmocom's encoder (invented octets) | 2 of 2 decoded |
| BCCH in all 66 recordings | 249 of 379 blocks decoded; 137 of them have no independent confirmation |
| SCH against gr-gsm (M3), 57 pairs of recording and cell | 22 agree, 0 differ, 34 without a result from gr-gsm, 1 where it finds only the other cell |
| Mutation checks (M4) | 15 deliberate defects, all found. Two others first survived: one led to a better test, one to removing the timing search, which lost blocks |
| GitHub Actions CI | pass on Linux for M4 (pull request 6). macOS runs on `main` only; its jobs failed there after M3 because GitHub had no runner free |
| Live reception (2026-12-23, M3) | V4, whole E-GSM band, 18 captures of 2 s: 17 cells synchronised, no samples dropped ([hardware.md](hardware.md)). M4 used these captures as files |

## Work in progress

None.

## Known blockers

None.

## Known limitations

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

- The backend works on Linux.
- The usable passband scales with the sample rate.
- One channel decodes as a cell in one capture but is absent minutes later; not
  explained.

## Open technical questions

1. Pause semantics for live devices (frontend-integration.md) — M6.
2. One selector per carrier or a channeliser for many — M6, with measurements.

Settled in M3: resampling (ADR 0010).

## Next recommended task

**M5 — GSM protocol layer** ([roadmap](roadmap.md)).
Context and a ready-to-use prompt: [handoff-m5.md](handoff-m5.md).

## Decisions requiring owner approval

1. Go-ahead for M5.
2. A public contact address for a code of conduct.
