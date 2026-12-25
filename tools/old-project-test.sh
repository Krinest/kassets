#!/usr/bin/env bash
# Tests of tools/old-project.sh, with a false `curl` and a false Kassets that writes as the true one.
set -uo pipefail
script=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/old-project.sh
root=$(mktemp -d); trap 'rm -rf "$root"' EXIT
failures=0
ok() { if "${@:2}"; then echo "ok    $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi; }

release() { # <version> <what its help says beside the rest>
  mkdir -p "$root/bin/releases/v$1" "$root/pack"
  cat >"$root/pack/kassets" <<END
#!/usr/bin/env bash
set -eu
drawn=\$(printf '%04d' \$((RANDOM % 10000)))
case \$1 in
  --version) echo "kassets $1 (beta, 0123456789ab)" ;;
  --help) printf 'Commands:\n  views  List\n$2' ;;
  new) echo "return 1" >"\$2" ;;
  categories | size | limits) echo "\$*" >>kassets.toml ;;
  views) mkdir -p kassets/views && echo "\$3" >"kassets/views/across-the-table-\$drawn.toml" ;;
  export)
    [ "\$2" != --all ] || exit 0
    mkdir -p kassets/exports && echo glb >furniture/stool-low.glb
    echo "\$4" >"kassets/exports/stool-low-\$drawn.toml" ;;
  trust) pwd >"\$XDG_STATE_HOME/kassets/trusted.toml"; touch "\$XDG_STATE_HOME/kassets/trusted.lock" ;;
  update)
    curl | tail -1 | grep -qF '"tag_name":"v$1"'
    mkdir -p "\$XDG_CONFIG_HOME/kassets" && echo "\$3" >"\$XDG_CONFIG_HOME/kassets/settings.toml" ;;
  inspect) echo '{"has_trial": true}' ;;
esac
END
  chmod +x "$root/pack/kassets"; ln -sfn kassets "$root/pack/ka"
  (cd "$root/bin/releases/v$1" && tar -czf "kassets-$1-x86_64-linux.tar.gz" -C "$root/pack" kassets ka \
    && sha256sum "kassets-$1-x86_64-linux.tar.gz" >"kassets-$1-x86_64-linux.tar.gz.sha256")
}
mkdir -p "$root/bin"
ln -s "$(dirname "$script")/../crates/kassets/tests/common/false-curl.sh" "$root/bin/curl"
run() { HOME=$root/user PATH=$root/bin:$PATH "$script" "$@" >"$root/out" 2>&1; }
at=$root/one/0.4.0-beta.1
holds() { grep -qF -- "$1" "$at/$2"; }

release 0.4.0-beta.1 ''
release 0.5.0-beta.2 '  limits  List\n  looks  List\n'
ok "a version is made" run 0.4.0-beta.1 "$root/one"
ok "its state, its settings and its project are there" \
  test -s "$at/state/kassets/trusted.toml" -a -s "$at/config/kassets/settings.toml" -a -s "$at/project/kassets.toml"
ok "what is drawn at random is always the same" test -s "$at/project/kassets/views/across-the-table-2345.toml" \
  -a -s "$at/project/kassets/exports/stool-low-2345.toml"
ok "no lock is kept" test ! -e "$at/state/kassets/trusted.lock"
ok "what the version does not know is not there" eval '! holds look_name expected.toml && ! holds limits project/kassets.toml'
ok "the files of the state are named after their paths" \
  grep -q '^variant = "blue-seat-2345"$' "$at/state/kassets/trials/28db4d9ec8b42e34.toml"
ok "each trial, the text and the folder have one" \
  test "$(find "$at/state/kassets/trials" "$at/state/kassets/texts" "$at/state/kassets/folders" -type f | wc -l)" = 5
ok "nothing of this machine is in it" eval '! grep -rqF -e "$root" -e "$HOME" "$at"'
ok "the files PROVENANCE.md needs are said" grep -qF 0.4.0-beta.1/project/furniture/stool-low.glb "$root/out"
ok "again gives the same bytes" eval 'run 0.4.0-beta.1 "$root/two" && diff -r "$root/one" "$root/two"'
ok "a later one has more" eval 'run v0.5.0-beta.2 "$root/one" && at=$root/one/0.5.0-beta.2 &&
  holds look_name expected.toml && holds limits project/kassets.toml && test -s "$at/project/kassets/looks/dark-silk-2345.toml"'
ok "a binary that is there is taken" eval 'KASSETS_BINARY=$root/pack/ka run 0.5.0-beta.2 "$root/three"'
ok "but not the one of another version" \
  eval '! KASSETS_BINARY=$root/pack/ka run 0.4.0-beta.1 "$root/three" && grep -qF "another version" "$root/out"'
echo damage >>"$root/bin/releases/v0.4.0-beta.1/kassets-0.4.0-beta.1-x86_64-linux.tar.gz"
ok "a damaged archive is refused" eval '! run 0.4.0-beta.1 "$root/four" && grep -qF "damaged" "$root/out"'
ok "what is not a version is refused" eval '! run "../x" "$root/four"'
mkdir /tmp/kassets-old-project
ok "a folder that something else uses is left" eval '! run 0.5.0-beta.2 "$root/four" && test -d /tmp/kassets-old-project'
rmdir /tmp/kassets-old-project
ok "nothing is left behind" test ! -e /tmp/kassets-old-project -a ! -e "$root/user"
exit "$((failures > 0))"
