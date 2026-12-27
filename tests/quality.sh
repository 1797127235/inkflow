#!/usr/bin/env bash
# Run one fixed corpus in two isolated, unpersonalized sessions.
set -euo pipefail
cd "$(dirname "$0")/.."
source source/linux/cache.sh
inkflow_lock_cache
inkflow_prepare
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT
cargo +1.99.1 run --manifest-path source/Cargo.toml --release --locked -p inkflow-core \
    --example quality -- "$PWD/resources" "$tmp" "${1:-tests/quality.tsv}"
