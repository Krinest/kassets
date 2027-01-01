# Moving a project to `.kasset`

Since 1.4, **a model is a `.kasset` file, and a `.luau` file is a helper** ([the rule](scripts.md#the-files)).
A project of before has its models in `.luau` files: they are no longer models, and Kassets renames nothing. This
page says what to do by hand, in this order. The commands are run from the root of the project, in a repository of
Git, after a commit: `git diff` then shows all that they changed. A project without Git is made one for the time of the
move, with `git init`, `git add -A` and `git commit -m before`: once all is right, its folder `.git` can go.

In the window first, before anything is renamed:

- save the texts that are being written;
- leave each [trial](changes.md#where-a-trial-is-kept) as it is, or end it with `Keep` or by undoing it: one that is not
  ended is kept by the path of its model, and is given to the new one [after step 3](#what-is-tried-on-the-models);
- close it. The tabs and the favourites of the models are to be chosen again after.

Then note what there is, to compare with it at the end: `ka validate . --trust` with the version of before 1.4, which counts
the models and says what was wrong already, and `ka export --all --check` for a project that has exports. When that
version is gone, the list of step 1 is the count.

The project of the examples, invented:

```text
common.luau                         a helper, which gives a material
seats/chair.luau                    a model, which requires ./caster and ../common
seats/caster.luau                   a model
seats/stool.luau                    a model, which requires ./chair.luau
kassets.toml                        [categories] "seats/chair.luau" = "Seats"
kassets/variants/blue-1a2b.toml     model = "seats/chair.luau"
kassets/references/photo-1a2b.toml  model = "seats/chair.luau"
kassets/exports/chair-9d1c.toml     script = "seats/chair.luau", and its sources
```

## 1. The files

Kassets says which `.luau` files are models, as they end with `return ka.model(…)`. They are listed in a file, which the
next steps read:

```sh
ka validate . --json | jq -r '.misnamed[].file | select(endswith(".luau"))' >models.txt
ka validate . --json | jq -r '.helpers[]'
```

It is the end of the file that tells: a helper that makes models in one of its functions is not in that list. Without `jq`,
both are in the JSON, `misnamed` and `helpers`.

**The second command lists the helpers: read it.** A model that ends otherwise, with what a helper gives
(`return common.model(…)`) or with a name (`return chair`), is among them, and nothing else says so. Add each to
`models.txt`.

```sh
while read -r file; do git mv "$file" "${file%.luau}.kasset"; done <models.txt
```

## 2. Each `require`

A model is asked for with its extension: `require("./caster")` becomes `require("./caster.kasset")`.
`require("./common")` stays, as it asks for a helper.

```sh
while read -r file; do
  name=$(basename "$file" .luau)
  git grep -lE "require *\(? *['\"][./[:alnum:]_-]*/$name(\.luau)?['\"]" -- '*.kasset' '*.luau' |
    xargs -r sed -i -E "s#(require *\(? *['\"][./[:alnum:]_-]*/$name)(\.luau)?(['\"])#\1.kasset\3#g"
done <models.txt
```

**A path that the script puts together is not changed**: `require("./" .. name)`. This lists what is left to do by hand, each
`require` that is not of one text:

```sh
git grep -nE 'require' -- '*.luau' '*.kasset' | grep -vE "require *\(? *['\"][^'\"]*['\"] *(\)|$)"
```

Where it asks for a model, the extension goes at its end: `require("./" .. name .. ".kasset")`.

The loop changes each `require` of that name, in any folder: a helper of the same name elsewhere would be changed too. `git
diff` shows it, and step 4 says it.

## 3. The paths in the files of the project

The variants, the references, `[categories]` in `kassets.toml` and the records of the exports name a model by its
path. The views and the looks name none.

```sh
while read -r file; do
  grep -rlF "\"$file\"" kassets.toml kassets/ 2>/dev/null |
    xargs -r sed -i "s#\"$file\"#\"${file%.luau}.kasset\"#g"
done <models.txt
```

**Every export is then out of date**: a record has the paths of the scripts in the number that tells it. `ka export
--all`, once the project is [trusted](cli.md#trust), writes them all again, with the same bytes, but for a GLB with a
part that is turned by half a turn (since 1.4, it is written as a turn). A CI that runs `ka export --all --check` is red until
that is committed.

### What is tried on the models

**Before the window is opened again**: a gesture on a model there begins a trial at its new path, which is never written
over. Each trial is given to the new path of its model:

```sh
while read -r file; do
  ka variants give "$file" "${file%.luau}.kasset" </dev/null || true
done <models.txt
rm models.txt
```

`nothing is tried on it` is said of the models that had no trial. For the others, all goes, and
[what waits](cli.md#a-model-with-another-name) is said with why. It runs the scripts that something is tried on.

## 4. The check

```sh
ka validate . --trust
```

`--trust` runs the scripts for this time: without it, those of a project that is not [trusted](cli.md#trust) are not run,
and what is wrong inside them is not said. It says what is left:

- a `.luau` file that makes a model: `warning: seats/stool.luau makes a model, and a model is a .kasset file: rename
  it to seats/stool.kasset`;
- what names a model that is not there, with the `.kasset` of the same name when there is one: ``warning:
  kassets/variants/blue-1a2b.toml: the variant `Blue` names a model that is not there: seats/chair.luau, and
  seats/chair.kasset is: a model is a .kasset file``;
- a `require` without the extension of a model, on its line: `"./caster.luau": the file is not found, and a model is
  asked for with its extension: require("./caster.kasset")`.

It cannot say that a model is still taken for a helper: compare the number of models with that of before.

Then, for the editors, the two lines of [`In an editor`](scripts.md#in-an-editor).

## What was tried

The commands were run on the project above, with Git 2, GNU sed and jq 1.8: they gave the files, the `require` and the paths
that this page says. The whole page was then followed on several real projects with 1.4: step 4 had nothing left to say,
and each model gave the export of before.
