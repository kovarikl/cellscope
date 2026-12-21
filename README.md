# Cellscope

Cellscope is a native Rust platform for **passive** cellular radio discovery
and analysis with software-defined radio receivers. Its first goal is a
standards-based GSM (2G) cell scanner for the RTL-SDR Blog V4. It will find
GSM carriers, synchronise to them, decode the publicly broadcast System
Information, and report ARFCN, BSIC, MCC/MNC/LAC/Cell ID, neighbour cells and
relative signal levels.

> **Status: M0 (engineering foundation).** There is no scanning yet. What
> works today: GSM band/ARFCN tables from 3GPP TS 45.005 and a CLI to query
> them. See [docs/development/project-state.md](docs/development/project-state.md)
> and the [roadmap](docs/development/roadmap.md).

Cellscope only receives. It does not transmit, impersonate base stations,
identify or track subscribers, intercept private communications, or break
encryption.

## Try it

```sh
cargo run -p cellscope-cli -- bands
cargo run -p cellscope-cli -- arfcn 975 --band egsm900
```

## Layout

The work is split into library crates: `cellscope-core` (shared types),
`cellscope-sdr` (IQ source model), `cellscope-gsm` (GSM implementation), and
later `cellscope-dsp`, `cellscope-scanner` and `cellscope-rtlsdr`. The
`cellscope-cli` binary sits on top. See
[docs/architecture/overview.md](docs/architecture/overview.md).

## Development

```sh
scripts/check.sh            # fmt, clippy, tests, docs, cargo-deny
scripts/fetch-standards.sh  # download the 3GPP/ETSI baseline (not committed)
```

The default build needs no SDR hardware or drivers. Details:
[docs/development/setup.md](docs/development/setup.md). Contributor and agent
rules: [CONTRIBUTING.md](CONTRIBUTING.md), [AGENTS.md](AGENTS.md).

## License

**Not yet chosen.** Until the owner picks one (see
[ADR 0008](docs/adr/0008-license-selection.md)), all rights are reserved.
