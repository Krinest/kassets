#!/usr/bin/env bash
# Refuses private data before it leaves the machine (see AGENTS.md, Privacy).
#   tools/private-check.sh <file>...   texts: an issue, a pull request, a comment, a commit message
#   tools/private-check.sh --staged    what the next commit adds (the pre-commit hook)
#   tools/private-check.sh --range <r> commits: authors, messages, names and added lines (pre-push)
#   tools/private-check.sh --tree      every tracked file (CI)
# The words to refuse live outside the repository, one per line, in the file named by
# `git config kassets.privateWords`. Without it only CI may run, on the general rules.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

WORDS=$(git config --path kassets.privateWords || true)
if [ -z "$WORDS" ] && [ -z "${CI:-}" ]; then
  echo "private-check: no word list; set it with: git config kassets.privateWords <file outside the repository>" >&2
  exit 1
fi
if [ -n "$WORDS" ] && [ ! -s "$WORDS" ]; then
  echo "private-check: the word list is missing or empty" >&2
  exit 1
fi

status=0
fail() { echo "private-check: $1" >&2; status=1; }

# The word itself is never printed: this output may end up in a public log.
scan() { # <where>, the text on stdin
  local where=$1 text line
  text=$(tr -d '\0')
  if [ -n "$WORDS" ]; then
    line=$(grep -aniFf <(grep -v '^#' "$WORDS" | grep .) <<<"$text" | head -1 | cut -d: -f1 || true)
    [ -z "$line" ] || fail "$where: a private word at line $line"
  fi
  line=$(grep -anE '/(home|Users)/[A-Za-z0-9._-]+' <<<"$text" | head -1 | cut -d: -f1 || true)
  [ -z "$line" ] || fail "$where: a path of someone's home at line $line"
  line=$(grep -anoE '[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}' <<<"$text" \
    | grep -avE ':(git@github\.com|noreply@github\.com|.*@users\.noreply\.github\.com|.*@example\.(com|org))$' | head -1 | cut -d: -f1 || true)
  [ -z "$line" ] || fail "$where: an e-mail address at line $line"
}

# A binary file or a media file, even one written as text (FBX, glTF, OBJ), is refused unless
# PROVENANCE.md names it: who made it, under which licence.
MEDIA='\.(fbx|gltf|glb|obj|mtl|blend|bin|png|jpe?g|webp|tga|tiff?|exr|hdr|psd|svg|gif|mp4|webm|ttf|otf|woff2?|zip|gz|zst)$'
listed() { # <path>
  grep -qF "\`$1\`" PROVENANCE.md 2>/dev/null || fail "$1: a media or binary file PROVENANCE.md does not name"
}

diff_check() { # <where> <git diff arguments>...
  local where=$1; shift
  # Never `… | scan`: a pipe runs it in a subshell, and its refusal would be lost.
  scan "$where, file names" < <(git "$@" --name-only --diff-filter=d)
  scan "$where, added lines" < <(git "$@" --unified=0 --no-color | grep -aE '^\+' | grep -avE '^\+\+\+ ')
  while IFS=$'\t' read -r added _ path; do
    if [ "$added" = "-" ] || grep -qiE "$MEDIA" <<<"$path"; then listed "$path"; fi
  done < <(git "$@" --numstat --diff-filter=d --no-renames)
}

case "${1:-}" in
  --staged) diff_check "staged" diff --cached ;;
  --range)
    commits=$(git rev-list "$2")
    for sha in $commits; do
      git log -1 --format='%ae%n%ce' "$sha" | grep -qvE '@users\.noreply\.github\.com$|^noreply@github\.com$' \
        && fail "${sha:0:8}: the author's address is not a noreply one"
      scan "${sha:0:8}, message" < <(git log -1 --format=%B "$sha")
      diff_check "${sha:0:8}" show --format= "$sha"
    done ;;
  --tree)
    scan "file names" < <(git ls-files)
    while read -r path; do
      [ -s "$path" ] || continue
      if ! grep -qI . "$path" || grep -qiE "$MEDIA" <<<"$path"; then listed "$path"; fi
      if grep -qI . "$path"; then scan "$path" <"$path"; fi
    done < <(git ls-files) ;;
  ''|-*) echo "usage: private-check.sh <file>... | --staged | --range <range> | --tree" >&2; exit 2 ;;
  *) for file in "$@"; do scan "${file##*/}" <"$file"; done ;;
esac
exit $status
