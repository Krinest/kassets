#!/usr/bin/env bash
# Runs a command, and says where each of its processes that a signal killed was, thread by thread:
# only the signal would be known otherwise. On CI only: it changes where the machine puts its cores.
#   tools/crash.sh <command>...
set -uo pipefail

[ "${CI:-}" = true ] || { echo "crash.sh: on CI only" >&2; exit 2; }
cores=$(mktemp -d)
# The number of the process, then its file, whose / are written !.
echo "$cores/%p.%E" | sudo tee /proc/sys/kernel/core_pattern >/dev/null
sudo prlimit --pid $$ --core=unlimited

"$@"
code=$?

shopt -s nullglob
for core in "$cores"/*; do
  command -v gdb >/dev/null || sudo apt-get install -y -qq --no-install-recommends gdb >/dev/null
  file=${core##*/} file=${file#*.} file=${file//!//}
  echo "::group::Where ${file##*/} died"
  # The names of what is in the driver are not in its package.
  DEBUGINFOD_URLS=https://debuginfod.ubuntu.com gdb -batch -iex 'set debuginfod enabled on' \
    -ex 'p $_siginfo._sifields._sigfault' -ex bt -ex 'info registers' -ex 'x/6i $pc' -ex 'info sharedlibrary' \
    -ex 'thread apply all bt 40' "$file" "$core" 2>&1 | grep -v '^\[New LWP\|^warning: '
  echo '::endgroup::'
  rm "$core"
done
exit "$code"
