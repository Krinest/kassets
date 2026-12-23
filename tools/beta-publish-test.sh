#!/usr/bin/env bash
# The publishing job of .github/workflows/beta.yml runs only on a base branch, and nothing of the
# repository: its script is read from the workflow and run here against a false `gh`.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

awk '/^      - name: Publish$/ { found = 1 }
     found && /^        run: \|$/ { on = 1; next }
     on && /^          / { print substr($0, 11); next }
     on && /^$/ { print; next }
     { on = 0 }' "$here/../.github/workflows/beta.yml" >"$tmp/publish.sh"
[ -s "$tmp/publish.sh" ] || { echo 'FAIL the script of the Publish step is not found'; exit 1; }

mkdir "$tmp/bin"
# What exists is in $tmp/tags, $tmp/draft and $tmp/releases; what is written goes to $tmp/done.
cat >"$tmp/bin/gh" <<'GH'
#!/usr/bin/env bash
case "$1 $2" in
  'api '*) cat "$FAKE/tags" ;;
  'release view') [ -s "$FAKE/draft" ] && cat "$FAKE/draft" || exit 1 ;;
  'release list') cat "$FAKE/releases" ;;
  *) echo "$*" >>"$FAKE/done" ;;
esac
GH
chmod +x "$tmp/bin/gh"

failed=0
check() { # <scenario> <got> <want>
  if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: $2"; cat "$tmp/log"; failed=1; fi
}
reset() {
  rm -rf "$tmp/work"; mkdir -p "$tmp/work/beta-out" "$tmp/runner"
  : >"$tmp/tags"; : >"$tmp/draft"; : >"$tmp/releases"; : >"$tmp/done"
}
publish() { # <channel> <version> [sha256]: accepted or refused
  local archive="$tmp/work/beta-out/kassets-$2-x86_64-linux.tar.gz"
  echo archive >"$archive"
  if (cd "$tmp/work" && PATH="$tmp/bin:$PATH" FAKE="$tmp" RUNNER_TEMP="$tmp/runner" \
      GH_REPO=some/repo GITHUB_SHA=abc CHANNEL=$1 VERSION=$2 \
      SHA256=${3:-$(sha256sum "$archive" | cut -d' ' -f1)} bash "$tmp/publish.sh") >"$tmp/log" 2>&1
  then echo accepted; else echo refused; fi
}
written() { wc -l <"$tmp/done" | tr -d ' '; }

reset
check 'a beta is published' "$(publish beta 0.1.0-beta.3)" accepted
check 'as a pre-release on its commit, with its files' "$(cat "$tmp/done")" \
  'release create v0.1.0-beta.3 --target abc --title 0.1.0-beta.3 --notes-file beta-out/notes.md --prerelease --latest=false beta-out/kassets-0.1.0-beta.3-x86_64-linux.tar.gz beta-out/kassets-0.1.0-beta.3-x86_64-linux.tar.gz.sha256'
reset
check 'a next beta is published' "$(publish next 0.2.0-next.4)" accepted
for bad in '0.1.0' '0.1.0-beta.0' '00.1.0-beta.1' '0.1.0-beta.1 x' '0.1.0-next.1'; do
  reset
  check "a version of another form is refused: $bad" "$(publish beta "$bad") $(written)" 'refused 0'
done
reset
check 'a next version is X.Y.0' "$(publish next 0.2.1-next.4) $(written)" 'refused 0'
reset
check 'another archive is refused' "$(publish beta 0.1.0-beta.3 0000) $(written)" 'refused 0'
reset; echo refs/tags/v0.1.0-beta.3 >"$tmp/tags"
check 'a tag that exists is refused' "$(publish beta 0.1.0-beta.3) $(written)" 'refused 0'
reset; echo refs/tags/v0.1.0-beta.30 >"$tmp/tags"
check 'a longer tag is another one' "$(publish beta 0.1.0-beta.3)" accepted
reset; echo false >"$tmp/draft"
check 'a published release is never touched' "$(publish beta 0.1.0-beta.3) $(written)" 'refused 0'
reset; echo true >"$tmp/draft"
publish beta 0.1.0-beta.3 >/dev/null
check 'a draft left behind is made again' "$(head -1 "$tmp/done")" 'release delete v0.1.0-beta.3 --yes'

reset
for i in $(seq 1 22); do printf '2030-01-%02dT00:00:00Z v0.1.0-beta.%d\n' "$i" "$i"; done >"$tmp/releases"
printf '%s\n' '2029-01-01T00:00:00Z v0.0.1' '2029-01-01T00:00:00Z v0.2.0-next.1' >>"$tmp/releases"
publish beta 0.1.0-beta.22 >/dev/null
check 'the last 20 betas stay, the older ones go with their tags' "$(grep delete "$tmp/done" | paste -sd'|')" \
  'release delete v0.1.0-beta.2 --yes --cleanup-tag|release delete v0.1.0-beta.1 --yes --cleanup-tag'

# More stable versions than are kept, older than every beta, as many as `gh` lists.
reset
{
  for i in $(seq 1 450); do printf '2029-01-01T00:00:00Z v0.0.%d\n' "$i"; done
  for i in $(seq 1 25); do printf '2030-01-%02dT00:00:00Z v0.1.0-beta.%d\n' "$i" "$i"; done
  for i in $(seq 1 25); do printf '2030-02-%02dT00:00:00Z v0.2.0-next.%d\n' "$i" "$i"; done
} >"$tmp/releases"
for channel in 'beta 0.1.0-beta.26' 'next 0.2.0-next.26'; do
  # shellcheck disable=SC2086
  publish $channel >/dev/null
done
check 'cleaning_the_betas_keeps_the_stable_ones' \
  "$(grep -c '^release delete ' "$tmp/done") $(grep -cE '^release delete v[0-9]+\.[0-9]+\.[0-9]+ ' "$tmp/done" || true)" \
  '10 0'
exit $failed
