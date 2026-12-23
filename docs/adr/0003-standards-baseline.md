# 0003 — Standards baseline: 3GPP Release 19

- Status: Accepted
- Date: 2026-12-21

## Context

GSM is specified across the 45-series (physical layer), 44-series (L2/L3 RR)
and 24.008 (common IEs). Implementing from mixed versions risks inconsistent
references.

## Decision

Use 3GPP Release 19: TS 45.001/002/003/004/005/008/010 and TS 44.006/018 at
V19.0.0, and TS 24.008 at V19.5.0, read from the ETSI PDF publications. The
full register, with URLs and checksums, is `docs/standards/register.md`. Code
cites the 3GPP number, version and clause.

Addition (2026-12-23, approved by the owner): TS 44.004 V19.0.0, of the same
release, for the order of bit transmission.

## Consequences

- Clause numbers in code and docs are stable references for review.
- PDFs are fetched locally by script and never committed (copyright).
- A future baseline bump requires re-checking every traceability row whose
  clause changed.

## Alternatives considered

- **Original GSM Phase 2 (05.xx/04.xx):** historically accurate for many
  deployed networks but superseded; harder to obtain; later corrections lost.
- **Rel-18:** equally usable; Rel-19 is the newest complete set.
