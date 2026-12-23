#!/usr/bin/env bash
# Installs lavapipe, the Vulkan driver of Mesa that runs on the processor. On CI only: its machines
# have no graphics card. The package servers do not always answer, so it is tried again.
set -euo pipefail

for attempt in 1 2 3; do
  if sudo apt-get update -qq \
    && sudo apt-get install -y -qq --no-install-recommends mesa-vulkan-drivers libvulkan1 >/dev/null; then
    dpkg-query -W mesa-vulkan-drivers
    exit
  fi
  echo "attempt $attempt failed" >&2
  sleep $((attempt * 10))
done
echo "::error::the software graphics driver could not be installed"
exit 1
