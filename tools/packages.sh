#!/usr/bin/env bash
# Installs the packages Kassets needs on Ubuntu, from 22.04. README.md names them too.
#   tools/packages.sh <set>...
#     build   to compile it
#     run     to start it: the window, and the command line, which is the same file
#     driver  lavapipe, the Vulkan driver of Mesa that runs on the processor: CI has no card
#     smoke   a compositor without a screen, for tools/ci-window-smoke.py
set -euo pipefail

packages=() driver=
for set in "$@"; do
  case "$set" in
    build) packages+=(pkg-config libfontconfig-dev libfreetype-dev libxkbcommon-dev
      libxkbcommon-x11-dev libxcb1-dev) ;;
    run) packages+=(libfontconfig1 libfreetype6 libxkbcommon0 libxkbcommon-x11-0 libxcb1
      libwayland-client0 libvulkan1 libstdc++6 fonts-dejavu-core) ;;
    driver) packages+=(mesa-vulkan-drivers libvulkan1); driver=1 ;;
    smoke) packages+=(sway grim wtype wl-clipboard) ;;
    *) echo "usage: packages.sh build|run|driver|smoke..." >&2; exit 2 ;;
  esac
done

install=(apt-get install -y -qq --no-install-recommends)
# Where the machines of GitHub list the servers they take packages from, the one near them first.
mirrors=/etc/apt/apt-mirrors.txt

# The package servers do not always answer, or give a few bytes at a time, so it is tried again, and
# waited for longer each time. What was downloaded is kept, and nothing is cut once the packages are being
# put in place. The first of them is given up after one try: a server that is slow stays so for long, and
# it takes half a minute when it is well.
for attempt in 1 2 3; do
  if [ "$attempt" = 2 ] && [ -n "${GITHUB_ACTIONS:-}" ] && grep -qsv azure "$mirrors"; then
    sudo sed -i /azure/d "$mirrors"
  fi
  if sudo timeout $((attempt * 90)) apt-get update -qq \
    && sudo timeout $((attempt * 120)) "${install[@]}" --download-only "${packages[@]}" >/dev/null \
    && sudo "${install[@]}" "${packages[@]}" >/dev/null; then
    [ -n "$driver" ] || exit 0
    dpkg-query -W mesa-vulkan-drivers
    # Its speed is that of the processor, which is not the same from a run to the next.
    grep -m1 'model name' /proc/cpuinfo
    # The width it takes from the processor changes the picture: the driver of Ubuntu 22.04 draws
    # black stripes over textures with 128.
    [ -z "${GITHUB_ENV:-}" ] || echo LP_NATIVE_VECTOR_WIDTH=256 >>"$GITHUB_ENV"
    exit 0
  fi
  echo "attempt $attempt failed" >&2
  sleep $((attempt * 10))
done
echo "::error::the packages could not be installed: ${packages[*]}"
exit 1
