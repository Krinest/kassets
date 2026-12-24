//! What a script finds when it starts. The names are listed: what a new version of Luau brings is
//! closed until someone opens it here. `require` and `ka`, which are ours, are given to each script
//! by `scripts.rs`: the functions of `ka` are listed in `api.rs`.

use mlua::chunk::{ChunkMode, Compiler};
use mlua::{Function, Lua, LuaOptions, Result, StdLib, Table, Value};

/// The functions of Luau that are given, by their library. Those without one come first.
const GIVEN: [(&str, &[&str]); 9] = [
    (
        "",
        &[
            "assert",
            "error",
            "getmetatable",
            "ipairs",
            "next",
            "pairs",
            "pcall",
            "rawequal",
            "rawget",
            "rawlen",
            "rawset",
            "select",
            "setmetatable",
            "tonumber",
            "tostring",
            "type",
            "typeof",
            "unpack",
            "xpcall",
        ],
    ),
    (
        "bit32",
        &[
            "arshift", "band", "bnot", "bor", "btest", "bxor", "byteswap", "countlz", "countrz",
            "extract", "lrotate", "lshift", "replace", "rrotate", "rshift",
        ],
    ),
    (
        "buffer",
        &[
            "copy",
            "create",
            "fill",
            "fromstring",
            "len",
            "readbits",
            "readf32",
            "readf64",
            "readi16",
            "readi32",
            "readi8",
            "readstring",
            "readu16",
            "readu32",
            "readu8",
            "tostring",
            "writebits",
            "writef32",
            "writef64",
            "writei16",
            "writei32",
            "writei8",
            "writestring",
            "writeu16",
            "writeu32",
            "writeu8",
        ],
    ),
    (
        "coroutine",
        &[
            "close",
            "create",
            "isyieldable",
            "resume",
            "running",
            "status",
            "wrap",
            "yield",
        ],
    ),
    (
        "math",
        &[
            "abs", "acos", "asin", "atan", "atan2", "ceil", "clamp", "cos", "cosh", "deg", "e",
            "exp", "floor", "fmod", "frexp", "huge", "isfinite", "isinf", "isnan", "ldexp", "lerp",
            "log", "log10", "map", "max", "min", "modf", "nan", "noise", "phi", "pi", "pow", "rad",
            "random", "round", "sign", "sin", "sinh", "sqrt", "sqrt2", "tan", "tanh", "tau",
        ],
    ),
    // Without `pack` and `unpack`: each text they make is compared with all those of the same mark,
    // and one call makes a million of them. A buffer does the same.
    (
        "string",
        &[
            "byte", "char", "find", "format", "gmatch", "gsub", "len", "lower", "match", "rep",
            "reverse", "split", "sub", "upper",
        ],
    ),
    (
        "table",
        &[
            "clear", "clone", "concat", "create", "find", "freeze", "insert", "isfrozen", "move",
            "pack", "remove", "sort", "unpack",
        ],
    ),
    (
        "utf8",
        &["char", "charpattern", "codepoint", "codes", "len", "offset"],
    ),
    (
        "vector",
        &[
            "abs",
            "angle",
            "ceil",
            "clamp",
            "create",
            "cross",
            "dot",
            "floor",
            "lerp",
            "magnitude",
            "max",
            "min",
            "normalize",
            "one",
            "sign",
            "zero",
        ],
    ),
];

/// The name of the prelude in what Luau says of a place.
const PRELUDE: &str = "=prelude";

/// Luau, and the table of what is given to a script.
pub fn machine(seed: u32) -> Result<(Lua, Table)> {
    // Neither `os` nor `debug`: they tell the time, and look at the functions of others.
    let libraries = StdLib::COROUTINE
        | StdLib::TABLE
        | StdLib::STRING
        | StdLib::UTF8
        | StdLib::BIT
        | StdLib::MATH
        | StdLib::BUFFER
        | StdLib::VECTOR;
    let lua = Lua::new_with(libraries, LuaOptions::default())?;
    let globals = lua.globals();
    // Its start is else made of the time and of an address.
    let start: Function = globals.get::<Table>("math")?.get("randomseed")?;
    start.call::<()>(i64::from(seed.cast_signed()))?;
    load(&lua, include_str!("prelude.luau"), PRELUDE, None)?.call::<()>(())?;

    let is_library = |name: &str| GIVEN.iter().any(|(library, _)| *library == name);
    keep_only(&globals, |name| {
        is_library(name) || GIVEN[0].1.contains(&name)
    })?;
    for (library, names) in &GIVEN[1..] {
        keep_only(&globals.get(*library)?, |name| names.contains(&name))?;
    }
    // The libraries, what the texts share and the globals can no longer be changed.
    lua.sandbox(true)?;
    Ok((lua, globals))
}

fn keep_only(table: &Table, is_given: impl Fn(&str) -> bool) -> Result<()> {
    let names = table.pairs::<String, Value>().map(|pair| Ok(pair?.0));
    for name in names.collect::<Result<Vec<_>>>()? {
        if !is_given(&name) {
            table.raw_set(name, Value::Nil)?;
        }
    }
    Ok(())
}

/// The function a text is, from its source only: compiled code is run without being checked.
pub fn load(
    lua: &Lua,
    source: impl AsRef<[u8]>,
    name: &str,
    own: Option<Table>,
) -> Result<Function> {
    // The next level writes functions into those that call them, and a small text then becomes a huge
    // one.
    let compiler = Compiler::new().set_optimization_level(1).set_debug_level(1);
    let chunk = lua
        .load(compiler.compile(source)?)
        .set_name(name)
        .set_mode(ChunkMode::Binary);
    match own {
        Some(own) => chunk.set_environment(own),
        None => chunk,
    }
    .into_function()
}

/// The globals of one script: it reads what is given, and what it writes there stays its own.
pub fn globals_of_its_own(lua: &Lua, given: &Table) -> Result<Table> {
    let behind = lua.create_table()?;
    behind.raw_set("__index", given)?;
    behind.raw_set("__metatable", false)?;
    behind.set_readonly(true);
    let own = lua.create_table()?;
    own.set_metatable(Some(behind))?;
    // It is read by one script, once: the calls of the libraries may be found ahead.
    own.set_safeenv(true);
    Ok(own)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list here and the libraries say the same: a name that Luau no longer has is seen too.
    #[test]
    fn a_script_finds_what_is_listed_and_nothing_else() {
        let (_lua, given) = machine(0).unwrap();
        let names = |table: &Table| {
            let names = table.pairs::<String, Value>().map(|pair| pair.unwrap().0);
            let mut names: Vec<_> = names.collect();
            names.sort();
            names
        };
        let libraries = GIVEN.iter().map(|(library, _)| *library).skip(1);
        let mut wanted: Vec<_> = GIVEN[0].1.iter().copied().chain(libraries).collect();
        wanted.sort();
        assert_eq!(names(&given), wanted);
        assert!(given.is_readonly());
        for (library, own) in &GIVEN[1..] {
            let table: Table = given.get(*library).unwrap();
            assert_eq!(names(&table), *own, "{library}");
            assert!(table.is_readonly(), "{library}");
        }
    }
}
