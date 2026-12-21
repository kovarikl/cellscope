# 0005 — Frontend-independent application interface

- Status: Proposed (implemented and confirmed in M6)
- Date: 2026-12-21

## Context

Planned frontends: CLI, TUI, Tauri, native GUI, local web dashboard, remote
monitoring. None may shape the core, and none is built now.

## Decision

The scanner exposes plain Rust types: `ScanConfig` → validated `ScanPlan`
(against source capabilities) → `start` returns a `ScanHandle` (commands:
cancel, pause/resume where supported, state snapshot, latest spectrum, join)
and an event receiver (`ScanEvent`). Details and delivery semantics:
`docs/architecture/frontend-integration.md` and `concurrency.md`.

- No GUI framework, web framework or async runtime in library crates.
- serde support behind an optional `serde` feature on result/vocabulary types.
- Exported results carry a `schema_version`.

## Consequences

Frontends are adapters. The CLI must be written against the same public API a
GUI would use, which keeps the API honest.

## Alternatives considered

- **Async stream API (`futures::Stream`)**: convenient for async frontends but
  imposes a runtime model; can be added as an adapter later.
- **Callback registration**: runs consumer code on scanner threads; rejected
  because a slow callback would stall processing.
