#!/usr/bin/env bash
# The summary of a run of ci.yml: each job with its time and the step where it failed, then the
# longest that a job waited for a machine and the minutes of all the jobs added up, which is what the
# run cost. `verify`, which writes it, is not counted.
#   gh api --paginate repos/<repository>/actions/runs/<run>/attempts/<attempt>/jobs | tools/ci-summary.sh
set -euo pipefail
jq -rs '
  def time: "\(. / 60 | floor) min \(. % 60) s";
  def seconds($from; $to): ($to | fromdateiso8601) - ($from | fromdateiso8601);
  [.[].jobs[] | select(.name != "verify")] as $jobs
  | [$jobs[] | select(.conclusion != "skipped" and .started_at != null)
     | {name, waited: seconds(.created_at; .started_at),
        took: (if .completed_at == null then 0 else seconds(.started_at; .completed_at) end)}] as $ran
  | "| Job | Result | Time | Failed at |",
    "|---|---|---|---|",
    ($jobs[]
     | "| \(.name) | \(.conclusion // .status) | "
       + (if .conclusion == "skipped" or .completed_at == null then "–"
          else seconds(.started_at; .completed_at) | time end)
       + " | \([.steps[]? | select(.conclusion == "failure") | .name] | join(", ")) |"),
    "",
    (if $ran == [] then "No job ran."
     else ($ran | max_by(.waited)) as $longest
       | "The longest wait for a machine: \($longest.waited | time), by \($longest.name).",
         "All the jobs added up: \([$ran[].took] | add | time), in \($ran | length) jobs."
     end)'
