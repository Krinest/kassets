#!/usr/bin/env bash
# The publishing job of .github/workflows/beta.yml runs only on a base branch, and nothing of the
# repository: its script is read from the workflow and run here against a false `gh`.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT

workflow="$here/../.github/workflows/beta.yml"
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
# What exists is in $tmp/tags, $tmp/draft and $tmp/releases; what is written goes to $tmp/done.
cat >"$tmp/bin/gh" <<'GH'
#!/usr/bin/env bash
case "$1 $2" in
  'api '*) cat "$FAKE/tags" ;;
  'release view') [ -s "$FAKE/draft" ] && cat "$FAKE/draft" || exit 1 ;;
  'release list') cat "$FAKE/releases" ;;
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
  rm -rf "$tmp/work"; mkdir -p "$tmp/work/beta-out" "$tmp/runner"
  : >"$tmp/tags"; : >"$tmp/draft"; : >"$tmp/releases"; : >"$tmp/done"; rm -f "$tmp/attestation-fails"
}
publish() { # <channel> <version> [sha256]: accepted or refused
  local archive="$tmp/work/beta-out/kassets-$2-x86_64-linux.tar.gz"
  echo archive >"$archive"
  : >"$tmp/env"
  if (cd "$tmp/work" && export PATH="$tmp/bin:$PATH" FAKE="$tmp" RUNNER_TEMP="$tmp/runner" GITHUB_ENV="$tmp/env" GH_TOKEN=token CARGO_INCREMENTAL=0 \
      GH_REPO=some/repo CHANNEL=$1 VERSION=$2 \
      SHA256=${3:-$(sha256sum "$archive" | cut -d' ' -f1)} && run_job) >"$tmp/log" 2>&1
  then echo accepted; else echo refused; fi
}
written() { wc -l <"$tmp/done" | tr -d ' '; }

reset
check 'a beta is published' "$(publish beta 0.1.0-beta.3)" accepted
check 'as a pre-release on its commit, with its files' "$(cat "$tmp/done")" \
  'release create v0.1.0-beta.3 --target abc --title 0.1.0-beta.3 --notes-file beta-out/notes.md --prerelease --latest=false beta-out/kassets-0.1.0-beta.3-x86_64-linux.tar.gz beta-out/kassets-0.1.0-beta.3-x86_64-linux.tar.gz.sha256'
reset
check 'a next beta is published' "$(publish next 0.2.0-next.4)" accepted
for bad in '0.1.0' '0.1.0-beta.0' '00.1.0-beta.1' '0.1.0-beta.1 x' '0.1.0-next.1'; do
  reset
  check "a version of another form is refused: $bad" "$(publish beta "$bad") $(written)" 'refused 0'
done
reset
check 'a next version is X.Y.0' "$(publish next 0.2.1-next.4) $(written)" 'refused 0'
reset
check 'another archive is refused' "$(publish beta 0.1.0-beta.3 0000) $(written)" 'refused 0'
reset; echo refs/tags/v0.1.0-beta.3 >"$tmp/tags"
check 'a tag that exists is refused' "$(publish beta 0.1.0-beta.3) $(written)" 'refused 0'
reset; echo refs/tags/v0.1.0-beta.30 >"$tmp/tags"
check 'a longer tag is another one' "$(publish beta 0.1.0-beta.3)" accepted
reset; echo false >"$tmp/draft"
check 'a published release is never touched' "$(publish beta 0.1.0-beta.3) $(written)" 'refused 0'
reset; echo true >"$tmp/draft"
publish beta 0.1.0-beta.3 >/dev/null
check 'a draft left behind is made again' "$(head -1 "$tmp/done")" 'release delete v0.1.0-beta.3 --yes'

reset
for i in $(seq 1 22); do printf '2030-01-%02dT00:00:00Z v0.1.0-beta.%d\n' "$i" "$i"; done >"$tmp/releases"
printf '%s\n' '2029-01-01T00:00:00Z v0.0.1' '2029-01-01T00:00:00Z v0.2.0-next.1' >>"$tmp/releases"
publish beta 0.1.0-beta.22 >/dev/null
check 'the last 20 betas stay, the older ones go with their tags' "$(grep delete "$tmp/done" | paste -sd'|')" \
  'release delete v0.1.0-beta.2 --yes --cleanup-tag|release delete v0.1.0-beta.1 --yes --cleanup-tag'

# More stable versions than are kept, older than every beta, as many as `gh` lists.
reset
{
  for i in $(seq 1 450); do printf '2029-01-01T00:00:00Z v0.0.%d\n' "$i"; done
  for i in $(seq 1 25); do printf '2030-01-%02dT00:00:00Z v0.1.0-beta.%d\n' "$i" "$i"; done
  for i in $(seq 1 25); do printf '2030-02-%02dT00:00:00Z v0.2.0-next.%d\n' "$i" "$i"; done
} >"$tmp/releases"
for channel in 'beta 0.1.0-beta.26' 'next 0.2.0-next.26'; do
  # shellcheck disable=SC2086
  publish $channel >/dev/null
done
check 'cleaning_the_betas_keeps_the_stable_ones' \
  "$(grep -c '^release delete ' "$tmp/done") $(grep -cE '^release delete v[0-9]+\.[0-9]+\.[0-9]+ ' "$tmp/done" || true)" \
  '10 0'
# The attestation: between the check of the sum and the release, and nothing lets the job go on
# without it.
reset; : >"$tmp/attestation-fails"
check 'when_the_attestation_fails_nothing_is_published' "$(publish beta 0.1.0-beta.3) $(written)" 'refused 0'
rm "$tmp/attestation-fails"
check 'when_the_attestation_fails_running_the_job_again_works' "$(publish beta 0.1.0-beta.3)" accepted
check 'the_steps_of_the_publishing_job' \
  "$(sed -nE 's/^      - (name|uses): ([^@ ]*).*/\2/p' "$tmp/job" | paste -sd' ')" \
  'actions/cache/restore Check Attest Publish'
check 'no_step_of_the_publishing_job_is_skipped_or_forgiven' \
  "$(grep -cE '^        (if|continue-on-error):' "$tmp/job" || true)" 0
# The very file that was checked and is then published, by an action pinned to a commit.
check 'the_attested_archive_is_the_published_one' \
  "$(grep -cxF '          subject-path: beta-out/${{ env.ARCHIVE }}' "$tmp/job") $(grep -cE '^        uses: actions/attest@[0-9a-f]{40} # v[0-9.]+$' "$tmp/job")" \
  '1 1'

# The rights a job asks for, as `<right>: <level>` on one line.
rights() { # <file> <job>
  awk -v job="  $2:" '$0 == job { on = 1; next } on && /^  [^ #]/ { exit }
    on && /^    permissions:$/ { list = 1; next }
    list && /^      / { sub(/^ +/, ""); sub(/ +#.*/, ""); print; next }
    { list = 0 }' "$1" | sort | paste -sd' '
}
check 'the_job_that_runs_the_repository_has_no_new_right' "$(rights "$workflow" build)" \
  'contents: read'
check 'the_job_that_attests_has_only_the_rights_it_needs' "$(rights "$workflow" publish)" \
  'attestations: write contents: write id-token: write'
ci="$here/../.github/workflows/ci.yml"
check 'the_caller_gives_the_same_rights' "$(rights "$ci" beta)" \
  'attestations: write contents: write id-token: write'
# No other job of `ci`, and no other workflow run by a pull request, can sign anything.
check 'only_the_beta_job_of_ci_can_sign' \
  "$(grep -cE '^ *(id-token|attestations):' "$ci") $(grep -lE '^ *(id-token|attestations):' "$here"/../.github/workflows/*.yml | xargs -n1 basename | paste -sd' ')" \
  '2 beta.yml ci.yml release.yml'
# `ci` runs for pull requests too: that job only for the tip of a pushed branch.
check 'a_pull_request_never_reaches_it' \
  "$(grep -cF "needs.verify.outputs.tip == 'true'" "$ci") $(grep -A1 -xF '        id: tip' "$ci" | grep -cxF "        if: github.event_name == 'push'")" \
  '1 1'
exit $failed
