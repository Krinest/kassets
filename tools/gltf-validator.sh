#!/usr/bin/env bash
# Puts the validator of Khronos in target/, for the tests of the GLB that is written, and says where
# to the steps that follow. Run by CI only.
set -euo pipefail

version=2.0.0-dev.3.10
sha256=168eba887964125abe17ae97899b38d0b3cfd73c266c78424c194929ddcbc522
folder=$PWD/target/gltf-validator
archive=gltf_validator-$version-linux64.tar.xz

mkdir -p "$folder"
curl --fail --silent --show-error --location --retry 3 -o "$folder/$archive" \
  "https://github.com/KhronosGroup/glTF-Validator/releases/download/$version/$archive"
echo "$sha256  $folder/$archive" | sha256sum -c --quiet -
tar -C "$folder" -xJf "$folder/$archive" gltf_validator
echo "KASSETS_GLTF_VALIDATOR=$folder/gltf_validator" >>"${GITHUB_ENV:?this script is run by CI}"
