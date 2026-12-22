# Project state

Snapshot for resuming work without conversation history. Replace stale
content; do not append a log. Last updated: 2026-12-22 (M2).

## Current milestone

**M2 — RF observation: all criteria met, pending owner review**, on branch
`m2-rf-observation` (pull request 2). M3 must not start until the owner
gives the go-ahead.

| M2 acceptance criterion | Status | Evidence |
|---|---|---|
| Multi-tone and GMSK-like inputs detected at the right ARFCN, power error within a derived tolerance | met | `cellscope-scanner/tests/survey.rs`: five standard errors, computed from noise, bandwidth and dwell |
| Hop plan covers E-GSM 900 with no gaps | met | 18 hops; also checked for all nine bands at five sample rates |
| DC spike and band edges handled | met | `survey.rs` (offset on and off a carrier, first and last channel); seen on the V4 |
| Candidates on a real recording match independently identified carriers (owner-verified) | met, see note | all 12 carriers of GSM-CARRIERS-1 (numpy) are found; the owner saw the four strongest in SDR++ |

Note: the owner checked 930.0, 940.2, 948.6 and 949.2 MHz, with the same
receiver ([validation.md](../testing/validation.md)). The other eight carriers
rest on the numpy analysis. No cell has been identified yet.

## Completed

- M0: workspace, tooling, CI, docs; `core::Frequency`, GSM band/ARFCN tables,
  `cellscope bands` and `arfcn`.
- M1: `cellscope-sdr` (IQ sources, SigMF, conformance suite) and
  `cellscope-rtlsdr` (V4 backend). Merged; CI passed on Linux and macOS.
- M2, `cellscope-dsp`: averaged power spectra, frequency shift, FIR low-pass
  and decimation; benchmarks.
- M2, `cellscope-scanner`: hop planning, survey of any `IqSource`, candidate
  detection with shape (carrier, tone, broadband), spectrum snapshots.
- M2, `cellscope-gsm::modulation`: spectrum figures of a GMSK carrier.
- M2, `survey` example in `cellscope-cli`, for recordings and the live V4.

## Validation status (observed 2026-12-22, macOS 27.2 arm64, Rust 1.100.1)

| Check | Result |
|---|---|
| `scripts/check.sh` | pass — 108 tests (core 7, sdr 39, dsp 21, gsm 7, scanner 23, rtlsdr 8, cli 3) and one doc test |
| Opt-in test on recordings | pass |
| Channel levels against numpy, same samples | within ±0.05 dB |
| Live survey of E-GSM 900 on the V4 | three runs, 6.6 to 6.8 s, no breaks |
| Mutation checks | 8 deliberate defects; 7 found at once, the 8th (alias direction) after adding a test |
| GitHub Actions CI | runs on pull request 2, which has the current result. The first run failed on macOS only: a test allowed 50 ms for a late wake-up. Fixed in the test |
| Linux | M2 builds and its tests pass in CI; not run with a receiver |

## Work in progress

None.

## Known blockers

None.

## Known limitations

- Detection by power misses weak carriers. The threshold is 2 dB above the
  local floor; six carriers below it still showed frequency correction bursts
  to numpy. M3 can search for bursts on any channel.
- Shape is a hint. Parts of an LTE signal can look like a carrier (seen live
  at 951.2, 955.2 and 959.2 MHz), and a carrier inside a wideband signal is
  found only if it stands out from it.
- The local floor fails if carriers fill more than three quarters of the
  channels within 1 MHz.
- Usable width (±5/12 of the sample rate) and alias rejection (29 dB) were
  measured on the V4 at 2.4 MS/s only.
- Aliases are discounted only if their source is inside the surveyed band.
- `RtlSdrSource` cannot see losses inside the receiver or USB stack. They
  occur at 3.2 MS/s; use at most 2.88 MS/s, 2.4 MS/s by default.
- The driver reports neither the synthesiser's frequency error (up to about
  1.5 kHz) nor a failed lock.
- SigMF: one channel, `cu8` and `cf32_le`, 1.x metadata, no archives; one
  `SigMfWriter` recording holds one stream at one centre frequency.

## Unverified assumptions

- The backend works on Linux.
- The usable passband scales with the sample rate.
- ARFCN 996 (929.4 MHz) showed bursts in one of two captures; not explained.

## Open technical questions

1. Resampling to a GSM-friendly rate: `dsp` resampler from 2.4 MS/s
   (assumed), or a device rate that is a multiple of the symbol rate — M3.
2. Pause semantics for live devices (frontend-integration.md) — M6.

Settled in M2: no retune call on a running stream (ADR 0002); divan for
benchmarks; BT = 0.3 and continuous BCCH transmission confirmed in the
specifications (traceability GSM-PHY-002, -009). **Corrected:** the M1 carrier
at 951.0 MHz was an alias of 948.6 MHz ([hardware.md](hardware.md)).

## Next recommended task

After owner review: **M3 — GSM physical layer** ([roadmap](roadmap.md)).
Context and a ready-to-use prompt: [handoff-m3.md](handoff-m3.md).

## Decisions requiring owner approval

1. Review and merge the M2 pull request.
2. Go-ahead for M3.
