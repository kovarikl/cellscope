# Fixtures

See [docs/testing/fixtures.md](../docs/testing/fixtures.md) for formats,
metadata, provenance rules and storage. Summary:

- `synthetic/` — generator parameters and small generated outputs with expected results.
- `recordings/` — SigMF `.sigmf-meta` files only; data files are fetched, not committed.
- `golden/` — independent reference vectors, each listed in
  [docs/testing/validation.md](../docs/testing/validation.md).

Empty in M0: the first fixtures arrive in M1 (synthetic and SigMF) and M3
(golden PHY vectors). M0's golden ARFCN vectors are inline literals in
`crates/cellscope-gsm/src/band.rs` (vector set GSM-FREQ-GOLDEN-1).
