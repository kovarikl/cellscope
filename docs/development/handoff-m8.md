# Handoff: starting M8 (robustness and performance)

Use this once the M7 pull request is merged and the owner has approved starting M8.
Paste the prompt below into a fresh session in the repository root.

## Prompt

```text
You are continuing development of Cellscope, a passive, receive-only Rust GSM
cell scanner. Start milestone M8 (robustness and performance). I approve
starting M8.

1. Read AGENTS.md, docs/development/project-state.md, the M8 section of
   docs/development/roadmap.md and docs/development/handoff-m8.md (context
   below the prompt). Then read docs/architecture/concurrency.md, ADR 0011,
   docs/testing/{strategy,benchmarks,validation}.md and
   docs/development/hardware.md.
2. Check that main contains M7 (crates/cellscope-cli/src/record.rs exists);
   if not, stop and tell me. Create a branch from main. Run scripts/check.sh
   first.
3. Work through the impairment matrix of the test strategy, then profile and
   measure, then the long run. Measure before optimising.
4. Ask me when you need the receiver, above all for the 24 h run, and tell me
   exactly what to run.
5. Finish with the milestone-validate skill, scripts/check.sh green, docs and
   project-state updated, and a report separating verified, unverified, planned
   and hardware-dependent items.

Privacy: the GitHub repository is public. Never commit channels together with
their BSICs, or anything from BCCH blocks that identifies a cell. Keep such data
in fixtures/local/. Before any push, scan every commit for such data, not only
the final files.

Work autonomously, commit in small steps on your branch, and ask me before
pushing or publishing anything.
```

## Context the next session needs

**The 24 h run has no command yet.** `ScanMode::Continuous` exists in the scanner,
but `cellscope scan` makes one pass. A continuous mode needs an output of its own, such
as one JSON object per line; events are not serializable yet (ADR 0012).

**Not tried:** unplugging the receiver during a scan (the backend alone was tested in
M1), Linux with a receiver, fading, runs longer than some minutes.

**Weak cells.** Six cells of the live scans of M7 have no independent confirmation;
gr-gsm finds nothing there ([validation](../testing/validation.md)). Decode rates against
Es/N0 are in the [benchmarks](../testing/benchmarks.md), from synthetic signals only.

**Speed.** Selecting a channel takes 90 % of the computing time (ADR 0011). A scan of
all channels takes about twice as long as one of the candidates.
