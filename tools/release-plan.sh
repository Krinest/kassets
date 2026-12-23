#!/usr/bin/env bash
# Says whether the beta that was accepted can be published as stable, and as what
# (docs/releases.md). Run on main, with all its history and tags, and `gh` able to read.
#   tools/release-plan.sh <beta> <version typed to confirm> <notes file>
# Prints `version=` and `commit=` and writes the notes, or fails saying why.
set -euo pipefail
beta=$1 typed=$2 notes=$3
repo=${GH_REPO:-${GITHUB_REPOSITORY:?}}

refuse() { echo "release-plan: $1" >&2; exit 1; }

n='(0|[1-9][0-9]*)'
[[ $beta =~ ^$n\.$n\.$n-beta\.[1-9][0-9]*$ ]] || refuse "$beta is not a beta, such as 0.1.0-beta.40"
version=${beta%-beta.*}

# What was tried is a published beta: its tag says the commit.
unpublished="the beta $beta was never published, or is no longer kept"
commit=$(git rev-parse --verify --quiet "refs/tags/v$beta^{commit}") || refuse "$unpublished"
[ "$(gh release view "v$beta" --json isDraft --jq .isDraft)" = false ] || refuse "$unpublished"
git merge-base --is-ancestor "$commit" refs/remotes/origin/main || refuse "$commit is not on main"

! git rev-parse --verify --quiet "refs/tags/v$version" >/dev/null || refuse "$version is already released"
last=$(git tag --list 'v*' | grep -E "^v$n\.$n\.$n\$" | sort -V | tail -n 1 || true)
if [ -n "$last" ] && [ "$(printf '%s\n%s\n' "$version" "${last#v}" | sort -V | tail -n 1)" != "$version" ]; then
  refuse "$version is not above the last stable $last"
fi

# The `verify` of `ci` on this very commit: every one of them, and at least one.
checks=$(gh api "repos/$repo/commits/$commit/check-runs?check_name=verify&filter=latest&per_page=100" \
  --jq '.check_runs[] | select(.app.slug == "github-actions") | .conclusion')
[ -n "$checks" ] && ! grep -qvx success <<<"$checks" || refuse "verify is not green on $commit"

[ "$typed" = "$version" ] || refuse "this releases $version: type it to confirm"

# For whoever uses it: what is new, fixed and faster since the last stable version. `ka update`
# lists the lines that start with `- `.
range=$commit
[ -z "$last" ] || range="refs/tags/$last..$commit"
subjects=$(git log --first-parent --format=%s "$range")
section() { # <title> <type>
  local lines
  lines=$(sed -nE "s/^$2(\([a-z0-9-]+\))?!?: /- /p" <<<"$subjects")
  [ -z "$lines" ] || printf '## %s\n%s\n\n' "$1" "$lines"
}
text=$(section New feat; section Fixed fix; section Faster perf)
echo "${text:-Nothing new to use since the last version.}" >"$notes"

echo "version=$version"
echo "commit=$commit"
