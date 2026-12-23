#!/usr/bin/env bash
# Shell script to run the loan race tests 100 times in a row

set -euo pipefail
cargo test -p library-api --test race --no-run

for i in {1..100}; do
    echo "$i / 100"
    cargo test -p library-api --test race
done

echo "All 100 runs passed!"
