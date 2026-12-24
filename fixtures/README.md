# Fixtures

See [docs/testing/fixtures.md](../docs/testing/fixtures.md) for formats,
metadata, provenance rules and storage. Summary:

- `synthetic/` — generator parameters and small generated outputs with expected results.
- `recordings/` — SigMF `.sigmf-meta` files only; data files stay local, not committed.
- `golden/` — independent reference vectors, each listed in
  [docs/testing/validation.md](../docs/testing/validation.md).

`synthetic/ci-tone` is a tiny synthetic tone for CI, `synthetic/two-cells` a short
recording of two invented cells. Real recordings are not published. The golden ARFCN vectors are inline in
`crates/cellscope-gsm/src/band.rs` (GSM-FREQ-GOLDEN-1).
