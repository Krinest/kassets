#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Makes again the models and the picture of the builds that the tests in the editor read, from source/,
# by the Kassets given, in a project of its own with a home of its own. The JSON of the builds is
# written by hand.
#   KA=<kassets> make.sh
# Or makes again made/build, all of it, from made/project: a test of Kassets compares the two.
#   KA=<kassets> make.sh made
# Or makes again the two builds that have pieces, broken/build from broken/project, and broken/second/build from the same
# with what broken/second/project changes:
#   KA=<kassets> make.sh broken
# Or writes again held/build, the description of the yard of broken whose parts are held, to compare with the one that was
# written by hand; its other files are those of broken/build:
#   KA=<kassets> make.sh held
# Or writes again the files of joined/build, a street that places the yard of made, and in it what is held through two
# occurrences, on a part that has a size, and on the second of two of one name; the others are those of made/build:
#   KA=<kassets> make.sh joined
# Or makes again the two pictures of the yard of made/project, whose outlines Unity is compared with:
#   KA=<kassets> make.sh outline
# Or makes again tied/build, all of it, from tied/project:
#   KA=<kassets> make.sh tied
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ka=$(realpath "${KA:?the kassets to use}")
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/user" "$tmp/project"
export HOME=$tmp/user XDG_CONFIG_HOME=$tmp/user/config XDG_DATA_HOME=$tmp/user/data \
  XDG_CACHE_HOME=$tmp/user/cache XDG_STATE_HOME=$tmp/user/state
whole() { # <where the build goes> <project>, then what is put over it
  local build=$1 project; shift
  for project in "$@"; do cp -r "$project/." "$tmp/project/"; done
  (cd "$tmp/project" && "$ka" export --all --engine --trust)
  # It keeps a build out of Git, and this one is in it.
  rm "$tmp/project/kassets/build/.gitignore"
  rm -rf "$build"
  cp -r "$tmp/project/kassets/build" "$build"
}
if [ "${1:-}" = made ]; then
  whole "$here/made/build" "$here/made/project"
  exit
fi
if [ "${1:-}" = outline ]; then
  cp -r "$here/made/project/." "$tmp/project/"
  # By the processor: the .json says what drew, and not the card of whoever makes it.
  picture() { # <name> <view>
    (cd "$tmp/project" && "$ka" render yard.kasset --view "$2" --output "$1.png" --size 640x480 --background transparent --light inside --driver software --json > "$tmp/$1.json")
    cp "$tmp/$1.json" "$tmp/project/$1.png" "$here/outline/"
  }
  mkdir -p "$here/outline"
  picture yard three-quarters
  # The crate is in front of the floor in the first one, which is the same without it. Here it is against the sky.
  picture yard_front front
  exit
fi
if [ "${1:-}" = broken ]; then
  mkdir -p "$here/broken/project/textures"
  python3 - "$here/broken/project/textures/bump_normal.png" <<'PY'
import math, struct, sys, zlib
SIZE, RADIUS, LEFT, DOWN = 64, 12, 18, 22
# One bump, nearer to the left and to the top: it tells left from right, and up from down. Green goes up.
def colour(x, y):
    a, b = (x + 0.5 - LEFT) / RADIUS, (DOWN - y - 0.5) / RADIUS
    if a * a + b * b >= 1:
        a = b = 0
    a, b = 0.8 * a, 0.8 * b
    return [round((n + 1) * 127.5) for n in (a, b, math.sqrt(1 - a * a - b * b))]
rows = b''.join(b'\0' + b''.join(bytes(colour(x, y)) for x in range(SIZE)) for y in range(SIZE))
def chunk(kind, data):
    return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data) & 0xffffffff)
with open(sys.argv[1], 'wb') as f:
    f.write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', SIZE, SIZE, 8, 2, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(rows, 9)) + chunk(b'IEND', b''))
PY
  whole "$here/broken/build" "$here/broken/project"
  whole "$here/broken/second/build" "$here/broken/project" "$here/broken/second/project"
  exit
fi
if [ "${1:-}" = held ]; then
  whole "$tmp/held" "$here/broken/project" "$here/held/project"
  cp "$tmp/held/outputs/yard.json" "$here/held/build/outputs/yard.json"
  exit
fi
if [ "${1:-}" = joined ]; then
  whole "$tmp/joined" "$here/made/project" "$here/joined/project"
  (cd "$here/joined/build" && find . -type f) | while read -r file; do cp "$tmp/joined/$file" "$here/joined/build/$file"; done
  exit
fi
if [ "${1:-}" = tied ]; then
  whole "$here/tied/build" "$here/tied/project"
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
