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

Dependabot proposes updates monthly (`.github/dependabot.yml`) and security
fixes at once. Review them like any other change, and update the versions below.

## In use

Data from crates.io on 2026-12-21 and 2026-12-22.

| Crate | Version | License | Used by | Why | Notes |
|---|---|---|---|---|---|
| clap | 4.6.10 | MIT OR Apache-2.0 | cellscope-cli | Argument parsing with derive, help, version. | `default-features = false`; features std, help, usage, error-context, derive. MSRV 1.85. |
| tracing | 0.1.45 | MIT | cellscope-cli (libraries later) | Structured diagnostics; libraries emit events, frontends choose the subscriber. | MSRV 1.71. |
| tracing-subscriber | 0.3.24 | MIT | cellscope-cli only | stderr log output with level from `-v`. | `default-features = false`; features fmt, std, ansi. No `env-filter` (avoids regex deps) until needed. |
| num-complex | 0.4.6 | MIT OR Apache-2.0 | cellscope-sdr, cellscope-dsp, cellscope-gsm | `Complex<f32>`, the sample type. The type rustfft uses. | `default-features = false`; feature std. One transitive crate (num-traits). MSRV 1.60. |
| serde, serde_json | 1.0.230, 1.0.157 | MIT OR Apache-2.0 | cellscope-sdr | SigMF metadata is JSON. | `default-features = false`; features std, derive. Not optional: every build of the crate has the SigMF source. MSRV 1.71. |
| sha2 | 0.11.3 | MIT OR Apache-2.0 | cellscope-sdr | `core:sha512` of SigMF recordings. RustCrypto, widely used. | `default-features = false`. Integrity check only, not security. Preferred over an own SHA-512, which would need its own validation. |
| rtl-sdr-rs | 0.4.5 | MPL-2.0 | cellscope-rtlsdr only | RTL-SDR driver (ADR 0009). | Pure Rust over `nusb` 0.2.9 (Apache-2.0 OR MIT). MPL-2.0 is file-level copyleft: fine as an unmodified dependency of an MIT project; changes to its files would have to be published under MPL-2.0. Lists `mockall` 0.11 as a normal dependency, which adds a dozen needless build-time crates and a second `syn` (duplicate warning in `cargo deny`). Single maintainer. |
| rustfft | 6.4.1 | MIT OR Apache-2.0 | cellscope-dsp | FFT. An own one would be slower and need its own validation. | Pure Rust with NEON/SSE/AVX selected at run time. Default features. Transitive: num-integer, num-traits, primal-check, strength_reduce, transpose. MSRV 1.61. Uses `unsafe` internally. |
| divan | 0.1.21 | MIT OR Apache-2.0 | cellscope-dsp, dev-dependency | Benchmarks. Lighter than criterion 0.8, whose statistics and plots are not needed. | Last release 2025-04. Pulls in clap, which `deny.toml` therefore allows below divan as well. |

## Evaluated, planned

| Crate | Version | License | For | Assessment |
|---|---|---|---|---|
| serde (more crates) | 1.0.230 | MIT OR Apache-2.0 | results export (M7) | Optional `serde` feature on core, gsm and scanner. **Planned.** |
| csv | 1.4.0 | Unlicense/MIT | CSV export (M7) | Mature. Unlicense would need adding to the allow-list, or choose the MIT side (deny handles OR). **Planned, CLI only.** |
| crossbeam-channel | 0.5.17 | MIT OR Apache-2.0 | event/IQ queues if std mpsc is insufficient | **Fallback only**; std channels chosen in M1 (ADR 0007). |
| rand + rand_chacha | 0.10.5 / 0.10.1 | MIT OR Apache-2.0 | Seeded randomness in tests (M2/M3) | Only if needed: the synthetic source uses an in-tree SplitMix64 (a few lines, sequence fixed for good, checked against published values). |
| proptest | 1.12.0 | MIT OR Apache-2.0 | Property tests of parsers | Not needed in M5: messages have 22 octets, so loops over all octet values and seeded random messages do the same without a dependency. |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | Error enums | Not needed yet: M0 errors are hand-written. Adopt only if error boilerplate grows. |

## Rejected

| Crate | Reason |
|---|---|
| rtlsdr 0.1.4 | Last release 2016; FFI bindings without maintenance. |
| rtlsdr_mt 2.2.0 | Last release 2022; GPL-2.0+. |
| sdr-rtl 0.1.1 | Pure Rust, MIT OR Apache-2.0, but its description covers R820T/R820T2 tuners only; the Blog V4 has an R828D. First releases. Revisit if it gains V4 support. |
| sigmf 0.1.1 | Read-only, pre-1.0, no repository link on crates.io; we need writing too. Revisit later. |
| soapysdr 0.5.1 | Requires native SoapySDR (C++); possible future backend, not now. |
| chrono / time / jiff | Not needed: timestamps are sample-clock based; wall-clock uses `std::time::SystemTime`. The one UTC string so far (`core:datetime` in SigMF) is formatted by a small tested function. Revisit in M7 for RFC 3339 output (jiff or time). |
| anyhow | Libraries return typed errors; the CLI's error handling is simple enough without it. |
| any GSM decoder crate or binding | Forbidden by ADR 0004. |

## Auditing

`cargo deny check` (CI and `scripts/check.sh`) covers RustSec advisories
(including unmaintained and yanked crates), licenses, sources and
architectural bans. Review this register at every milestone exit.
