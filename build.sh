#!/usr/bin/env bash
# Build the release locally. No changes to the user's input methods or desktop.
set -euo pipefail
cd "$(dirname "$0")"
[[ "$(uname -sm)" == "Linux x86_64" ]] || { echo "InkFlow v0.12 requires Linux x86_64." >&2; exit 1; }
/usr/bin/python3 -B source/engine.py
if [[ ! -f source/rune/Cargo.toml && -f .cache/archives/rune.tar.gz && -f .cache/archives/psychoscript.tar.gz ]]; then
    /usr/bin/python3 -B source/prepare.py --archives .cache/archives
fi
bash source/build.sh
mkdir -p lib/glibc-hwcaps/x86-64-v3
cp source/build/glibc-hwcaps/x86-64-v3/libinkflow_core.so lib/glibc-hwcaps/x86-64-v3/
cp source/build/{libinkflow_core.so,libinkflow.so,inkflow-panel,inkflow-lookup,inkflow-dict} lib/
bash source/package.sh
