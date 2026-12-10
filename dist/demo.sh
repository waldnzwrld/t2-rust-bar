#!/bin/bash
# Show off the Touch Bar effects: each notification entrance, a workspace switch, then a streak.
# Usage: bash dist/demo.sh [gap-seconds]   (default 9, longer than the 8 s streak window)
gap=${1:-9}
effects=(Flames Lasers Lightning Slam Shockwave Glitch)
for e in "${effects[@]}"; do
  notify-send -a "Rust Bar" "$e" "Entrance effect: $e"
  sleep "$gap"
done

cur=$(swaymsg -t get_workspaces | jq -r '.[] | select(.focused) | .name')
# Hop to another workspace, or (single workspace) to a fresh one: an empty workspace vanishes when
# you leave it, so the bar's list changes either way. Then hop back.
other=$(swaymsg -t get_workspaces | jq -r --arg c "$cur" '[.[] | select(.name != $c) | .name][0] // "demo-hop"')
for target in "$other" "$cur"; do
  swaymsg workspace "$target" >/dev/null
  sleep 1.5
done

for i in 1 2 3 4 5 6; do
  notify-send -a "Rust Bar" "Streak $i" "Notifications in quick succession"
  sleep 0.8
done
