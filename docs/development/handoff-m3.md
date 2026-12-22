# Handoff: starting M3 (GSM physical layer)

**Used on 2026-12-22.** Kept as a template; the current state is in
[project-state.md](project-state.md).

Use this once the M2 pull request is merged and the owner has approved
starting M3. Paste the prompt below into a fresh session in the repository
root.

## Prompt

```text
You are continuing development of Cellscope, a passive, receive-only Rust GSM
cell scanner. Start milestone M3 (GSM physical layer): find the FCCH,
synchronise to the SCH, and decode BSIC and frame number. I approve starting
M3.

1. Read AGENTS.md, crates/cellscope-gsm/AGENTS.md,
   docs/development/project-state.md, the M3 section of
   docs/development/roadmap.md and docs/development/handoff-m3.md (context
   below the prompt). Then read docs/development/dsp-guidelines.md,
   docs/testing/{strategy,validation}.md and the rows GSM-PHY-*, GSM-COD-001
   and GSM-RR-001 of docs/standards/traceability.md with their clauses.
2. Check that main contains M2 (crates/cellscope-scanner exists); if not, stop
   and tell me. Create a branch from main. Run scripts/check.sh first.
3. Settle open question 1 (resampling) before writing the demodulator, and
   record the decision.
4. Use the standards-feature skill. Build in this order, each step tested:
   channel selection, FCCH detection with frequency estimate, SCH
   synchronisation, demodulation, SCH channel decoding, SCH information.
5. Validate SCH decoding against a vector that our own encoder did not produce
   (GSM-COD-001). On recordings, compare BSIC with an independent tool.
   Record only observed results.
6. Keep scope: broadcast channels only; no BCCH decoding (M4), no scan
   orchestration (M6), no CLI scan command (M7).
7. Review with the dsp-review and milestone-validate skills. Finish with
   scripts/check.sh green, docs, traceability and project-state updated, and a
   report separating verified, unverified, planned and hardware-dependent
   items. Do not start M4.

Work autonomously, commit in small steps on your branch, and ask me before
pushing or publishing anything.
```

## Context the next session needs

**Interfaces from M2.** `cellscope_dsp::{FrequencyShifter, FirDecimator,
fir::low_pass, SpectrumEstimator}`: state survives any buffer split; call
`reset` or `gap` after a discontinuity. There is no rational resampler.
`cellscope_scanner::{SurveyPlan, survey, detect}` gives ranked candidates.
`cellscope-gsm` does not use `cellscope-dsp` yet; the edge is allowed.

**GMSK generator.** `crates/cellscope-scanner/tests/support/mod.rs` makes
continuous random GMSK from TS 45.004. It has no bursts, training sequences or
differential encoding (§2.3), so M3 needs its own.

**Real input** in `fixtures/local/` (owner's machine, `cu8`, 2.4 MS/s):

- `m2-egsm-<centre kHz>`, 1 s each. Strong broadcast carriers: 948.6 MHz (30 dB
  above the floor, file 948100), 940.2 MHz (22 dB, 940100), 930.0 MHz (20 dB,
  930100), 931.0 MHz (14 dB, 930100), 949.2 MHz (14 dB, 950100). The full
  list is vector set GSM-CARRIERS-1.
- `m1-survey-948` and `m1-survey-940`: 2 s each with 948.6 and 940.2 MHz.
- One SCH burst follows each FCCH burst one frame later, so 1 s holds about 21.

**Traps.**

- A strong carrier appears again one sample rate away (2.4 MHz) with intact
  bursts. M1 took such an alias for a cell. Repeat at another sample rate if
  in doubt.
- At 949.2 and 949.4 MHz, more bursts than one cell can send were seen: two
  cells may share a channel.
- Levels of some carriers changed by 10 dB and more within minutes.
- Frequency error on the V4: allow ±3.4 kHz at 950 MHz.

**Independent tools.** `scripts/find-fcch-carriers.py` finds the bursts with
numpy only. No independent SCH decoder (such as gr-gsm) is installed; the BSIC
criterion needs one.
