# Kassets

A desktop application to find, look at and vary 3D assets, and a command line that does the same.

Open a folder of models as it is. Turn around one, change the texture or the tint of one of its
parts, keep the result under a name, compare it with another at the same scale. No engine, no
network, nothing to write by hand, and the models are never modified.

`kassets` and `ka` are the same command.

**State:** being built. The plan is in the milestones.

## Install the latest beta

Each change of the product merged into `main` publishes a beta, for Linux x86_64. The repository is
private: `gh` has to be signed in with an account that can read it.

```sh
tag=$(gh release list -R Krinest/kassets --limit 100 --json tagName --jq '[.[].tagName | select(contains("-beta."))][0]')
mkdir -p ~/.local/bin && gh release download "$tag" -R Krinest/kassets -p '*.tar.gz' -O - | tar -xz -C ~/.local/bin kassets ka
```

`ka --version` says which one is installed.

- [What Kassets is and the decisions behind it](docs/design.md)
- [The command line: commands, exit codes, JSON](docs/cli.md)
- [How textures are found](docs/textures.md)
- [Broken and hostile files: the limits, the fuzzing](docs/hostile-files.md)
- [How to work in this repository](AGENTS.md)
- [Versions and betas](docs/releases.md)

## Licence

[AGPL-3.0-only](LICENSE).
