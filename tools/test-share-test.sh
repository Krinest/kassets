#!/usr/bin/env bash
# tools/test-share.sh, with a cargo that is not the real one: three binaries, whose tests only say their name.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

mkdir "$tmp/bin" "$tmp/binaries"
printf '%s\n' window::a window::b window::c 'window::b::c' z >"$tmp/binaries/window"
# `z` and `window::a` are in two binaries.
printf '%s\n' z y window::a >"$tmp/binaries/render"
echo alone >"$tmp/binaries/alone"
cat >"$tmp/bin/cargo" <<'END'
#!/usr/bin/env bash
set -euo pipefail
[ "$1 $2 $3" = 'test --lib --' ] || { echo "cargo $*" >&2; exit 2; }
shift 3
for binary in "$FAKE"/binaries/*; do
  case "$1" in
    --list)
      sed 's/$/: test/' "$binary"
      [ -z "${NO_LIST:-}" ] || { echo "the list is cut" >&2; exit 101; } ;;
    --exact)
      ran=$(grep -xF "$(printf '%s\n' "${@:2}")" "$binary" || true)
      [ -z "${LOSES:-}" ] || ran=$(grep -vx "$LOSES" <<<"$ran" || true)
      echo "running $(grep -c . <<<"$ran" || true) tests"
      [ -z "$ran" ] || sed "s|^|ran ${binary##*/} |" <<<"$ran"
      ! grep -qx "${FAILS:-none}" <<<"$ran" || { echo "a test failed" >&2; exit 101; } ;;
  esac
done
END
chmod +x "$tmp/bin/cargo"
export FAKE=$tmp PATH=$tmp/bin:$PATH

failed=0
check() { # <scenario> <command>...
  local scenario=$1
  shift
  if "$@" >"$tmp/log" 2>&1; then echo "ok   $scenario"; else echo "FAIL $scenario"; cat "$tmp/log"; failed=1; fi
}
share() { "$here/test-share.sh" "$1" cargo test --lib --; }
refused() { # <words of the refusal> <command>...
  local words=$1
  shift
  if "$@" >"$tmp/out" 2>&1; then echo 'it is accepted'; return 1; fi
  grep -F "$words" "$tmp/out" || { cat "$tmp/out"; return 1; }
}

every_test_is_in_one_share() {
  local count at
  for count in 1 2 3 5; do
    for ((at = 1; at <= count; at++)); do
      share "$at-of-$count" >"$tmp/out" || return 1
      sed -n 's/^ran //p' "$tmp/out"
    done | sort >"$tmp/ran"
    for binary in "$tmp"/binaries/*; do sed "s|^|${binary##*/} |" "$binary"; done | sort | diff - "$tmp/ran" || return 1
  done
}
check every_test_is_in_one_share every_test_is_in_one_share
check an_empty_share_is_refused refused 'the share 8-of-8 has no test' share 8-of-8
check 'a share that is not one of the shares is refused' refused 'there is no share 4-of-3' share 4-of-3
check 'a share without a name is refused' refused 'is not a share' share ''
NO_LIST=1 check 'a list that could not be read is refused' refused 'the list is cut' share 1-of-1
LOSES=y check 'a test that does not run is refused' refused '8 tests ran in the share 1-of-1, not 9' share 1-of-1
FAILS=y check 'a test that fails is red' refused 'a test failed' share 1-of-1
exit $failed
