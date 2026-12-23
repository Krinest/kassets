#!/usr/bin/env bash
# The scenarios of tools/private-check.sh, in a throwaway repository with a made-up word list.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
unset CI
mkdir "$tmp/repo"; cd "$tmp/repo"
printf '# a comment\nzebra10\n' >"$tmp/words"
git init -q -b main
git config user.name Someone
git config user.email someone@users.noreply.github.com
git config kassets.privateWords "$tmp/words"
git commit -q --allow-empty -m start

failed=0
expect() { # <accepted|refused> <scenario> <arguments>...
  local want=$1 name=$2 got; shift 2
  if "$here/private-check.sh" "$@" >"$tmp/out" 2>&1; then got=accepted; else got=refused; fi
  if [ "$got" = "$want" ]; then echo "ok   $name"; else echo "FAIL $name: $got"; cat "$tmp/out"; failed=1; fi
}
text() { printf '%s\n' "$1" >"$tmp/text"; }
stage() { git reset -q --hard; mkdir -p "$(dirname "$1")"; printf "$2" >"$1"; git add -A; }

text 'a clean text, git@github.com';     expect accepted 'a clean text' "$tmp/text"
text 'seen in ZeBra10 today';            expect refused  'a private word, whatever its case' "$tmp/text"
if grep -qi zebra "$tmp/out"; then echo 'FAIL the word is printed'; failed=1; fi
text "in /ho""me/bob/file";              expect refused  'a path of a home' "$tmp/text"
text "write to bob""@corp.fr";           expect refused  'an e-mail address' "$tmp/text"
stage notes.md 'nothing\n';              expect accepted 'a clean staged file' --staged
stage notes.md 'about zebra10\n';        expect refused  'a private word in a staged file' --staged
stage zebra10/notes.md 'nothing\n';      expect refused  'a private word in a file name' --staged
stage model.fbx '; FBX as text\n';       expect refused  'a model written as text, not listed' --staged
stage data.dat 'a\0b';                   expect refused  'a binary file, not listed' --staged
printf '| `data.dat` | us | CC0 |\n' >PROVENANCE.md; git add -A
                                         expect accepted 'a binary file, listed' --staged
git commit -q -m first;                  expect accepted 'a clean commit' --range HEAD^..HEAD
                                         expect accepted 'a clean tree' --tree
git commit -q --allow-empty -m 'zebra10'; expect refused 'a private word in a message' --range HEAD^..HEAD
stage notes.md 'about zebra10\n'; git commit -q -m second
                                         expect refused  'a private word in a commit' --range HEAD^..HEAD
                                         expect refused  'a private word in the tree' --tree
git reset -q --hard HEAD^
git -c user.email="bob""@corp.fr" commit -q --allow-empty -m third
                                         expect refused  'an author with a real address' --range HEAD^..HEAD
git config --unset kassets.privateWords
text 'a clean text';                     expect refused  'no word list outside CI' "$tmp/text"
exit $failed
