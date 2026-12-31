#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Makes again the models and the picture of the builds that the tests in the editor read, from source/,
# by the Kassets given, in a project of its own with a home of its own. The JSON of the builds is
# written by hand.
#   KA=<kassets> make.sh
# Or makes again made/build, all of it, from made/project: a test of Kassets compares the two.
#   KA=<kassets> make.sh made
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ka=$(realpath "${KA:?the kassets to use}")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/user" "$tmp/project"
export HOME=$tmp/user XDG_CONFIG_HOME=$tmp/user/config XDG_DATA_HOME=$tmp/user/data \
  XDG_CACHE_HOME=$tmp/user/cache XDG_STATE_HOME=$tmp/user/state
if [ "${1:-}" = made ]; then
  cp -r "$here/made/project/." "$tmp/project/"
  (cd "$tmp/project" && "$ka" export --all --engine --trust)
  # It keeps a build out of Git, and this one is in it.
  rm "$tmp/project/kassets/build/.gitignore"
  rm -rf "$here/made/build"
  cp -r "$tmp/project/kassets/build" "$here/made/build"
  exit
fi
python3 - "$here/source/textures" "$here/build/pictures" <<'PY'
import struct, sys, zlib
def png(path, colour):
    rows = b''.join(b'\0' + b''.join(bytes(colour(x, y)) for x in range(8)) for y in range(8))
    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data) & 0xffffffff)
    with open(path, 'wb') as f:
        f.write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 8, 8, 8, 2, 0, 0, 0))
                + chunk(b'IDAT', zlib.compress(rows, 9)) + chunk(b'IEND', b''))
png(sys.argv[1] + '/stone_color.png', lambda x, y: (120 + 8 * ((x + y) % 3), 118 + 4 * (y % 4), 110))
# The occlusion in red, the roughness in green, the metal in blue: none is the same on two pixels of a row or a column.
png(sys.argv[2] + '/brass.orm.png', lambda x, y: (160 + 12 * x, 20 + 30 * y, 255 - 30 * x))
PY
mkdir "$tmp/project/out"
cp -r "$here/source/." "$tmp/project/"
# The volumes are meshes in the model, as in a build.
printf '[export]\nvolumes = "meshes"\n' > "$tmp/project/kassets.toml"
for model in lamp lamp_second yard gate gate_renamed; do
  (cd "$tmp/project" && "$ka" export "$model.luau" --to "out/$model.fbx")
done
cp "$tmp/project/out/lamp.fbx" "$tmp/project/out/yard.fbx" "$tmp/project/out/gate.fbx" "$here/build/models/"
cp "$tmp/project/out/lamp_second.fbx" "$here/second/models/lamp.fbx"
cp "$tmp/project/out/gate_renamed.fbx" "$here/renamed/models/gate.fbx"
cp "$here/source/textures/stone_color.png" "$here/build/pictures/stone.png"
# Those of the project that Kassets makes whole are the same two.
cp "$here/source/textures/stone_color.png" "$here/made/project/textures/stone_color.png"
cp "$here/build/pictures/brass.orm.png" "$here/made/project/textures/brass_orm.png"
