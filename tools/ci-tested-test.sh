#!/usr/bin/env bash
# The scenarios of tools/ci-tested.sh, in a throwaway repository and with a false `gh`.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
export GITHUB_REPOSITORY=someone/something GITHUB_REF GITHUB_RUN_ATTEMPT ANSWERS=$tmp/answers
mkdir "$tmp/bin" "$tmp/repository" "$ANSWERS"
# It answers with a file, filtered as the real one does. Without the file, it fails.
cat >"$tmp/bin/gh" <<'GH'
#!/usr/bin/env bash
case "$2" in
  */check-runs*) file=checks ;;
  */actions/caches*) file=caches ;;
  # GitHub would take a name for the one of the main branch.
  */commits/HEAD/*) exit 1 ;;
  */pulls) file=pulls ;;
  */commits/*/statuses) file=${2%/statuses}; file=status-${file##*/} ;;
esac
[ -e "$ANSWERS/$file" ] || { echo 'gh: HTTP 403' >&2; exit 1; }
[ "$3" = --jq ]
jq -r "$4 // empty" "$ANSWERS/$file"
GH
chmod +x "$tmp/bin/gh"
PATH=$tmp/bin:$PATH

cd "$tmp/repository"
git init -q -b main
git config user.name Someone
git config user.email someone@users.noreply.github.com
mkdir -p crates/one; echo a >Cargo.lock; echo a >crates/one/Cargo.toml; echo a >code
git add -A; git commit -q -m start
before=$(git rev-parse HEAD)
echo b >code; git commit -q -a -m change
head=$(git rev-parse HEAD) tree=$(git rev-parse 'HEAD^{tree}')

status() { # <id> <state> <tree> [creator]
  echo "{\"id\":$1,\"context\":\"tested files\",\"state\":\"$2\",\"description\":\"$3\",\"creator\":{\"login\":\"${4:-github-actions[bot]}\"}}"
}
check() { echo "{\"check_runs\":[{\"id\":1,\"conclusion\":$1,\"app\":{\"slug\":\"${2:-github-actions}\"}}]}"; }
usual() {
  GITHUB_REF=refs/heads/main GITHUB_RUN_ATTEMPT=1
  rm -f "$ANSWERS"/*
  check '"success"' >"$ANSWERS/checks"
  echo '{"total_count":1}' >"$ANSWERS/caches"
  echo '[{"head":{"sha":"one"}}]' >"$ANSWERS/pulls"
  echo "[$(status 1 success "$tree")]" >"$ANSWERS/status-one"
}
failed=0
expect() { # <none|adapters|all> <scenario> [scope] [head]
  local got
  got=$("$here/ci-tested.sh" "${3:-all}" "$before" "${4:-HEAD}" 2>"$tmp/why") || got="failed"
  if [ "$got" = "$1" ]; then echo "ok   $2"; else echo "FAIL $2: $got, $(cat "$tmp/why")"; failed=1; fi
}

usual;                                                          expect none 'the same files, green in the pull request'
usual; echo "[$(status 1 success "$before")]" >"$ANSWERS/status-one"; expect all 'other files'
usual; echo "[$(status 1 success "$tree" someone)]" >"$ANSWERS/status-one"; expect all 'said by someone else'
usual; echo "[$(status 2 failure "$tree"),$(status 1 success "$tree")]" >"$ANSWERS/status-one"
expect all 'green, then red'
usual; echo "[$(status 1 failure "$tree"),$(status 2 success "$tree")]" >"$ANSWERS/status-one"
expect none 'red, then green'
usual; echo '[]' >"$ANSWERS/status-one";                        expect all 'a pull request that did not test everything'
usual; echo '[]' >"$ANSWERS/pulls";                             expect all 'no pull request'
usual; echo '[{"head":{"sha":"two"}},{"head":{"sha":"one"}}]' >"$ANSWERS/pulls"; echo '[]' >"$ANSWERS/status-two"
expect none 'two pull requests, one of which has them'
usual; rm "$ANSWERS/pulls";                                     expect all 'the pull request cannot be read'
usual; rm "$ANSWERS/status-one";                                expect all 'its status cannot be read'
usual; GITHUB_RUN_ATTEMPT=2;                                    expect all 'a run started again'
usual; echo '{"total_count":0}' >"$ANSWERS/caches";             expect all 'nothing is kept on main'
usual; rm "$ANSWERS/caches";                                    expect all 'what is kept cannot be read'
usual; rm "$ANSWERS/caches"; GITHUB_REF=refs/heads/next/0.2;    expect none 'nothing is kept on next'

for file in Cargo.lock crates/one/Cargo.toml; do
  git reset -q --hard "$head"; echo b >"$file"; git commit -q -a -m dependencies
  changed=$(git rev-parse HEAD) files=$(git rev-parse 'HEAD^{tree}')
  usual; echo "[$(status 1 success "$files")]" >"$ANSWERS/status-one"
  expect all "$file changed on main" all "$changed"
  GITHUB_REF=refs/heads/next/0.2; expect none "$file changed on next" all "$changed"
done

usual;                                                          expect none 'a document after a green commit' none
usual; check '"failure"' >"$ANSWERS/checks";                    expect all 'a document after a red commit' none
usual; check null >"$ANSWERS/checks";                           expect all 'a document after a commit that is being tested' none
usual; check '"success"' other >"$ANSWERS/checks";              expect all 'a document after a commit that another tool finds green' none
usual; echo '{"check_runs":[]}' >"$ANSWERS/checks";             expect all 'a document after a commit that nothing tested' none
usual; rm "$ANSWERS/checks";                                    expect all 'a document after a commit that cannot be read' none
# The adapters alone build in a short job: tested again, unless what is before them is not known green.
usual;                                                          expect adapters 'an adapter after a green commit' adapters
usual; check '"failure"' >"$ANSWERS/checks";                    expect all 'an adapter after a red commit' adapters
usual; check null >"$ANSWERS/checks";                           expect all 'an adapter after a commit that is being tested' adapters
usual; rm "$ANSWERS/checks";                                    expect all 'an adapter after a commit that cannot be read' adapters
exit $failed
