#!/usr/bin/env bash
# Tests of tools/measure.sh, with a false window: none is opened.
set -uo pipefail
script=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/measure.sh
root=$(mktemp -d); trap 'rm -rf "$root"' EXIT
failures=0
ok() { if "${@:2}"; then echo "ok    $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi; }

cat >"$root/large" <<'END'
#!/bin/sh
mkdir -p "$1/five-million-triangles" "$1/script-at-its-limits"
END
# As `message_line` writes them.
cat >"$root/kassets" <<END
#!/usr/bin/env bash
echo "\$1" >>"$root/asked"
case "\$1" in
  --version) echo 'kassets 0.6.0 (try, 0123456789ab)' ;;
  render) echo '{ "version": 1, "adapter": { "name": "A card", "driver": "card" } }' ;;
  trust) echo "\$2: trusted" ;;
  *)
    [ ! -e "$root/closes" ] || exit 0
    echo 'warning: something else' >&2
    echo 'picture: 1960 x 1508 in 9.10 ms, 0.60 of them in the interface' >&2
    echo 'interface: stopped for 6.3 ms at most while sheet came, in 840 ms' >&2
    echo 'picture: 1960 x 1508 in 12.25 ms, 0.50 of them in the interface: light 0.05, commands 0.30, sent 0.15, for 52 draws' >&2
    exec sleep 60 ;;
esac
END
chmod +x "$root/large" "$root/kassets"
run() { "$script" "$root/kassets" "$root/large" <<<"$1" >"$root/out" 2>"$root/err"; }

ok 'without the word nothing is opened' eval '! run no && [ ! -e "$root/asked" ]'
ok 'with it, there is a table' run open
ok 'it has a line for each model' [ "$(grep -c ' | 840 ms | 6.3 ms | 12.25 ms | 0.50 ms |$' "$root/out")" = 4 ]
ok 'it says the version and the card' grep -qx 'kassets 0.6.0 (try, 0123456789ab), on A card' "$root/out"
ok 'it says no path' eval '! grep -q / "$root/out"'
ok 'each window had a folder of its own' [ "$(grep -c '^/' "$root/asked")" = 4 ]
touch "$root/closes"
ok 'a window that closes is said' eval '! run open && grep -q "the window is closed" "$root/err"'
exit $((failures > 0))
