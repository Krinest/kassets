#!/usr/bin/env bash
# The scenarios of tools/ci-scope.sh, in a throwaway repository.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
cd "$tmp"
git init -q -b main
git config user.name Someone
git config user.email someone@users.noreply.github.com
mkdir -p crates/kassets-core/src
seq 20 >crates/kassets-core/src/moved.rs
git add -A; git commit -q -m start
start=$(git rev-parse HEAD)

failed=0
expect() { # <none|adapters|all> <scenario> [base]
  local got
  got=$("$here/ci-scope.sh" "${3:-$start}" HEAD)
  if [ "$got" = "$1" ]; then echo "ok   $2"; else echo "FAIL $2: $got"; failed=1; fi
}
change() { # <path>...
  git reset -q --hard "$start"
  for path in "$@"; do mkdir -p "$(dirname "$path")"; echo x >"$path"; done
  git add -A; git commit -q -m change
}

expect none 'no change'
change docs/design.md README.md LICENSE;           expect none 'only documents'
change crates/kassets-core/src/lib.rs;             expect all  'a file of the core'
change docs/design.md crates/kassets-core/a.rs;    expect all  'the core and a document'
change crates/kassets-core/README.md;              expect all  'a document inside a crate, which a test may read'
change docs/scripts/chair.kasset;                  expect all  'a script of the documents, which the tests run'
change skills/kassets/SKILL.md;                     expect all  'the skill, which the tests run'
change adapters/unity/package.json;                expect adapters 'a file of an adapter'
change adapters/unity/README.md docs/unity.md;     expect adapters 'an adapter and a document'
change 'adapters/unity/Tests/Editor/Data~/made/build/index.json'; expect all 'the build that a test of the crates makes again'
change 'adapters/unity/Tests/Editor/Data~/broken/build/index.json'; expect all 'the build that a test of the crates makes again'
change 'adapters/unity/Tests/Editor/Data~/tied/build/index.json'; expect all 'the build that a test of the crates makes again'
change adapters/unity/a.cs crates/kassets/a.rs;    expect all  'an adapter and a crate'
change adapters/unity/a.cs something/new.txt;      expect all  'an adapter and a path nobody thought of'
change docs/scripts.md;                            expect none 'the document of the scripts'
change Cargo.lock;                                 expect all  'the lock file'
change rust-toolchain.toml;                        expect all  'the toolchain'
change .github/workflows/ci.yml;                   expect all  'the workflow'
change something/new.txt;                          expect all  'a path nobody thought of'
change 'crates/kassets/é.rs';                      expect all  'a name outside ASCII'
expect all 'an unknown base' 0000000000000000000000000000000000000000
git reset -q --hard "$start"; mkdir -p crates/kassets
git mv crates/kassets-core/src/moved.rs docs.md; git commit -q -m move
expect all 'a file that leaves the core'
exit $failed
