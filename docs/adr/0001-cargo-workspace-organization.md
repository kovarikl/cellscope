# 0001 — Cargo workspace organization

- Status: Accepted
- Date: 2026-12-21

## Context

Cellscope must keep radio processing, GSM protocol logic and scanning usable
without any particular frontend, keep native SDR drivers out of normal builds,
and stay easy to navigate for humans and agents. The bootstrap brief proposed
seven crates.

## Decision

- A virtual Cargo workspace (`resolver = "3"`, edition 2024) under `crates/`.
- Seven planned crates: `cellscope-core`, `-sdr`, `-rtlsdr`, `-dsp`, `-gsm`,
  `-scanner`, `-cli`. Their duties and allowed dependencies are in
  `docs/architecture/overview.md` and `dependency-graph.md`.
- A crate is created only when it has real content. M0 creates `core`,
  `sdr`, `gsm` and `cli`; `rtlsdr` arrives in M1, `dsp` and `scanner` in M2.
- Hardware backends are workspace members but not `default-members`.
- Shared package metadata, third-party versions and lints are defined once
  in the root manifest (`[workspace.package]`, `[workspace.dependencies]`,
  `[workspace.lints]`).
- Toolchain pinned in `rust-toolchain.toml` (1.100.1). `rust-version` equals
  the pinned minor version, because that is the only version tested.
- All crates are `publish = false` until a license is chosen and a release
  is planned.
- Cross-crate integration tests live in the crate that owns the behaviour
  (`crates/*/tests/`). The root `tests/` directory of the brief was dropped:
  a virtual workspace root cannot hold test targets.

## Consequences

- `cargo test --workspace` never compiles a driver.
- Dependency direction is checked by `cargo deny` (`wrappers`), not only by
  convention.
- GSM layers are modules inside one crate, so internal refactoring does not
  cause churn in crate boundaries.

## Alternatives considered

- **Single crate with modules:** simpler, but cannot keep native deps out of
  default builds or enforce `gsm ↛ sdr`.
- **One crate per GSM layer (phy/coding/rr):** more boundaries than the
  layers need; they are always used together.
- **Create all seven crates now, empty:** rejected as scaffolding without
  content; the plan and rules are documented instead.
