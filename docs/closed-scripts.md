# How a script is closed in

A script in Luau may come with a project that somebody else made. `kassets-script` runs it and takes
[the model it gives back](scripts.md#in-the-code), or plain values: texts, numbers, booleans, vectors,
lists, tables under names. Whatever is written in it, it does that or it fails.

It takes a `Runnable`, which only [the check of the trusted projects](scripts.md#the-list-of-the-trusted-projects)
gives. The commands run it through that check: [`ka inspect`, `render` and `validate`](cli.md#a-script).

## What bounds it

| What | Limit |
|---|---|
| Time, all the scripts it asks for included | 5 seconds, a limit the caller sets |
| Memory of its values | 256 MiB, a limit the caller sets |
| Shapes | 2,000,000 triangles and 1 GiB, limits the caller sets, counted before each is made and never given back. The parts, the materials and the settings are counted there too |
| What the meshes of a model hold | The triangles and the memory of the shapes, once more. A part that is there twice counts once, a shape in two parts twice, a part that is mirrored once more |
| Triangles that a model shows | 10,000,000, a limit the caller sets, counted as each part is made. A part that is there twice counts twice |
| Texts it gives back | The same as its values |
| Values it gives back | 2,000,000, and 100 tables inside each other. A table counts each time it is met |
| One script | 1 MiB. The reader of Luau takes some hundred times that, by estimate, which is not counted |
| Scripts asked for | 100 |
| What is looked for in a text | The length of the one by that of the other: 268,435,456 |
| Threads left behind | 2, or the runs of movements that were on their way at once, as many as there are cores at most: see [below](#a-stop-that-is-not-seen) |

## The doors

What a script finds is a list in `given.rs`, of names: what a new version of Luau brings stays closed
until it is written there. Each line has its test, in `tests/doors.rs`, `tests/running.rs` or `tests/hostile.rs`.

| Door | |
|---|---|
| Files, network, processes | Luau has none. `require` is the only function that reads, and it reads scripts |
| `require` | Through the same `Folder` as the files of a model: not by `..`, an absolute path, an address or a link. Each script is read once, and a circle is an error |
| The textures of a material | Through the same `Folder` too. Their names are looked for, and nothing in them is read but whether Git LFS brought them |
| `ka.file`, in `tests/placed_file.rs` | Through the same `Folder` too, a `.glb`, `.gltf` or `.fbx` alone. Read by the readers of the files, with their limits and what is left of the time, the memory and the triangles of the run, once, 100 files at most. Its pictures are those that the reader finds in the project. An error says no path out of the project |
| `placed` of `ka.model`, in `tests/by_hand.rs` | Through the same `Folder` too, a `.placed.toml` alone, by its own name and by that of the file that a link leads to, 1 MiB at most. What it puts down goes by the doors of `require` and of `ka.file`, with their limits |
| `ka`, and what it gives | Read-only. The metatables are not shown |
| Options and lists given to `ka` | Plain ones: a metatable is refused, and nothing of the script runs while they are read |
| The function given to `:warp` | The stop is looked for at each point. It cannot yield, nor make anything |
| Parts that hold each other twice, 60 times over | Counted as they are made |
| The clock: `os` | Not given |
| `debug`, `getfenv`, `setfenv`, `_G`, `newproxy`, `collectgarbage`, `gcinfo`, `print` | Not given |
| The calls that run, which Kassets notes [for the lines of a part](scripts.md#the-lines-of-a-part) | Read from outside of the script, which is given none of them. They count with its shapes |
| Code made while it runs: `loadstring` | Not given |
| Compiled code, which the machine of Luau runs without checking it | A file is always read as a text, and compiled here |
| The libraries, and the metatable of the texts and of the vectors | Read-only |
| The globals | Each script has its own over the shared ones, which are read-only |
| `__gc` | Luau does not have it |
| A stop, or a lack of memory, that is caught (`pcall`, `xpcall`, a coroutine) | The stop comes again at the next place where it is seen. Memory stays bounded |
| Recursion: functions, metamethods, coroutines, patterns, `sort` | Counted by Luau: "stack overflow". The thread of the script has a stack of 64 MiB |
| Recursion in what is written: `((((…` | Refused by the reader of Luau |
| `find`, `match`, `gmatch`, `gsub`, `split` on two long texts | The limit above: one call could last for hours, and no stop is seen in it |
| Patterns that try everything | A stop is seen at each try |
| `sort` of long texts, `split` in very many | Done in Luau, where a stop is seen |
| `string.pack`, `string.unpack` | Not given: one call makes a million texts. `buffer` does the same |
| `string.rep`, `table.create`, `buffer.create`, `concat` | The memory is refused before it is taken |
| An error that is not a text, or that is very long, or holds what acts on a terminal | Said in words, on one line, in 300 characters |
| A value that is not plain, holds itself, or is too deep | An error that says where it is |
| A place outside a `buffer` | Checked by Luau |

## How far a script reads

It reads scripts, textures, [the variants and the files it places](assemblies.md#with-settings-a-variant-or-a-file) and the
[places given by hand](assemblies.md#places-given-by-hand) of its project, and nothing else: `Folder` refuses what leaves it. So what the project
is says how far that goes. It is [the same for the window and the commands](variants.md#the-root-of-the-project).

**In a Git repository where Kassets keeps nothing yet, the project is the whole repository**, not the folder of the
script. What that opens:

- A script that is named, `ka render furniture/chair.kasset`, may ask for the other scripts of the repository and name
  its textures, hidden folders included. From the folder alone, `../` was refused.
- What it asks for runs with it, wherever it is in the repository.
- A yes to the question of the window, or `ka trust`, is for all the scripts of the repository. The question and the
  command say that folder.

What it does not open:

- A variant is asked for by the name of its file in `kassets/variants/`, which is no path. One behind a link is not
  read, and none of its pictures out of the project is. Only its own script gets it.
- A file that is placed is a model of the project, written with its extension. The records of the exports are read to
  refuse one that a script made, but only when they are in the folder that the script reads.
- It reads no other kind of file, writes nothing and has no network: the doors above are the same.
- A folder that keeps something of Kassets is still a project of its own, and its scripts do not leave it.
- A repository inside another one, a submodule or a worktree, is not left.
- The home folder, what holds it, and a folder where every user writes are never taken for the project because of a
  `.git`: it stays the folder of the script.
- [A folder that was trusted](scripts.md#the-list-of-the-trusted-projects) does not make its repository trusted: it is asked.

`--folder furniture` closes it again: the script then reads that folder only, unless one around it keeps something of
Kassets.

## A stop that is not seen

Luau looks for a stop at each call, each return and each turn of a loop, and at each try of a pattern.
What lies between two of these is not interrupted:

- **One function of a library.** Those that are given do a work that follows the memory they work on.
- **Lines without a call nor a loop.** `t = s .. s` on a long text, on each line of a script of 1 MiB,
  lasts for some twenty minutes, by estimate: 20,000 of them took more than three.
- **The reading of the script**, bounded by its size.
- **One shape**, bounded by its triangles.

So a script has a thread of its own, and whoever runs it is always answered. Two seconds after a stop
that is not seen, the thread is left to itself: it ends with its work, or with the program. While two of
them have not ended, no other script is started, and the error says so. The runs of [a movement](movements.md#how-the-places-are-noted)
that go at once have all started before one of them is left, so as many may be left together. To end one at once
would take a process of its own.

The scripts and Kassets share one memory. A fault in the machine of Luau, which is written in C++,
would be a fault in Kassets: the [fuzzing](hostile-files.md#fuzzing) looks for one.

## The same thing each time

| | |
|---|---|
| Maths | `sin`, `^`, `log`… are those of the `libm` crate, in the compiler of Luau as in its machine: the last digit of the system's changes with its version and with the processor. `.cargo/config.toml` builds Luau so, and the crate does not build without it |
| Random numbers | Those of `math.random` always start from the same number. `math.randomseed` is not given. One of [`ka.random`](scripts.md#a-number-of-chance) is made from what it is given, and from nothing else |
| The order of a table | The same for keys that are texts, numbers, booleans or vectors |
| `tostring` of a table or a function | `table`, `function`: without its address |
| Time | A slow machine may refuse what another one runs: that is an error, never another value |

**One thing is not the same**: the order of a table whose *keys* are tables, functions, coroutines or
buffers. It follows their addresses, and Luau has no other. A list, or keys that are texts, keep theirs.

## What it weighs

2.0 MB of the binary (4 %), or 0.8 MB of the archive. It needs `libstdc++.so.6` of GCC 11 or later, which
`tools/packages.sh run` installs. The version of glibc it asks for stays 2.35.

`mlua`, `mlua-sys` and Luau are under the MIT licence, `libm` too.
