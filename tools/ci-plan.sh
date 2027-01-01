#!/usr/bin/env bash
# Says what a run of .github/workflows/ci.yml runs, as lines name=value for $GITHUB_OUTPUT, and why
# on the error output.
#   tools/ci-plan.sh push                                           on main and next/X.Y: everything
#   tools/ci-plan.sh pull_request <base> <head> <its description>   what its changes can break
#   tools/ci-plan.sh shares <window|scenes>                         the shares of a whole run
# A push is judged whole: the run of a merge may have been replaced by that of the next one, so no
# commit before it is known to be tested. A pull request runs the build with clippy, the tests of the
# window that its files and its line `Tests:` choose (tools/changed-tests.py), and one scene; the core
# and the scripts when they or what they depend on changed. Only what is known to be harmless is left
# out: a path that no line below names runs all that a pull request can.
set -euo pipefail

refuse() { echo "::error::ci-plan: $*" >&2; exit 1; }
shares() { # <count>
  seq "$1" | sed "s/\$/-of-$1/"
}
json() { jq -cnR '[inputs]'; }

case "${1:-}" in
  shares)
    case "${2:-}" in
      window) shares 9 ;;
      scenes) shares 7 ;;
      *) refuse "no shares of \"${2:-}\"" ;;
    esac
    exit ;;
  push)
    echo "a push to a base branch runs everything" >&2
    echo core=true
    echo script=true
    echo adapters=true
    echo pictures=true
    echo "window=$("$0" shares window | json)"
    echo "scenes=$("$0" shares scenes | json)"
    echo tests=
    exit ;;
  pull_request) base=$2 head=$3 description=$4 ;;
  *) echo "usage: ci-plan.sh push | pull_request <base> <head> <description> | shares <window|scenes>" >&2; exit 2 ;;
esac

core=false script=false adapters=false tests=()
everything() { core=true script=true adapters=true; }
# A name of a file reaches a command line: only one that cannot be taken for an option.
file='^[A-Za-z0-9_][A-Za-z0-9_./~-]*$'
while IFS= read -r path; do
  case "$path" in
    '') continue ;;
    crates/kassets-core/*|tools/gltf-validator.sh) core=true script=true ;;
    # The tests of the scripts read their page and run its scripts.
    crates/kassets-script/*|tools/luau-lsp.sh|docs/scripts/*|docs/scripts.md) script=true ;;
    # The window and the renderer: the build and the tests of the window, which every pull request has.
    crates/*) ;;
    adapters/*) adapters=true ;;
    docs/*|*.md|LICENSE) ;;
    *) echo "$path: all that a pull request can run" >&2; everything ;;
  esac
  if [[ $path =~ $file && $path == *[./]* ]]; then tests+=("$path"); else echo "$path: a name that no test is chosen by" >&2; fi
done < <(git -c core.quotePath=false diff --name-only --no-renames "$base" "$head")

# The line `Tests: <name> …` of the description: names of tests or of their modules, as
# window::tests::glide, quoted or not. Anything else is refused rather than passed on.
name='^[A-Za-z_][A-Za-z0-9_]*(::[A-Za-z_][A-Za-z0-9_]*)*$'
while read -ra words; do
  for word in "${words[@]}"; do
    [[ $word =~ $name ]] || refuse "\"$word\" of the line Tests: is not the name of a test or of a module"
    tests+=("$word")
  done
done < <(tr -d '\r' <"$description" | sed -n 's/^[[:space:]]*Tests:\(.*\)$/\1/p' | tr '`,' '  ')

echo "core=$core"
echo "script=$script"
echo "adapters=$adapters"
echo pictures=false
echo 'window=["changed"]'
echo 'scenes=["smoke"]'
echo "tests=${tests[*]}"
