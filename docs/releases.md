# Versions and betas

A change of the product merged into `main` publishes a beta: a GitHub pre-release with the Linux
binary, to download. A beta that was accepted is published again as a stable version, on request.
Nothing else is published.

| Branch | Channel | Version | Tag |
|---|---|---|---|
| a commit of `main` that was accepted | stable | `0.1.0` | `v0.1.0` |
| `main` | beta | `0.1.0-beta.7` | `v0.1.0-beta.7` |
| `next/X.Y` | next | `X.Y.0-next.12` | `vX.Y.0-next.12` |

## The channel an installation follows

| Channel | Gives the highest of |
|---|---|
| `stable` | the stable versions |
| `beta` | the betas and the stable versions |
| `next` | all of them, once a `next` version was published |

For the same `X.Y.Z`, the stable version is above its betas, and a beta above what was prepared:
when the version being prepared reaches `main`, `next` gives its betas. A channel with no version
says so and changes nothing. A draft is never given.

The channel is the one that was chosen last, or else the one of the version that is installed. A first
installation is `stable`.

`ka update` ([command line](cli.md)) and `tools/install.sh` follow the same rule, tested on the
cases of `tools/channel-cases.txt`. Both ask GitHub without an account, through `curl`, and read a
hundred releases at a time, a thousand at most. The files of a release keep their names: the versions
already installed look for them.

## Accepting a version

To publish the beta that was tried, say which one, and type its version to confirm:
`gh workflow run release -f beta=0.1.0-beta.40 -f version=0.1.0`

`.github/workflows/release.yml` then builds the commit of that beta again, as `stable`, and publishes
it. `tools/release-plan.sh` refuses a beta that was never published or is no longer kept, a commit
that is not on `main` or whose `verify` is not green, and a version that is already released or not
above the last stable one. Its notes list what is new, fixed and faster since the last stable version.

## The version

Computed from the commits by `tools/version.sh`, never typed.

- It counts from the highest stable tag, of the exact form `vX.Y.Z`. Without one, the first version
  is `0.1.0`.
- After one, `feat` bumps the minor, a breaking change (`!` or a `BREAKING CHANGE:` footer) the major,
  the minor while the major is 0, and anything else the patch.
- N counts the commits since the stable tag, or all those of the branch without one.
- A `Release-As: X.Y.Z` footer in a commit since the stable tag sets the version by hand, on `main`.
  The most recent one wins. A version that is not above the last stable one is an error.
  It is read on the commits of `main` itself, not on those a merge brings. The merge of `next/X.Y` is one
  of them, `feat(repo): the X.Y`, and so bumps the minor.
- On `next/X.Y` the version is `X.Y.0` and N counts all the commits of the branch, so that it never
  goes back when `main` is merged in.

## What the next versions read

The files of a published version are kept for the tests of all that follow, once it is accepted:

```
tools/old-project.sh 0.5.0
```

It needs Linux, the network and no screen, and says which lines `PROVENANCE.md` has to get.

## What publishes

Once `verify` is green on a commit of `main` or `next/X.Y`, if it is still the last one of its
branch, `.github/workflows/beta.yml` runs. One beta of a branch is published at a time: of the
merges that arrive meanwhile, only the last one is published next.

`tools/beta-plan.sh` compares the commit with the previous beta of the channel. Nothing is published
when all that changed is in `docs/`, `.github/`, `.githooks/`, `tools/`, a `*.md` outside the
crates, `.gitignore` or the tests of a crate (`crates/*/tests/`). Any other path publishes.

## A release

- `kassets-<version>-x86_64-linux.tar.gz`: `kassets` without debug symbols, `ka` as a link to it,
  the licence. The same commit and binary give the same bytes.
- Its `.sha256`.
- The notes of a beta: the subjects of the commits since the previous beta.

A release is never edited, and a tag never moved. The last 20 of each channel are kept, the older
ones are deleted with their tags.

A stable version is never deleted: only betas are.

The job that builds runs the code of the repository with a token that can only read. The job that
publishes can write releases and attestations, and runs nothing of the repository. The binary goes
from one to the other through the cache of the runs.

## Where an archive was built

Every version, stable included, carries an [attestation of GitHub][attest] on its `.tar.gz`,
written before the release is created. With `gh`, logged in to any account:

```
gh attestation verify kassets-<version>-x86_64-linux.tar.gz --repo Krinest/kassets
```

It says that these very bytes were signed by a run of a workflow of this repository. Add
`--signer-workflow Krinest/kassets/.github/workflows/beta.yml` for a beta, or
`.../release.yml` for a stable version, and `--source-ref refs/heads/main` (`refs/heads/next/X.Y`
for a next version) to say which workflow and which branch.

It does not say that the program is safe, that the code was reviewed, or that the version is still
offered: the archive of a beta deleted since is still accepted. The commit it names is the one the
run was started on. For a stable version that is the head of `main` then, not the commit of the beta
that was built: `ka --version` gives that one. `ka update` and `tools/install.sh` do not check the
attestation.

A run whose attestation failed published nothing: run its failed jobs again.

[attest]: https://docs.github.com/en/actions/concepts/security/artifact-attestations
