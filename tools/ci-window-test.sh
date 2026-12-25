#!/usr/bin/env bash
# What tools/ci-window-smoke.py and the jobs of .github/workflows/ci.yml have to agree on for every
# test and every scene to run, once. No window is opened.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
workflow=$here/../.github/workflows/ci.yml
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

failed=0
check() { # <scenario> <command>...
  local scenario=$1
  shift
  if "$@" >"$tmp/log" 2>&1; then echo "ok   $scenario"; else echo "FAIL $scenario"; cat "$tmp/log"; failed=1; fi
}
list() { python3 -I "$1" --list; }
refused() { # <words of the refusal> <command>...
  local words=$1
  shift
  if "$@" >"$tmp/out" 2>&1; then echo 'it is accepted'; return 1; fi
  grep -F "$words" "$tmp/out" || { cat "$tmp/out"; return 1; }
}
changed() { # <sed script>: the script of the window, so changed
  sed "$1" "$here/ci-window-smoke.py" >"$tmp/changed.py"
}

every_scene() {
  [ "$(list "$here/ci-window-smoke.py" | wc -l)" = "$(grep -cx '@scene' "$here/ci-window-smoke.py")" ]
}
check 'every scene is in one group' every_scene
changed '/^        gone,$/d'
check 'a scene that is in no group is refused' refused 'gone is in 0 groups' list "$tmp/changed.py"
changed 's/^        gone,$/        gone,\n        gone,/'
check 'a scene that is in two groups is refused' refused 'gone is in 2 groups' list "$tmp/changed.py"
check 'a name that is not known is refused' refused 'no group and no scene is named nosuch' \
  python3 -I "$here/ci-window-smoke.py" none "$tmp" nosuch

every_group() {
  diff <(list "$here/ci-window-smoke.py" | cut -d' ' -f1 | sort -u) \
    <(sed -n 's/^        group: \[\(.*\)\]$/\1/p' "$workflow" | tr -d , | tr ' ' '\n' | sort)
}
check 'every group of scenes has its job' every_group

# The kinds of targets that have tests: one that no job names would not run.
every_kind() {
  local kind
  for kind in --bins --lib "--test '\*'" --doc; do
    grep -q "^        run: \(tools/crash.sh \)\?cargo test .*--exclude kassets-core.* $kind\( \|$\)" "$workflow" || { echo "$kind"; return 1; }
  done
}
check 'every kind of test has its job' every_kind

# What one job of the unit tests takes by a filter, another takes all but.
shared_out_whole() {
  local taken left
  taken=$(sed -n 's/^        run: \(tools\/crash.sh \)\?cargo test .* --bins -- \([^- ][^ ]*\)$/\2/p' "$workflow")
  left=$(sed -n 's/^        run: \(tools\/crash.sh \)\?cargo test .* --bins -- --skip \([^ ]*\)$/\2/p' "$workflow")
  [ -n "$taken" ] && [ "$taken" = "$left" ] || { echo "taken: $taken, left: $left"; return 1; }
}
check 'the tests of the window are shared out whole' shared_out_whole
exit $failed
