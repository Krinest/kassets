#!/usr/bin/env bash
# The scenarios of tools/ci-plan.sh, in a throwaway repository, and the jobs of
# .github/workflows/ci.yml that its answers start.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
workflow=$here/../.github/workflows/ci.yml
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
mkdir "$tmp/repository"; cd "$tmp/repository"
git init -q -b main
git config user.name Someone
git config user.email someone@users.noreply.github.com
mkdir -p crates/kassets-core/src
seq 20 >crates/kassets-core/src/moved.rs
git add -A; git commit -q -m start
start=$(git rev-parse HEAD)
: >"$tmp/description"

failed=0
plan() { # <the lines of the plan that are asked>...: nothing when it is refused
  "$here/ci-plan.sh" pull_request "$start" HEAD "$tmp/description" 2>/dev/null >"$tmp/plan" || return 0
  grep -xE "($(IFS='|'; echo "$*"))=.*" "$tmp/plan" | paste -sd ' '
}
expect() { # <the lines of the plan> <scenario> <names of the lines>...
  local want=$1 scenario=$2 got
  shift 2
  got=$(plan "$@")
  if [ "$got" = "$want" ]; then echo "ok   $scenario"; else echo "FAIL $scenario: $got"; failed=1; fi
}
change() { # <path>...
  git reset -q --hard "$start"
  for path in "$@"; do mkdir -p "$(dirname -- "$path")"; echo x >"$path"; done
  git add -A; git commit -q -m change
}
jobs() { # <core|script|pictures>: true when it runs
  plan core script pictures | tr ' ' '\n' | grep -c '=true' || true
}

expect 'core=false script=false adapters=false' 'no change' core script adapters
change docs/design.md README.md LICENSE;           expect 'core=false script=false adapters=false' 'only documents' core script adapters
change crates/kassets-core/src/lib.rs;             expect 'core=true script=true' 'the core, which the scripts depend on' core script
change crates/kassets-script/src/lib.rs;           expect 'core=false script=true' 'the scripts' core script
change crates/kassets/src/main.rs;                 expect 'core=false script=false' 'the window, which every pull request builds' core script
change crates/kassets-render/src/lib.rs;           expect 'core=false script=false' 'the renderer' core script
change docs/scripts.md;                            expect 'core=false script=true' 'the page of the scripts, which their tests read' core script
change docs/scripts/chair.kasset;                  expect 'core=false script=true' 'a script of the documents' core script
change adapters/unity/package.json;                expect 'core=false script=false adapters=true' 'an adapter' core script adapters
change Cargo.lock;                                 expect 'core=true script=true adapters=true' 'the lock file' core script adapters
change .github/workflows/ci.yml;                   expect 'core=true script=true adapters=true' 'the workflow' core script adapters
change something/new.txt;                          expect 'core=true script=true adapters=true' 'a path nobody thought of' core script adapters

# a_pull_request_runs_the_tests_of_the_files_that_it_changes
change crates/kassets/src/window/glide.rs docs/design.md
expect 'tests=crates/kassets/src/window/glide.rs docs/design.md' a_pull_request_runs_the_tests_of_the_files_that_it_changes tests
change LICENSE '-x.rs' 'a b.rs'
expect 'tests=' 'a name that could be taken for an option, or two, is not passed on' tests
# a_line_of_tests_in_the_description_adds_them
git reset -q --hard "$start"
printf 'What\r\n\r\nTests: `glide` window::tests::layers, by_hand\r\n' >"$tmp/description"
expect 'tests=glide window::tests::layers by_hand' a_line_of_tests_in_the_description_adds_them tests
for word in --include-ignored '$(true)' 'a;b' '../x'; do
  echo "Tests: glide $word" >"$tmp/description"
  expect '' "\"$word\" in the line Tests: is refused" tests
done
: >"$tmp/description"

# the_rules_over_the_whole_repository_run_on_every_pull_request: the tests of the window, whose share
# has them, whatever changes.
change docs/design.md
expect 'window=["changed"] scenes=["smoke"]' the_rules_over_the_whole_repository_run_on_every_pull_request window scenes
every_run_builds() {
  local job
  for job in build window scenes; do
    sed -n "/^  $job:\$/,/^    steps:\$/p" "$workflow" | grep -q '^    if:' && { echo "$job has a condition"; return 1; }
  done
  return 0
}
if every_run_builds; then echo 'ok   the build and the window run on every pull request'; else echo 'FAIL the build and the window run on every pull request'; failed=1; fi

# a_pull_request_takes_seven_jobs_at_most: verify included. quick, build and verify always run, and
# beta never for a pull request.
job_names() { sed -n '/^jobs:$/,$ s/^  \([a-z_-]*\):$/\1/p' "$workflow" | sort | paste -sd ' '; }
seven() {
  local path count
  [ "$(job_names)" = 'beta build core pictures quick scenes script verify window' ] || { echo "the jobs are $(job_names)"; return 1; }
  grep -qxF "    if: \${{ !cancelled() && needs.verify.result == 'success' && needs.verify.outputs.tip == 'true' }}" "$workflow" || return 1
  # The jobs that a pull request may not need run on the word of the plan, and those in shares on its list.
  for job in core script pictures; do
    sed -n "/^  $job:\$/,/^    steps:\$/p" "$workflow" | grep -qE "^    if: .*needs\.quick\.outputs\.$job == 'true'" \
      || { echo "$job does not wait for the word of the plan"; return 1; }
  done
  for path in docs/design.md crates/kassets/src/main.rs crates/kassets-core/src/lib.rs something/new.txt; do
    change "$path"
    count=$((3 + $(jobs) + $(plan window scenes | grep -o '"[^"]*"' | wc -l)))
    [ "$count" -le 7 ] || { echo "$path: $count jobs"; return 1; }
  done
}
if seven; then echo 'ok   a_pull_request_takes_seven_jobs_at_most'; else echo 'FAIL a_pull_request_takes_seven_jobs_at_most'; failed=1; fi

# a_merge_runs_everything_once: every job and every share after a merge, whatever changed, and a run
# that is never cut; a pull request has none of the shares.
merge() { "$here/ci-plan.sh" push 2>/dev/null | paste -sd ' '; }
whole="core=true script=true adapters=true pictures=true window=$("$here/ci-plan.sh" shares window | jq -cnR '[inputs]') scenes=$("$here/ci-plan.sh" shares scenes | jq -cnR '[inputs]') tests="
once() {
  [ "$(merge)" = "$whole" ] || { merge; return 1; }
  [ "$("$here/ci-plan.sh" shares window | wc -l)" -gt 1 ] && [ "$("$here/ci-plan.sh" shares scenes | wc -l)" -gt 1 ] || return 1
  grep -qxF "  cancel-in-progress: \${{ github.event_name == 'pull_request' }}" "$workflow" || { echo 'a run of a merge may be cut'; return 1; }
  grep -qxF '  group: ci-${{ github.ref }}' "$workflow" || { echo 'the runs of a branch are not one after the other'; return 1; }
}
if once; then echo 'ok   a_merge_runs_everything_once'; else echo 'FAIL a_merge_runs_everything_once'; failed=1; fi
exit $failed
