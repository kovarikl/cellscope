# Project state

Snapshot for resuming work without conversation history. Replace stale
content; do not append a log. Last updated: 2026-12-23 (after M3).

## Current milestone

**M3 — GSM physical layer: complete**, merged (pull request 3). M4 must not start
until the owner gives the go-ahead.

| M3 acceptance criterion | Status | Evidence |
|---|---|---|
| BSIC and FN decoded from synthetic bursts across documented frequency offset, timing offset and SNR ranges | met | `cellscope-gsm/tests/synchronisation.rs`; rates in [benchmarks.md](../testing/benchmarks.md): all of 400 bursts from 3 dB Es/N0, ±15 kHz, any timing |
| SCH decoding validated against an independent vector (GSM-COD-001) | met | GSM-SCH-AIR-1: three blocks sent by a real base station. GSM-SCH-HAND-1: parity by hand |
| On a real recording, BSIC matches an independent tool | met | gr-gsm and Osmocom's decoder: 8 cells, 262 bursts, no difference ([validation.md](../testing/validation.md)) |

## Completed

- M0: workspace, tooling, CI, docs; frequencies, GSM band/ARFCN tables.
- M1: IQ sources, SigMF, RTL-SDR backend.
- M2: spectra, survey, carrier candidates. Merged (pull request 2).
- M3, `cellscope-dsp`: resampler for any ratio (ADR 0010).
- M3, `cellscope-gsm`: `phy` (channel selection, FCCH detection with frequency
  estimate, SCH timing, channel estimate and soft demodulation),
  `coding::sch`, `rr::sch`, `FrameNumber`, `sync`.
- M3: `synchronise` example in `cellscope-scanner` lists the cells in
  recordings; `scripts/decode-sch.py` does so with numpy only.
- Public repository: security policy, issue forms, pull request template,
  monthly Dependabot updates, README at M3. A code of conduct is missing: it
  needs a public contact address from the owner.

## Cells decoded in the recordings (observed 2026-12-22)

19 channels, one of them with two cells, including all 12 carriers of
GSM-CARRIERS-1. Three channels rest on three or four bursts only. gr-gsm
confirms eight cells. Which cell is on which channel is recorded in
`fixtures/local/m3-evidence/` on the owner's machine only: **channels with their
BSICs reveal where a recording was made, so never commit them** (owner
decision, 2026-12-22; the repository is public).

## Validation status (observed 2026-12-22, macOS 27.2 arm64, Rust 1.100.1)

| Check | Result |
|---|---|
| All steps of `scripts/check.sh` | pass — 141 tests |
| Opt-in tests on recordings | pass: 12 carriers detected, 9 pairs of recording and carrier decoded as by numpy |
| gr-gsm with Osmocom's SCH decoder, 37 pairs of recording and carrier | 15 agree in BSIC and frame numbers, 0 differ, 22 without a result from gr-gsm |
| Mutation checks | 11 deliberate defects; 10 found at once, the 11th (a wrong training bit) after adding a test |
| GitHub Actions CI | pass on Linux and macOS for commit `556f54a`. Pull requests now run on Linux only; macOS runs on `main` |
| Live reception (2026-12-23) | V4, whole E-GSM band, 18 captures of 2 s: 17 cells decoded, no samples dropped; gr-gsm agrees on 6 of them, none differ ([hardware.md](hardware.md)) |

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

**M4 — Broadcast channel decoding** ([roadmap](roadmap.md)).
Context and a ready-to-use prompt: [handoff-m4.md](handoff-m4.md).

## Decisions requiring owner approval

1. Go-ahead for M4.
