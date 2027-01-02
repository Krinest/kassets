#!/usr/bin/env python3
"""Chooses the tests of the window that a pull request can break, for the share `changed` of
tools/test-share.sh.

    tools/changed-tests.py <listing> [<file or name>...]

The listing has a test by line: the file of its binary from the root of the repository (as
crates/kassets/src/main.rs), a tab, its name. What is asked is files that changed, from the root, and
names of tests or of their modules (as window::tests::glide), those of the line `Tests:`; the lines of
tools/everywhere.txt are added, which hold a rule over the whole repository and no file chooses. A line
`<file>: <name>...` there adds its names only when that file is asked.

A file of `src/` takes the tests of its module; past MANY, as for src/main.rs and src/window.rs, whose
modules are most of the program, only those written in the file itself. With none, it takes those of a
module of its name anywhere in its crate, as window::tests::glide for src/window/glide.rs. A file of
`tests/` takes its binary, or its module in the binary of its folder; one that the binaries share, as
tests/common/mod.rs, takes those that declare it. Any other file, and one that took nothing, takes the tests of
the files that name it, with its folder or with the folder of one of its folders. A name takes the
tests whose name holds it, whole parts between `::`, in any binary.

The names go to the standard output, what each took to the error output. A name that takes nothing is
refused: it was asked for.
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
EVERYWHERE = ROOT / "tools" / "everywhere.txt"
# A file has a folder or a dot, which no name of a test has. Neither can be taken for an option.
FILE = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_~-]*([./][A-Za-z0-9_.~-]+)+")
NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_]*(::[A-Za-z_][A-Za-z0-9_]*)*")
ROOTS = ("src/main.rs", "src/lib.rs")
# The tests of a module that one share runs in a quarter of an hour, with those of the modules below it.
MANY = 200


def fail(message):
    print(f"::error::changed-tests: {message}", file=sys.stderr)
    sys.exit(1)


def holds(name, parts):
    """Whether these parts are whole parts of the name, one after the other."""
    words = name.split("::")
    return any(words[at : at + len(parts)] == parts for at in range(len(words) - len(parts) + 1))


def module(path):
    """The crate, the binaries the file is in, and its module in them, or None for a file of no binary."""
    match = re.fullmatch(r"(crates/[^/]+)/(src|tests)/(.+)\.rs", path)
    if not match:
        return None
    crate, kind, rest = match.groups()
    parts = rest.split("/")
    if kind == "src":
        binaries = [f"{crate}/{root}" for root in ROOTS]
    elif len(parts) == 1:
        return crate, [path], []
    else:
        binaries, parts = [f"{crate}/tests/{parts[0]}/main.rs"], parts[1:]
    if parts[-1] in ("mod", "main", "lib"):
        parts = parts[:-1]
    return crate, binaries, parts


def by_file(path, listing):
    found = module(path)
    if not found:
        return []
    crate, binaries, parts = found
    mine = [(binary, name) for binary, name in listing if binary in binaries]
    beside = [name for _, name in mine if name.split("::")[: len(parts)] == parts]
    if len(beside) > MANY and path.startswith(f"{crate}/src/"):
        return [name for name in beside if name.split("::")[len(parts) : -1] in ([], ["tests"])]
    if beside or not parts:
        return beside
    return [name for _, name in mine if holds(name, parts[-1:])]


def naming(path):
    """What a file that names this one writes of it: its last two parts, or a folder of it that is deep
    enough to be its own."""
    parts = path.split("/")
    keys = ["/".join(parts[-2:])] if len(parts) > 1 else [path]
    keys += ["/".join(parts[:end]) for end in range(3, len(parts))]
    return keys


def sharing(path, listing, sources):
    """The tests of the binaries that declare the module of this file, which is in `tests/` and in none."""
    found = re.fullmatch(r"(crates/[^/]+/tests)/([^/]+)/.+\.rs", path)
    if not found:
        return []
    declared = re.compile(rf"^(pub )?mod {re.escape(found[2])};", re.MULTILINE)
    binaries = {
        source
        for source, text in sources.items()
        if re.fullmatch(rf"{re.escape(found[1])}/[^/]+(/main)?\.rs", source) and declared.search(text)
    }
    return [name for binary, name in listing if binary in binaries]


def by_naming(path, listing, sources):
    keys = naming(path)
    chosen = []
    for source, text in sources.items():
        if any(key in text for key in keys):
            chosen += by_file(source, listing)
    return chosen


def main(listed, asked):
    listing = []
    for line in pathlib.Path(listed).read_text().splitlines():
        binary, _, name = line.partition("\t")
        if name:
            listing.append((binary, name))
    sources = {
        source.relative_to(ROOT).as_posix(): source.read_text(errors="replace")
        for source in sorted((ROOT / "crates").rglob("*.rs"))
    }
    rules = [line.strip() for line in EVERYWHERE.read_text().splitlines()]
    rules = [line for line in rules if line and not line.startswith("#")]
    beside = {}
    for line in rules:
        if ": " in line:
            path, _, names = line.partition(": ")
            beside[path] = names.split()
    rules = [line for line in rules if ": " not in line]
    # Each is checked, as a rule is, though few pull requests take it.
    for path, names in beside.items():
        for name in names:
            if not (NAME.fullmatch(name) and any(holds(test, name.split("::")) for _, test in listing)):
                fail(f"{name} of {path} in tools/everywhere.txt has no test")
    asked = [*asked, *(name for what in asked for name in beside.get(what, []))]
    chosen = {}
    for what in [*rules, *asked]:
        if FILE.fullmatch(what):
            took = (
                by_file(what, listing)
                or sharing(what, listing, sources)
                or by_naming(what, listing, sources)
            )
            if not took and what in rules:
                fail(f"{what} of tools/everywhere.txt has no test")
        elif NAME.fullmatch(what):
            took = [name for _, name in listing if holds(name, what.split("::"))]
            if not took:
                fail(f"no test is named {what}")
        else:
            fail(f'"{what}" is neither a file nor a name')
        kind = "rule" if what in rules else "asked"
        print(f"{kind} {what}: {len(set(took))} tests", file=sys.stderr)
        chosen.update(dict.fromkeys(took))
    print("\n".join(chosen))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        fail("usage: changed-tests.py <listing> [<file or name>...]")
    main(sys.argv[1], sys.argv[2:])
