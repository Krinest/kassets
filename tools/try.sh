#!/usr/bin/env bash
# What the `try` workflow runs, on CI only.
#   tools/try.sh test <package> [name] [times]   the test of that name, or those whose name contains
#                                                it, so many times
#   tools/try.sh lint <package>                  clippy, as ci.yml runs it
#   tools/try.sh scene <group, scene or share> [times]
#                                                scenes of the window, with what is said to the
#                                                compositor when one fails
#   tools/try.sh build <package>                 the binary, as it would be published, what makes the
#                                                models of tools/measure.sh, and camera-times
set -euo pipefail

# Goes on after a time that fails: how often it does is what is asked.
again() { # <times> <command>...
  local times=$1 failed=0 at
  shift
  for ((at = 1; at <= times; at++)); do
    export TIME=$at
    "$@" || { failed=$((failed + 1)); echo "::error::time $at of $times failed"; }
  done
  echo "$failed of $times failed"
  [ "$failed" = 0 ]
}

scenes() { # <group, scene or share>...
  local folder=target/window/$TIME
  # The pictures of a time that passes are like those of the others.
  WAYLAND_DEBUG=1 tools/ci-window-smoke.py target/debug/kassets "$folder" "$@" && rm -r "$folder"
}

action=$1
case "$action" in
  build)
    cargo build --locked --release -p "$2" --bins
    cargo build --locked --release -p kassets-core --example large-models
    cargo build --locked --release -p kassets-render --example camera-times ;;
  lint)
    cargo clippy --locked -p "$2" --all-targets -- -D warnings ;;
  scene)
    # As the job `scenes` of ci.yml does.
    cargo test --locked --workspace --exclude kassets-core --exclude kassets-script --test cli --no-run
    read -ra names <<<"$2"
    again "${3:-1}" scenes "${names[@]}" ;;
  test)
    package=$2 name=${3:-} times=${4:-1}
    # Every file of tests that fails is said, not the first alone.
    [ -n "$name" ] || { again "$times" tools/crash.sh cargo test --locked --no-fail-fast -p "$package"; exit; }
    all=$(cargo test --locked -p "$package" -- --list --format terse | sed -n 's/: test$//p')
    # A test that has exactly this name runs alone, even when the name of another contains it, and also
    # when it is one that is only run when it is asked for.
    mapfile -t chosen < <(NAME=$name awk '
      BEGIN { name = ENVIRON["NAME"]; end = "::" name }
      $0 == name || substr($0, length($0) - length(end) + 1) == end' <<<"$all")
    asked=--include-ignored
    [ "${#chosen[@]}" -gt 0 ] || { asked=; mapfile -t chosen < <(grep -F -e "$name" <<<"$all"); }
    [ "${#chosen[@]}" -gt 0 ] || { echo "try: no test of $package is named like \"$name\"" >&2; exit 1; }
    again "$times" tools/crash.sh cargo test --locked -p "$package" -- ${asked:+"$asked"} --show-output --exact "${chosen[@]}" ;;
  *) echo "usage: try.sh test <package> [name] [times] | lint <package> | scene <name> [times] | build <package>" >&2; exit 2 ;;
esac
