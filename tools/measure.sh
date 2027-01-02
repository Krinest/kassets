#!/usr/bin/env bash
# The times of the large models on the graphics card of this machine, as a table in Markdown to put
# beside the last one.
#   tools/measure.sh <kassets> <large-models>
# Both are in what the workflow `try` builds. It opens a window on the screen, once for each model, and
# waits for a word before: it is never run by an agent. It needs `jq`. The table has the version and the
# name of the card, and nothing else of the machine.
set -euo pipefail

die() { echo "measure: $1" >&2; exit "${2:-1}"; }
[ $# = 2 ] || die 'usage: measure.sh <kassets> <large-models>' 2
kassets=$(realpath -e "$1") large=$(realpath -e "$2")
command -v jq >/dev/null || die 'jq is not there'

echo "This opens the window of Kassets four times on this screen, for some seconds each." >&2
printf 'Type "open" to go on: ' >&2
word=
read -r word || true
[ "$word" = open ] || die 'nothing was opened'

window=
tmp=$(mktemp -d)
end() {
  [ -z "$window" ] || kill "$window" 2>/dev/null || true
  rm -rf "$tmp"
}
trap end EXIT
trap 'exit 130' INT TERM
# Nothing of the user is read, nor changed. What a driver keeps is made anew.
export HOME=$tmp/home
export XDG_CONFIG_HOME=$HOME/config XDG_STATE_HOME=$HOME/state XDG_CACHE_HOME=$HOME/cache XDG_DATA_HOME=$HOME/data
mkdir -p "$XDG_CONFIG_HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" "$XDG_DATA_HOME"

"$large" "$tmp/models"
version=$("$kassets" --version)
"$kassets" render "$tmp/models/five-thousand-models/boxes00/box0000.glb" --driver card \
  --output "$tmp/box.png" --json >"$tmp/box.json" || die 'the graphics card draws nothing'
card=$(jq -er .adapter.name "$tmp/box.json")
# Else the window asks before it runs the script.
"$kassets" trust "$tmp/models/script-at-its-limits" >/dev/null

measure() { # <what it is> <folder>
  local log=$tmp/log waited=0 stop all picture held
  # Not left to the window: the lines of the one before would be read.
  : >"$log"
  KASSETS_TIMES=1 "$kassets" "$tmp/models/$2" 2>"$log" >/dev/null &
  window=$!
  until grep -q '^interface: ' "$log"; do
    kill -0 "$window" 2>/dev/null || die "$2: the window is closed"
    [ "$waited" -lt 600 ] || die "$2: no picture after two minutes"
    sleep 0.2
    waited=$((waited + 1))
  done
  # The next images, with the exact light.
  sleep 2
  kill "$window" 2>/dev/null || true
  wait "$window" 2>/dev/null || true
  window=
  read -r stop all < <(sed -nE \
    's/^interface: stopped for ([0-9.]+) ms at most while .* came, in ([0-9]+) ms$/\1 \2/p' "$log") \
    || die "$2: its times are not understood"
  read -r picture held < <(sed -nE \
    's/^picture: [0-9]+ x [0-9]+ in ([0-9.]+) ms, ([0-9.]+) of them in the interface(:.*)?$/\1 \2/p' "$log" \
    | sort -g | tail -n 1) || die "$2: its times are not understood"
  echo "| $1 | $all ms | $stop ms | $picture ms | $held ms |" >>"$tmp/table"
}
measure 'Five million triangles' five-million-triangles
measure 'Ten thousand parts' ten-thousand-parts
measure 'The first of five thousand models' five-thousand-models
measure 'Two million triangles of a script' script-at-its-limits

echo "$version, on $card"
echo
echo '| Model | Until its first picture | The window stops for | The longest picture | Of it, in the interface |'
echo '|---|---|---|---|---|'
cat "$tmp/table"
