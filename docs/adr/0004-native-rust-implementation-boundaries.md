# 0004 — Native Rust implementation boundaries

- Status: Accepted
- Date: 2026-12-21

## Decision

- All GSM-specific processing (synchronisation, demodulation, channel
  decoding, LAPDm, RR parsing) is implemented in Rust in `cellscope-gsm`.
  No GSM decoder library, binding or code port is used.
- Third-party crates are allowed for: SDR/USB access, FFT, complex numbers,
  generic numerics, serialization, CLI parsing, logging, testing and
  benchmarking — each evaluated per `docs/development/dependencies.md`.
- gr-gsm, OsmocomBB, libosmocore and similar GPL projects may be used as
  **external validation tools** (run separately, compare outputs) and read as
  references. Their code is not copied or translated.
- `unsafe` is forbidden workspace-wide. A hardware backend that needs FFI
  overrides the lint locally, wraps all `unsafe` in one module, and documents
  each block's invariants (`// SAFETY:` comments; clippy
  `undocumented_unsafe_blocks` is on).

## Consequences

The project owns its correctness and needs independent test vectors
(ADR 0006). Licensing of the core stays independent of GPL references.
