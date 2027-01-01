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
      echo "     Running crates/${binary##*/}/src/lib.rs (target/debug/deps/${binary##*/})" >&2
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

# The share of a pull request, with a rule of its own.
mkdir "$tmp/tools"
cp "$here/test-share.sh" "$here/deal.sh" "$here/changed-tests.py" "$tmp/tools/"
echo alone >"$tmp/tools/everywhere.txt"
changed() { CHANGED=$1 "$tmp/tools/test-share.sh" changed cargo test --lib --; }
the_changed_share_runs_what_is_chosen() {
  changed 'window::b' >"$tmp/out" || return 1
  [ "$(sed -n 's/^ran //p' "$tmp/out" | sort | paste -sd '|')" = 'alone alone|window window::b|window window::b::c' ] \
    || { cat "$tmp/out"; return 1; }
  grep -qx 'asked window::b: 2 tests' "$tmp/out"
}
check the_changed_share_runs_what_is_chosen the_changed_share_runs_what_is_chosen
check 'a name of the share that finds nothing is refused' refused 'no test is named nothing' changed nothing
check 'a file of the share is of its binary' eval "changed crates/render/src/lib.rs | grep -x 'ran render y' >/dev/null"

# tools/deal.sh, with a list that is not the real one: the share of the longest has nothing else.
cp "$here/deal.sh" "$tmp/deal.sh"
printf '%s\n' '# seconds, then a name' '90 long' '50 longish' '40 a_little_less' '70 gone' >"$tmp/slow.txt"
deal() { printf '%s\n' "${@:2}" | "$tmp/deal.sh" "$1" | paste -sd ' '; }
the_longest_are_dealt_out_first() {
  local names=(a_little_less b c d long longish)
  [ "$(deal 1-of-2 "${names[@]}")" = 'long b d' ] || { deal 1-of-2 "${names[@]}"; return 1; }
  [ "$(deal 2-of-2 "${names[@]}")" = 'longish a_little_less c' ] || { deal 2-of-2 "${names[@]}"; return 1; }
}
check the_longest_are_dealt_out_first the_longest_are_dealt_out_first
no_share_is_empty() {
  local names=(a b long longish) count at
  for count in 1 2 3 4; do
    for ((at = 1; at <= count; at++)); do
      [ -n "$(deal "$at-of-$count" "${names[@]}")" ] || { echo "$at-of-$count"; return 1; }
    done
  done
}
check no_share_is_empty no_share_is_empty
a_name_of_the_list_is_in_the_code() { # <the list>
  local name
  grep -v '^#' "$1" | cut -d' ' -f2 | sort | uniq -d | sed 's/$/ is there twice/' | grep . && return 1
  while read -r _ name; do
    grep -qrE "(fn|def) ${name##*::}\(" "$here/../crates" "$here/ci-window-smoke.py" || { echo "$name is gone"; return 1; }
  done < <(grep -v '^#' "$1")
}
check a_name_of_the_list_is_in_the_code a_name_of_the_list_is_in_the_code "$here/slow.txt"
check 'a name that is gone from the code is refused' refused 'longish is gone' a_name_of_the_list_is_in_the_code "$tmp/slow.txt"
exit $failed
