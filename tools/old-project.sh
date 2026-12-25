#!/usr/bin/env bash
# Makes a small project, and the state of a user, as a published version of Kassets wrote them:
# crates/kassets-core/tests/projects/<version>, which the tests read with the Kassets of today.
#   tools/old-project.sh <version> [<folder>]
# The binary is downloaded and checked by tools/install.sh, in a home that goes away.
# KASSETS_BINARY=<file> takes one that is there, of that version.
#
# No window is opened. The published binary writes all that its commands can. What only the window
# writes is written here, in the form that version gives it: `made-by.md` says which, and
# `going_back_a_version_loses_nothing` holds that form to the code that writes it.
set -euo pipefail
export LC_ALL=C
umask 022
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

fail() {
  echo "old-project.sh: $*" >&2
  exit 1
}

[ $# -ge 1 ] && [ $# -le 2 ] || fail "usage: old-project.sh <version> [<folder>]"
version=${1#v}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-(beta|next)\.[0-9]+)?$ ]] || fail "$1 is not a version, such as 0.4.0-beta.34"
into=${2:-$root/crates/kassets-core/tests/projects}

# The state holds whole paths, and names its files after them: the same on every machine. The tests
# put another one in its place (crates/kassets-core/tests/common/older.rs).
made=/tmp/kassets-old-project
mkdir -m 700 "$made" 2>/dev/null || fail "$made is there: something else uses it, or it is to be removed"
trap 'rm -rf "$made"' EXIT
project=$made/project state=$made/state/kassets out=$made/out
mkdir -p "$project/furniture" "$state"/{trials,texts,folders} "$made"/{user,config,cache,elsewhere,false} "$out"

if [ -n "${KASSETS_BINARY:-}" ]; then
  binary=$(realpath "$KASSETS_BINARY")
else
  HOME=$made/user sh "$root/tools/install.sh" "$version" >&2
  binary=$made/user/.local/bin/ka
fi
ka() {
  (cd "$project" && env -i PATH="$PATH" HOME="$made/user" XDG_STATE_HOME="$made/state" \
    XDG_CONFIG_HOME="$made/config" XDG_CACHE_HOME="$made/cache" "$binary" "$@")
}
said=$(ka --version)
case $said in "kassets $version ("*) ;; *) fail "the binary is another version: $said" ;; esac
commands=$(ka --help)
has() { grep -qE "^  $1( |\$)" <<<"$commands"; }

number() { sha256sum "$1" | cut -d' ' -f1; }
# The name of a file of the state: FNV-1a on 64 bits of what is on the input.
named_after() {
  local hash=$((0xcbf29ce484222325)) byte
  for byte in $(od -An -v -tu1); do hash=$(((hash ^ byte) * 0x100000001b3)); done
  printf '%016x.toml' "$hash"
}
# The names of the files end with four characters drawn at random: always the same ones here.
settle() { # <folder of the project> <start of the name>
  local file
  for file in "$project/$1/$2"-????.*; do mv "$file" "${file%-????.*}-2345.${file##*.}"; done
}

# ---------------------------------------------------------------- what the tests look for
category=Seats factor=2 triangles=20000
view_name="Across the table" view_height=1.2 view_distance=1.4 view_fov=50 view_direction=35
blue_name="Blue seat" blue_file=blue-seat-2345 blue_tint=#3f6a8c blue_roughness=0.35 blue_pattern=0.1
dust_name=Dust dust_strength=0.4 dust_tint=#c8c8c8
low_name=Low low_file=low-2345 low_height=0.35 low_legs=4 low_tint=#7a2e2e
tried_tint=#2f7d4f tried_roughness=0.8 tried_width=0.42
look_name="Dark silk" look_tint=#0a141e look_roughness=0.25
typed="-- Typed, and not saved."
words=stool window_width=1100.5 list_width=333.5 tab_yaw=-93.5 tab_distance=1.25

# ---------------------------------------------------------------- the project, by the binary
chair=furniture/chair.fbx stool=furniture/stool.luau
cp "$root/assets/demo/chair_simple.fbx" "$project/$chair"
ka new "$stool" >&2
ka categories rename Furniture "$category" >&2
ka size set "$chair" --factor "$factor" >&2
ka views keep "$view_name" --eye-height "$view_height" --distance "$view_distance" --fov "$view_fov" \
  --direction "$view_direction" >&2
settle kassets/views across-the-table
if has limits; then
  ka limits set triangles "$triangles" >&2
  ka limits set height 20cm 3m --category "$category" >&2
fi

# ---------------------------------------------------------------- what only the window keeps
# Four pixels by four, chosen from elsewhere: the copy is in a folder named after its content.
weave=$made/elsewhere/weave.png
base64 -d >"$weave" <<<iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAAGElEQVR42mOIstE4saoCQjLAWUCSAacMACziFUF8442MAAAAAElFTkSuQmCC
content=$(cd "$made/elsewhere" && sha256sum weave.png | sha256sum | cut -c1-16)
texture=kassets/textures/weave-$content/weave.png
mkdir -p "$project/${texture%/*}" "$project/kassets/variants"
cp "$weave" "$project/$texture"

blue() { # <roughness>
  cat <<END

[[change]]
on = { object = "chair_simple", material = "chair_simple" }
texture = { color = "$texture" }
pattern = $blue_pattern
tint = "$blue_tint"
roughness = $1

[[change.layer]]
id = 1
name = "$dust_name"
strength = $dust_strength
mask = "everywhere"
tint = "$dust_tint"
END
}
heading() { # <name> <model>
  printf 'version = 1\nname = "%s"\nmodel = "%s"\ncontent = "%s"\nsize = %s\n' \
    "$1" "$2" "$(number "$project/$2")" "$(stat -c %s "$project/$2")"
}
{ heading "$blue_name" "$chair"; blue "$blue_roughness"; } >"$project/kassets/variants/$blue_file.toml"
{
  heading "$low_name" "$stool"
  cat <<END

[settings]
height = $low_height
legs = $low_legs

[[change]]
on = { object = "stool/seat" }
tint = "$low_tint"
END
} >"$project/kassets/variants/$low_file.toml"

if has looks; then
  mkdir "$project/kassets/looks"
  cat >"$project/kassets/looks/dark-silk-2345.toml" <<END
version = 1
name = "$look_name"
texture = { color = "$texture" }
tint = "$look_tint"
roughness = $look_roughness
END
fi

# ---------------------------------------------------------------- the binary again, on all of that
ka export "$stool" --variant "$low_name" >&2
settle kassets/exports stool-low
if has references; then
  ka references add "$chair" "$weave" --name Shop >&2
  settle kassets/references shop
  sed -i 's/^picture = "shop-....\./picture = "shop-2345./' "$project/kassets/references/shop-2345.toml"
fi
ka trust >&2
rm -f "$state/trusted.lock"
# The channel is kept by an update that finds nothing newer: this curl knows that version alone.
case $version in *-beta.*) channel=beta ;; *-next.*) channel=next ;; *) channel=stable ;; esac
printf '#!/bin/sh\nprintf '\''HTTP/2 200 \\r\\n\\r\\n[{"tag_name":"v%s","draft":false}]'\''\n' "$version" >"$made/false/curl"
chmod +x "$made/false/curl"
PATH=$made/false:$PATH ka update --channel "$channel" >&2

# ---------------------------------------------------------------- the state, as the window leaves it
cat >"$state/state.toml" <<END
last_folder = "$project"

[window]
width = $window_width
height = 700.0
maximized = false
panel = false
END
cat >"$state/folders/$(printf %s "$project" | named_after)" <<END
folder = "$project"
chosen = "$stool"
words = "$words"
category = "$category"
used = ["$stool", "$chair", ""]
favourites = ["$chair"]

[widths]
list = $list_width
grid = 620.0
is_grid = true

[library]
view = "front"
light = 75.0

[[tabs]]
path = "$chair"
yaw = $tab_yaw
pitch = 12.5
target = [0.0, 0.45, 0.0]
distance = $tab_distance
sizes = true

[[tabs]]
path = "$stool"
view = "left"
END
trial() { # <model>
  printf 'version = 1\nmodel = "%s"\nfolder = "%s"\n' "$project/$1" "$project"
}
{
  trial "$chair"
  printf '\n[[change]]\non = { object = "chair_simple" }\ntint = "%s"\n' "$tried_tint"
} >"$state/trials/$(printf %s "$project/$chair" | named_after)"
{
  trial "$stool"
  printf '\n[settings]\nwidth = %s\n' "$tried_width"
} >"$state/trials/$(printf %s "$project/$stool" | named_after)"
# What the variant said when the trial began: the number of its changes alone.
base=$({ echo "version = 1"; blue "$blue_roughness"; } | sha256sum | cut -d' ' -f1)
{
  trial "$chair"
  printf 'variant = "%s"\nbase = "%s"\n' "$blue_file" "$base"
  blue "$tried_roughness"
} >"$state/trials/$(printf '%s\0%s' "$project/$chair" "$blue_file" | named_after)"
cat >"$state/texts/$(printf %s "$project/$stool" | named_after)" <<END
version = 1
script = "$project/$stool"
model = "$project/$stool"
base = "$(number "$project/$stool")"
text = "$typed\n"
END

# What this version says of the files that were written here.
inspected=$(ka inspect "$chair" --json 2>&1)
grep -q '"has_trial": *true' <<<"$inspected" || fail "this version does not find the variant and its trial: $inspected"
ka export --all --check >&2 || fail "this version does not take its own export for one that is up to date"

# ---------------------------------------------------------------- what is kept of it
cp -r "$project" "$made/state" "$made/config" "$out"
{
  echo "# What $version wrote, and what tools/old-project.sh put there. One text a line."
  for name in version chair stool texture category factor view_name view_height view_distance view_fov \
    view_direction blue_name blue_file blue_tint blue_roughness blue_pattern dust_name dust_strength \
    dust_tint low_name low_file low_height low_legs low_tint tried_tint tried_roughness tried_width \
    typed words window_width list_width tab_yaw tab_distance channel; do
    printf '%s = "%s"\n' "$name" "${!name}"
  done
  if has limits; then printf 'triangles = "%s"\n' "$triangles"; fi
  if has looks; then
    printf '%s = "%s"\n' look_name "$look_name" look_tint "$look_tint" look_roughness "$look_roughness"
  fi
  if has references; then echo 'reference_name = "Shop"'; fi
} >"$out/expected.toml"
cat >"$out/made-by.md" <<END
# Made by tools/old-project.sh

Never changed by hand: the script writes it again.

**By the published binary of $version**: \`$stool\`, \`furniture/stool-low.glb\`, \`kassets.toml\`, what is in
\`kassets/views/\`, \`kassets/exports/\` and \`kassets/references/\`, \`trusted.toml\` and \`settings.toml\`. The
end of the names of these files, which is drawn at random, was made the same.

**By the script, in the form of that version**, as no command writes them: what is in \`kassets/variants/\`,
\`kassets/textures/\` and \`kassets/looks/\`, \`state.toml\`, and what is in \`trials/\`, \`texts/\` and
\`folders/\`. The binary then exported one of the variants, and found the other one and its trial.

\`$chair\` is \`assets/demo/chair_simple.fbx\`.
END
mkdir -p "$into"
rm -rf "${into:?}/$version"
cp -r "$out" "$into/$version"

echo "$into/$version is written. PROVENANCE.md has to name:"
(cd "$into/$version" && find . -name '*.fbx' -o -name '*.glb' -o -name '*.png' | sort |
  sed "s|^\./|crates/kassets-core/tests/projects/$version/|")
