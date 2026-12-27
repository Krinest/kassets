#!/usr/bin/env bash
# The tests of the adapters for engines that need no engine: the half of the package for Unity that
# reads the description, run by the dotnet of the machine (see adapters/unity/Tests~).
set -euo pipefail
export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 DOTNET_SKIP_FIRST_TIME_EXPERIENCE=1
cd "$(dirname "${BASH_SOURCE[0]}")/.."
dotnet --version
dotnet run --project 'adapters/unity/Tests~/Kassets.Tests.csproj' -c Release
