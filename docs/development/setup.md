# Development setup

## Requirements

| Tool | Version | Needed for |
|---|---|---|
| rustup | any recent | installs the pinned toolchain automatically from `rust-toolchain.toml` |
| Rust | **1.100.1** (pinned), with rustfmt + clippy | everything |
| cargo-deny | 0.22.3 (tested) | `cargo deny check`: licenses, advisories, dependency rules |
| curl, shasum | system | `scripts/fetch-standards.sh` |
| Python 3 + `pypdf` | optional | `scripts/extract-standards-text.py` (greppable spec text) |
| RTL-SDR driver | **not needed** for default builds | hardware work only, see [hardware.md](hardware.md) |

No crate needs a native library, the RTL-SDR backend included.

```sh
# one-time
rustup show                       # inside the repo: installs 1.100.1 if missing
cargo install cargo-deny --locked
scripts/fetch-standards.sh        # downloads the spec PDFs (~17 MB) to docs/standards/local/
```

## Validation commands

`scripts/check.sh` runs all of these in order and is what CI runs:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p cellscope-rtlsdr --all-targets --features hardware-tests --locked -- -D warnings
cargo clippy -p cellscope-scanner --all-targets --locked -- -D warnings
cargo clippy -p cellscope-cli --all-targets --features rtlsdr --locked -- -D warnings
cargo test --workspace --all-targets --locked
cargo test --workspace --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
cargo deny check
```

Hardware tests: CI compiles them, only a person with a receiver runs them
([hardware.md](hardware.md)):

```sh
cargo clippy -p cellscope-rtlsdr --all-targets --features hardware-tests --locked -- -D warnings
cargo clippy -p cellscope-cli --all-targets --features rtlsdr --locked -- -D warnings
```

## Lints

Configured once in the root `Cargo.toml` (`[workspace.lints]`), inherited by
every crate with `[lints] workspace = true`. Highlights: `unsafe_code =
"forbid"`, `missing_docs`, clippy cast lints (explicit numeric conversions),
`unwrap_used`/`expect_used`/`panic` outside tests, no `print!` (results go
through `Write`, logs through `tracing`). `clippy.toml` relaxes the panicking
lints inside `#[test]` functions.

## Toolchain updates

1. Change `channel` in `rust-toolchain.toml` and `rust-version` in
   `Cargo.toml`.
2. Run `scripts/check.sh`; fix new lints rather than allowing them.
3. Note the change in project-state.

## Platforms

| Platform | Status |
|---|---|
| macOS 27 (arm64) | M0 validation run locally (2026-12-21): all checks pass. No hardware tested. |
| Linux (Ubuntu, CI) | CI (`ubuntu-latest`) passes since 2026-12-22. No hardware tested. Intended primary hardware platform. |
| macOS (CI) | CI (`macos-latest`) passes since 2026-12-22. Runs on pushes to `main` and by hand, not on pull requests. |
| Windows | Not tested. The hardware-independent crates use only `std`, so they are expected to build; no claim is made. |

## Editor

`.editorconfig` sets UTF-8, LF, 4-space Rust indentation. rust-analyzer picks
up the pinned toolchain automatically.

## Claude Code and other agent tooling

Nothing agent-specific is required to develop Cellscope; plain cargo works.

Available and used in M0: web research and page fetching (spec/driver
research), Bash, file tools. No plugins or MCP servers were installed.
Repository-local skills live in `.claude/skills/` (see `CLAUDE.md`).

Optional tools that would help, none required:

| Tool | Provides | Why useful | Setup |
|---|---|---|---|
| rust-analyzer LSP integration for the agent | go-to-definition, type info | faster navigation as the codebase grows | editor/agent LSP plugin of your choice |
| `pdftotext` (poppler) | better PDF text than pypdf | grepping equations/tables in specs | `brew install poppler` / `apt install poppler-utils` |
| GNU Radio + gr-gsm (outside the repo) | independent GSM decoder | producing validation vectors (M3–M5) | distro packages; Linux recommended |
| Wireshark | GSMTAP dissector | independent SI message decoding (M5) | distro packages |
