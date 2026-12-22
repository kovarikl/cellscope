# Handoff: starting M1 (IQ input foundation)

Use this when the owner has approved starting M1. Paste the prompt below into
a fresh Claude Code session in the repository root.

## Prompt

```text
You are continuing development of Cellscope, a passive, receive-only Rust GSM
cell scanner. Start milestone M1 (IQ input foundation).

1. Read AGENTS.md, docs/development/project-state.md and the M1 section of
   docs/development/roadmap.md. Then read ADR 0002 (SDR abstraction),
   ADR 0006 (testing and fixtures, SigMF), ADR 0007 (concurrency),
   ADR 0009 (RTL-SDR driver), docs/development/dependencies.md and
   docs/development/dsp-guidelines.md.
2. Run scripts/check.sh to confirm a green baseline before changing anything.
3. Implement the hardware-independent part of M1 first, in small tested steps:
   a. Add num-complex (record it in dependencies.md). Define the sample type
      and cu8 -> Complex<f32> conversion; decide and document the zero offset
      (open question 1); test it against hand-computed values.
   b. Finalise ADR 0002: SourceCapabilities (tuning, sample rates, gain model,
      native format, frequency correction), StreamConfig/AppliedConfig,
      SourceError taxonomy, and the IqSource trait with bounded-time reads,
      sample-index metadata and discontinuity flags.
   c. A synthetic source (seeded tones and noise) and a reusable conformance
      test suite that every IqSource must pass (lifecycle, end of stream,
      cancellation latency, discontinuities, error injection via a mock).
   d. A minimal in-tree SigMF reader/writer for the fields in
      docs/testing/fixtures.md (serde/serde_json behind evaluation in
      dependencies.md). Validate reading against a SigMF file produced by an
      independent tool, with provenance in docs/testing/validation.md.
   e. Decide the channel implementation (open question 3) with a short note.
4. Prepare the RTL-SDR part but do not claim it works: create
   crates/cellscope-rtlsdr as a non-default workspace member (add its
   wrappers entry in deny.toml), implement IqSource on the chosen driver
   (ADR 0009 proposes rtl-sdr-rs), add opt-in hardware tests
   (#[ignore] + CELLSCOPE_HW_TESTS=1 + `hardware-tests` feature), and a CI
   job that only compiles it. Ask the owner to run the hardware tests and
   report results; record only observed results.
5. Keep scope: no DSP beyond conversion, no GSM processing, no scanner.
6. Finish with scripts/check.sh green, docs and traceability updated,
   project-state updated, and a report separating verified, unverified,
   planned and hardware-dependent items. Do not start M2.

If ADR 0009 selects rtl-sdr-rs, add MPL-2.0 to the deny.toml allow-list (the
project is MIT, ADR 0008; MPL-2.0 is compatible as a dependency). Ask the
owner before pushing or publishing anything, or when hardware results are
needed.
```

## Context the next session needs

- Spec PDFs are not in Git; run `scripts/fetch-standards.sh` (about 17 MB)
  if `docs/standards/local/` is empty.
- No hardware was available in M0. The owner has (or will have) an RTL-SDR
  Blog V4.
- `cargo-deny` 0.22.3 is installed on the owner's machine in
  `~/.cargo/bin`.
- `fixtures/synthetic/ci-tone` is a committed 8 KiB `cu8` tone at
  +sample_rate/4: use it for the conversion and SigMF reader tests. Our own
  script wrote it, so it does not count as the independent SigMF file.
