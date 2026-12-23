#!/usr/bin/env bash
# The scenarios of tools/release-plan.sh, in a throwaway repository with a false `gh`.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
mkdir "$tmp/repo" "$tmp/bin" "$tmp/drafts" "$tmp/releases" "$tmp/verify"; cd "$tmp/repo"
git init -q -b main
git config user.name Someone
git config user.email someone@users.noreply.github.com

# A release is a file of $FAKE/releases that holds its isDraft, the checks of a commit a file of
# $FAKE/verify with one conclusion a line.
cat >"$tmp/bin/gh" <<'GH'
#!/usr/bin/env bash
case "$1 $2" in
  'release view') cat "$FAKE/releases/$3" 2>/dev/null || exit 1 ;;
  'api '*) sha=${2#*/commits/}; cat "$FAKE/verify/${sha%%/*}" 2>/dev/null || true ;;
  *) echo "unexpected: gh $*" >&2; exit 1 ;;
esac
GH
chmod +x "$tmp/bin/gh"

failed=0
check() { # <scenario> <got> <want>
  if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: $2"; cat "$tmp/log" 2>/dev/null; failed=1; fi
}
plan() { # <beta> <typed version>: what is released on one line, or `refused: <why>`
  local out
  : >"$tmp/notes"
  if out=$(PATH="$tmp/bin:$PATH" FAKE="$tmp" GH_REPO=some/repo \
      "$here/release-plan.sh" "$1" "$2" "$tmp/notes" 2>"$tmp/log")
  then paste -sd' ' <<<"$out"; else echo "refused: $(sed -n 's/^release-plan: //p' "$tmp/log")"; fi
}
commit() { git commit -q --allow-empty -m "$1"; git update-ref refs/remotes/origin/main main; }
beta() { # <version>: a published beta of HEAD, on a green commit
  git tag "v$1"
  echo false >"$tmp/releases/v$1"
  echo success >"$tmp/verify/$(git rev-parse HEAD)"
}
notes() { paste -sd'|' "$tmp/notes"; }

commit 'docs(repo): start'
commit 'feat(cli): one (#1)'
commit 'fix(core): two'
commit 'ci(repo): three'
commit 'perf(render): four'
commit 'refactor(core): five'
commit 'feat(core)!: six'
beta 0.1.0-beta.7
tried=$(git rev-parse HEAD)
commit 'feat(gui): not tried'

check 'the accepted beta is released from its commit' "$(plan 0.1.0-beta.7 0.1.0)" \
  "version=0.1.0 commit=$tried"
check 'the notes say what is new and fixed, for whoever uses it' "$(notes)" \
  '## New|- six|- one (#1)||## Fixed|- two||## Faster|- four'

# a_commit_that_is_not_green_is_not_released
for said in failure cancelled null $'success\nfailure'; do
  echo "$said" >"$tmp/verify/$tried"
  check "a_commit_that_is_not_green_is_not_released: ${said//$'\n'/, }" "$(plan 0.1.0-beta.7 0.1.0)" \
    "refused: verify is not green on $tried"
done
rm "$tmp/verify/$tried"
check 'a_commit_that_is_not_green_is_not_released: no verify' "$(plan 0.1.0-beta.7 0.1.0)" \
  "refused: verify is not green on $tried"
echo success >"$tmp/verify/$tried"

check 'a version that is not typed publishes nothing' "$(plan 0.1.0-beta.7 '')" \
  'refused: this releases 0.1.0: type it to confirm'
check 'another version typed publishes nothing' "$(plan 0.1.0-beta.7 0.2.0)" \
  'refused: this releases 0.1.0: type it to confirm'
for bad in 0.1.0 0.1.0-next.1 v0.1.0-beta.7 "$tried"; do
  check "only a beta is accepted: $bad" "$(plan "$bad" 0.1.0)" "refused: $bad is not a beta, such as 0.1.0-beta.40"
done
check 'a beta that was never published' "$(plan 0.1.0-beta.8 0.1.0)" \
  'refused: the beta 0.1.0-beta.8 was never published, or is no longer kept'
git tag v0.1.0-beta.8
check 'a tag without its release' "$(plan 0.1.0-beta.8 0.1.0)" \
  'refused: the beta 0.1.0-beta.8 was never published, or is no longer kept'
echo true >"$tmp/releases/v0.1.0-beta.8"
check 'a draft is not published' "$(plan 0.1.0-beta.8 0.1.0)" \
  'refused: the beta 0.1.0-beta.8 was never published, or is no longer kept'

git switch -q -c aside
git commit -q --allow-empty -m 'fix(core): aside'
beta 0.1.0-beta.9
check 'a commit that is not on main' "$(plan 0.1.0-beta.9 0.1.0)" \
  "refused: $(git rev-parse HEAD) is not on main"
git switch -q main

# a_version_is_released_once
git tag v0.1.0 "$tried"
check 'a_version_is_released_once' "$(plan 0.1.0-beta.7 0.1.0)" 'refused: 0.1.0 is already released'

# after_0_1_0_the_betas_count_towards_the_next_version
commit 'fix(cli): after'
after=$("$here/version.sh" beta)
check 'after_0_1_0_the_betas_count_towards_the_next_version' "$after" 0.2.0-beta.2
# The order is the one an installation follows.
# shellcheck disable=SC1090
choose=$(sed -n '/^choose() {/,/^}/p' "$here/install.sh")
check 'after_0_1_0_the_betas_count_towards_the_next_version: above it' \
  "$(printf 'v0.1.0\nv0.1.0-beta.7\nv%s\n' "$after" | sh -c "$choose"$'\nchoose beta')" "v$after"
beta "$after"
check 'the next release' "$(plan "$after" 0.2.0)" "version=0.2.0 commit=$(git rev-parse HEAD)"
check 'the notes count from the last stable version' "$(notes)" '## New|- not tried||## Fixed|- after'

git tag v0.3.0
check 'a version under the last stable one' "$(plan "$after" 0.2.0)" \
  'refused: 0.2.0 is not above the last stable v0.3.0'

commit 'docs(repo): only words'
beta 0.4.0-beta.1
git tag v0.3.1 HEAD
check 'a release with nothing to tell' "$(plan 0.4.0-beta.1 0.4.0 >/dev/null; notes)" \
  'Nothing new to use since the last version.'
exit $failed
