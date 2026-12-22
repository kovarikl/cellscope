# Dependency graph

## Allowed internal dependencies

An arrow `A --> B` means "A may depend on B". Any edge not drawn is forbidden.

```mermaid
flowchart LR
    cli[cellscope-cli] --> scanner[cellscope-scanner]
    cli --> gsm[cellscope-gsm]
    cli --> sdr[cellscope-sdr]
    cli --> rtlsdr[cellscope-rtlsdr]
    cli --> core[cellscope-core]
    scanner --> gsm
    scanner --> dsp[cellscope-dsp]
    scanner --> sdr
    scanner --> core
    gsm --> dsp
    gsm --> core
    dsp --> core
    sdr --> core
    rtlsdr --> sdr
    rtlsdr --> core
```

Today (M1) `core`, `sdr`, `gsm`, `rtlsdr` and `cli` exist; the edges in use
are `cli → gsm`, `cli → core`, `gsm → core`, `sdr → core`, `rtlsdr → sdr`,
`rtlsdr → core`. The CLI uses the backend from M7.

## Rules and their reasons

| Rule | Reason |
|---|---|
| `core` depends on no internal crate. | It is the shared vocabulary; anything else would create cycles. |
| `gsm` and `dsp` never depend on `sdr` or a backend. | Signal and protocol code must run on buffers from any source (files, synthetic, any device) and be testable without hardware. |
| `dsp` never depends on `gsm`. | Keeps generic primitives free of protocol constants; GSM-specific filters live in `gsm::phy`. |
| `scanner` never depends on a backend crate. | A frontend chooses the device and passes a `Box<dyn IqSource>` (or generic) in. Scanner tests use file/synthetic sources. |
| Only frontends depend on backends. | The frontend is the composition root. |
| `cli → gsm` is allowed for vocabulary only (`Band`, `Arfcn`). | Users name bands and channels on the command line. Any processing goes through the scanner. |
| Frontend-only crates (`clap`, `tracing-subscriber`) appear only under `cellscope-cli`. | Libraries emit `tracing` events but never install a subscriber or parse arguments. |

## Enforcement

`cargo deny check bans` (in CI) enforces the rules through `wrappers` entries
in [`deny.toml`](../../deny.toml): each entry lists the only crates allowed to
depend directly on a given crate. Verified on 2026-12-21: adding
`cellscope-gsm` as a dependency of `cellscope-sdr` makes `cargo deny check
bans` fail with `crate 'cellscope-gsm = 0.0.0' is explicitly banned`.

When a planned crate is created, add its `wrappers` entry in the same change.
`unused-wrapper` warnings for crates that do not exist yet are expected.

## Third-party dependencies

Current (M1): `clap`, `tracing`, `tracing-subscriber` in `cellscope-cli`;
`num-complex`, `serde`, `serde_json`, `sha2` in `cellscope-sdr`; `rtl-sdr-rs`
in `cellscope-rtlsdr` only (enforced by a `wrappers` entry). `tracing` will be
allowed in libraries for diagnostics.
Planned additions and their evaluation are in
[`../development/dependencies.md`](../development/dependencies.md).
