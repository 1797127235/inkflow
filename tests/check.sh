#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source ./source/linux/cache.sh
if [[ -f source/rune/Cargo.toml ]]; then
    (
        inkflow_lock_cache
        cargo +1.99.1 test --manifest-path source/Cargo.toml -p inkflow-desktop -p inkflow-panel -p inkflow-sound -p inkflow-core --profile prototype --locked --lib --bin inkflow-settings
    )
fi
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT
export HOME="$tmp" XDG_DATA_HOME="$tmp/data" XDG_CACHE_HOME="$tmp/cache" XDG_CONFIG_HOME="$tmp/config"
themes=(nocturne jade paper lilac blossom brass tide apricot bamboo terminal dusk minimal glass cyber orbit fan whale)
lib/inkflow-panel --check "${themes[@]}"
for theme in "${themes[@]}"; do
    lib/inkflow-panel --thumbnail "$theme" > "$tmp/thumbnail"
    test "$(wc -c < "$tmp/thumbnail")" -gt 8
done
for scheme in quanpin xiaohe ziranma microsoft smart_abc shoudao; do
    printf 'scheme=%s\ncount=3\n' "$scheme" > "$tmp/input.conf"
    printf 'nihao\nni\nnihc\n' | lib/inkflow-lookup "$(pwd -P)" "$tmp" > "$tmp/words"
    grep -q 你好 "$tmp/words"
    awk 'NR == 2 && NF == 3 { found = 1 } END { exit !found }' "$tmp/words"
    echo "$scheme OK"
done
core="$CARGO_TARGET_DIR/release/libinkflow_core.a"
if [[ -f "$core" ]]; then
    c++ -std=c++20 -Wall -Wextra -Isource/core tests/input.cpp "$core" -lasound -ldl -lpthread -lm \
        -o "$tmp/replay"
    "$tmp/replay" "$PWD/resources" "$tmp/work" "$tmp/personal"
    # Real engine overlay, separate from both the replay and the installed profile.
    dict() { lib/inkflow-dict "$PWD/resources" "$tmp/frequency"; }
    word='{"kind":"pinyin","key":"xi\u0027hu","value":"洗护","weight":8654321}'
    [[ $(dict <<<"{\"action\":\"restore-weights\",\"rows\":[$word]}") == 1 ]]
    [[ $(dict <<<"{\"action\":\"reset-weight\",\"old\":$word}") == 6320 ]]
    echo "Bundled frequency restore OK"
else
    echo "Core replay needs a source build. Run bash build.sh in the repository first."
fi
