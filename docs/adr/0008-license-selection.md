# 0008 — Project license

- Status: **Open — requires the owner's decision.** No license has been
  applied; `Cargo.toml` has no `license` field and there is no `LICENSE`
  file. Until a license is chosen, the code is all-rights-reserved by
  default, which blocks outside contributions.
- Date: 2026-12-21

## Options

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
- `deny.toml` holds a provisional dependency license allow-list (MIT,
  Apache-2.0, Unicode-3.0) to update once this is decided.

## Decision

Pending. Recommended for discussion: `MIT OR Apache-2.0` for the library
crates, which keeps them reusable by any frontend. Owner to confirm.
