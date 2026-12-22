# Dependency policy and register

## Policy

Before adding a third-party crate, answer in this file: what it does for us;
maintenance (recent releases, maintainers); license (must pass `deny.toml`);
portability (pure Rust? native libs?); transitive dependency count;
performance relevance; and why std or a few lines of our own code would not
do. GSM-specific processing is never delegated to a dependency (ADR 0004).

Add versions in root `[workspace.dependencies]`; crates use
`foo.workspace = true`. Prefer `default-features = false` plus explicit
features. Run `cargo deny check` and `cargo tree -d` (duplicates) after.

## In use (M0)

Data from crates.io on 2026-12-21.

| Crate | Version | License | Used by | Why | Notes |
|---|---|---|---|---|---|
| clap | 4.6.10 | MIT OR Apache-2.0 | cellscope-cli | Argument parsing with derive, help, version. | `default-features = false`; features std, help, usage, error-context, derive. MSRV 1.85. |
| tracing | 0.1.45 | MIT | cellscope-cli (libraries later) | Structured diagnostics; libraries emit events, frontends choose the subscriber. | MSRV 1.71. |
| tracing-subscriber | 0.3.24 | MIT | cellscope-cli only | stderr log output with level from `-v`. | `default-features = false`; features fmt, std, ansi. No `env-filter` (avoids regex deps) until needed. |

## Evaluated, planned

| Crate | Version | License | For | Assessment |
|---|---|---|---|---|
| num-complex | 0.4.6 | MIT/Apache-2.0 | `Complex<f32>` sample type (M1) | De-facto standard; used by rustfft; tiny. **Planned.** |
| rustfft | 6.4.1 | MIT OR Apache-2.0 | FFT for PSD and FCCH detection (M2/M3) | Pure Rust, SIMD (NEON/AVX), widely used (44M downloads), MSRV 1.61. **Planned.** |
| serde + serde_json | 1.0.230 / 1.0.157 | MIT OR Apache-2.0 | SigMF metadata (M1), results export (M7) | Optional `serde` feature on library crates. **Planned.** |
| csv | 1.4.0 | Unlicense/MIT | CSV export (M7) | Mature. Unlicense would need adding to the allow-list, or choose the MIT side (deny handles OR). **Planned, CLI only.** |
| rtl-sdr-rs | 0.4.5 | MPL-2.0 | RTL-SDR backend (M1) | Pure Rust over `nusb`, claims Blog V4 support. Single maintainer, low download count, lists `mockall` as a normal dependency. Compatible with our MIT license; add MPL-2.0 to the allow-list if selected. **Candidate**, see ADR 0009. |
| nusb | 0.2.9 | Apache-2.0 OR MIT | transitively via rtl-sdr-rs | Pure Rust USB; maintained. |
| crossbeam-channel | 0.5.17 | MIT OR Apache-2.0 | event/IQ queues if std mpsc is insufficient | **Fallback only** (ADR 0007). |
| rand + rand_chacha | 0.10.5 / 0.10.1 | MIT OR Apache-2.0 | Seeded noise for synthetic fixtures (M2/M3) | dev-dependency or generator-only. **Planned.** |
| proptest | 1.12.0 | MIT OR Apache-2.0 | Property/fuzz-style tests of parsers (M5) | dev-dependency; MSRV 1.88. **Planned.** |
| criterion / divan | 0.8.2 / 0.1.21 | Apache-2.0 OR MIT / MIT OR Apache-2.0 | Benchmarks (M2+) | Choose one in M2; divan is lighter, criterion has richer statistics. |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | Error enums | Not needed yet: M0 errors are hand-written. Adopt only if error boilerplate grows. |

## Rejected

| Crate | Reason |
|---|---|
| rtlsdr 0.1.4 | Last release 2016; FFI bindings without maintenance. |
| rtlsdr_mt 2.2.0 | Last release 2022; GPL-2.0+. |
| sigmf 0.1.1 | Read-only, pre-1.0, no repository link on crates.io; we need writing too. Revisit later. |
| soapysdr 0.5.1 | Requires native SoapySDR (C++); possible future backend, not now. |
| chrono / time / jiff | Not needed: timestamps are sample-clock based; wall-clock uses `std::time::SystemTime`, formatted only at the export boundary. Revisit in M7 for RFC 3339 output (jiff or time). |
| anyhow | Libraries return typed errors; the CLI's error handling is simple enough without it. |
| any GSM decoder crate or binding | Forbidden by ADR 0004. |

## Auditing

`cargo deny check` (CI and `scripts/check.sh`) covers RustSec advisories
(including unmaintained and yanked crates), licenses, sources and
architectural bans. Review this register at every milestone exit.
