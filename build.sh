#!/usr/bin/env bash
# Build the release locally. No changes to the user's input methods or desktop.
set -euo pipefail
cd "$(dirname "$0")"
[[ "$(uname -sm)" == "Linux x86_64" ]] || { echo "InkFlow requires Linux x86_64." >&2; exit 1; }
bash source/linux/build.sh
source source/linux/artifacts.sh
for name in "${artifacts[@]}"; do
    install -D -m755 "source/linux/build/$name" "lib/$name"
done
if [[ ! -x source/linux/build/inkflow-ibus ]]; then
    rm -f lib/inkflow-ibus
fi
bash source/linux/package.sh
