#!/usr/bin/env bash
# Tests of tools/install.sh, with a false `gh` and a home of their own.
set -uo pipefail
script=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/install.sh
root=$(mktemp -d); trap 'rm -rf "$root"' EXIT
failures=0
ok() { if "${@:2}"; then echo "ok    $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi; }

release() { # <version>
  mkdir -p "$root/releases/v$1" "$root/pack"
  printf '#!/bin/sh\necho "kassets %s"\n' "$1" >"$root/pack/kassets"
  chmod +x "$root/pack/kassets"; ln -sfn kassets "$root/pack/ka"
  (cd "$root/releases/v$1" && tar -czf "kassets-$1.tar.gz" -C "$root/pack" kassets ka \
    && sha256sum "kassets-$1.tar.gz" >"kassets-$1.tar.gz.sha256")
}
mkdir -p "$root/bin"
# The tag is the third argument of `gh release download`.
cat >"$root/bin/gh" <<GH
#!/bin/sh
case "\$2" in
  list) cat "$root/latest" ;;
  download) cp "$root/releases/\$3/"* "\$7" ;;
esac
GH
chmod +x "$root/bin/gh"
run() { HOME=$root/user PATH=$root/bin:$PATH sh "$script" "$@" >"$root/out" 2>&1; }
installed() { "$root/user/.local/bin/ka" --version 2>/dev/null; }
nothing_left() { [ -z "$(find "$root/user/.local/bin" -name '.kassets.*')" ]; }

release 0.1.0-beta.1; release 0.1.0-beta.2
echo v0.1.0-beta.1 >"$root/latest"
run
ok "the latest beta is installed" [ "$(installed)" = "kassets 0.1.0-beta.1" ]
ok "ka is a link" [ -L "$root/user/.local/bin/ka" ]
ok "a folder out of PATH is said" grep -q "is not in PATH" "$root/out"
echo v0.1.0-beta.2 >"$root/latest"
run
ok "running it again updates" [ "$(installed)" = "kassets 0.1.0-beta.2" ]
run 0.1.0-beta.1
ok "a version can be asked for" [ "$(installed)" = "kassets 0.1.0-beta.1" ]
echo damage >>"$root/releases/v0.1.0-beta.2/kassets-0.1.0-beta.2.tar.gz"
ok "a damaged archive is refused" eval '! run'
ok "and what was installed stays" [ "$(installed)" = "kassets 0.1.0-beta.1" ]
: >"$root/latest"
ok "no beta is an error" eval '! run'
ok "a version that does not exist is an error" eval '! run 9.9.9'
ok "nothing is left behind" nothing_left
exit "$((failures > 0))"
