#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
# The source checkout and the installed scripts/ directory have different depths.
case "$PWD" in */source/linux) cd ../.. ;; esac
umask 077
exec ./lib/inkflow-config "$@"
