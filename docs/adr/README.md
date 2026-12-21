# Architecture Decision Records

One file per decision: `NNNN-short-title.md`. Never rewrite an accepted
ADR's decision; supersede it with a new ADR and update the old one's status.

Status values: **Proposed** (direction agreed for planning; to be confirmed
when implemented), **Accepted**, **Open** (needs an owner decision),
**Superseded by NNNN**.

| ADR | Title | Status |
|---|---|---|
| [0001](0001-cargo-workspace-organization.md) | Cargo workspace organization | Accepted |
| [0002](0002-sdr-hardware-abstraction.md) | SDR hardware abstraction | Accepted (principles); trait shape Proposed for M1 |
| [0003](0003-standards-baseline.md) | Standards baseline: 3GPP Release 19 | Accepted |
| [0004](0004-native-rust-implementation-boundaries.md) | Native Rust implementation boundaries | Accepted |
| [0005](0005-frontend-independent-interface.md) | Frontend-independent application interface | Proposed (M6) |
| [0006](0006-testing-and-fixture-strategy.md) | Testing and fixture strategy | Accepted; SigMF adoption Proposed (M1) |
| [0007](0007-concurrency-and-data-flow.md) | Concurrency and data flow | Accepted (principles) |
| [0008](0008-license-selection.md) | Project license | **Open — owner decision** |
| [0009](0009-rtl-sdr-driver.md) | RTL-SDR driver approach | Proposed (decide in M1) |

Template:

```markdown
# NNNN — Title
- Status: Proposed | Accepted | Open | Superseded by NNNN
- Date: YYYY-MM-DD
## Context
## Decision
## Consequences
## Alternatives considered
```
