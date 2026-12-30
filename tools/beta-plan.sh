#!/usr/bin/env bash
# Says whether a commit of a branch is published as a beta, and as what (docs/releases.md).
#   tools/beta-plan.sh <branch> <commit> <notes file>
# Prints `publish=false`, or `publish=true`, `channel=` and `version=`, and writes the notes.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
branch=$1 notes=$3
at=$(git rev-parse --verify "$2^{commit}")

nothing() { echo "beta-plan: $1: nothing is published" >&2; echo publish=false; exit 0; }

case "$branch" in
  main) channel=beta line=beta tags='^v[0-9]+\.[0-9]+\.[0-9]+-beta\.[0-9]+$' ;;
  next/*)
    [[ $branch =~ ^next/(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || nothing "$branch is not next/X.Y"
    channel=next line=$branch tags="^v${branch#next/}\\.0-next\\.[0-9]+\$"
    tags=${tags/./\\.} ;;
  *) nothing "$branch has no channel" ;;
esac

# The previous beta is the nearest one in the history of this commit.
previous= distance=
while read -r tag; do
  if git merge-base --is-ancestor "$at" "refs/tags/$tag"; then nothing "$tag already holds this commit"; fi
  git merge-base --is-ancestor "refs/tags/$tag" "$at" || continue
  d=$(git rev-list --count "refs/tags/$tag..$at")
  if [ -z "$previous" ] || [ "$d" -lt "$distance" ]; then previous=$tag distance=$d; fi
done < <(git tag --list 'v*' | grep -E "$tags" || true)

# Only a change of the product publishes. As in ci-scope.sh, only what is known to leave the
# archive alone is left out. Compared with the previous beta, so that nothing is lost when a
# commit in between was not published.
if [ -n "$previous" ]; then
  product=false
  while IFS= read -r path; do
    case "$path" in
      '') ;;
      crates/*/tests/*) ;;
      crates/*) product=true ;;
      # The adapters are installed from the repository, never from the archive.
      adapters/*) ;;
      docs/*|.github/*|.githooks/*|tools/*|*.md|.gitignore) ;;
      *) product=true ;;
    esac
  done < <(git -c core.quotePath=false diff --name-only --no-renames "refs/tags/$previous" "$at")
  [ "$product" = true ] || nothing "the product has not changed since $previous"
fi

status=0
version=$("$here/version.sh" "$line" --at "$at") || status=$?
[ "$status" -ne 3 ] || nothing 'nothing since the last stable tag'
[ "$status" -eq 0 ] || exit "$status"

since=$previous
[ -n "$since" ] || since=$(git tag --list 'v*' --merged "$at" | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -n 1 || true)
range=$at
[ -z "$since" ] || range="refs/tags/$since..$at"
git log --first-parent --format='- %s' "$range" >"$notes"

echo publish=true
echo "channel=$channel"
echo "version=$version"
