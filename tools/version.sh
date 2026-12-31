#!/usr/bin/env bash
# The version a build gets, computed from the commits, never typed (docs/releases.md).
#   tools/version.sh beta [--at <rev>]           X.Y.Z-beta.N, of main
#   tools/version.sh next/X.Y [--at <rev>]       X.Y.0-next.N, of that branch
# Exits 3, printing nothing, when nothing was committed since the last stable tag.
set -euo pipefail

die() { echo "version.sh: $1" >&2; exit "${2:-1}"; }
NUMBER='(0|[1-9][0-9]*)'
[[ ${1:-} =~ ^(beta|next/$NUMBER\.$NUMBER)$ ]] || die 'usage: version.sh beta|next/X.Y [--at <rev>]' 2
line=$1
at=HEAD
if [ $# -gt 1 ]; then
  [ "$2" = --at ] && [ $# -eq 3 ] || die 'usage: version.sh beta|next/X.Y [--at <rev>]' 2
  at=$3
fi
at=$(git rev-parse --verify "$at^{commit}")

# Only the exact form is a stable tag: the highest one, compared as versions.
base=$(git tag --list 'v*' | grep -E "^v$NUMBER\.$NUMBER\.$NUMBER\$" | sort -V | tail -n 1 || true)
range=$at
[ -z "$base" ] || range="refs/tags/$base..$at"
count=$(git rev-list --count --first-parent "$range")
[ "$count" -gt 0 ] || die "nothing committed since $base" 3

above() { # <version>: is it above the last stable one
  [ -z "$base" ] && return 0
  [ "$1" != "${base#v}" ] && [ "$(printf '%s\n%s\n' "$1" "${base#v}" | sort -V | tail -n 1)" = "$1" ]
}

if [ "$line" != beta ]; then
  next="${line#next/}.0"
  above "$next" || die "$line is not above the last stable $base"
  # All the commits of the branch: a stable tag merged in from main must not make N go back.
  echo "$next-next.$(git rev-list --count --first-parent "$at")"
  exit 0
fi

# A merge into main speaks for what it brings: it is how a next/X.Y gets there.
# The newest Release-As wins, whatever the older ones say.
wanted= wanted_by=
while IFS= read -r -d '' record; do
  found=$(sed -n 's/^Release-As:[[:space:]]*//p' <<<"${record#*$'\n'}" | tail -n 1 | sed 's/[[:space:]]*$//')
  if [ -n "$found" ]; then wanted=$found wanted_by=${record%%$'\n'*}; break; fi
done < <(git log -z --topo-order --first-parent --format=%H%n%B "$range")

if [ -n "$wanted" ]; then
  [[ $wanted =~ ^$NUMBER\.$NUMBER\.$NUMBER$ ]] || die "commit $wanted_by says Release-As: '$wanted', which is not X.Y.Z"
  above "$wanted" || die "commit $wanted_by says Release-As: $wanted, not above the last stable $base"
  next=$wanted
elif [ -z "$base" ]; then
  next=0.1.0
else
  # feat bumps the minor, a breaking change the major (the minor while the major is 0), anything
  # else the patch.
  subjects=$(git log --first-parent --format=%s "$range")
  bodies=$(git log --first-parent --format=%B "$range")
  IFS=. read -r major minor patch <<<"${base#v}"
  if grep -qE '^[a-z]+(\([a-z0-9-]+\))?!: ' <<<"$subjects" || grep -qE '^BREAKING[ -]CHANGE: ' <<<"$bodies"; then
    if [ "$major" -eq 0 ]; then next="0.$((minor + 1)).0"; else next="$((major + 1)).0.0"; fi
  elif grep -qE '^feat(\([a-z0-9-]+\))?: ' <<<"$subjects"; then
    next="$major.$((minor + 1)).0"
  else
    next="$major.$minor.$((patch + 1))"
  fi
fi
echo "$next-beta.$count"
