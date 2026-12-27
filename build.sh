#!/usr/bin/env bash
# Build the release locally. No changes to the user's input methods or desktop.
set -euo pipefail
cd "$(dirname "$0")"
[[ "$(uname -sm)" == "Linux x86_64" ]] || { echo "InkFlow v0.18 requires Linux x86_64." >&2; exit 1; }
/usr/bin/python3 -B source/engine.py
bash source/linux/build.sh
mkdir -p lib/glibc-hwcaps/x86-64-v3
cp source/linux/build/glibc-hwcaps/x86-64-v3/libinkflow_core.so lib/glibc-hwcaps/x86-64-v3/
cp source/linux/build/{libinkflow_core.so,libinkflow.so,inkflow-panel,inkflow-lookup,inkflow-dict,inkflow-config,inkflow-mcp,inkflow-settings} lib/
if [[ -x source/linux/build/inkflow-ibus ]]; then
    cp source/linux/build/inkflow-ibus lib/
else
    rm -f lib/inkflow-ibus
fi
bash source/linux/package.sh
