#!/usr/bin/env bash
# The archive of a beta: the binary, `ka` as a link to it, and the licence. The same input gives
# the same bytes: names sorted, no owner, the date of the commit.
#   tools/package.sh <binary> <archive> <seconds since the epoch>
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
install -m 755 "$1" "$tmp/kassets"
ln -s kassets "$tmp/ka"
install -m 644 "$here/../LICENSE" "$tmp/LICENSE"
tar -C "$tmp" --format=gnu --owner=0 --group=0 --numeric-owner --mtime="@$3" -cf - LICENSE ka kassets \
  | gzip -n -9 >"$2"
