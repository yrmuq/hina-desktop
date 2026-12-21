#!/bin/bash
set -eu
export XDG_DATA_HOME="$(mktemp -d)"
unset WAYLAND_DISPLAY
target/debug/hina-desktop &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for i in {1..100}; do
    kill -0 "$pid"
    if test -s "$XDG_DATA_HOME/hina/tasks.sqlite"; then
        sleep 3
        kill -0 "$pid"
        exit 0
    fi
    sleep .2
done
exit 1
