#!/usr/bin/env bash
# The publishing job of .github/workflows/release.yml runs only when a version is accepted, and
# nothing of the repository: its script is read from the workflow and run here against a false `gh`.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

workflow="$here/../.github/workflows/release.yml"
# The job `publish`, which is the last one of the file.
awk '/^  publish:$/ { on = 1 } on' "$workflow" >"$tmp/job"
script() { # <step>
  awk -v step="      - name: $1" '$0 == step { found = 1; next }
       found && /^      - / { exit }
       found && /^        run: \|$/ { on = 1; next }
       on && /^          / { print substr($0, 11); next }
       on && /^$/ { print; next }
       { on = 0 }' "$tmp/job"
}
script Check >"$tmp/check.sh"
script Publish >"$tmp/publish.sh"
for step in check publish; do
  [ -s "$tmp/$step.sh" ] || { echo "FAIL the script of the step $step is not found"; exit 1; }
done

mkdir "$tmp/bin"
# What exists is in $tmp/commit, $tmp/tags and $tmp/draft; what is written goes to $tmp/done.
cat >"$tmp/bin/gh" <<'GH'
#!/usr/bin/env bash
case "$1 $2" in
  'api '*/commits/*) cat "$FAKE/commit" ;;
  'api '*) cat "$FAKE/tags" ;;
  'release view') [ -s "$FAKE/draft" ] && cat "$FAKE/draft" || exit 1 ;;
  *) echo "$*" >>"$FAKE/done" ;;
esac
GH
chmod +x "$tmp/bin/gh"

# The names under `env:` of a step of the job, and of the workflow.
step_env() { # <step>
  awk -v step="      - name: $1" '$0 == step { found = 1; next }
       found && /^      - / { exit }
       found && /^        env:$/ { on = 1; next }
       on && /^          [A-Z_0-9]+:/ { sub(/:.*/, ""); print $1; next }
       { on = 0 }' "$tmp/job"
}
workflow_env() {
  awk '/^env:$/ { on = 1; next } on && /^  [A-Z_0-9]+:/ { sub(/:.*/, ""); print $1; next } { on = 0 }' "$workflow"
}

# A script of the job gets what the workflow gives it and nothing else: the names of the two `env:`,
# with their values from here, what an earlier step wrote to GITHUB_ENV, and what the runner sets.
# FAKE is for the false `gh`.
run_step() { # <step> <script>
  local name names given=()
  while IFS= read -r name; do given+=("$name"); done <"$GITHUB_ENV"
  names="$(workflow_env) $(step_env "$1")"
  for name in $names; do given+=("$name=${!name?the test has no value for it}"); done
  env -i PATH="$PATH" FAKE="$FAKE" GITHUB_ENV="$GITHUB_ENV" RUNNER_TEMP="$RUNNER_TEMP" \
    GITHUB_SHA=abc "${given[@]}" bash "$2"
}

# The two scripts of the job, as the runner chains them. The attestation, between the two, is
# GitHub's.
run_job() {
  run_step Check "$tmp/check.sh" || return
  [ ! -e "$tmp/attestation-fails" ] || return
  run_step Publish "$tmp/publish.sh"
}

failed=0
check() { # <scenario> <got> <want>
  if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: $2"; cat "$tmp/log"; failed=1; fi
}
reset() {
  rm -rf "$tmp/work"; mkdir -p "$tmp/work/release-out" "$tmp/runner"
  echo abc >"$tmp/commit"; : >"$tmp/tags"; : >"$tmp/draft"; : >"$tmp/done"; rm -f "$tmp/attestation-fails"
}
publish() { # <beta> <typed version> [sha256]: accepted or refused
  local archive="$tmp/work/release-out/kassets-$2-x86_64-linux.tar.gz"
  echo archive >"$archive"
  : >"$tmp/env"
  if (cd "$tmp/work" && export PATH="$tmp/bin:$PATH" FAKE="$tmp" RUNNER_TEMP="$tmp/runner" GITHUB_ENV="$tmp/env" GH_TOKEN=token CARGO_INCREMENTAL=0 \
      GH_REPO=some/repo BETA=$1 CONFIRM=$2 COMMIT=abc \
      SHA256=${3:-$(sha256sum "$archive" | cut -d' ' -f1)} && run_job) >"$tmp/log" 2>&1
  then echo accepted; else echo refused; fi
}
written() { wc -l <"$tmp/done" | tr -d ' '; }

reset
check 'a stable version is published' "$(publish 0.1.0-beta.40 0.1.0)" accepted
check 'as the latest release, not a pre-release, on the commit of the beta' "$(cat "$tmp/done")" \
  'release create v0.1.0 --target abc --title 0.1.0 --notes-file release-out/notes.md --latest release-out/kassets-0.1.0-x86_64-linux.tar.gz release-out/kassets-0.1.0-x86_64-linux.tar.gz.sha256'
reset
check 'another version typed is refused' "$(publish 0.1.0-beta.40 0.2.0) $(written)" 'refused 0'
reset
check 'what is not a beta is refused' "$(publish 0.1.0 0.1.0) $(written)" 'refused 0'
reset; echo def >"$tmp/commit"
check 'a beta of another commit than the built one is refused' "$(publish 0.1.0-beta.40 0.1.0) $(written)" 'refused 0'
reset
check 'another archive is refused' "$(publish 0.1.0-beta.40 0.1.0 0000) $(written)" 'refused 0'
reset; echo refs/tags/v0.1.0 >"$tmp/tags"
check 'a_version_is_released_once: its tag exists' "$(publish 0.1.0-beta.40 0.1.0) $(written)" 'refused 0'
reset; echo false >"$tmp/draft"
check 'a_version_is_released_once: its release exists' "$(publish 0.1.0-beta.40 0.1.0) $(written)" 'refused 0'
reset; echo refs/tags/v0.1.0-beta.40 >"$tmp/tags"
check 'the tags of the betas are others' "$(publish 0.1.0-beta.40 0.1.0)" accepted
reset; echo true >"$tmp/draft"
publish 0.1.0-beta.40 0.1.0 >/dev/null
check 'a draft left behind is made again' "$(head -1 "$tmp/done")" 'release delete v0.1.0 --yes'
# The attestation: between the check of the sum and the release, and nothing lets the job go on
# without it.
reset; : >"$tmp/attestation-fails"
check 'when_the_attestation_fails_nothing_is_published' "$(publish 0.1.0-beta.40 0.1.0) $(written)" 'refused 0'
rm "$tmp/attestation-fails"
check 'when_the_attestation_fails_running_the_job_again_works' "$(publish 0.1.0-beta.40 0.1.0)" accepted
check 'the_steps_of_the_publishing_job' \
  "$(sed -nE 's/^      - (name|uses): ([^@ ]*).*/\2/p' "$tmp/job" | paste -sd' ')" \
  'actions/cache/restore Check Attest Publish'
check 'no_step_of_the_publishing_job_is_skipped_or_forgiven' \
  "$(grep -cE '^        (if|continue-on-error):' "$tmp/job" || true)" 0
# The very file that was checked and is then published, by an action pinned to a commit.
check 'the_attested_archive_is_the_published_one' \
  "$(grep -cxF '          subject-path: release-out/${{ env.ARCHIVE }}' "$tmp/job") $(grep -cE '^        uses: actions/attest@[0-9a-f]{40} # v[0-9.]+$' "$tmp/job")" \
  '1 1'

# The rights a job asks for, as `<right>: <level>` on one line.
rights() { # <file> <job>
  awk -v job="  $2:" '$0 == job { on = 1; next } on && /^  [^ #]/ { exit }
    on && /^    permissions:$/ { list = 1; next }
    list && /^      / { sub(/^ +/, ""); sub(/ +#.*/, ""); print; next }
    { list = 0 }' "$1" | sort | paste -sd' '
}
check 'the_job_that_runs_the_repository_has_no_new_right' "$(rights "$workflow" build)" \
  'checks: read contents: read'
check 'the_job_that_attests_has_only_the_rights_it_needs' "$(rights "$workflow" publish)" \
  'attestations: write contents: write id-token: write'
exit $failed
