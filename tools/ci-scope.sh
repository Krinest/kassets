#!/usr/bin/env bash
# Says what CI has to build for the changes between two commits: none, adapters or all.
#   tools/ci-scope.sh <base> <head>
# Only what is known to be harmless is left out: a path that no line below names builds everything.
set -euo pipefail
shopt -s extglob

# An unknown base (a new branch, a rewritten history) builds everything.
if ! git cat-file -e "$1^{commit}" 2>/dev/null; then echo all; exit; fi

# Without renames, a file that moves out of a crate counts for the crate it leaves too.
changed=$(git -c core.quotePath=false diff --name-only --no-renames "$1" "$2")
scope=none
while IFS= read -r path; do
  case "$path" in
    '') ;;
    crates/*) echo all; exit ;;
    # A test of the crates makes the builds of these projects again.
    'adapters/unity/Tests/Editor/Data~/'@(made|broken|tied)/*) echo all; exit ;;
    # The adapters for engines are built apart, without the crates.
    adapters/*) scope=adapters ;;
    # The tests run them.
    docs/scripts/*|skills/*) echo all; exit ;;
    docs/*|*.md|LICENSE) ;;
    *) echo all; exit ;;
  esac
done <<<"$changed"
echo "$scope"
