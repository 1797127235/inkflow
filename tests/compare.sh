#!/usr/bin/env bash
# Use an extracted previous package's lib directory, not a live user profile.
set -euo pipefail
[[ $# -ge 1 && $# -le 3 ]] || { echo "usage: bash tests/compare.sh OLD_LIB_DIR [typing-chat-v1.tsv] [typing-tatoeba-v1.tsv]" >&2; exit 2; }
old=$(realpath "$1")
chat=${2:+$(realpath "$2")}
tatoeba=${3:+$(realpath "$3")}
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT
cat tests/{quality,context}.tsv >"$tmp/fixtures"
if [[ -n "$chat" ]]; then awk -f tests/chat.awk "$chat" >>"$tmp/fixtures"; fi
if [[ -n "$tatoeba" ]]; then
    cp tests/terms.tsv "$tmp/additional"
    awk -f tests/tatoeba.awk "$tatoeba" >>"$tmp/additional"
fi
c++ -std=c++20 -Wall -Wextra -O2 -Isource/core tests/compare.cpp -Llib -linkflow_core -o "$tmp/compare"
for dir in "$old" "$PWD/lib"; do
    [[ -f "$dir/libinkflow_core.so" ]]
    echo "Library $dir"
    for set in fixtures additional; do
        [[ -f "$tmp/$set" ]] || continue
        echo "Corpus $set"
        profile=$(mktemp -d "$tmp/clean.XXXXXX")
        LD_LIBRARY_PATH="$dir" "$tmp/compare" "$PWD/resources" "$profile" < "$tmp/$set"
    done
done
