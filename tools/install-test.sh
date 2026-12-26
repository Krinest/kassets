#!/usr/bin/env bash
# Tests of tools/install.sh, with a false `curl` and a home of their own.
set -uo pipefail
script=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/install.sh
root=$(mktemp -d); trap 'rm -rf "$root"' EXIT
failures=0
ok() { if "${@:2}"; then echo "ok    $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi; }

release() { # <version>
  mkdir -p "$root/bin/releases/v$1" "$root/pack"
  # It says its version, and notes what else it is asked.
  printf '#!/bin/sh\n[ "$1" = --version ] && echo "kassets %s" || echo "$*" >>"%s"\n' "$1" "$root/asked" >"$root/pack/kassets"
  chmod +x "$root/pack/kassets"; ln -sfn kassets "$root/pack/ka"
  (cd "$root/bin/releases/v$1" && tar -czf "kassets-$1-x86_64-linux.tar.gz" -C "$root/pack" kassets ka \
    && sha256sum "kassets-$1-x86_64-linux.tar.gz" >"kassets-$1-x86_64-linux.tar.gz.sha256")
}
published() { # <tag>...
  printf '%s\n' "$@" | jq -R 'select(. != "") | {tag_name: ., draft: false}' | jq -s . >"$root/bin/releases-1.json"
}
mkdir -p "$root/bin"
ln -s "$(dirname "$script")/../crates/kassets/tests/common/false-curl.sh" "$root/bin/curl"
# Nothing asks `gh`, whether it is there or not.
printf '#!/bin/sh\necho "$*" >>"%s"\n' "$root/asked-gh" >"$root/bin/gh"
chmod +x "$root/bin/gh"
run() { env -u XDG_CONFIG_HOME HOME="$root/user" PATH="$root/bin:$PATH" sh "$script" "$@" >"$root/out" 2>&1; }
installed() { "$root/user/.local/bin/ka" --version 2>/dev/null; }
nothing_left() { [ -z "$(find "$root/user/.local/bin" -name '.kassets.*')" ]; }

release 0.1.0-beta.1; release 0.1.0-beta.2; release 0.2.0-next.1
published v0.1.0-beta.1
ok "without a stable version, a first installation says so" eval '! run && grep -q "in the stable channel" "$root/out"'
release 0.0.9
published v0.0.9 v0.1.0-beta.1 v0.2.0-next.1
run
ok "the first installation takes the stable version" [ "$(installed)" = "kassets 0.0.9" ]
run
ok "and follows it" [ "$(installed)" = "kassets 0.0.9" ]
settings=$root/user/.config/kassets/settings.toml
mkdir -p "$(dirname "$settings")"
printf 'theme = "dark"\nchannel = "next"\n' >"$settings"
run
ok "a channel that is kept does not change" [ "$(installed)" = "kassets 0.2.0-next.1" ]
rm "$settings"
rm "$root/asked"
run 0.1.0-beta.1
ok "a beta is installed when it is asked for" [ "$(installed)" = "kassets 0.1.0-beta.1" ]
ok "ka is a link" [ -L "$root/user/.local/bin/ka" ]
ok "a folder out of PATH is said" grep -q "is not in PATH" "$root/out"
published v0.1.0-beta.1 v0.1.0-beta.2 v0.2.0-next.1
run
ok "running it again updates" [ "$(installed)" = "kassets 0.1.0-beta.2" ]
ok "the program is asked for its entry in the menu" grep -qxF "update --desktop-entry" "$root/asked"
ok "without a channel, none is kept" eval '! grep -q channel "$root/asked"'
run --channel next
ok "another channel can be asked for" [ "$(installed)" = "kassets 0.2.0-next.1" ]
ok "and the command keeps it" grep -qxF "update --channel next" "$root/asked"
ok "an empty channel is said" eval '! run --channel stable'
ok "and what was installed stays" [ "$(installed)" = "kassets 0.2.0-next.1" ]
ok "an unknown channel is refused" eval '! run --channel nightly'
run 0.1.0-beta.1
ok "a version can be asked for" [ "$(installed)" = "kassets 0.1.0-beta.1" ]
# A version from before the entry refuses the option, and another one cannot write it.
for code in 2 3; do
  release "0.0.$code"
  printf '#!/bin/sh\n[ "$1" = --version ] && echo "kassets 0.0.%s" && exit\necho "error: no" >&2\nexit %s\n' "$code" "$code" >"$root/pack/kassets"
  (cd "$root/bin/releases/v0.0.$code" && tar -czf "kassets-0.0.$code-x86_64-linux.tar.gz" -C "$root/pack" kassets ka \
    && sha256sum "kassets-0.0.$code-x86_64-linux.tar.gz" >"kassets-0.0.$code-x86_64-linux.tar.gz.sha256")
  ok "an entry that is not written stops nothing ($code)" run "0.0.$code"
  ok "and what it says ($code)" [ "$(grep -c "menu of the desktop: error: no" "$root/out")" = "$((code - 2))" ]
done
run 0.1.0-beta.1
echo damage >>"$root/bin/releases/v0.1.0-beta.2/kassets-0.1.0-beta.2-x86_64-linux.tar.gz"
published v0.1.0-beta.2
ok "a damaged archive is refused" eval '! run'
ok "and what was installed stays" [ "$(installed)" = "kassets 0.1.0-beta.1" ]
published
ok "no beta is an error" eval '! run'
ok "a version that does not exist is an error" eval '! run 9.9.9'
ok "what is not a version is refused" eval '! run "0.1.0/../x"'
ok "nothing is left behind" nothing_left
ok "gh is not asked" [ ! -e "$root/asked-gh" ]

# A download cut short, wherever it is cut before the last line.
rm -r "$root/user"
published v0.1.0-beta.1
whole=$script script=$root/cut.sh
for part in 1 2 3 4 5 6 7 8 9; do
  head -c $(($(wc -c <"$whole") * part / 10)) "$whole" >"$script"
  run
done
head -n -1 "$whole" >"$script"
run
ok "a script cut short does nothing" [ ! -e "$root/user" ]
script=$whole

# The rule itself, on the cases `ka update` is tested on too.
eval "$(sed -n '/^choose() {/,/^}/p' "$script")"
while read -r channel expected tags; do
  case $channel in '' | '#'*) continue ;; esac
  found=$(printf '%s\n' $tags | grep -v '^draft:' | choose "$channel")
  ok "$channel of $tags" [ "${found:-none}" = "$expected" ]
done <"$(dirname "$script")/channel-cases.txt"
exit "$((failures > 0))"
