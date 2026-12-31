#!/usr/bin/env bash
# Deals names out to shares, one name by line, and says those of one share.
#   tools/deal.sh <k>-of-<n> < <names>
# Those of tools/slow.txt first, from the longest, each to the share that has the least to do. Then all
# the others, by name, each to the next share, from the one that has the least: as long as there are as
# many names as shares, none is empty.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

[[ ${1:-} =~ ^([1-9][0-9]*)-of-([1-9][0-9]*)$ ]] || { echo "deal: \"${1:-}\" is not a share, as 1-of-3 is" >&2; exit 2; }

LC_ALL=C sort -u | awk '
  NR == FNR { if (!/^#/) seconds[$2] = $1; next }
  { print seconds[$0] + 0, $0 }' "$here/slow.txt" - |
  LC_ALL=C sort -k1,1nr -k2 | awk -v at="${BASH_REMATCH[1]}" -v count="${BASH_REMATCH[2]}" '
  function least(    share, found) {
    for (share = 1; share <= count; share++)
      if (!(share in taken) && (!found || load[share] < load[found])) found = share
    return found
  }
  $1 > 0 { share = least(); load[share] += $1 }
  # Every share is taken once before one is taken again.
  $1 == 0 {
    if (others++ % count == 0) split("", taken)
    share = least(); taken[share] = 1
  }
  share == at { sub(/^[^ ]+ /, ""); print }'
