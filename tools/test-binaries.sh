#!/usr/bin/env bash
# Tests built in one job of CI and run in others, which have no compiler.
#   tools/test-binaries.sh pack <what `cargo test --no-run --message-format json` said> <archive>
#   tools/test-binaries.sh run <what the tests are given>...
# The archive is unpacked at the root of the same checkout: the binaries hold the paths of the
# machine that built them, those of CARGO_BIN_EXE_* and CARGO_TARGET_TMPDIR among them.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
list=target/tests.list

case "${1:-}" in
  pack)
    messages=$2 archive=$3
    # Every executable is kept, the binary that the tests of the command line start too; those built
    # for tests are listed: a package folder, the file of the test, the binary.
    jq -r --arg root "$root/" '
      select(.reason == "compiler-artifact" and .executable != null)
      | (.manifest_path | ltrimstr($root) | rtrimstr("/Cargo.toml")) as $package
      | [(.profile.test | tostring), $package, (.target.src_path | ltrimstr($root + $package + "/")),
         (.executable | ltrimstr($root))] | @tsv' "$messages" | sort -u >"$root/target/executables"
    awk -F '\t' -v OFS='\t' '$1 == "true" { print $2, $3, $4 }' "$root/target/executables" >"$root/$list"
    [ -s "$root/$list" ] || { echo "::error::test-binaries: no test was built" >&2; exit 1; }
    cut -f4 "$root/target/executables" >"$root/target/files"
    echo "$list" >>"$root/target/files"
    tar -C "$root" --zstd -cf "$archive" -T "$root/target/files"
    echo "$(wc -l <"$root/$list") binaries of tests, $(du -ch $(sed "s|^|$root/|" "$root/target/files") | tail -1 | cut -f1) packed in $(du -h "$archive" | cut -f1)"
    ;;
  run)
    shift
    [ -s "$root/$list" ] || { echo "::error::test-binaries: $list is not there" >&2; exit 1; }
    mkdir -p "$root/target/tmp"
    status=0
    # As `cargo test` runs them: from the folder of their package, which some read files from, every
    # file of tests even when one fails. The list is read from its own descriptor: a test may read
    # what is given to it.
    while IFS=$'\t' read -r -u 3 package source binary; do
      echo "     Running $package/$source ($binary)" >&2
      (cd "$root/$package" && CARGO_MANIFEST_DIR=$PWD "$root/$binary" "$@") || {
        status=$?
        echo "::error::$package/$source failed" >&2
      }
    done 3<"$root/$list"
    exit "$status"
    ;;
  *) echo "usage: test-binaries.sh pack <messages> <archive> | run <arguments>..." >&2; exit 2 ;;
esac
