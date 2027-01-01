#!/usr/bin/env bash
# The job `verify` of .github/workflows/ci.yml: its script is read from the workflow and run here
# with the results that the other jobs can have.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
workflow=$here/../.github/workflows/ci.yml
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

awk '/^      - name: Everything that had to run is green$/ { found = 1 }
     found && /^        run: \|$/ { on = 1; next }
     on && /^          / { print substr($0, 11); next }
     on && /^$/ { print; next }
     { on = 0 }' "$workflow" >"$tmp/verify.sh"
[ -s "$tmp/verify.sh" ] || { echo 'FAIL the script of verify is not found'; exit 1; }

# Every job but the one that judges and the one that comes after it.
mapfile -t jobs < <(sed -n '/^jobs:$/,$ s/^  \([a-z_-]*\):$/\1/p' "$workflow" | grep -vx -e verify -e beta)
needs=" $(sed -n '/^  verify:$/,/^    steps:$/ s/^    needs: \[\(.*\)\]$/\1/p' "$workflow" | tr -d ,) "

failed=0
expect() { # <green|red> <scenario> [NAME=value]...
  local want=$1 scenario=$2 got=green job
  shift 2
  local all=(CORE_NEEDED=true SCRIPT_NEEDED=true PICTURES_NEEDED=true)
  for job in "${jobs[@]}"; do all+=("${job^^}=success"); done
  env "${all[@]}" "$@" bash -e "$tmp/verify.sh" >"$tmp/log" 2>&1 || got=red
  if [ "$got" = "$want" ]; then echo "ok   $scenario"; else echo "FAIL $scenario: $got"; cat "$tmp/log"; failed=1; fi
}

expect green 'verify is green when every job is'
for job in "${jobs[@]}"; do
  [[ $needs == *" $job "* ]] || { echo "FAIL verify does not wait for the job $job"; failed=1; }
  for result in failure cancelled skipped ''; do
    expect red "verify is red when the job $job is ${result:-missing}" "${job^^}=$result"
  done
done

# What a pull request does not need may be skipped, and only that.
pull=(CORE_NEEDED=false CORE=skipped SCRIPT_NEEDED=false SCRIPT=skipped PICTURES_NEEDED=false PICTURES=skipped)
expect green 'a pull request skips what its changes cannot break' "${pull[@]}"
expect red 'what is not needed cannot fail unseen' "${pull[@]}" CORE=failure
expect red 'nothing is skipped when what is needed is not known' "${pull[@]}" SCRIPT_NEEDED=
expect red 'a job that is needed is not skipped' "${pull[@]}" CORE_NEEDED=true
for job in build window scenes; do
  expect red "the job $job is needed by every run" "${pull[@]}" "${job^^}=skipped"
done
exit $failed
