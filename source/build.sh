#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")"
inc=${FCITX_HEADERS:-/usr/include/Fcitx5}
mkdir -p build
case "${1:-both}" in
  plugin|both)
    cargo +1.99.1 build --manifest-path core/Cargo.toml --target-dir "$PWD/target-core" --release --locked
    strip -o build/inkflow-dict target-core/release/inkflow-dict; chmod 755 build/inkflow-dict
    # Same pinned MSIME code and model. glibc chooses the vectorized build only on
    # compatible CPUs. An explicit target keeps Cargo's host build scripts portable.
    caps=glibc-hwcaps/x86-64-v3
    mkdir -p "build/$caps"
    strip -o build/libinkflow_core.so target-core/release/libinkflow_core.so
    RUSTFLAGS="-Ctarget-cpu=x86-64-v3" cargo +1.99.1 build --manifest-path core/Cargo.toml \
      --target x86_64-unknown-linux-gnu --target-dir "$PWD/target-core" --lib --release --locked
    strip -o "build/$caps/libinkflow_core.so" target-core/x86_64-unknown-linux-gnu/release/libinkflow_core.so
    core=(-L"$PWD/build" -linkflow_core '-Wl,-z,origin,--enable-new-dtags,-rpath,$ORIGIN' -s)
    c++ -std=c++20 -Wall -Wextra -O2 -fPIC -shared -fvisibility=hidden -Wl,-z,defs \
      -I"$inc/Core" -I"$inc/Config" -I"$inc/Utils" -I"$inc/Module" plugin/inkflow.cpp \
      -o build/libinkflow.so "${core[@]}" \
      -l:libFcitx5Core.so.7 -l:libFcitx5Config.so.6 -l:libFcitx5Utils.so.2
    c++ -std=c++20 -Wall -Wextra -O2 plugin/lookup.cpp -o build/inkflow-lookup "${core[@]}"
    ;;
  ui) ;;
  *) echo 'build.sh [plugin|ui|both]'; exit 2 ;;
esac
if [ "${1:-both}" != plugin ]; then
  if [ ! -e rune/Cargo.toml ]; then /usr/bin/python3 prepare.py; fi
  export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
  cargo +1.99.1 build --manifest-path ui/Cargo.toml --profile prototype --locked -j 2
  # Do not modify the shared Cargo output or strip a concurrently copied file.
  staged=$(mktemp -d "$PWD/build/panel.XXXXXXXX")
  trap 'rm -rf -- "$staged"' EXIT
  strip -o "$staged/inkflow-panel" "$CARGO_TARGET_DIR/prototype/inkflow-panel"
  chmod 755 "$staged/inkflow-panel"
  mv "$staged/inkflow-panel" build/inkflow-panel
fi
