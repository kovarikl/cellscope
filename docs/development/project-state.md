# Project state

Snapshot for resuming work without conversation history. Replace stale
content; do not append a log. Last updated: 2026-12-21 (end of M0).

## Current milestone

**M0 — Engineering foundation: complete pending owner review.** M1 must not
start until the owner gives the go-ahead (see the handoff:
[handoff-m1.md](handoff-m1.md)).

## Completed (M0)

- Workspace: `cellscope-core`, `cellscope-sdr`, `cellscope-gsm`,
  `cellscope-cli`. Toolchain pinned to Rust 1.100.1, edition 2024.
- Real code with tests:
  - `core::Frequency`/`FrequencyRange` (integer Hz, checked arithmetic,
    exact display).
  - `sdr::SampleFormat`, `sdr::TuningCapabilities` (sorted/merged ranges,
    coverage queries for planning bands against hardware).
  - `gsm::band`: TS 45.005 §2 Table 2-2 fixed ARFCN designation for 9 bands,
    downlink band edges, reverse lookup.
  - `cellscope` CLI: `bands`, `arfcn <n> --band <id>`, `-v` logging.
- Tooling: workspace lints, rustfmt, clippy config, `.editorconfig`,
  `deny.toml` (licenses, advisories, sources, architectural bans),
  `scripts/check.sh`, `scripts/fetch-standards.sh` (+ checksums),
  `scripts/extract-standards-text.py`, CI workflow
  (`.github/workflows/ci.yml`).
- Docs: architecture (5), standards register + traceability, development
  (setup, roadmap, hardware, dependencies, DSP guidelines), testing
  (strategy, fixtures, validation), ADRs 0001–0009, AGENTS.md/CLAUDE.md,
  scoped GSM instructions, three Claude skills.

## Validation status (observed 2026-12-21, macOS 27.2.1 arm64, Rust 1.100.1)

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass |
| `cargo test --workspace --all-targets --locked` | pass — 22 tests (core 7, sdr 5, gsm 7, cli e2e 3) |
| `cargo test --workspace --doc --locked` | pass (no doc tests yet) |
| `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` | pass |
| `cargo deny check` (cargo-deny 0.22.3) | pass (`unused-wrapper` warnings expected for crates not created yet) |
| Dependency ban negative test | adding `cellscope-gsm` to `cellscope-sdr` → `cargo deny check bans` fails as intended (reverted) |
| Mutation check on band table | DCS 1800 origin altered → 2 tests fail as intended (reverted) |
| GitHub Actions CI | **never run** — no remote repository |
| Linux | **not run** |
| Hardware | **none attached; nothing hardware-verified** |

## Work in progress

None.

## Known blockers

- **License not chosen** (ADR 0008). Blocks outside contributions and any
  publishing. Owner decision.
- **No RTL-SDR available to the agent.** M1 hardware criteria need the owner
  to run opt-in tests.
- **No Git remote**, so CI has not executed. M0 is committed locally on
  `main` (initial commit); nothing has been pushed.

## Unverified assumptions

- RTL-SDR Blog V4 practical maximum sample rate without sample loss, and gain
  table: not stated in official pages read (docs/development/hardware.md).
- V4 output is interleaved unsigned 8-bit I/Q like other RTL2832U devices
  (standard librtlsdr behaviour, not confirmed from a V4-specific source).
- `rtl-sdr-rs` 0.4.5 works with the V4 as its README claims (untested).
- GMSK BT = 0.3 (TS 45.004 §2.4): text extraction garbled; confirm on the
  PDF page before M3 relies on it.
- BCCH carrier transmits on all timeslots with dummy bursts (TS 45.002
  §5.2.6): to confirm in M2 before using it for carrier classification.
- SigMF checksum field name (`core:sha512`): to confirm in M1.
- CI workflow syntax and action versions (`actions/checkout@v7`,
  `Swatinem/rust-cache@v2`, `EmbarkStudios/cargo-deny-action@v2`) are
  current per their GitHub releases on 2026-12-21 but have not run.

## Open technical questions

1. `cu8` → float zero offset (127.5 vs 127/128) — M1.
2. RTL-SDR capture rate: integer multiple of the GSM symbol rate via the
   RTL2832U resampler, or a convenient rate + rational resampling in `dsp`
   — M1/M3.
3. Channel implementation: `std::sync::mpsc::sync_channel` vs
   `crossbeam-channel` — M1.
4. Driver: `rtl-sdr-rs` vs FFI to Osmocom librtlsdr ≥ 2.0.0 (ADR 0009) — M1.
5. Storage for large recordings (Git LFS, release assets, object storage) —
   owner, before M2's real-recording criteria.
6. Pause semantics for live devices (frontend-integration.md) — M6.

## Next recommended task

Start **M1 — IQ input foundation** with the hardware-independent part first:
`Complex<f32>` sample type and `cu8` conversion, the `IqSource` trait and
`SourceCapabilities` (ADR 0002), a synthetic source and a source conformance
test suite. The RTL-SDR spike (ADR 0009) needs the owner's hardware. Details
and a ready-to-use prompt: [handoff-m1.md](handoff-m1.md).

## Decisions requiring owner approval

1. Project license (ADR 0008).
2. Whether to create a Git remote and push (then CI runs).
3. Recording storage strategy (open question 5).
4. Go-ahead for M1.
