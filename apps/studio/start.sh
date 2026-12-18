#!/bin/sh
# Foreground only. The Rust server holds the desk lock until it exits.
set -eu
umask 077
if [ "$#" -lt 2 ]; then
    echo 'Usage: start.sh WORKSPACE DESK [--library DIR] [--port PORT] [--chrome-home]' >&2
    exit 2
fi
workspace=$1
desk=$2
shift 2
bin=${MOTEPRESS_BIN_DIR:-"$(dirname "$0")/../../target/debug"}
if [ ! -x "$bin/motepress-studio" ] || [ ! -x "$bin/motepress" ]; then
    echo 'Build both motepress and motepress-studio first.' >&2
    exit 1
fi
if [ ! -d "$workspace" ]; then
    echo 'Missing input workspace.' >&2
    exit 1
fi
if [ ! -d "$desk" ]; then mkdir -m 700 "$desk"; fi
exec "$bin/motepress-studio" --workspace "$workspace" --desk "$desk" "$@"
