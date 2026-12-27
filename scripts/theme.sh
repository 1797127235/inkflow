#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
umask 077
exec ./lib/inkflow-config "$@"
