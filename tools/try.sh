#!/usr/bin/env bash
# What the `try` workflow runs, on CI only.
#   tools/try.sh test <package> [name]   the test of that name, or those whose name contains it
#   tools/try.sh build <package>         the binary, as it would be published
set -euo pipefail

action=$1 package=$2 name=${3:-}
case "$action" in
  build) cargo build --locked --release -p "$package" --bins ;;
  test)
    if [ "$name" = "watch::" ]; then
      for run in $(seq 100); do
        cargo test --locked -q -p "$package" --lib watch:: || { echo "failed at run $run"; exit 1; }
      done
      echo "100 runs, all green"; exit
    fi
    [ -n "$name" ] || exec cargo test --locked -p "$package"
    all=$(cargo test --locked -p "$package" -- --list --format terse | sed -n 's/: test$//p')
    # A test that has exactly this name runs alone, even when the name of another contains it.
    mapfile -t chosen < <(NAME=$name awk '
      BEGIN { name = ENVIRON["NAME"]; end = "::" name }
      $0 == name || substr($0, length($0) - length(end) + 1) == end' <<<"$all")
    [ "${#chosen[@]}" -gt 0 ] || mapfile -t chosen < <(grep -F -e "$name" <<<"$all")
    [ "${#chosen[@]}" -gt 0 ] || { echo "try: no test of $package is named like \"$name\"" >&2; exit 1; }
    cargo test --locked -p "$package" -- --exact "${chosen[@]}" ;;
  *) echo "usage: try.sh test <package> [name] | build <package>" >&2; exit 2 ;;
esac
