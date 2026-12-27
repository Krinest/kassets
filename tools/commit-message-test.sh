#!/usr/bin/env bash
# tools/commit-message.sh, on messages and in a repository made for the test.
set -euo pipefail
check=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/commit-message.sh
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

failed=0
expect() { # <accepted|refused> <scenario> <command>...
  local want=$1 scenario=$2 got=accepted
  shift 2
  "$@" >"$tmp/log" 2>&1 || got=refused
  if [ "$got" = "$want" ]; then echo "ok   $scenario"; else echo "FAIL $scenario: $got"; cat "$tmp/log"; failed=1; fi
}
message() { printf '%s\n' "$1" >"$tmp/message"; }
long() { printf "fix(core): %0$(($1 - 11))d" 0 | tr 0 a; }

message 'fix(core): read a file twice'
expect accepted 'a message in the right form' "$check" "$tmp/message"
message 'feat(unity): make a prefab of each piece'
expect accepted 'the scope of the package for unity' "$check" "$tmp/message"
message 'Read a file twice'
expect refused 'a message without a type' "$check" "$tmp/message"
message "$(long 72)"
expect accepted 'a subject of 72 characters' "$check" "$tmp/message"
message "$(long 73)"
expect refused 'a subject of 73 characters' "$check" "$tmp/message"
message "$(long 65)"
expect accepted 'a title that holds with its number' "$check" --title "$tmp/message" 123
message "$(long 66)"
expect refused 'a title that its number makes too long' "$check" --title "$tmp/message" 123
message 'fix(core): read a file.'
expect refused 'a title with a final period' "$check" --title "$tmp/message" 123
message 'fix(core):'
expect refused 'a title without a subject' "$check" --title "$tmp/message" 123

repository=$tmp/repository
git init -q -b work "$repository"
cd "$repository"
commit() { git -c user.name=test -c user.email=test@users.noreply.github.com -c core.hooksPath=/dev/null commit -q --allow-empty -m "$1"; }
commit 'fix(core): begin'
commit "$(long 80)"
expect refused 'a commit that is too long, in a range' "$check" --range HEAD^..HEAD
commit 'fix(core): go on'
for base in main next/9.9; do
  git update-ref "refs/remotes/origin/$base" HEAD^
  expect accepted "one that $base already has" "$check" --range HEAD^^..HEAD
  git update-ref -d "refs/remotes/origin/$base"
done
git update-ref refs/remotes/origin/fix/other HEAD^
expect refused 'one that another branch has' "$check" --range HEAD^^..HEAD
exit $failed
