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
list() { python3 -I "$1" --list "${@:2}"; }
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

shares() { # <job>: the shares of a whole run, one by line
  "$here/ci-plan.sh" shares "$1"
}
job() { sed -n "/^  $1:\$/,/^  [a-z]/p" "$workflow"; }
every_share() { # <job>: a job for each share that the plan gives, all of the same number
  local count
  count=$(shares "$1" | grep -c .)
  [ "$count" -gt 0 ] || { echo 'it has none'; return 1; }
  diff <(seq "$count" | sed "s/$/-of-$count/") <(shares "$1") || return 1
  job "$1" | grep -xF "        share: \${{ fromJSON(needs.quick.outputs.$1) }}" >/dev/null || { echo 'its shares are not those of the plan'; return 1; }
  # Its steps run the share of the job, and none is left out of the list.
  job "$1" | grep -xF '          SHARE: ${{ matrix.share }}' >"$tmp/share" || { echo 'it does not run its share'; return 1; }
  ! job "$1" | grep -E '^ +(include|exclude):|^ +SHARE: [^$]'
}
check 'every share of the tests has its job' every_share window
check 'every share of the scenes has its job' every_share scenes

every_scene_is_in_one_share() {
  local names
  mapfile -t names < <(shares scenes)
  diff <(list "$here/ci-window-smoke.py" | cut -d' ' -f2 | sort) \
    <(list "$here/ci-window-smoke.py" "${names[@]}" | cut -d' ' -f2 | sort)
}
check every_scene_is_in_one_share every_scene_is_in_one_share
check 'the scene of a pull request is one' eval '[ "$(list "$here/ci-window-smoke.py" smoke | wc -l)" = 1 ]'
check an_empty_share_is_refused refused 'the share 500-of-500 has no scene' list "$here/ci-window-smoke.py" 500-of-500
check 'a share that is not one of the shares is refused' refused 'the share 4-of-3 has no scene' \
  list "$here/ci-window-smoke.py" 4-of-3

# The kinds of targets that have tests: one that no job builds would not run. The shares of the window
# run every test that was built.
every_kind() {
  local kind
  for kind in --bins --lib "--test '\*'" --doc; do
    job build | grep -q "^        run: cargo test .*--workspace .*--exclude kassets-core.* $kind\( \|$\)" || { echo "$kind"; return 1; }
  done
  job window | grep -qxF '        run: tools/crash.sh tools/test-share.sh "$SHARE" tools/test-binaries.sh run'
}
check 'every kind of test has its job' every_kind
exit $failed
