#!/usr/bin/env bash
set -e
cd "$(dirname "$0")/.."

cargo build
cargo fmt --check || cargo fmt
cargo clippy -- -D warnings
cargo test
bash scripts/curl_tests.sh
bash scripts/race_test_loop.sh
