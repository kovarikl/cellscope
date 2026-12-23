# Cellscope

[![CI](https://github.com/kovarikl/cellscope/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/kovarikl/cellscope/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Cellscope is a native Rust platform for **passive** cellular radio discovery
and analysis with software-defined radio receivers. Its first goal is a
standards-based GSM (2G) cell scanner for the RTL-SDR Blog V4. It will find
GSM carriers, synchronise to them, decode the publicly broadcast System
Information, and report ARFCN, BSIC, MCC/MNC/LAC/Cell ID, neighbour cells and
relative signal levels.

> **Status: early development, M6 (scanner library) complete.**
> Cellscope finds GSM carriers, synchronises to their cells (BSIC, frame number),
> decodes the blocks of the broadcast control channel and parses their System
> Information. One library call scans a band and reports its cells; the command
> for it comes next. It has been tested on recordings and live. There are no
> releases, and the library APIs will change. See the
> [project state](docs/development/project-state.md) and the
> [roadmap](docs/development/roadmap.md).

What works today:

- IQ samples from an RTL-SDR Blog V4, SigMF recordings and a synthetic
  generator through one interface, and recording to SigMF
- Surveying a band and ranking carrier candidates
- Scanning bands in one call, once or continuously, with events, pause and
  cancellation
- Synchronising to cells in recordings and decoding their broadcast blocks,
  checked against gr-gsm
- Parsing System Information 1, 2, 2bis, 2ter, 3 and 4: network, location area and
  cell identity, neighbour lists, selection parameters; checked against Wireshark
- GSM band and ARFCN tables from 3GPP TS 45.005, with a CLI to query them

Cellscope only receives. It does not transmit, impersonate base stations,
identify or track subscribers, intercept private communications, or break
encryption.

## Try it

You need [rustup](https://rustup.rs), which installs the pinned Rust version by
itself. No SDR hardware or driver is needed for the first commands:

```sh
git clone https://github.com/kovarikl/cellscope.git
cd cellscope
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

Or scan the whole band for cells, live or in a set of recordings with one centre
frequency each; the output is as sensitive:

```sh
cargo run --release -p cellscope-cli --features rtlsdr --example live_scan -- egsm900 40
cargo run --release -p cellscope-scanner --example scan -- fixtures/local/*.sigmf-meta
```

Only the RTL-SDR Blog V4 on macOS has been tested with real signals. On Linux,
the code is built and tested without a receiver. See
[docs/development/hardware.md](docs/development/hardware.md).

## Legal

Radio reception is regulated differently in each country. You are responsible
for following the law where you use Cellscope. Recordings, decoded broadcast
blocks, and channels listed with their identity codes reveal where a recording
was made, so think before you publish them.

## Layout

The work is split into library crates: `cellscope-core` (shared types),
`cellscope-sdr` (IQ sources), `cellscope-rtlsdr` (RTL-SDR backend),
`cellscope-dsp` (signal processing), `cellscope-gsm` (GSM implementation) and
`cellscope-scanner` (surveys and complete scans). The `cellscope-cli` binary
sits on top. See
[docs/architecture/overview.md](docs/architecture/overview.md).

## Development

```sh
scripts/check.sh            # fmt, clippy, tests, docs, cargo-deny
scripts/fetch-standards.sh  # download the 3GPP/ETSI baseline (not committed)
```

The default build needs no SDR hardware or drivers. Details:
[docs/development/setup.md](docs/development/setup.md).

## Contributing

Bug reports and pull requests are welcome. Read
[CONTRIBUTING.md](CONTRIBUTING.md) first; [AGENTS.md](AGENTS.md) holds the rules
for all contributors, coding agents included. Report vulnerabilities privately
as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE), © 2026 Lukáš Kovařík.
