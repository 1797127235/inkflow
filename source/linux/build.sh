#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
# shellcheck source=source/linux/cache.sh
source ./cache.sh
mode=${1:-both}
case "$mode" in
  plugin|ui|both) ;;
  *) echo 'build.sh [plugin|ui|both]' >&2; exit 2 ;;
esac
inkflow_lock_cache
inkflow_prepare
mkdir -p build
staged=$(mktemp -d "$PWD/build/staged.XXXXXXXX")
trap 'rm -rf -- "$staged"' EXIT
# Keep timestamps stable for the native link step, even when Cargo was already fresh.
inkflow_stage() {
    local from=$1 name=$2
    if [[ $name == *.so || $name == inkflow-dict ]]; then
        strip -o "$staged/output" "$from"
    else
        cp "$from" "$staged/output"
    fi
    if ! cmp -s "$staged/output" "build/$name"; then
        chmod 755 "$staged/output"
        mv "$staged/output" "build/$name"
    fi
}
cargo_build=(cargo +1.99.1 build --locked -j "${INKFLOW_JOBS:-6}")
if [[ $mode != ui ]]; then
    "${cargo_build[@]}" -p inkflow-core --release
    inkflow_stage "$CARGO_TARGET_DIR/release/inkflow-dict" inkflow-dict
    inkflow_stage "$CARGO_TARGET_DIR/release/libinkflow_core.so" libinkflow_core.so
    # glibc selects this build only on compatible CPUs. Keep host tools portable.
    caps=glibc-hwcaps/x86-64-v3
    mkdir -p "build/$caps"
    RUSTFLAGS="-Ctarget-cpu=x86-64-v3" "${cargo_build[@]}" -p inkflow-core \
        --target x86_64-unknown-linux-gnu --lib --release
    inkflow_stage "$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/libinkflow_core.so" "$caps/libinkflow_core.so"
    make --no-print-directory -f plugin/Makefile
fi
if [[ $mode != plugin ]]; then
    "${cargo_build[@]}" --profile prototype -p inkflow-panel -p inkflow-desktop
    for name in inkflow-panel inkflow-config inkflow-settings inkflow-mcp; do
        inkflow_stage "$CARGO_TARGET_DIR/prototype/$name" "$name"
    done
fi
if [[ ${INKFLOW_SWEEP:-auto} != off && $CARGO_TARGET_DIR == "$cache/target" ]]; then
    inkflow_sweep || echo "缓存维护失败，请检查 bash source/linux/cache.sh plan" >&2
fi
