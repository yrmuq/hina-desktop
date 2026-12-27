#!/usr/bin/env bash
set -euo pipefail
export XDG_DATA_HOME="$(mktemp -d)"
export XDG_CONFIG_HOME="$XDG_DATA_HOME/config"
unset WAYLAND_DISPLAY
export XDG_RUNTIME_DIR="$XDG_DATA_HOME/runtime"
mkdir -m 700 "$XDG_RUNTIME_DIR"
export LIBGL_ALWAYS_SOFTWARE=1
openbox >"$XDG_DATA_HOME/wm.log" 2>&1 &
wm=$!
sleep 1
if [[ $# == 0 ]]; then set -- target/debug/hina-desktop; fi
"$@" &
pid=$!
trap 'kill "$pid" "$wm" 2>/dev/null || true' EXIT
for i in {1..60}; do
    kill -0 "$pid"
    window=$(xdotool search --onlyvisible --name 'Hina' 2>/dev/null | head -1 || true)
    if [[ -n "$window" && -s "$XDG_DATA_HOME/hina-dev/tasks.sqlite" ]]; then
        xdotool windowactivate "$window"
        # Exercise expose/resize and capture pixels from the displayed screen.
        if (( i == 6 || i == 20 )); then
            xdotool windowsize --sync "$window" 980 730
            sleep .5
            xdotool windowsize --sync "$window" 970 720
        fi
        xwd -silent -screen -id "$window" | convert xwd:- window.png
        colors=$(convert window.png -shave 16x16 -format '%k' info:)
        light=$(convert window.png -shave 16x16 -colorspace Gray -format '%[fx:mean>0.3]' info:)
        if (( colors > 32 )) && [[ "$light" == 1 ]]; then
            echo "Rendered Hina window, $colors colors"
            exit 0
        fi
    fi
    sleep .5
done
xwininfo -root -tree
cat "$XDG_DATA_HOME/wm.log"
exit 1
