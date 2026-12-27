#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export HOME="$tmp" XDG_DATA_HOME="$tmp/data" XDG_CACHE_HOME="$tmp/cache" XDG_CONFIG_HOME="$tmp/config" PYTHONDONTWRITEBYTECODE=1
/usr/bin/python3 -B -m unittest discover -s tests -v
lib/inkflow-panel --check jade paper lilac blossom brass tide apricot bamboo terminal dusk minimal glass cyber orbit fan
for scheme in quanpin xiaohe ziranma microsoft smart_abc shoudao; do
    printf 'scheme=%s\ncount=3\n' "$scheme" > "$tmp/input.conf"
    printf 'nihao\nni\nnihc\n' | lib/inkflow-lookup "$(pwd -P)" "$tmp" > "$tmp/words"
    grep -q 你好 "$tmp/words"
    awk 'NR == 2 && NF == 3 { found = 1 } END { exit !found }' "$tmp/words"
    echo "$scheme OK"
done
core=source/target-core/release/libinkflow_core.a
if [[ -f "$core" ]]; then
    c++ -std=c++20 -Wall -Wextra -Isource/core tests/input.cpp "$core" -ldl -lpthread -lm \
        -Llib -l:libmsime_engine.so.1 -Wl,-rpath,"$PWD/lib" -o "$tmp/replay"
    "$tmp/replay" "$PWD/resources" "$tmp/work" "$tmp/personal"
else
    echo "Core replay needs a source build. Run bash build.sh in the repository first."
fi
