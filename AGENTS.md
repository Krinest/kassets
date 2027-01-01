# AGENTS.md — Kassets

Instructions for any coding agent working in this repository. `CLAUDE.md` is a symbolic link to
this file. Read [`docs/design.md`](docs/design.md) before any work: it is the specification, this
file is how to work.

## Privacy (non-negotiable)

**No private data in a commit, an issue, a pull request, a comment, a branch name, a CI log or an
artifact.** This repository is public: what is pushed or written is read at once, and stays.

- Never name a project Kassets is used on, its files, its figures or its paths. Say "a large
  model", "a real folder"; give a number only when it was measured on a file of this repository.
- Models, textures, pictures and logs of a real project stay outside this repository and never
  reach CI. Tests use files made for Kassets, listed in `PROVENANCE.md`.
- Code, shaders and presets are written for Kassets, never copied from a private project.
- Authors use a noreply address.
- The hooks refuse what breaks these rules. Once per clone:

  ```
  git config core.hooksPath .githooks
  git config kassets.privateWords <the word list, outside the repository>
  ```

- A text written on GitHub goes through the same check first: write it to a file, run
  `tools/private-check.sh <file>`, then post that file. A refusal is fixed in the text, never
  bypassed.

## Building

**Nothing is compiled on the maintainer's machine**: no `cargo build`, `test`, `clippy` or `run`.
Only `cargo fmt` and `cargo generate-lockfile` run
there. CI builds and tests; the binary to try is downloaded from it.

- A pull request runs what it can break (`tools/ci-plan.sh`): the quick checks, `core` and `script`
  when they or what they depend on changed, `build` with clippy, `window (changed)` and
  `scenes (smoke)`: seven jobs with `verify`. `window (changed)` has the tests of the changed files
  (`tools/changed-tests.py`), the rules of `tools/everywhere.txt`, and those of a line
  `Tests: <name> …` of the description, names of tests or of modules. Its summary says what each took.
- A merge on `main` or `next/X.Y` runs everything, once: the tests and the scenes of the window in
  shares, `window (2-of-5)` and `scenes (3-of-6)` (how many in `tools/ci-plan.sh`, 16 jobs at the
  most), the longest of `tools/slow.txt` dealt out first (`tools/deal.sh`). That run is never cut; a newer
  merge takes the place of one that waits. Of merges that follow closely, the last one alone gives a beta.
- `verify` is the check to read: green on a pull request when what it can break holds, on a base
  branch when all does, and only then is the beta published. **A red `main` stops the merges** until
  it is mended. Its summary gives the time of each job, the longest wait and the minutes added up.
- A title corrected after a red run: `gh run rerun <id> --failed`. A title changed after a green one
  is judged by the check `title`. After three days what was built is gone: run all the jobs again.
- One test, one share, clippy on a crate, one binary, or the tests of the adapters, from a branch,
  never a whole run:

  ```
  gh workflow run try --ref <branch> -f action=test -f package=kassets-core -f test=<name>
  gh workflow run try --ref <branch> -f action=lint -f package=kassets-core
  gh workflow run try --ref <branch> -f action=build -f package=kassets
  gh workflow run try --ref <branch> -f action=adapters
  ```
- What fails now and then runs again and again with `-f times=20`: tests, or scenes of the window
  with `-f action=scene -f test=<scenes>`, a share as `3-of-6` too. A scene that fails leaves a
  picture `failed-…` and, there, what the window and the compositor said of the mouse and the
  keyboard. A test that a signal kills says where each of its threads was (`tools/crash.sh`).
- A change to the reading of files is [fuzzed](docs/hostile-files.md) from its branch.

No window is ever opened on the maintainer's screens by an agent.

The adapters for engines are not built with Kassets. What needs the editor of an engine is run on the maintainer's
machine, only when it is needed: without a window, in a small project made for these tests, never in an editor that is
open nor in a project of theirs. The pull request says what was run, and in which version.

## Principles

- **Think before coding.** Say what is assumed. When the code and the issue disagree, the issue
  wins; when the issue is wrong, say so.
- **The minimum that solves the problem.** No feature, option or abstraction nobody asked for.
- **Surgical changes.** Every changed line comes from the task.
- **The failing test first.** Every scenario of an issue has a test with its name. The test is seen
  failing for the right reason before the fix.
- Tests run in a temporary home, with temporary XDG folders. No network.

## Code

- Rust 2024, clean under `cargo fmt` and `clippy -D warnings`.
- Code, comments, documents, issues, commits and the interface are in English.
- A comment says why, not what.
- Versions of dependencies are exact. A dependency of weight is said in the pull request.

## Window

- A screen that is new or changes a lot starts with an HTML mockup, accepted before the code by
  whoever leads the project. The maintainer sees the result with the version.
- Everything that moves is animated, with the helpers of the kit.
- A component that is missing goes into the kit, in a generic form, in its own pull request first.
- What the command line does has its place in the window, and the other way round.

## Git and pull requests

- Work happens on a branch, `feat/…` or `fix/…`, and is squashed into its base through a pull
  request. The base is `main`, unless the issue says otherwise.
- **The maintainer validates each version**, by a trial of their own or by that of an agent on real
  models. When every issue of a milestone is merged, its version waits for that trial on `main`, which
  then takes fixes only. What the trial did not cover is said with the version. The next version goes on meanwhile
  on `next/X.Y`, started from `main`; `main` is merged forward into it after each fix, by a merge
  commit. Once the version is accepted, `next/X.Y` becomes `main` and is deleted.
- Nobody commits or pushes to `main` or `next/X.Y` directly.
- Commits and pull request titles: `<type>(<scope>): <subject>`, in lowercase, 72 characters at
  most, no final period. The ` (#123)` that the merge adds to a title counts.
- Types: feat, fix, refactor, test, docs, chore, build, ci, perf.
- Scopes: `core`, `import`, `render`, `cli`, `gui`, `repo`.
- No `Co-Authored-By`, no mention of a tool.
- One issue is one behaviour, one pull request closes it.
- **A pull request is merged only when CI is green.** GitHub refuses the merge until `verify` is.
- A change to file reading, to what is written on disk, to the CI or to privacy has a second,
  independent review before the merge.
- CI is free here, but a run is long: check with `cargo fmt` and a careful reading before a
  push.

## Issues

- `What`, `Scenarios` (the names of the tests), and what is out of it.
- The milestone is the version it ships in. Feedback of the maintainer goes to `Feedback`.
- Only the current version and the next are detailed. The label `to detail` marks an issue that is
  a direction, not yet a task.
