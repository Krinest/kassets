#!/usr/bin/env bash
# The scenarios of tools/package.sh.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

failed=0
check() { # <scenario> <command>...
  local name=$1; shift
  if "$@"; then echo "ok   $name"; else echo "FAIL $name"; failed=1; fi
}

printf '#!/bin/sh\necho it runs\n' >"$tmp/built"
"$here/package.sh" "$tmp/built" "$tmp/one.tar.gz" 1000000
touch -d '2001-01-01' "$tmp/built"; chmod 700 "$tmp/built"
(umask 077; "$here/package.sh" "$tmp/built" "$tmp/two.tar.gz" 1000000)
check 'the same input gives the same bytes' cmp -s "$tmp/one.tar.gz" "$tmp/two.tar.gz"
mkdir "$tmp/out"; tar -C "$tmp/out" -xzf "$tmp/one.tar.gz" kassets ka
check 'ka is a link to kassets' test "$(readlink "$tmp/out/ka")" = kassets
check 'ka runs' test "$("$tmp/out/ka")" = 'it runs'
check 'the licence is in the archive' grep -qx LICENSE <(tar -tzf "$tmp/one.tar.gz")
exit $failed
