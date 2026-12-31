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
  local all=(BUILD_NEEDED=true ADAPTERS_NEEDED=true)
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

# What a change does not build may be skipped, and only that.
crates=(BUILD_NEEDED=false CORE=skipped SCRIPT=skipped BUILD=skipped WINDOW=skipped SCENES=skipped PICTURES=skipped)
none=("${crates[@]}" ADAPTERS_NEEDED=false ADAPTERS=skipped)
expect green 'a change of a document builds nothing' "${none[@]}"
expect red 'what is not built cannot fail unseen' "${none[@]}" SCENES=failure
expect red 'nothing is skipped when what to build is not known' "${none[@]}" BUILD_NEEDED=
expect red 'the adapters are not skipped when it is not known' "${none[@]}" ADAPTERS_NEEDED=
expect green 'a change of an adapter builds the adapters alone' "${crates[@]}"
expect red 'an adapter that fails is seen' "${crates[@]}" ADAPTERS=failure
expect red 'an adapter to build is not skipped' "${crates[@]}" ADAPTERS=skipped
exit $failed
