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
stage notes.md '++ zebra10\n';           expect refused  'a private word in a line that looks like a header' --staged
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
                                         expect refused  'a range that does not exist' --range nowhere..HEAD
git reset -q --hard HEAD^^

# What the hook lets go to a remote. The two are not tracked, as if they were of the clone.
git init -q --bare "$tmp/remote.git"
git remote add origin "$tmp/remote.git"
mkdir -p tools .githooks
cp "$here/private-check.sh" tools; cp "$here/../.githooks/pre-push" .githooks
printf '/tools\n/.githooks\n' >.git/info/exclude
git config core.hooksPath .githooks
push() { # <accepted|refused> <scenario> <branch>
  local got=accepted
  git push -q origin "$3" >"$tmp/out" 2>&1 || got=refused
  if [ "$got" = "$1" ]; then echo "ok   $2"; else echo "FAIL $2: $got"; cat "$tmp/out"; failed=1; fi
}
commit() { git add -A; git commit -q -m "$1"; }
                                         push accepted 'a push of clean commits' main
git switch -q -c work
printf 'about zebra10\n' >notes.md; commit bad; git rm -q notes.md; commit gone
                                         push refused  'a private word that a later commit takes away' work
git switch -q -c other main
printf 'mine\n' >mine.md; commit mine
git merge -q --no-edit work >/dev/null
                                         push refused  'a private word that a merge brings' other
git switch -q -c old main
git rm -q data.dat PROVENANCE.md; commit 'no file any more'
                                         push accepted 'a listed file that is taken away' old
git switch -q -c late HEAD^^
printf 'late\n' >late.md; commit late
                                         push accepted 'another branch' late
git merge -q --no-edit old >/dev/null
                                         push accepted 'what was public before the file went away' late
git switch -q -c again old
printf 'a\0b' >data.dat; commit 'the file, not listed'
                                         push refused  'a binary file that is not listed any more' again
git switch -q -c elsewhere main
printf 'about zebra10\n' >notes.md; commit bad
git update-ref refs/remotes/backup/elsewhere HEAD
                                         push refused  'a private word that only another remote has' elsewhere
git update-ref refs/remotes/origin/elsewhere HEAD
                                         push refused  'a private word that the remote has no more' elsewhere
git switch -q main
git tag -a v1 -m 'nothing';              push accepted 'a clean tag' v1
git tag -a v2 -m 'zebra10';              push refused  'a private word in the message of a tag' v2
git -c user.email="bob""@corp.fr" tag -a v3 -m 'nothing'
                                         push refused  'a tag of a real address' v3
git tag v4 "$(git hash-object -w "$tmp/words")"
                                         push refused  'a tag on a file' v4
git config --unset kassets.privateWords
text 'a clean text';                     expect refused  'no word list outside CI' "$tmp/text"
exit $failed
