#!/usr/bin/env bash
set -euo pipefail
export XDG_DATA_HOME="$(mktemp -d)"
export XDG_CONFIG_HOME="$XDG_DATA_HOME/config"
unset WAYLAND_DISPLAY
openbox >"$XDG_DATA_HOME/wm.log" 2>&1 &
wm=$!
sleep 1
if [[ $# == 0 ]]; then set -- target/debug/hina-desktop; fi
"$@" &
pid=$!
trap 'kill "$pid" "$wm" 2>/dev/null || true' EXIT
for i in {1..40}; do
    kill -0 "$pid"
    window=$(xdotool search --onlyvisible --name 'Hina' 2>/dev/null | head -1 || true)
    if [[ -n "$window" && -s "$XDG_DATA_HOME/hina/tasks.sqlite" ]]; then
        xdotool windowactivate "$window"
        xwd -silent -id "$window" | convert xwd:- window.png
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
