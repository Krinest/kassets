#!/usr/bin/env bash
# The publishing job of .github/workflows/release.yml runs only when a version is accepted, and
# nothing of the repository: its script is read from the workflow and run here against a false `gh`.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

awk '/^      - name: Publish$/ { found = 1 }
     found && /^        run: \|$/ { on = 1; next }
     on && /^          / { print substr($0, 11); next }
     on && /^$/ { print; next }
     { on = 0 }' "$here/../.github/workflows/release.yml" >"$tmp/publish.sh"
[ -s "$tmp/publish.sh" ] || { echo 'FAIL the script of the Publish step is not found'; exit 1; }

mkdir "$tmp/bin"
# What exists is in $tmp/commit, $tmp/tags and $tmp/draft; what is written goes to $tmp/done.
cat >"$tmp/bin/gh" <<'GH'
#!/usr/bin/env bash
case "$1 $2" in
  'api '*/commits/*) cat "$FAKE/commit" ;;
  'api '*) cat "$FAKE/tags" ;;
  'release view') [ -s "$FAKE/draft" ] && cat "$FAKE/draft" || exit 1 ;;
  *) echo "$*" >>"$FAKE/done" ;;
esac
GH
chmod +x "$tmp/bin/gh"

failed=0
check() { # <scenario> <got> <want>
  if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: $2"; cat "$tmp/log"; failed=1; fi
}
reset() {
  rm -rf "$tmp/work"; mkdir -p "$tmp/work/release-out" "$tmp/runner"
  echo abc >"$tmp/commit"; : >"$tmp/tags"; : >"$tmp/draft"; : >"$tmp/done"
}
publish() { # <beta> <typed version> [sha256]: accepted or refused
  local archive="$tmp/work/release-out/kassets-$2-x86_64-linux.tar.gz"
  echo archive >"$archive"
  if (cd "$tmp/work" && PATH="$tmp/bin:$PATH" FAKE="$tmp" RUNNER_TEMP="$tmp/runner" \
      GH_REPO=some/repo BETA=$1 CONFIRM=$2 COMMIT=abc \
      SHA256=${3:-$(sha256sum "$archive" | cut -d' ' -f1)} bash "$tmp/publish.sh") >"$tmp/log" 2>&1
  then echo accepted; else echo refused; fi
}
written() { wc -l <"$tmp/done" | tr -d ' '; }

reset
check 'a stable version is published' "$(publish 0.1.0-beta.40 0.1.0)" accepted
check 'as the latest release, not a pre-release, on the commit of the beta' "$(cat "$tmp/done")" \
  'release create v0.1.0 --target abc --title 0.1.0 --notes-file release-out/notes.md --latest release-out/kassets-0.1.0-x86_64-linux.tar.gz release-out/kassets-0.1.0-x86_64-linux.tar.gz.sha256'
reset
check 'another version typed is refused' "$(publish 0.1.0-beta.40 0.2.0) $(written)" 'refused 0'
reset
check 'what is not a beta is refused' "$(publish 0.1.0 0.1.0) $(written)" 'refused 0'
reset; echo def >"$tmp/commit"
check 'a beta of another commit than the built one is refused' "$(publish 0.1.0-beta.40 0.1.0) $(written)" 'refused 0'
reset
check 'another archive is refused' "$(publish 0.1.0-beta.40 0.1.0 0000) $(written)" 'refused 0'
reset; echo refs/tags/v0.1.0 >"$tmp/tags"
check 'a_version_is_released_once: its tag exists' "$(publish 0.1.0-beta.40 0.1.0) $(written)" 'refused 0'
reset; echo false >"$tmp/draft"
check 'a_version_is_released_once: its release exists' "$(publish 0.1.0-beta.40 0.1.0) $(written)" 'refused 0'
reset; echo refs/tags/v0.1.0-beta.40 >"$tmp/tags"
check 'the tags of the betas are others' "$(publish 0.1.0-beta.40 0.1.0)" accepted
reset; echo true >"$tmp/draft"
publish 0.1.0-beta.40 0.1.0 >/dev/null
check 'a draft left behind is made again' "$(head -1 "$tmp/done")" 'release delete v0.1.0 --yes'
exit $failed
