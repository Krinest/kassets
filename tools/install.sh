#!/bin/sh
# Installs the latest beta of Kassets into ~/.local/bin, or updates it. The repository is private:
# `gh` has to be signed in with an account that can read it.
#   gh api repos/Krinest/kassets/contents/tools/install.sh -H 'Accept: application/vnd.github.raw' | sh
#   … | sh -s -- --channel next     the latest of another channel (stable, beta, next), kept
#   … | sh -s -- 0.1.0-beta.11      that version, to go back to it
# Everything is in `main`, called on the last line: a download cut short runs nothing.
set -eu

fail() {
  echo "install.sh: $*" >&2
  exit 1
}

# The tag a channel gives, of the tags on its input, or nothing. The same rule as `ka update`
# (crates/kassets/src/update/version.rs); tools/channel-cases.txt is read by the tests of both.
choose() { # <channel>
  n='(0|[1-9][0-9]*)'
  { grep -E "^v$n\\.$n\\.$n(-(beta|next)\\.$n)?\$" || true; } |
    # major, minor, patch, then next below beta below the release, then N.
    awk '{
      split(substr($0, 2), part, /[.-]/)
      stage = part[4] == "" ? 2 : (part[4] == "beta" ? 1 : 0)
      print part[1], part[2], part[3], stage, part[5] + 0, $0
    }' |
    sort -k1,1n -k2,2n -k3,3n -k4,4n -k5,5n |
    awk -v channel="$1" '
      $4 == 0 { prepared = 1 }
      channel == "next" || (channel == "beta" && $4 > 0) || (channel == "stable" && $4 == 2) { last = $6 }
      END { if (last != "" && (channel != "next" || prepared)) print last }
    '
}

main() {
  repo=Krinest/kassets
  bin=$HOME/.local/bin
  channel=
  if [ "${1:-}" = --channel ]; then
    [ $# -eq 2 ] || fail "usage: install.sh [--channel stable|beta|next | <version>]"
    case $2 in
      stable | beta | next) channel=$2 ;;
      *) fail "a channel is stable, beta or next" ;;
    esac
    shift 2
  fi
  [ $# -le 1 ] || fail "usage: install.sh [--channel stable|beta|next | <version>]"
  [ "$(uname -sm)" = "Linux x86_64" ] || fail "only Linux x86_64 is published"
  command -v gh >/dev/null || fail "gh is needed: https://cli.github.com"

  if [ $# -gt 0 ]; then
    tag=v${1#v}
  else
    tags=$(gh api "repos/$repo/releases?per_page=100" --jq '.[] | select(.draft | not) | .tag_name') ||
      fail "the releases cannot be read: is gh signed in?"
    tag=$(printf '%s\n' "$tags" | choose "${channel:-beta}")
    [ -n "$tag" ] || fail "no version in the ${channel:-beta} channel yet: nothing is installed"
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
  # The command keeps the choice: the file of settings has one writer.
  if [ -n "$channel" ] && ! "$bin/ka" update --channel "$channel" >/dev/null; then
    echo "the channel is not kept: run ka update --channel $channel" >&2
  fi
  case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "$bin is not in PATH: add it to run ka" ;;
  esac
}

main "$@"
