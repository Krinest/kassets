#!/usr/bin/env bash
# Reads files made up from those of the tests, to find one that crashes. Run by the `try` workflow,
# on CI only.
#   tools/fuzz.sh <changes|fbx|glb|gltf|kept|pieces|references|script|all> <minutes for each>
# The C library of FBX and Luau are watched like the Rust code: a read or a write out of bounds stops
# them.
set -euo pipefail

nightly=nightly-2026-12-15
formats=$1 minutes=$2
case "$formats" in
  all) formats="changes fbx glb gltf kept pieces references script" ;;
  changes|fbx|glb|gltf|kept|pieces|references|script) ;;
  *) echo "fuzz: \"$formats\" is not a format" >&2; exit 2 ;;
esac
[[ $minutes =~ ^[1-9][0-9]?$ ]] || { echo "fuzz: \"$minutes\" is not a number of minutes" >&2; exit 2; }

seeds=$PWD/target/seeds
mkdir -p "$seeds"/{changes,fbx,glb,gltf,kept,pieces,references,script}
KASSETS_SEEDS=$seeds cargo test --locked --quiet -p kassets-core -p kassets-script
cp crates/kassets-core/tests/files/blender.fbx assets/demo/chair_simple.fbx "$seeds/fbx/"
cp assets/demo/chair_simple.glb "$seeds/glb/"
for kind in changes fbx glb gltf kept pieces references script; do echo "seeds of $kind: $(find "$seeds/$kind" -type f | wc -l)"; done

rustup toolchain install "$nightly" --profile minimal
cargo install --locked --quiet cargo-fuzz --version 0.13.2
export CC_x86_64_unknown_linux_gnu=clang CXX_x86_64_unknown_linux_gnu=clang++
export CFLAGS_x86_64_unknown_linux_gnu="-DUFBX_ENABLE_ERROR_STACK -fsanitize=address,fuzzer-no-link -fno-omit-frame-pointer"
export CXXFLAGS_x86_64_unknown_linux_gnu="-fsanitize=address,fuzzer-no-link -fno-omit-frame-pointer"

cd crates/kassets-core
found=0
for format in $formats; do
  echo "::group::$format"
  # Goes on after a failure, to tell all of them at once.
  cargo "+$nightly" fuzz run "$format" "$seeds/$format" -- \
    -fork="$(nproc)" -ignore_crashes=1 -ignore_timeouts=1 -ignore_ooms=1 \
    -max_total_time=$((minutes * 60)) -max_len=160000 -timeout=40 -rss_limit_mb=3000 \
    2>&1 | grep -v '^INFO: Loaded\|^INFO: Seed'
  echo "::endgroup::"
  mapfile -t failures < <(find "fuzz/artifacts/$format" -type f ! -name 'slow-unit-*' -printf '%s %p\n' | sort -n)
  echo "$format: ${#failures[@]} failing files"
  [ "${#failures[@]}" -gt 0 ] || continue
  found=1
  # The smallest ones: the others are often the same failure.
  for failure in "${failures[@]:0:6}"; do
    file=${failure#* }
    echo "::group::$failure"
    timeout 120 cargo "+$nightly" fuzz run "$format" "$file" -- -timeout=40 -rss_limit_mb=3000 2>&1 | tail -n 70 || true
    if [ "${failure%% *}" -le 20000 ]; then
      echo "To get it back: base64 -d | gunzip"
      gzip -9 -c "$file" | base64
    fi
    echo "::endgroup::"
  done
done
exit "$found"
