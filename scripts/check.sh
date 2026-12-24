#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo fmt --check
./scripts/check-style.sh
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
echo "All checks passed"
