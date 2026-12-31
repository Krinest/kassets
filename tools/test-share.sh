#!/usr/bin/env bash
# Runs one share of tests, on CI only: the first of three, for one, has the first name of the list, the
# fourth, and so on. A new test falls in a share by itself.
#   tools/test-share.sh <k>-of-<n> <the command that runs the tests, before what the tests are given>...
# As `cargo test --lib --`, or `tools/test-binaries.sh run`.
set -euo pipefail

refuse() { echo "::error::test-share: $*" >&2; exit 1; }

share=${1:-}
[[ $share =~ ^([1-9][0-9]*)-of-([1-9][0-9]*)$ ]] || refuse "\"$share\" is not a share, as 1-of-3 is"
at=${BASH_REMATCH[1]} count=${BASH_REMATCH[2]}
[ "$at" -le "$count" ] || refuse "there is no share $share"
shift
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

"$@" --list --format terse >"$tmp/list"
sed -n 's/: test$//p' "$tmp/list" >"$tmp/all"
# A name that two binaries have is there once: both of its tests are in the same share.
LC_ALL=C sort -u "$tmp/all" | awk -v at="$at" -v count="$count" 'NR % count == at % count' >"$tmp/names"
[ -s "$tmp/names" ] || refuse "the share $share has no test, of $(wc -l <"$tmp/all")"
mapfile -t names <"$tmp/names"
due=$(grep -cxFf "$tmp/names" "$tmp/all")
echo "share $share: $due tests of $(wc -l <"$tmp/all")"

"$@" --exact "${names[@]}" | tee "$tmp/log"
# A filter that finds nothing is green.
ran=$(awk '/^running [0-9]+ tests?$/ { ran += $2 } END { print ran + 0 }' "$tmp/log")
[ "$ran" = "$due" ] || refuse "$ran tests ran in the share $share, not $due"
