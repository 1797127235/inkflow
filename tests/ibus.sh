#!/usr/bin/env bash
# Exercise the installed engine, including discovery, without contacting the desktop bus.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT
if [[ -f SHA256SUMS ]]; then
    package="$PWD"
else
    version=$(/usr/bin/python3 -c 'import json; print(json.load(open("source/pins.json"))["version"])')
    package="$tmp/InkFlow-$version-Ubuntu26.04-x86_64"
    tar -xzf "${INKFLOW_PACKAGE_DIR:-build}/${package##*/}.tar.gz" -C "$tmp"
fi
# shellcheck disable=SC2046
c++ -std=c++20 -Wall -Wextra $(pkg-config --cflags ibus-1.0) tests/ibus.cpp \
    -o "$tmp/client" $(pkg-config --libs ibus-1.0)
bash tests/isolated.sh bash -s -- "$package" "$tmp/client" <<'SESSION'
set -euo pipefail
[[ $INKFLOW_PRIVATE_TEST == yes && $HOME == "$XDG_RUNTIME_DIR" ]]
cd "$1"
env_file="$XDG_CONFIG_HOME/environment.d/90-inkflow-ibus.conf"
base="$XDG_DATA_HOME/inkflow"
mkdir -p "$XDG_CONFIG_HOME/fcitx5" "$XDG_CONFIG_HOME/environment.d"
printf 'original\n' > "$XDG_CONFIG_HOME/fcitx5/profile"
printf 'unrelated\n' > "$env_file"
if bash install.sh --ibus 2>/dev/null; then exit 1; fi
[[ ! -e $base && $(cat "$env_file") == unrelated ]]
rm "$env_file"
bash install.sh --ibus
cp "$XDG_DATA_HOME/inkflow-studio/settings.json" "$HOME/settings.before"
bash install.sh --ibus
cmp "$HOME/settings.before" "$XDG_DATA_HOME/inkflow-studio/settings.json"
[[ ! -e $XDG_DATA_HOME/gnome-shell && ! -e $XDG_DATA_HOME/fcitx5 ]]
[[ $(cat "$XDG_CONFIG_HOME/fcitx5/profile") == original ]]
generator=/usr/lib/systemd/user-environment-generators/30-systemd-environment-d-generator
paths=$("$generator" | grep '^IBUS_COMPONENT_PATH=')
[[ $paths == "IBUS_COMPONENT_PATH=/usr/share/ibus/component:$base/ibus" ]]
export "$paths"
export IBUS_ADDRESS="unix:abstract=inkflow-test-$$" WAYLAND_DISPLAY=inkflow-test
ibus-daemon --single --emoji-extension=disable --address="$IBUS_ADDRESS" --cache=auto \
    > "$HOME/daemon.log" 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" || true' EXIT
for ((i=0; i<100; i++)); do
    if ibus list-engine > "$HOME/engines" 2>/dev/null && grep -q 'inkflow - InkFlow' "$HOME/engines"; then
        break
    fi
    sleep 0.05
done
grep -q 'inkflow - InkFlow' "$HOME/engines"
grep -q 'xkb:us:' "$HOME/engines"
"$2"
kill "$pid"
wait "$pid" || true
trap - EXIT
if grep -q 'CRITICAL' "$HOME/daemon.log"; then exit 1; fi
bash "$base/uninstall.sh"
[[ ! -e $env_file && ! -e $base && ! -e $XDG_CACHE_HOME/ibus/bus/registry ]]
cmp "$HOME/settings.before" "$XDG_DATA_HOME/inkflow-studio/settings.json"
[[ $(cat "$XDG_CONFIG_HOME/fcitx5/profile") == original ]]
echo 'IBus install, upgrade and removal OK'
SESSION
