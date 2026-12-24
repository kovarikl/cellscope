# Handoff: starting M7 (CLI and live validation)

Use this once the M6 pull request is merged and the owner has approved
starting M7. Paste the prompt below into a fresh session in the repository
root.

## Prompt

```text
You are continuing development of Cellscope, a passive, receive-only Rust GSM
cell scanner. Start milestone M7 (CLI and live validation): a usable command
line tool on top of the scanner library. I approve starting M7.

1. Read AGENTS.md, docs/development/project-state.md, the M7 section of
   docs/development/roadmap.md and docs/development/handoff-m7.md (context
   below the prompt). Then read docs/architecture/frontend-integration.md,
   ADRs 0005 and 0011, docs/development/{hardware,dependencies}.md and
   docs/testing/{strategy,fixtures}.md.
2. Check that main contains M6 (crates/cellscope-scanner/src/scan/mod.rs
   exists); if not, stop and tell me. Create a branch from main. Run
   scripts/check.sh first.
3. Build in small tested steps: scan and replay with table output, then
   JSON and CSV with a schema version, then devices and record.
4. Keep scan logic out of the CLI. If something is missing, extend the
   scanner.
5. Test the binary end to end with synthetic signals. Ask me when you need
   the receiver, and tell me exactly what to run.
6. Finish with the milestone-validate skill, scripts/check.sh green, docs and
   project-state updated, and a report separating verified, unverified, planned
   and hardware-dependent items. Do not start M8.

Privacy: the GitHub repository is public. Never commit channels together with
their BSICs, or anything from BCCH blocks that identifies a cell. Keep such data
in fixtures/local/. Before any push, scan every commit for such data, not only
the final files.

Work autonomously, commit in small steps on your branch, and ask me before
pushing or publishing anything.
```

## Context the next session needs

**Interface from M6.** `ScanConfig::plan` and `scan::start`;
`crates/cellscope-scanner/examples/scan.rs` is a complete consumer in 90 lines.

**Live scans work.** `crates/cellscope-cli/examples/live_scan.rs` scans with the V4:
33 s for the candidates of E-GSM 900, 69 s for all channels, no samples lost
([hardware.md](hardware.md)). Its cells match earlier recordings, but no other
program has confirmed a live scan; that is the acceptance criterion of M7.
Cancelling takes up to 0.4 s, because tuning cannot be interrupted.

**Replay.** A `SigMfSource` can be tuned only to the frequencies it holds.
`tests/support/recordings.rs` joins one file per hop into a source; `replay` needs
the same, so it should move into a library.

**Serialization.** No scanner or GSM type has serde support yet (ADR 0005: an
optional feature and a `schema_version`).

**Committed expected output.** The acceptance criterion asks for offline replay of
a published recording with committed output. A result from real recordings
identifies cells, so use a synthetic recording, or ask the owner.

**Defaults to decide.** Candidates only (default) misses some weak cells; `All`
finds them and takes about twice as long live.
