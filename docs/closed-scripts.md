# How a script is closed in

A script in Luau may come with a project that somebody else made. `kassets-script` runs it and takes
[the model it gives back](scripts.md#in-the-code), or plain values: texts, numbers, booleans, vectors,
lists, tables under names. Whatever is written in it, it does that or it fails.

It takes a `Runnable`, which only [the check of the trusted projects](scripts.md#the-list-of-the-trusted-projects)
gives. Nothing calls it yet but its tests.

## What bounds it

| What | Limit |
|---|---|
| Time, all the scripts it asks for included | 5 seconds, a limit the caller sets |
| Memory of its values | 256 MiB, a limit the caller sets |
| Shapes | 2,000,000 triangles and 1 GiB, limits the caller sets, counted before each is made and never given back. The parts, the materials and the settings are counted there too |
| Triangles that a model shows | 2,000,000. A part that is there twice counts twice |
| Texts it gives back | The same as its values |
| Values it gives back | 2,000,000, and 100 tables inside each other. A table counts each time it is met |
| One script | 1 MiB. The reader of Luau takes some hundred times that, by estimate, which is not counted |
| Scripts asked for | 100 |
| What is looked for in a text | The length of the one by that of the other: 268,435,456 |
| Threads left behind | 2: see [below](#a-stop-that-is-not-seen) |

## The doors

What a script finds is a list in `given.rs`, of names: what a new version of Luau brings stays closed
until it is written there. Each line has its test, in `tests/doors.rs`, `tests/running.rs` or `tests/hostile.rs`.

| Door | |
|---|---|
| Files, network, processes | Luau has none. `require` is the only function that reads, and it reads scripts |
| `require` | Through the same `Folder` as the files of a model: not by `..`, an absolute path, an address or a link. Each script is read once, and a circle is an error |
| The textures of a material | Through the same `Folder` too. Their names are looked for, and nothing in them is read but whether Git LFS brought them |
| `ka`, and what it gives | Read-only. The metatables are not shown |
| Options and lists given to `ka` | Plain ones: a metatable is refused, and nothing of the script runs while they are read |
| The function given to `:warp` | The stop is looked for at each point. It cannot yield, nor make anything |
| Parts that hold each other twice, 60 times over | Counted as they are made |
| The clock: `os` | Not given |
| `debug`, `getfenv`, `setfenv`, `_G`, `newproxy`, `collectgarbage`, `gcinfo`, `print` | Not given |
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
them have not ended, no other script is started, and the error says so. To end one at once would take a
process of its own.

The scripts and Kassets share one memory. A fault in the machine of Luau, which is written in C++,
would be a fault in Kassets: the [fuzzing](hostile-files.md#fuzzing) looks for one.

## The same thing each time

| | |
|---|---|
| Maths | `sin`, `^`, `log`… are those of the `libm` crate, in the compiler of Luau as in its machine: the last digit of the system's changes with its version and with the processor. `.cargo/config.toml` builds Luau so, and the crate does not build without it |
| Random numbers | They always start from the same number. `math.randomseed` is not given |
| The order of a table | The same for keys that are texts, numbers, booleans or vectors |
| `tostring` of a table or a function | `table`, `function`: without its address |
| Time | A slow machine may refuse what another one runs: that is an error, never another value |

**One thing is not the same**: the order of a table whose *keys* are tables, functions, coroutines or
buffers. It follows their addresses, and Luau has no other. A list, or keys that are texts, keep theirs.

## What it weighs

Nothing for now: the binary does not hold it. Once it calls a script, it grows by 2.0 MB (4 %), or
0.8 MB in the archive, and needs `libstdc++.so.6` of GCC 11 or later, which `tools/packages.sh run` and
the README will have to name. The version of glibc it asks for stays 2.35.

`mlua`, `mlua-sys` and Luau are under the MIT licence, `libm` too.
