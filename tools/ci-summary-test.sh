#!/usr/bin/env bash
# tools/ci-summary.sh, on the jobs of a run that is not a real one, in two pages as `gh --paginate` gives them.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

job() { # <name> <conclusion> <created> <started> <completed> [failed step]
  local steps='[]'
  [ -z "${6:-}" ] || steps="[{\"name\":\"$6\",\"conclusion\":\"failure\"}]"
  echo "{\"name\":\"$1\",\"status\":\"completed\",\"conclusion\":\"$2\",\"created_at\":\"2027-01-01T10:$3Z\",\"started_at\":\"2027-01-01T10:$4Z\",\"completed_at\":\"2027-01-01T10:$5Z\",\"steps\":$steps}"
}
{
  echo "{\"jobs\":[$(job quick success 00:00 00:05 01:00),$(job build success 01:00 01:10 09:10)]}"
  echo "{\"jobs\":[$(job 'window (changed)' failure 09:10 12:40 20:00 Tests),$(job pictures skipped 20:00 20:00 20:00),"
  echo "$(job verify success 20:00 20:01 20:02 | sed 's/"completed_at":"[^"]*"/"completed_at":null/')]}"
} >"$tmp/jobs"
"$here/ci-summary.sh" <"$tmp/jobs" >"$tmp/summary"

failed=0
has() { # <scenario> <line>
  if grep -qxF "$2" "$tmp/summary"; then echo "ok   $1"; else echo "FAIL $1"; cat "$tmp/summary"; failed=1; fi
}
has 'each job has its time' '| build | success | 8 min 0 s |  |'
has 'the step that failed is said' '| window (changed) | failure | 7 min 20 s | Tests |'
has 'a skipped job has no time' '| pictures | skipped | – |  |'
has the_summary_says_the_minutes_of_all_the_jobs 'All the jobs added up: 16 min 15 s, in 3 jobs.'
has 'the summary says the longest wait' 'The longest wait for a machine: 3 min 30 s, by window (changed).'
grep -q '| verify |' "$tmp/summary" && { echo 'FAIL verify counts itself'; failed=1; } || echo 'ok   verify does not count itself'
exit $failed
