#!/usr/bin/env bash
# The scenarios of tools/beta-plan.sh, in a throwaway repository.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
mkdir "$tmp/repo"; cd "$tmp/repo"
git init -q -b main
git config user.name Someone
git config user.email someone@users.noreply.github.com

failed=0
check() { # <scenario> <got> <want>
  if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: $2"; failed=1; fi
}
plan() { # <branch>: what is published, on one line
  : >"$tmp/notes"
  "$here/beta-plan.sh" "$1" HEAD "$tmp/notes" 2>/dev/null | paste -sd' '
}
change() { # <subject> <path>...
  local subject=$1; shift
  for path in "$@"; do mkdir -p "$(dirname "$path")"; echo "$subject" >>"$path"; done
  git add -A; git commit -q -m "$subject"
}
notes() { paste -sd'|' "$tmp/notes"; }

change 'docs(repo): start' README.md
change 'feat(cli): one' crates/kassets/src/main.rs
check 'the first beta' "$(plan main)" 'publish=true channel=beta version=0.1.0-beta.2'
check 'the first notes' "$(notes)" '- feat(cli): one|- docs(repo): start'
git tag v0.1.0-beta.2
check 'a commit already published' "$(plan main)" 'publish=false'
check 'a commit older than a beta' "$("$here/beta-plan.sh" main HEAD^ "$tmp/notes" 2>/dev/null)" 'publish=false'
check 'a branch without channel' "$(plan feat/x)" 'publish=false'
check 'a next branch of another form' "$(plan next/soon)" 'publish=false'

change 'docs(repo): more' docs/design.md docs/mockups/a.html README.md
change 'ci(repo): workflow' .github/workflows/ci.yml .githooks/pre-push tools/a.sh .gitignore
change 'test(cli): more' crates/kassets/tests/cli.rs
change 'feat(unity): package' adapters/unity/Editor/a.cs
check 'documents, mockups, workflows, tests and adapters publish nothing' "$(plan main)" 'publish=false'
change 'fix(core): two' crates/kassets-core/src/lib.rs
check 'a change of the product publishes' "$(plan main)" 'publish=true channel=beta version=0.1.0-beta.7'
check 'the notes are the subjects since the previous beta' "$(notes)" \
  '- fix(core): two|- feat(unity): package|- test(cli): more|- ci(repo): workflow|- docs(repo): more'
change 'docs(repo): after' README.md
check 'a product change not yet published still publishes' "$(plan main)" 'publish=true channel=beta version=0.1.0-beta.8'
for path in Cargo.lock rust-toolchain.toml LICENSE something/new; do
  git tag -f v0.1.0-beta.8 >/dev/null
  change "build(repo): $path" "$path"
  check "$path is of the product" "$(plan main | cut -d' ' -f1)" 'publish=true'
done

git tag v0.1.0-beta.20; git tag v0.1.0
change 'docs(repo): after the stable' README.md
check 'documents after a stable tag' "$(plan main)" 'publish=false'

git switch -q -c next/0.2
change 'feat(gui): window' crates/kassets/src/window.rs
check 'the next channel' "$(plan next/0.2)" 'publish=true channel=next version=0.2.0-next.14'
git tag v0.2.0-next.14
change 'fix(gui): window' crates/kassets/src/window.rs
check 'the notes of next count from its previous beta' "$(plan next/0.2) $(notes)" \
  'publish=true channel=next version=0.2.0-next.15 - fix(gui): window'

git switch -q main
change 'chore(repo): bad' crates/a 
git commit -q --amend -m 'chore(repo): bad' -m 'Release-As: 0.0.1'
status=0; "$here/beta-plan.sh" main HEAD "$tmp/notes" >/dev/null 2>&1 || status=$?
check 'a version that cannot be computed fails' "$status" 1
exit $failed
