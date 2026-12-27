#!/bin/sh
set -eu
umask 077
cd "$(dirname "$0")/.."
# The source checkout and the installed scripts/ directory have different depths.
case "$PWD" in */source/linux) cd ../.. ;; esac
exec ./lib/inkflow-mcp
