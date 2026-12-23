# Versions and betas

A change of the product merged into `main` publishes a beta: a GitHub pre-release with the Linux
binary, to download. Nothing else is published, and nothing by hand.

| Branch | Channel | Version | Tag |
|---|---|---|---|
| `main` | beta | `0.1.0-beta.7` | `v0.1.0-beta.7` |
| `next/X.Y` | next | `X.Y.0-next.12` | `vX.Y.0-next.12` |

A stable version, `vX.Y.Z`, is the one that was accepted; none is published yet.

## The channel an installation follows

| Channel | Gives the highest of |
|---|---|
| `stable` | the stable versions |
| `beta` | the betas and the stable versions |
| `next` | all of them, once a `next` version was published |

For the same `X.Y.Z`, the stable version is above its betas, and a beta above what was prepared:
when the version being prepared reaches `main`, `next` gives its betas. A channel with no version
says so and changes nothing. A draft is never given.

`ka update` ([command line](cli.md)) and `tools/install.sh` follow the same rule, tested on the
cases of `tools/channel-cases.txt`.

## The version

Computed from the commits by `tools/version.sh`, never typed.

- It counts from the highest stable tag, of the exact form `vX.Y.Z`. Without one, the first version
  is `0.1.0`.
- After one, `feat` bumps the minor, a breaking change (`!` or a `BREAKING CHANGE:` footer) the major,
  the minor while the major is 0, and anything else the patch.
- N counts the commits since the stable tag, or all those of the branch without one.
- A `Release-As: X.Y.Z` footer in a commit since the stable tag sets the version by hand, on `main`.
  The most recent one wins. A version that is not above the last stable one is an error.
- On `next/X.Y` the version is `X.Y.0` and N counts all the commits of the branch, so that it never
  goes back when `main` is merged in.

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
- The notes: the subjects of the commits since the previous beta.

A release is never edited, and a tag never moved. The last 20 of each channel are kept, the older
ones are deleted with their tags.

The job that builds runs the code of the repository with a token that can only read. The job that
publishes can write releases and runs nothing of the repository. The binary goes from one to the
other through the cache of the runs.
