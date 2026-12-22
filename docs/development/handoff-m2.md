# Handoff: starting M2 (RF observation)

**Used on 2026-12-22.** Kept as a template; the current state is in
[project-state.md](project-state.md). One statement below is wrong: 951.0 MHz
(ARFCN 80) is an alias of 948.6 MHz, not a carrier (see
[hardware.md](hardware.md)).

Use this once the M1 pull request is merged and the owner has approved
starting M2. Paste the prompt below into a fresh session in the repository
root.

## Prompt

```text
You are continuing development of Cellscope, a passive, receive-only Rust GSM
cell scanner. Start milestone M2 (RF observation): survey a band and find
candidate GSM carriers with their relative power. I approve starting M2.

1. Read AGENTS.md, docs/development/project-state.md, the M2 section of
   docs/development/roadmap.md and docs/development/handoff-m2.md (context
   below the prompt). Then read docs/development/dsp-guidelines.md,
   docs/architecture/{overview,data-flow,dependency-graph}.md, ADR 0002,
   0005 and 0007, docs/development/dependencies.md, hardware.md
   ("Observations") and docs/testing/{strategy,validation}.md.
2. Check that main contains M1 (crates/cellscope-rtlsdr exists); if not, stop
   and tell me. Create a new branch from main. Run scripts/check.sh to
   confirm a green baseline before changing anything.
3. Create crates/cellscope-dsp (depends on cellscope-core only), in small
   tested steps:
   a. Windowed FFT power spectrum with averaging, on rustfft (evaluated in
      dependencies.md; record the decision). Window, FFT size, overlap and
      averaging are parameters. Test bin <-> frequency mapping, power scaling
      (Parseval) and noise level against derived values.
   b. Frequency shift, FIR filter and decimation. State must survive arbitrary
      buffer splits. Test frequency responses and phase continuity.
4. Create crates/cellscope-scanner with only what M2 needs:
   a. Hop planning: band x SourceCapabilities x sample rate -> centre
      frequencies, using only the flat part of the passband, with no gaps, and
      a report of what cannot be tuned.
   b. Survey over any IqSource: tune, discard settling samples if measurement
      shows it is needed, average, and handle timeouts and discontinuities.
   c. Candidate detection on the ARFCN raster: relative power above a local
      noise-floor estimate. Handle the DC spike, band edges and adjacent
      channels. Report relative levels in dB, never dBm.
   d. Spectrum snapshot as a plain result type.
   Do not build scan handles, events or threads: that is M6 (ADR 0005, 0007).
5. Decide open question 2 (retune call on a running stream) from measured
   survey time, and record it. Change IqSource only if the numbers justify it;
   then update ADR 0002 and the conformance suite.
6. Validate on synthetic input first: multi-tone and GMSK-like signals at known
   ARFCNs and powers, with the power tolerance derived, not tuned. Then on the
   recordings in fixtures/local (git-ignored, on this machine) and on the
   attached RTL-SDR Blog V4 if it is connected and no other program uses it.
   Compare with an independent analysis (e.g. numpy) and ask me to confirm the
   carriers with SDR++. Record only observed results.
7. Confirm in TS 45.002 (docs/standards/local, or scripts/fetch-standards.sh)
   whether the BCCH carrier transmits on all timeslots before using that to
   classify carriers. Cite clauses and add traceability rows.
8. Choose criterion or divan, add first benchmarks, and write measured numbers
   with machine and commit to docs/testing/benchmarks.md.
9. Keep scope: no FCCH/SCH detection, demodulation or decoding (M3), no CLI
   scan command (M7).
10. Review with the dsp-review and milestone-validate skills. Finish with
    scripts/check.sh green, docs, traceability and project-state updated, and
    a report separating verified, unverified, planned and hardware-dependent
    items. Do not start M3.

Work autonomously, commit in small steps on your branch, and ask me before
pushing or publishing anything.
```

## Context the next session needs

**Interfaces from M1.** `cellscope_sdr::IqSource` (configure, start, read,
stop), `SourceCapabilities`, `SyntheticSource` with a `Scene` of tones at
absolute frequencies plus seeded noise (so it can be "surveyed" hop by hop),
`SigMfSource`, and `testing::{MockSource, conformance}`. The synthetic source
has no modulated signals: a GMSK-like generator is new work.

**Measured on the V4** (details in [hardware.md](hardware.md)):

- 2.4 MS/s is loss-free for 60 s. 3.2 MS/s loses samples invisibly.
- Stop, configure, start and first samples take about 0.22 s. With about 2 MHz
  usable per hop, the 35 MHz of E-GSM 900 need about 18 hops, i.e. about 4 s of
  retuning. The usable width is an assumption: measure the passband.
- Tuning was within 1.0 ppm; allow ±3.4 kHz at 950 MHz.
- Mean code is 127.4 against our zero level of 127.5: a small DC offset exists.
- Levels at 947 MHz changed little between 0 and 25.4 dB gain (converter
  noise). The captures below used 40.2 dB without clipping. Use a fixed gain
  for surveys; automatic gain makes hops incomparable.

**Recordings** in `fixtures/local/`, `cu8`, 2.4 MS/s, 2 s, gain 40.2 dB:
`m1-survey-936` to `-958` (every 2 MHz, so about 934.8–959.2 MHz; 925–935 MHz
is not covered) and `m1-ppm{-10,0,10}` at 948 MHz with that correction.
Carriers identified by FCCH timing: 940.2 MHz (ARFCN 26), 948.6 MHz (68) and
951.0 MHz (80). In that rough analysis they stood about 28, 29 and 10 dB above
the weakest raster channel of the capture. 949.2 and 950.6 MHz showed similar
power to 951.0 MHz but no FCCH pattern: useful cases for detection. This is
not a complete list of carriers. More captures: the `record` example of
`cellscope-rtlsdr`.

**Rules that are easy to miss.** `dsp` must not depend on `gsm` or `sdr`, and
the 200 kHz raster belongs to `gsm::band`, not `dsp`. `deny.toml` needs a
`wrappers` entry for each new crate. Hardware tests share one device: run them
with `--test-threads=1`.
