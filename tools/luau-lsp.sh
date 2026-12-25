#!/usr/bin/env bash
# Puts the checker of types of luau-lsp in target/, for the test of the types of the scripts, and
# says where to the steps that follow. Run by CI only.
# The `luau-analyze` of Luau 0.748, the one that Kassets is built with, cannot be given a file of
# definitions: this one can, as the editors do. It holds Luau 0.750.
set -euo pipefail

version=1.71.0
sha256=8da6ed202c577bca5907ba40d43eb8f50c8807f427a866622c8831fdc11418c2
folder=$PWD/target/luau-lsp
archive=luau-lsp-linux-x86_64.zip

mkdir -p "$folder"
curl --fail --silent --show-error --location --retry 3 -o "$folder/$archive" \
  "https://github.com/JohnnyMorganz/luau-lsp/releases/download/$version/$archive"
echo "$sha256  $folder/$archive" | sha256sum -c --quiet -
unzip -q -o -d "$folder" "$folder/$archive" luau-lsp
echo "KASSETS_LUAU_LSP=$folder/luau-lsp" >>"${GITHUB_ENV:?this script is run by CI}"
