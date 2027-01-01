#!/usr/bin/env bash
# tools/test-binaries.sh, on a workspace of two packages whose "binaries" are scripts: packed in one
# checkout, unpacked and run in another at the same place.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

failed=0
check() { # <scenario> <command>...
  local scenario=$1
  shift
  if "$@" >"$tmp/log" 2>&1; then echo "ok   $scenario"; else echo "FAIL $scenario"; cat "$tmp/log"; failed=1; fi
}
refused() { # <words of the refusal> <command>...
  local words=$1
  shift
  if "$@" >"$tmp/out" 2>&1; then echo 'it is accepted'; return 1; fi
  grep -F "$words" "$tmp/out" || { cat "$tmp/out"; return 1; }
}

# A checkout: the script, two packages, and what cargo built.
checkout() { # <folder>
  mkdir -p "$1/tools" "$1/crates/trolley/src" "$1/crates/yard/tests" "$1/target/debug/deps"
  cp "$here/test-binaries.sh" "$1/tools/"
}
built=$tmp/built
checkout "$built"
binary() { # <name>: a test that says where it runs, and fails when it is asked to
  cat >"$built/target/debug/deps/$1" <<'END'
#!/usr/bin/env bash
echo "${0##*/} in ${PWD##*/}, manifest ${CARGO_MANIFEST_DIR##*/}, given $*"
[ "${FAILS:-}" != "${0##*/}" ] || exit 101
# What is given to a test is not the list of the others.
[ -z "${READS:-}" ] || cat >/dev/null
END
  chmod +x "$built/target/debug/deps/$1"
}
binary trolley-1
binary yard-2
binary crate-3
printf '#!/bin/sh\n' >"$built/target/debug/trolley" && chmod +x "$built/target/debug/trolley"
message() { # <package> <source> <executable> <test>
  printf '{"reason":"compiler-artifact","manifest_path":"%s/crates/%s/Cargo.toml","target":{"src_path":"%s/crates/%s/%s"},"profile":{"test":%s},"executable":"%s/%s"}\n' \
    "$built" "$1" "$built" "$1" "$2" "$4" "$built" "$3"
}
{
  message trolley src/main.rs target/debug/deps/trolley-1 true
  message trolley src/main.rs target/debug/trolley false
  message yard tests/crate.rs target/debug/deps/crate-3 true
  message yard src/lib.rs target/debug/deps/yard-2 true
  echo '{"reason":"compiler-artifact","manifest_path":"'"$built"'/crates/yard/Cargo.toml","executable":null}'
  echo '{"reason":"build-finished","success":true}'
} >"$tmp/messages"

packed() {
  "$built/tools/test-binaries.sh" pack "$tmp/messages" "$tmp/archive" || return 1
  tar --zstd -tf "$tmp/archive" | sort >"$tmp/files"
  printf '%s\n' target/debug/deps/crate-3 target/debug/deps/trolley-1 target/debug/deps/yard-2 \
    target/debug/trolley target/tests.list | diff - "$tmp/files"
}
check 'every executable is packed' packed

# `run` unpacks where `built` was, so that the paths are those the binaries were built with.
run() { # <arguments>...
  rm -rf "$tmp/other"
  mv "$built" "$tmp/kept"
  checkout "$built"
  tar --zstd -xf "$tmp/archive" -C "$built"
  local status=0
  "$built/tools/test-binaries.sh" run "$@" >"$tmp/ran" 2>&1 || status=$?
  rm -rf "$built"
  mv "$tmp/kept" "$built"
  cat "$tmp/ran"
  return "$status"
}
from_its_package() {
  run --list >"$tmp/out" || return 1
  printf '%s\n' 'trolley-1 in trolley, manifest trolley, given --list' \
    'yard-2 in yard, manifest yard, given --list' 'crate-3 in yard, manifest yard, given --list' \
    | diff - <(grep ' in ' "$tmp/out")
}
check 'each test runs from its package' from_its_package
check 'what runs is said' grep -qF 'Running crates/yard/tests/crate.rs (target/debug/deps/crate-3)' "$tmp/ran"
check 'the binary of the package is not run as a test' eval '! grep -q "^trolley " "$tmp/ran"'
all_after_a_failure() {
  FAILS=trolley-1 refused 'crate-3 in yard' run || return 1
}
check 'a test that fails is red, and the others still run' all_after_a_failure
READS=1 check 'a test that reads what is given to it does not take the list' eval \
  'run </dev/null | grep -c " in " | grep -qx 3'
no_test() {
  grep -v '"test":true' "$tmp/messages" >"$tmp/none"
  refused 'no test was built' "$built/tools/test-binaries.sh" pack "$tmp/none" "$tmp/nothing"
}
check 'nothing built is refused' no_test
exit $failed
