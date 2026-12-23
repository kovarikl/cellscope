# Cellscope

Cellscope is a native Rust platform for **passive** cellular radio discovery
and analysis with software-defined radio receivers. Its first goal is a
standards-based GSM (2G) cell scanner for the RTL-SDR Blog V4. It will find
GSM carriers, synchronise to them, decode the publicly broadcast System
Information, and report ARFCN, BSIC, MCC/MNC/LAC/Cell ID, neighbour cells and
relative signal levels.

> **Status: M4 (broadcast channel decoding).** Cellscope finds GSM carriers,
> synchronises to their cells (BSIC, frame number) and decodes the blocks of the
> broadcast control channel. It does not interpret their messages yet, so it
> cannot name a network or cell. IQ samples come from an RTL-SDR Blog V4, SigMF
> recordings or a synthetic generator. See [docs/development/project-state.md](docs/development/project-state.md)
> and the [roadmap](docs/development/roadmap.md).

Cellscope only receives. It does not transmit, impersonate base stations,
identify or track subscribers, intercept private communications, or break
encryption.

## Try it

```sh
cargo run -p cellscope-cli -- bands
cargo run -p cellscope-cli -- arfcn 975 --band egsm900
```

With an RTL-SDR attached, record 5 seconds at 947 MHz (the CLI gets this in
M7):

```sh
mkdir -p fixtures/local
cargo run --release -p cellscope-rtlsdr --example record -- fixtures/local/test 947000000 2400000 5
```

Survey the E-GSM 900 band live at 40 dB gain, or in recordings:

```sh
cargo run --release -p cellscope-cli --features rtlsdr --example survey -- egsm900 --live 40
cargo run --release -p cellscope-cli --example survey -- egsm900 fixtures/local/test
```

List the cells in recordings, with `-b` also their broadcast blocks in hex. That
output identifies cells and so the place of the recording; do not publish it:

```sh
cargo run --release -p cellscope-scanner --example synchronise -- fixtures/local/test
```

## Layout

The work is split into library crates: `cellscope-core` (shared types),
`cellscope-sdr` (IQ sources), `cellscope-rtlsdr` (RTL-SDR backend),
`cellscope-dsp` (signal processing), `cellscope-gsm` (GSM implementation) and
`cellscope-scanner` (surveys, later complete scans). The `cellscope-cli` binary
sits on top. See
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

[MIT](LICENSE), © 2026 Lukáš Kovařík.
