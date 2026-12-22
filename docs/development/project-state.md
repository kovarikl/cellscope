# Project state

Snapshot for resuming work without conversation history. Replace stale
content; do not append a log. Last updated: 2026-12-22 (M1).

## Current milestone

**M1 — IQ input foundation: complete pending owner review**, on branch
`m1-iq-input-foundation` (not pushed). M2 must not start until the owner
gives the go-ahead.

| M1 acceptance criterion | Status | Evidence |
|---|---|---|
| File and synthetic sources pass one conformance suite | met | `cellscope-sdr/tests/conformance.rs`; the suite detects 9 deliberate defects |
| `cu8` conversion checked against hand-computed values | met | vector set SDR-CU8-1 |
| Own SigMF files read back; independent file read | met | `cellscope-sdr/tests/sigmf.rs`, vector set SIGMF-PY-1 |
| V4 enumerated with capabilities | met | observed, [hardware.md](hardware.md) |
| ≥ 60 s recording with zero dropped buffers | met | 2.4 MS/s, checked with the receiver's test pattern |
| Known strong carrier at the expected frequency | met, see note | three GSM carriers within 1.0 ppm |
| ADR 0009 decided, dependency register updated | met | |

Note: the criteria say "owner-run". The agent ran the hardware tests on the
owner's attached V4. The carriers were identified by their FCCH timing with
SigMF Python and numpy, not by prior knowledge or a second receiver; the owner
can confirm ARFCN 26, 68 and 80 with SDR++.

## Completed

- M0: workspace, tooling, CI, docs; `core::Frequency`, GSM band/ARFCN tables,
  `cellscope bands` and `arfcn`.
- M1, `cellscope-sdr`: `Sample` and conversions; capabilities, configuration
  and error model; `IqSource`; `SyntheticSource`; SigMF reader and writer;
  conformance suite and `MockSource`.
- M1, `cellscope-rtlsdr` (not a default member): enumeration and
  `RtlSdrSource` on `rtl-sdr-rs`; opt-in hardware tests; `record` example.
- CI job `hardware-compile`, not yet run (nothing has been pushed).

## Validation status (observed 2026-12-22, macOS 27.2 arm64, Rust 1.100.1)

| Check | Result |
|---|---|
| `scripts/check.sh` | pass — 64 tests (core 7, sdr 39, rtlsdr 8, gsm 7, cli 3) |
| Hardware tests on the V4 | pass, except the unplug test: failed when the owner ran it, fixed since, retest pending |
| Mutation checks | zero offset 128 instead of 127.5 → conversion tests fail; stale first transfer kept → restart test fails (both reverted) |
| GitHub Actions CI | last run on M0 (`ab4741f`); **M1 has not run in CI** |
| Linux | M1 not built or tested there |

## Work in progress

None.

## Known blockers

None.

## Known limitations

- `RtlSdrSource` cannot see losses inside the receiver or USB stack. They
  occur at 3.2 MS/s; use at most 2.88 MS/s (12 s tested), 2.4 MS/s by default.
- The driver reports neither the synthesiser's frequency error (up to about
  1.5 kHz) nor a failed lock.
- A retune takes about 0.22 s, because it restarts the stream. A survey of
  the 35 MHz E-GSM 900 downlink needs roughly 20 hops.
- SigMF: one channel, `cu8` and `cf32_le`, 1.x metadata, no archives.
- One `SigMfWriter` recording holds one stream at one centre frequency.

## Unverified assumptions

- Disconnecting the receiver while streaming yields `DeviceLost`. The owner's
  unplug test failed on 2026-12-22 (reported as `Backend`); a fix is in place
  but has not been retested by unplugging.
- The backend works on Linux.
- GMSK BT = 0.3 (TS 45.004 §2.4): text extraction garbled; confirm on the
  PDF page before M3 relies on it.
- BCCH carrier transmits on all timeslots with dummy bursts (TS 45.002
  §5.2.6): to confirm in M2 before using it for carrier classification.

## Open technical questions

1. Resampling to a GSM-friendly rate: `dsp` resampler from 2.4 MS/s
   (assumed), or a device rate that is a multiple of the symbol rate — M3.
2. Is a retune call on a running stream needed for survey speed? — M2.
3. Pause semantics for live devices (frontend-integration.md) — M6.

Settled in M1: `cu8` zero level 127.5 (ADR 0002), std channels (ADR 0007),
`rtl-sdr-rs` (ADR 0009).

## Next recommended task

After owner review: **M2 — RF observation**
([roadmap](roadmap.md)). 15 captures of 2 s across 936–958 MHz are in
`fixtures/local/` on the owner's machine (git-ignored, 143 MB) and can serve
as first real input.

## Decisions requiring owner approval

1. Push the branch and open a pull request (this also runs CI for M1).
2. Go-ahead for M2.
