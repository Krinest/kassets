#!/usr/bin/env bash
# Tests of tools/install.sh, with a false `gh` and a home of their own.
set -uo pipefail
script=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/install.sh
root=$(mktemp -d); trap 'rm -rf "$root"' EXIT
failures=0
ok() { if "${@:2}"; then echo "ok    $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi; }

release() { # <version>
  mkdir -p "$root/releases/v$1" "$root/pack"
  # It says its version, and notes what else it is asked.
  printf '#!/bin/sh\n[ "$1" = --version ] && echo "kassets %s" || echo "$*" >>"%s"\n' "$1" "$root/asked" >"$root/pack/kassets"
  chmod +x "$root/pack/kassets"; ln -sfn kassets "$root/pack/ka"
  (cd "$root/releases/v$1" && tar -czf "kassets-$1.tar.gz" -C "$root/pack" kassets ka \
    && sha256sum "kassets-$1.tar.gz" >"kassets-$1.tar.gz.sha256")
}
published() { # <tag>..., draft:<tag> for a draft
  printf '%s\n' "$@" | jq -R 'select(. != "") | {tag_name: ltrimstr("draft:"), draft: startswith("draft:")}' \
    | jq -s . >"$root/releases.json"
}
mkdir -p "$root/bin"
# `api` runs the filter of the script on the list; the tag is the third argument of `download`.
cat >"$root/bin/gh" <<GH
#!/bin/sh
case "\$1 \$2" in
  "api "*) jq -r "\$4" "$root/releases.json" ;;
  "release download") cp "$root/releases/\$3/"* "\$7" ;;
esac
GH
chmod +x "$root/bin/gh"
run() { HOME=$root/user PATH=$root/bin:$PATH sh "$script" "$@" >"$root/out" 2>&1; }
installed() { "$root/user/.local/bin/ka" --version 2>/dev/null; }
nothing_left() { [ -z "$(find "$root/user/.local/bin" -name '.kassets.*')" ]; }

release 0.1.0-beta.1; release 0.1.0-beta.2; release 0.2.0-next.1
published v0.1.0-beta.1
run
ok "the latest beta is installed" [ "$(installed)" = "kassets 0.1.0-beta.1" ]
ok "ka is a link" [ -L "$root/user/.local/bin/ka" ]
ok "a folder out of PATH is said" grep -q "is not in PATH" "$root/out"
published v0.1.0-beta.1 v0.1.0-beta.2 v0.2.0-next.1 draft:v0.2.0-beta.9
run
ok "running it again updates" [ "$(installed)" = "kassets 0.1.0-beta.2" ]
ok "without a channel, none is kept" [ ! -e "$root/asked" ]
run --channel next
ok "another channel can be asked for" [ "$(installed)" = "kassets 0.2.0-next.1" ]
ok "and the command keeps it" grep -qxF "update --channel next" "$root/asked"
ok "an empty channel is said" eval '! run --channel stable'
ok "and what was installed stays" [ "$(installed)" = "kassets 0.2.0-next.1" ]
ok "an unknown channel is refused" eval '! run --channel nightly'
run 0.1.0-beta.1
ok "a version can be asked for" [ "$(installed)" = "kassets 0.1.0-beta.1" ]
echo damage >>"$root/releases/v0.1.0-beta.2/kassets-0.1.0-beta.2.tar.gz"
published v0.1.0-beta.2
ok "a damaged archive is refused" eval '! run'
ok "and what was installed stays" [ "$(installed)" = "kassets 0.1.0-beta.1" ]
published
ok "no beta is an error" eval '! run'
ok "a version that does not exist is an error" eval '! run 9.9.9'
ok "nothing is left behind" nothing_left

# The rule itself, on the cases `ka update` is tested on too.
eval "$(sed -n '/^choose() {/,/^}/p' "$script")"
while read -r channel expected tags; do
  case $channel in '' | '#'*) continue ;; esac
  found=$(printf '%s\n' $tags | grep -v '^draft:' | choose "$channel")
  ok "$channel of $tags" [ "${found:-none}" = "$expected" ]
done <"$(dirname "$script")/channel-cases.txt"
exit "$((failures > 0))"
