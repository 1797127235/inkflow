#!/usr/bin/env bash
# Run one disposable InkFlow desktop session. Keep stdout/stderr outside HOME.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd -P)
keep=${INKFLOW_KEEP_TEST:-0}
[[ $keep == 0 || $keep == 1 ]] || { echo "INKFLOW_KEEP_TEST must be 0 or 1" >&2; exit 2; }
[[ $# -gt 0 ]] || { echo "usage: bash tests/isolated.sh COMMAND [ARGS...]" >&2; exit 2; }
parent=${INKFLOW_TEST_ROOT:-${TMPDIR:-/tmp}}
mkdir -p "$parent"
parent=$(cd "$parent" && pwd -P)
base=$(mktemp -d "$parent/session.XXXXXXXX")
readonly base
child=
# shellcheck disable=SC2329
inkflow_exit_session() {
    local rc=$?
    trap - EXIT HUP INT TERM
    if [[ -n $child ]]; then
        # GNU timeout owns a separate process group and escalates after five seconds.
        kill -TERM "$child" 2>/dev/null || true
        wait "$child" 2>/dev/null || true
    fi
    if [[ $keep == 1 ]]; then
        echo "保留隔离测试目录 $base" >&2
    elif [[ -d $base && ! -L $base ]]; then
        rm -r -- "$base" || { echo "临时目录清理失败 $base" >&2; exit 1; }
    fi
    exit "$rc"
}
trap inkflow_exit_session EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
ulimit -c 0
env -i PATH=/usr/bin:/bin HOME="$base" XDG_RUNTIME_DIR="$base" \
    XDG_CACHE_HOME="$base/cache" XDG_CONFIG_HOME="$base/config" \
    XDG_DATA_HOME="$base/data" XDG_STATE_HOME="$base/state" \
    XDG_SESSION_TYPE=wayland LANG=C.UTF-8 XDG_CURRENT_DESKTOP=GNOME \
    GSETTINGS_BACKEND=keyfile GIO_USE_VFS=local GTK_A11Y=none NO_AT_BRIDGE=1 \
    INKFLOW_PRIVATE_TEST=yes timeout -k 5 "${INKFLOW_TEST_TIMEOUT:-100}" \
    dbus-run-session --config-file="$here/bus.conf" -- "$@" <&0 &
child=$!
rc=0
wait "$child" || rc=$?
child=
exit "$rc"
