#!/bin/sh
# Installs the latest stable version of Kassets into ~/.local/bin, or updates what is there in the channel
# it follows. No account is needed.
#   curl -fsSL https://raw.githubusercontent.com/Krinest/kassets/main/tools/install.sh | sh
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

# Puts a file of GitHub in $tmp, or says why not. No token is sent, even when there is one: the
# result is the same for everybody. The same options and messages as `ka update`.
fetch() { # <url> <name> <most bytes> <what fails>
  : >"$tmp/headers"
  code=0
  # Under 1 kB/s for 30 seconds, it stops.
  said=$(curl --silent --show-error --fail --location --proto =https --proto-redir =https \
    --max-redirs 5 --connect-timeout 15 --speed-limit 1000 --speed-time 30 --max-filesize "$3" \
    --dump-header "$tmp/headers" --output "$tmp/$2" "$1" 2>&1) || code=$?
  [ "$code" -ne 0 ] || return 0
  # What GitHub says to wait, when it was asked too much: the rule of `minutes_to_wait` in
  # crates/kassets/src/update.rs, on the last answer.
  minutes=$(awk -v now="$(date +%s)" '
    { sub(/\r$/, ""); name = tolower($1) }
    /^HTTP\// { status = $2; after = left = reset = "" }
    name == "retry-after:" { after = $2 }
    name == "x-ratelimit-remaining:" { left = $2 }
    name == "x-ratelimit-reset:" { reset = $2 }
    END {
      if (status != 403 && status != 429) exit
      if (after ~ /^[0-9]+$/) seconds = after + 0
      else if (left == "0" && reset ~ /^[0-9]+$/) { seconds = reset - now; if (seconds > 3600) seconds = 3600 }
      else if (status == 429) seconds = 60
      else exit
      minutes = int((seconds + 59) / 60)
      if (minutes <= 1) print "1 minute"; else print minutes " minutes"
    }' "$tmp/headers")
  [ -z "$minutes" ] ||
    fail "$4: GitHub was asked too many questions from this address, try again in $minutes"
  case $code in
    5 | 6 | 7 | 28 | 35 | 52 | 56) fail "$4: GitHub cannot be reached ($said)" ;;
    *) fail "$4: $said" ;;
  esac
}

# The tags of the releases, a hundred to a question. Drafts are not given without an account.
tags() {
  page=1
  while [ "$page" -le 10 ]; do
    fetch "https://api.github.com/repos/$repo/releases?per_page=100&page=$page" list 16777216 \
      "the releases cannot be read"
    # In the text of a release, a quote is written \": this only finds the names of the fields.
    grep -o '"tag_name": *"[^"]*"' "$tmp/list" | cut -d'"' -f4 >"$tmp/page"
    cat "$tmp/page" >>"$tmp/tags"
    [ "$(wc -l <"$tmp/page")" -ge 100 ] || break
    page=$((page + 1))
  done
}

# The channel an installation follows, as `ka update`: the one that was chosen last, or else the one of the
# version that is there. The first installation is stable.
followed() {
  settings=${XDG_CONFIG_HOME:-$HOME/.config}/kassets/settings.toml
  kept=$(sed -n 's/^channel *= *"\(stable\|beta\|next\)".*/\1/p' "$settings" 2>/dev/null || true)
  [ -z "$kept" ] || { echo "$kept"; return; }
  case $("$bin/ka" --version 2>/dev/null || true) in
    "kassets "*-beta.*) echo beta ;;
    "kassets "*-next.*) echo next ;;
    *) echo stable ;;
  esac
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
  command -v curl >/dev/null || fail "curl is needed: install it, then try again"
  case ${1:-} in
    *[!0-9a-z.-]*) fail "$1 is not a version, such as 0.1.0 or 0.1.0-beta.7" ;;
  esac

  # Beside the target: what replaces the binary is a rename, even while it runs.
  mkdir -p "$bin"
  tmp=$(mktemp -d "$bin/.kassets.XXXXXX")
  trap 'rm -rf "$tmp"' EXIT

  if [ $# -gt 0 ]; then
    tag=v${1#v}
  else
    tags
    from_channel=${channel:-$(followed)}
    tag=$(choose "$from_channel" <"$tmp/tags")
    [ -n "$tag" ] || fail "no version in the $from_channel channel yet: nothing is installed"
  fi

  archive=kassets-${tag#v}-x86_64-linux.tar.gz
  from=https://github.com/$repo/releases/download/$tag
  fetch "$from/$archive.sha256" "$archive.sha256" 4096 "$tag cannot be downloaded"
  fetch "$from/$archive" "$archive" 268435456 "$tag cannot be downloaded"
  (cd "$tmp" && sha256sum -c --quiet -- "$archive.sha256") || fail "the archive is damaged: nothing is installed"
  tar -xzf "$tmp/$archive" -C "$tmp" kassets ka
  "$tmp/kassets" --version >/dev/null || fail "$tag does not start here: nothing is installed"
  mv -f "$tmp/kassets" "$tmp/ka" "$bin/"

  "$bin/ka" --version
  # The command keeps the choice: the file of settings has one writer.
  if [ -n "$channel" ] && ! "$bin/ka" update --channel "$channel" >/dev/null; then
    echo "the channel is not kept: run ka update --channel $channel" >&2
  fi
  # The program writes its own entry in the menu. A version from before it refuses the option, as a
  # wrong command: it has none.
  said=$("$bin/ka" update --desktop-entry 2>&1 >/dev/null) || [ $? -eq 2 ] ||
    echo "Kassets is not written in the menu of the desktop: $said" >&2
  case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "$bin is not in PATH: add it to run ka" ;;
  esac
}

main "$@"
