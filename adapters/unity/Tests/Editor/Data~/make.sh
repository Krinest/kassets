#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Makes again what the tests in the editor import: the pictures of source/, then the street exported in
# pieces as FBX, by the Kassets given, in a project of its own with a home of its own.
#   make.sh <kassets>
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ka=$(realpath "$1")
python3 - "$here/source/textures" <<'PY'
import struct, sys, zlib
def png(path, colour):
    rows = b''.join(b'\0' + b''.join(bytes(colour(x, y)) for x in range(8)) for y in range(8))
    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data) & 0xffffffff)
    with open(path, 'wb') as f:
        f.write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 8, 8, 8, 2, 0, 0, 0))
                + chunk(b'IDAT', zlib.compress(rows, 9)) + chunk(b'IEND', b''))
png(sys.argv[1] + '/wood_color.png', lambda x, y: (150 + 8 * ((x + y) % 3), 100 + 4 * (y % 4), 60))
png(sys.argv[1] + '/wood_normal.png', lambda x, y: (128 + (10 if x % 4 == 0 else 0), 128, 255))
PY
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/user" "$tmp/project"
cp -r "$here/source/." "$tmp/project/"
touch "$tmp/project/kassets.toml"
(cd "$tmp/project" && HOME=$tmp/user XDG_CONFIG_HOME=$tmp/user/config XDG_DATA_HOME=$tmp/user/data \
  XDG_CACHE_HOME=$tmp/user/cache XDG_STATE_HOME=$tmp/user/state "$ka" export street.luau --pieces=fbx)
rm -rf "$here/street.json" "$here/street_pieces"
cp -r "$tmp/project/street.json" "$tmp/project/street_pieces" "$here/"
