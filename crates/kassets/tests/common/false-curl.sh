#!/bin/sh
# A false `curl` for the tests of `ka update` and of tools/install.sh: linked into a folder that
# holds what GitHub gives (`releases-<page>.json`, `releases/<tag>/<file>`). The file `offline`
# there means no network, `fails` the code that curl ends with, and `refused` holds the headers of
# a refusal. What is asked is noted in `asked`. Anything but https is refused.
here=$(dirname "$0")
printf '%s\n' "$*" >>"$here/asked"
output='' headers='' url='' safe=''
while [ $# -gt 0 ]; do
  case $1 in
    --proto | --proto-redir)
      [ "$2" = '=https' ] && safe=$safe$1
      shift
      ;;
    --output) output=$2 && shift ;;
    --dump-header) headers=$2 && shift ;;
    --max-* | --speed-* | --connect-timeout) shift ;;
    -*) ;;
    *) url=$1 ;;
  esac
  shift
done
[ "$safe" = --proto--proto-redir ] || { echo "not only https" >&2 && exit 2; }

head() { if [ "$headers" = - ]; then cat; else cat >"$headers"; fi; }
fail() { # <code> <what>
  echo "curl: ($1) $2" >&2
  exit "$1"
}

[ ! -e "$here/offline" ] || fail 6 "Could not resolve host: api.github.com"
# The code of curl that a test wants, as what it says of it.
[ ! -e "$here/fails" ] || fail "$(cat "$here/fails")" "Something the test wants"
if [ -e "$here/refused" ]; then
  head <"$here/refused"
  fail 22 "The requested URL returned error: 403"
fi
case $url in
  "https://api.github.com/repos/Krinest/kassets/releases?per_page=100&page="*)
    file=$here/releases-${url##*=}.json
    ;;
  https://github.com/Krinest/kassets/releases/download/*) file=$here/releases/${url#*/download/} ;;
  *) fail 3 "not an address of the tests: $url" ;;
esac
if [ ! -f "$file" ]; then
  printf 'HTTP/2 404 \r\n\r\n' | head
  fail 22 "The requested URL returned error: 404"
fi
# A file comes after a redirection: two answers.
printf 'HTTP/2 302 \r\nlocation: elsewhere\r\n\r\nHTTP/2 200 \r\n\r\n' | head
if [ -n "$output" ]; then cat "$file" >"$output"; else cat "$file"; fi
