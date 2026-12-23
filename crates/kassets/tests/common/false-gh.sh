#!/bin/sh
# A false `gh` for the tests of `ka update`: linked into a folder that holds what it gives.
here=$(dirname "$0")
case "$1 $2" in
  "api "*)
    if [ -f "$here/signed-out" ]; then
      echo "To get started with GitHub CLI, please run: gh auth login" >&2
      exit 4
    fi
    cat "$here/releases.json"
    ;;
  "release download") cp "$here/releases/$3/"* "$7" ;;
  *) exit 1 ;;
esac
