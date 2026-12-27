#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")"
inc=${FCITX_HEADERS:-/usr/include/Fcitx5}
mkdir -p build
case "${1:-both}" in
  plugin|both)
    cargo +1.99.1 build --manifest-path core/Cargo.toml --target-dir "$PWD/target-core" --release --locked
    core=("$PWD/target-core/release/libinkflow_core.a" -Wl,--exclude-libs,ALL -lpthread -ldl -lm)
    c++ -std=c++20 -Wall -Wextra -O2 -fPIC -shared -fvisibility=hidden -Wl,-z,defs \
      -I"$inc/Core" -I"$inc/Config" -I"$inc/Utils" -I"$inc/Module" -Iinclude plugin/inkflow.cpp \
      -o build/libinkflow.so "${core[@]}" -L../lib -l:libmsime_engine.so.1 -Wl,-rpath,'$ORIGIN' \
      -l:libFcitx5Core.so.7 -l:libFcitx5Config.so.6 -l:libFcitx5Utils.so.2
    cp -L ../lib/libmsime_engine.so.1 build/
    c++ -std=c++20 -Wall -Wextra -O2 -Iinclude plugin/lookup.cpp -o build/inkflow-lookup "${core[@]}" -L../lib -l:libmsime_engine.so.1 -Wl,-rpath,'$ORIGIN'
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
