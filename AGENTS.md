# AGENTS.md — Cellscope

Canonical instructions for any coding agent (and human) working in this
repository. Keep this file short; details live in the linked documents.

## Purpose

Cellscope is a native Rust platform for **passive** cellular radio discovery
and analysis with SDR hardware. First target: a standards-based GSM (2G) cell
scanner for the RTL-SDR Blog V4, starting with the GSM 900 downlink. The
library crates must be usable without the CLI.

## Scope boundaries (non-negotiable)

Receive-only. Publicly broadcast cell/network information only (FCCH, SCH,
BCCH, System Information). Never implement or add code paths for:
transmission, base station impersonation, subscriber identification or
tracking (IMSI/TMSI/paging content collection), interception of private
communications (traffic or dedicated channels), encryption cracking, or any
active interaction with a network. If a task seems to need any of these, stop
and ask the owner.

## Start of every session

1. Read this file and [`docs/development/project-state.md`](docs/development/project-state.md).
2. Find the active milestone and its acceptance criteria in
   [`docs/development/roadmap.md`](docs/development/roadmap.md).
3. Read the architecture and standards documents relevant to the task.
4. Follow the workflow below. Do not start the next milestone without the
   owner's go-ahead.

## Repository map

| Path | Content |
|---|---|
| `crates/cellscope-core` | Shared value types (frequencies; later measurements, timestamps, observations). No deps. |
| `crates/cellscope-sdr` | Hardware-independent IQ sources: `IqSource`, capabilities, SigMF and synthetic sources, conformance suite. |
| `crates/cellscope-rtlsdr` | RTL-SDR backend (not a default member). |
| `crates/cellscope-gsm` | Native GSM implementation. Has its own [`AGENTS.md`](crates/cellscope-gsm/AGENTS.md). |
| `crates/cellscope-dsp` | Generic DSP: power spectra, frequency shift, FIR, decimation, resampling. |
| `crates/cellscope-scanner` | Hop planning, band survey, carrier candidates, complete scans (threads, events, cells). |
| `crates/cellscope-cli` | Thin `cellscope` binary. Presentation only. |
| `docs/architecture/` | Overview, dependency graph, data flow, concurrency, frontend integration. |
| `docs/standards/` | Standards register, traceability matrix, local spec copies (git-ignored). |
| `docs/development/` | Setup, roadmap, project state, hardware, dependencies, handoff notes. |
| `docs/testing/` | Test strategy, fixtures, validation provenance. |
| `docs/adr/` | Architecture Decision Records. |
| `fixtures/` | Synthetic generators' outputs, recording metadata, golden vectors. |
| `scripts/` | `check.sh` (full local validation), `fetch-standards.sh`, generators and independent numpy checks. |

Responsibilities of each crate:
[`docs/architecture/overview.md`](docs/architecture/overview.md).

## Architectural rules

- Dependency direction is fixed in
  [`docs/architecture/dependency-graph.md`](docs/architecture/dependency-graph.md)
  and enforced by `cargo deny check bans`. Never add an edge it forbids;
  change the ADR first if a new edge is truly needed.
- `cellscope-gsm` and `cellscope-dsp` never depend on `cellscope-sdr` or any
  hardware crate. They process buffers, not devices.
- No GUI framework, async runtime, or frontend library in library crates.
- Hardware/native/FFI code lives only in backend crates, which are not
  `default-members`. `unsafe` is forbidden workspace-wide; a backend that
  needs it overrides the lint locally and documents every invariant.
- Raw IQ never travels through the application event channel (see
  [`docs/architecture/concurrency.md`](docs/architecture/concurrency.md)).
- No speculative abstractions: add a trait, crate or feature flag when a
  second real implementation or an accepted ADR needs it.

## Standards first

- The baseline is 3GPP Release 19 as listed in
  [`docs/standards/register.md`](docs/standards/register.md). Run
  `scripts/fetch-standards.sh` to get the PDFs locally (never commit them).
- Every standards-derived constant, table or algorithm cites spec, version
  and clause in a doc comment, and gets a row in
  [`docs/standards/traceability.md`](docs/standards/traceability.md).
- Never invent constants, field layouts or requirements. If the spec text is
  unavailable or ambiguous, mark it `UNVERIFIED` in code and in
  project-state, and ask.
- gr-gsm, OsmocomBB and similar projects may be read as independent
  references and used as external validation tools. Do not copy their code
  (GPL) and never add them as dependencies.

## Dependencies

Policy: [`docs/development/dependencies.md`](docs/development/dependencies.md).
Before adding any third-party crate, evaluate maintenance, license,
portability, transitive deps and necessity, and record the decision there.
Add versions via `[workspace.dependencies]`. `cargo deny check` must pass.

## Coding conventions

- Rust edition 2024, toolchain pinned in `rust-toolchain.toml`.
- Integer hertz for frequencies (`cellscope_core::Frequency`); `f32` complex
  baseband for DSP; document units in names or doc comments.
- Library code returns errors and never panics on input-dependent paths
  (`unwrap`/`expect`/`panic` are lint warnings → CI errors). Tests may unwrap.
- Lossy numeric casts must be explicit and justified (clippy cast lints on).
- Public items have doc comments (`missing_docs` is on).
- Stdout is for results, stderr for logs (`tracing`, initialised only in the
  CLI).

## Validation (all must pass before a task is done)

```sh
scripts/check.sh     # runs all of the following
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p cellscope-rtlsdr --all-targets --features hardware-tests --locked -- -D warnings
cargo clippy -p cellscope-scanner --all-targets --locked -- -D warnings
cargo clippy -p cellscope-cli --all-targets --features rtlsdr --locked -- -D warnings
cargo test --workspace --all-targets --locked
cargo test --workspace --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
cargo deny check
```

No command needs SDR hardware. Hardware tests are opt-in (see
[`docs/development/hardware.md`](docs/development/hardware.md)).

## Testing requirements

See [`docs/testing/strategy.md`](docs/testing/strategy.md). In short: unit
tests for all deterministic logic; standards-derived code is checked against
**independently sourced** vectors (hand-computed from the spec, official
examples, or external tools), never only against a round trip through code
written by the same agent. Record each vector's provenance in
[`docs/testing/validation.md`](docs/testing/validation.md). Fixed seeds for
anything random.

## Definition of done

A task is done only when: acceptance criteria are met; relevant tests exist
and pass; fmt/clippy/doc/deny pass; dependency rules hold; public API is
documented; standards references are recorded in the traceability matrix;
known limitations are written down; project-state is updated; and nothing
claims correctness, hardware behaviour or performance that was not observed.

## Workflow

1. Read AGENTS.md and project-state. 2. Identify the milestone and its
acceptance criteria. 3. Read the relevant architecture/standards docs.
4. List missing or unverified information. 5. Make a small, testable plan.
6. Write tests and implementation. 7. Run validation. 8. Fix failures — never
by deleting, ignoring or weakening tests. 9. Review correctness and
architecture. 10. Update docs. 11. Update project-state. 12. Report results
and blockers.

Work autonomously on reversible engineering decisions inside this scope.
**Ask the owner** when: hardware interaction is needed but unavailable; an
architectural decision is not settled by existing docs/ADRs; a specification
is unavailable or ambiguous; a licensing question arises; or an action is
irreversible or externally visible (pushing, publishing, creating accounts or
remote resources).

## Uncertainty and honesty

- Never fabricate test results, hardware observations, benchmarks or
  compliance claims. Label things *verified*, *unverified*, *planned* or
  *hardware-dependent*.
- Do not weaken acceptance criteria to finish a milestone; record the gap.
- This repository is public. Never commit data that reveals where a recording
  was made, such as channels with the identity codes received on them
  ([fixtures](docs/testing/fixtures.md)).
- Record new assumptions in project-state under "Unverified assumptions".

## Updating project state

Update [`docs/development/project-state.md`](docs/development/project-state.md)
at the end of every task: milestone, completed, in progress, blockers,
unverified assumptions, open questions, next task, validation status. Replace
stale content; it is a snapshot, not a log (Git is the log). Significant
decisions go into a new ADR, not into project-state.
