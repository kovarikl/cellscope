# Cellscope

[![CI](https://github.com/kovarikl/cellscope/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/kovarikl/cellscope/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Cellscope is a native Rust platform for **passive** cellular radio discovery
and analysis with software-defined radio receivers. Its first goal is a
standards-based GSM (2G) cell scanner for the RTL-SDR Blog V4. It finds
GSM carriers, synchronises to them, decodes the publicly broadcast System
Information, and reports ARFCN, BSIC, MCC/MNC/LAC/Cell ID, neighbour cells and
relative signal levels.

> **Status: early development, M7 (command line tool).**
> Cellscope finds GSM carriers, synchronises to their cells (BSIC, frame number),
> decodes the blocks of the broadcast control channel and parses their System
> Information. `cellscope scan` does all of this for a band. It has been tested on
> recordings and live. There are no releases, and the library APIs will change. See the
> [project state](docs/development/project-state.md) and the
> [roadmap](docs/development/roadmap.md).

What works today:

- A command line tool that scans live or in recordings and prints a table, JSON or CSV
- IQ samples from an RTL-SDR Blog V4, SigMF recordings and a synthetic
  generator through one interface, and recording to SigMF
- Surveying a band and ranking carrier candidates
- Scanning bands in one call, once or continuously, with events, pause and
  cancellation
- Synchronising to cells in recordings and decoding their broadcast blocks,
  checked against gr-gsm
- Parsing System Information 1, 2, 2bis, 2ter, 3 and 4: network, location area and
  cell identity, neighbour lists, selection parameters; checked against Wireshark
- GSM band and ARFCN tables from 3GPP TS 45.005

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

Find the cells in a recording. This one is synthetic, with two invented cells:

```sh
cargo run --release -p cellscope-cli -- replay fixtures/synthetic/two-cells
```

```text
ARFCN  DOWNLINK     BSIC   dBFS  OFFSET Hz  MCC  MNC    LAC     CI  BLOCKS  NEIGHBOURS
    1  935.200 MHz    10  -13.6        404  001   00  40501  57457     2/2           2
    4  935.800 MHz    53  -19.5       -251  001  011  27513  21158     2/2          1+
```

With an RTL-SDR attached, build with its driver, look at the receiver and scan the
E-GSM 900 band:

```sh
cargo build --release -p cellscope-cli --features rtlsdr
target/release/cellscope devices
target/release/cellscope scan
```

`scan` decodes the channels that stand out in a survey of the band. With
`--all-channels` it tries every channel: slower, but it finds some weak cells more.
`--format json` and `--format csv` are for other programs; the fields are described in
[docs/output-formats.md](docs/output-formats.md).

Record the band, one file per centre frequency, and evaluate it later:

```sh
mkdir -p fixtures/local/band
target/release/cellscope record fixtures/local/band/x --band egsm900
target/release/cellscope replay fixtures/local/band/x-*
```

Results and recordings of real cells tell where you are. Do not publish them without
a thought; `fixtures/local/` is ignored by Git.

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
