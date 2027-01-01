#!/usr/bin/env bash
# Runs one share of tests, on CI only, as tools/deal.sh deals them out. A new test falls in a share by itself.
#   tools/test-share.sh <k>-of-<n> <the command that runs the tests, before what the tests are given>...
# As `cargo test --lib --`, or `tools/test-binaries.sh run`. The share `changed` is of the tests that
# tools/changed-tests.py chooses for the files and the names of $CHANGED, said in the summary of the job.
set -euo pipefail

refuse() { echo "::error::test-share: $*" >&2; exit 1; }

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
share=${1:-}
if [ "$share" != changed ]; then
  [[ $share =~ ^([1-9][0-9]*)-of-([1-9][0-9]*)$ ]] || refuse "\"$share\" is not a share, as 1-of-3 is"
  [ "${BASH_REMATCH[1]}" -le "${BASH_REMATCH[2]}" ] || refuse "there is no share $share"
fi
shift
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

# Each binary says its file on the error output, before its list.
"$@" --list --format terse >"$tmp/list" 2>&1 || { cat "$tmp/list" >&2; exit 1; }
awk -v OFS='\t' '$1 == "Running" { file = $2; next } sub(/: test$/, "") { print file, $0 }' "$tmp/list" >"$tmp/listing"
cut -f2- "$tmp/listing" >"$tmp/all"
if [ "$share" = changed ]; then
  read -ra asked <<<"${CHANGED:-}"
  python3 -I "$here/changed-tests.py" "$tmp/listing" "${asked[@]}" >"$tmp/names" 2>"$tmp/why" \
    || { cat "$tmp/why" >&2; exit 1; }
  cat "$tmp/why"
  [ -z "${GITHUB_STEP_SUMMARY:-}" ] || { echo '### The tests that the changes chose'; echo '```'; cat "$tmp/why"; echo '```'; } >>"$GITHUB_STEP_SUMMARY"
else
  # A name that two binaries have is there once: both of its tests are in the same share.
  "$here/deal.sh" "$share" <"$tmp/all" >"$tmp/names"
fi
[ -s "$tmp/names" ] || refuse "the share $share has no test, of $(wc -l <"$tmp/all")"
mapfile -t names <"$tmp/names"
due=$(grep -cxFf "$tmp/names" "$tmp/all")
echo "share $share: $due tests of $(wc -l <"$tmp/all")"

"$@" --exact "${names[@]}" | tee "$tmp/log"
# A filter that finds nothing is green.
ran=$(awk '/^running [0-9]+ tests?$/ { ran += $2 } END { print ran + 0 }' "$tmp/log")
[ "$ran" = "$due" ] || refuse "$ran tests ran in the share $share, not $due"
