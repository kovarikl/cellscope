#!/usr/bin/env bash
# Full local validation, identical to CI (.github/workflows/ci.yml).
# Needs no SDR hardware and no native SDR libraries.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

run() { echo "+ $*"; "$@"; }

run cargo fmt --all -- --check
run cargo clippy --workspace --all-targets --locked -- -D warnings
# Without the optional features that the CLI turns on.
run cargo clippy -p cellscope-scanner --all-targets --locked -- -D warnings
# Compiles the hardware tests; running them needs a receiver.
run cargo clippy -p cellscope-rtlsdr --all-targets --features hardware-tests --locked -- -D warnings
run cargo clippy -p cellscope-cli --all-targets --features rtlsdr --locked -- -D warnings
run cargo test --workspace --all-targets --locked
run cargo test --workspace --doc --locked
RUSTDOCFLAGS="-D warnings" run cargo doc --workspace --no-deps --locked
if command -v cargo-deny >/dev/null 2>&1; then
  run cargo deny check
else
  echo "! cargo-deny not installed: skipping (CI runs it). Install: cargo install cargo-deny --locked" >&2
fi
echo "all checks passed"
