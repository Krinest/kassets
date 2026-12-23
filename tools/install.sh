#!/bin/sh
# Installs the latest beta of Kassets into ~/.local/bin, or updates it. The repository is private:
# `gh` has to be signed in with an account that can read it.
#   gh api repos/Krinest/kassets/contents/tools/install.sh -H 'Accept: application/vnd.github.raw' | sh
#   … | sh -s -- 0.1.0-beta.11      that version, to go back to it
# Everything is in `main`, called on the last line: a download cut short runs nothing.
set -eu

fail() {
  echo "install.sh: $*" >&2
  exit 1
}

main() {
  repo=Krinest/kassets
  bin=$HOME/.local/bin
  [ "$(uname -sm)" = "Linux x86_64" ] || fail "only Linux x86_64 is published"
  command -v gh >/dev/null || fail "gh is needed: https://cli.github.com"

  if [ $# -gt 0 ]; then
    tag=v${1#v}
  else
    tag=$(gh release list -R "$repo" --limit 100 --json tagName \
      --jq '[.[].tagName | select(contains("-beta."))][0] // ""') || fail "the releases cannot be read: is gh signed in?"
    [ -n "$tag" ] || fail "no beta is published"
  fi

  # Beside the target: what replaces the binary is a rename, even while it runs.
  mkdir -p "$bin"
  tmp=$(mktemp -d "$bin/.kassets.XXXXXX")
  trap 'rm -rf "$tmp"' EXIT
  gh release download "$tag" -R "$repo" -D "$tmp" -p '*.tar.gz' -p '*.sha256' || fail "$tag cannot be downloaded"
  (cd "$tmp" && sha256sum -c --quiet -- *.sha256) || fail "the archive is damaged: nothing is installed"
  tar -xzf "$tmp"/*.tar.gz -C "$tmp" kassets ka
  "$tmp/kassets" --version >/dev/null || fail "$tag does not start here: nothing is installed"
  mv -f "$tmp/kassets" "$tmp/ka" "$bin/"

  "$bin/ka" --version
  case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "$bin is not in PATH: add it to run ka" ;;
  esac
}

main "$@"
