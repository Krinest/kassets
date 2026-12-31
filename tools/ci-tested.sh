#!/usr/bin/env bash
# Says whether a commit pushed to a base branch has to be tested again: none, adapters or all.
#   tools/ci-tested.sh <none|adapters|all> <before> <head>
# The first word is what tools/ci-scope.sh found between the two commits. The answer goes to the
# standard output, its reason to the error output. Whatever is not known for sure is tested.
# In the environment: GH_TOKEN, GITHUB_REPOSITORY, GITHUB_REF, GITHUB_RUN_ATTEMPT.
set -euo pipefail
scope=$1 before=$2 head=$(git rev-parse "$3^{commit}")
repository=repos/$GITHUB_REPOSITORY
answer() { echo "$2" >&2; echo "$1"; exit; }

if [ "$scope" = none ] || [ "$scope" = adapters ]; then
  # Nothing of the crates to build here, but the beta of this commit also holds what was before it.
  verified=$(gh api "$repository/commits/$before/check-runs?check_name=verify" --jq '
    [.check_runs[] | select(.app.slug == "github-actions")] | max_by(.id) | .conclusion') || verified=
  [ "$verified" = success ] || answer all "the commit before is not known to be green"
  [ "$scope" = adapters ] || answer none "nothing to build"
  # Their job is short: it runs again rather than trust a status.
  answer adapters "only the adapters changed"
fi

# Someone wants it tested again.
[ "$GITHUB_RUN_ATTEMPT" = 1 ] || answer all "this run was started again"
if [ "$GITHUB_REF" = refs/heads/main ]; then
  # Only a full run on main keeps what was built for the others.
  git diff --quiet "$before" "$head" -- Cargo.lock Cargo.toml 'crates/*/Cargo.toml' .cargo rust-toolchain.toml \
    || answer all "the dependencies changed: they are built and kept"
  kept=$(gh api "$repository/actions/caches?ref=refs/heads/main&key=v0-rust-window" --jq .total_count) || kept=0
  [ "$kept" -gt 0 ] || answer all "nothing that was built is kept"
fi

tree=$(git rev-parse "$head^{tree}")
heads=$(gh api "$repository/commits/$head/pulls" --jq '.[].head.sha') \
  || answer all "::warning::the pull request cannot be read"
for pull in $heads; do
  # The last word of `verify` on the last commit of the pull request.
  tested=$(gh api "$repository/commits/$pull/statuses" --jq '
    [.[] | select(.context == "tested files" and .creator.login == "github-actions[bot]")]
    | max_by(.id) | select(.state == "success") | .description') \
    || answer all "::warning::the status of the pull request cannot be read"
  [ "$tested" != "$tree" ] || answer none "these very files were tested in the pull request"
done
answer all "these files were not tested together"
