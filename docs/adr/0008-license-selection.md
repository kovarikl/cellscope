# 0008 — Project license

- Status: Accepted (owner decision, 2026-12-22)
- Date: 2026-12-21

## Decision

**MIT**, copyright Lukáš Kovařík, for the whole repository. See `LICENSE`.

Consequences: anyone may reuse the code, including in closed-source products,
if they keep the notice. Dependencies must be compatible with MIT
distribution; `deny.toml` allows MIT, Apache-2.0 and Unicode-3.0. MPL-2.0
(`rtl-sdr-rs`) is compatible as an unmodified dependency and is added to the
allow-list only if ADR 0009 selects that driver. Binaries that link a GPL
driver such as librtlsdr must follow the GPL.

## Options considered

| Option | Fits | Watch out for |
|---|---|---|
| **MIT OR Apache-2.0** (Rust ecosystem default) | Most crates we depend on use it; maximal reuse of the libraries by other projects. | Allows closed-source derivatives. |
| **Apache-2.0** only | Explicit patent grant. | Incompatible with GPL-2.0-only code (not used here). |
| **MPL-2.0** | File-level copyleft: changes to Cellscope files stay open, linking from proprietary code allowed. | Less common in Rust; still OSI/FSF approved. |
| **GPL-3.0-or-later** | Strong copyleft; matches gr-gsm/Osmocom ecosystem. | Every downstream user (incl. future GUI) must be GPL; restricts library reuse. |

## Interactions to consider

- `rtl-sdr-rs` (backend candidate, ADR 0009) is **MPL-2.0**: compatible with
  all options above as a dependency (MPL is file-level).
- librtlsdr (alternative backend) is **GPL-2.0**; linking it from a backend
  crate makes that crate's distributed binaries GPL-bound. Keeping it in a
  separate, optional crate limits the effect.
