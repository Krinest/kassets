#!/usr/bin/env bash
# The scenarios of tools/version.sh, in a throwaway repository.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
cd "$tmp"
git init -q -b main
git config user.name Someone
git config user.email someone@users.noreply.github.com

failed=0
expect() { # <output, or exit:N> <scenario> [arguments of version.sh]
  local want=$1 name=$2 got status=0; shift 2
  got=$("$here/version.sh" "${@:-beta}" 2>/dev/null) || status=$?
  [ "$status" -eq 0 ] || got="exit:$status"
  if [ "$got" = "$want" ]; then echo "ok   $name"; else echo "FAIL $name: $got"; failed=1; fi
}
commit() { local args=() m; for m in "$@"; do args+=(-m "$m"); done; git commit -q --allow-empty "${args[@]}"; }

commit 'fix(core): first'
expect 0.1.0-beta.1 'the first version without a stable tag'
commit 'feat(core): second'
expect 0.1.0-beta.2 'the number counts the commits of the branch'
git tag v0.1.0-beta.2; git tag v0.9; git tag v01.0.0; git tag nightly
expect 0.1.0-beta.2 'a tag of another form is not a stable one'
git tag v0.1.0
expect exit:3 'nothing since the stable tag'
commit 'fix(core): a fix'
expect 0.1.1-beta.1 'a fix after a stable'
commit 'docs(repo): a word'
expect 0.1.1-beta.2 'the number counts from the stable tag'
commit 'feat(cli): a feature'
expect 0.2.0-beta.3 'a feature after a stable'
commit 'feat(cli)!: a break'
expect 0.2.0-beta.4 'a break while the major is 0'

commit 'chore(repo): move' 'Release-As: 2.0.0'
expect 2.0.0-beta.5 'a Release-As moves the version'
commit 'chore(repo): move again' 'Release-As: 1.0.0'
expect 1.0.0-beta.6 'the most recent Release-As wins'
commit 'fix(core): later'
expect 1.0.0-beta.7 'a Release-As holds until it is released'
commit 'chore(repo): under' 'Release-As: 0.0.9'
expect exit:1 'a Release-As under the last stable is an error'
commit 'chore(repo): same' 'Release-As: 0.1.0'
expect exit:1 'a Release-As equal to the last stable is an error'
commit 'chore(repo): odd' 'Release-As: v3'
expect exit:1 'a Release-As that is not X.Y.Z is an error'
git tag v1.0.0
commit 'fix(core): after'
expect 1.0.1-beta.1 'a released Release-As is forgotten'
commit 'feat(core)!: a break'
expect 2.0.0-beta.2 'a break after 1.0'

git switch -q -c next/1.1
expect 1.1.0-next.14 'the next version is the one of its branch' next/1.1
git tag v1.0.5 HEAD
commit 'fix(core): on next'
expect 1.1.0-next.15 'a stable tag does not make the next number go back' next/1.1
expect exit:1 'a next branch that is already released' next/1.0
expect exit:2 'an unknown channel' alpha

git switch -q main
commit 'fix(core): meanwhile'
git merge -q --no-ff -m 'feat(repo): the 1.1' next/1.1
expect 1.1.0-beta.2 'the merge of a next branch gives its version'
exit $failed
