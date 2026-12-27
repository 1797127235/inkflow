#!/usr/bin/env bash
# Use an extracted previous package's lib directory, not a live user profile.
set -euo pipefail
[[ $# -eq 1 || $# -eq 2 ]] || { echo "usage: bash tests/compare.sh OLD_LIB_DIR [typing-chat-v1.tsv]" >&2; exit 2; }
old=$(realpath "$1")
chat=${2:+$(realpath "$2")}
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT
cat tests/{quality,context}.tsv >"$tmp/fixtures"
if [[ -n "$chat" ]]; then awk -f tests/chat.awk "$chat" >>"$tmp/fixtures"; fi
c++ -std=c++20 -Wall -Wextra -O2 -Isource/core tests/compare.cpp -Llib -linkflow_core -o "$tmp/compare"
for dir in "$old" "$PWD/lib"; do
    [[ -f "$dir/libinkflow_core.so" ]]
    echo "Library $dir"
    profile=$(mktemp -d "$tmp/clean.XXXXXX")
    LD_LIBRARY_PATH="$dir" "$tmp/compare" "$PWD/resources" "$profile" < "$tmp/fixtures"
done
