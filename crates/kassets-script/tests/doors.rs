//! The ways out of a script, each tried by one that wants to do harm. The list is in
//! `docs/closed-scripts.md`.

mod common;

use std::fs;
use std::time::{Duration, Instant};

use common::{Project, assert_error, error_of, holds, value_of};
use kassets_script::{ScriptErrorKind, Value};

#[test]
fn a_script_reaches_nothing_outside() {
    // What reads, writes, tells the time, loads code, or looks at the program itself.
    holds(
        "local found = { io, os, debug, package, _G, shared, script, getfenv, setfenv, load, loadstring,
            loadfile, dofile, module, collectgarbage, gcinfo, newproxy, print, _VERSION,
            math.randomseed, string.pack, string.unpack, string.dump, require == nil or nil }
        return next(found) == nil",
    );

    let project = Project::new(&[
        ("inside.luau", "return 1"),
        ("parts/up.luau", "return require('../inside')"),
        ("up.luau", "require('../secret')"),
        ("deep.luau", "require('parts/../../secret')"),
        ("windows.luau", "require('..\\\\secret')"),
        ("sister.luau", "require('../project-secret/secret')"),
        ("home.luau", "require('~/secret')"),
        ("address.luau", "require('file:///etc/hostname')"),
        ("web.luau", "require('https://example.com/a')"),
        ("drive.luau", "require('C:/secret')"),
        ("null.luau", "require('inside.luau\\0.png')"),
        ("folder.luau", "require('folder')"),
        ("folder.luau.d/a", ""),
        ("link.luau", "require('linked')"),
        ("through.luau", "require('out/secret')"),
        (
            "caught.luau",
            "local fine, value = pcall(require, '../secret')\nreturn not fine",
        ),
        ("other.luau", "require('notes.txt')"),
        ("notes.txt", "return 1"),
    ]);
    let around = project.around.path();
    fs::write(around.join("secret.luau"), "return 'secret'").unwrap();
    fs::create_dir(around.join("project-secret")).unwrap();
    fs::write(around.join("project-secret/secret.luau"), "return 'secret'").unwrap();
    assert_eq!(project.run("parts/up.luau"), Ok(Value::Number(1.0)));
    assert_eq!(project.run("caught.luau"), Ok(Value::Bool(true)));
    let absolute = format!("require('{}')", around.join("secret.luau").display());
    project.write("absolute.luau", absolute.as_bytes());
    for name in ["up", "deep", "windows", "sister", "drive", "absolute"] {
        let error = project.run(&format!("{name}.luau")).unwrap_err();
        assert_error(&error, ScriptErrorKind::Unreadable, Some(1), "outside");
    }
    for name in ["home", "null", "other"] {
        let error = project.run(&format!("{name}.luau")).unwrap_err();
        assert_eq!(error.kind, ScriptErrorKind::Unreadable, "{name}: {error}");
    }
    for name in ["address", "web"] {
        let error = project.run(&format!("{name}.luau")).unwrap_err();
        assert_error(&error, ScriptErrorKind::Unreadable, Some(1), "address");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let inside = around.join("project");
        symlink(around.join("secret.luau"), inside.join("linked.luau")).unwrap();
        symlink(around, inside.join("out")).unwrap();
        for name in ["link", "through"] {
            let error = project.run(&format!("{name}.luau")).unwrap_err();
            assert_error(&error, ScriptErrorKind::Unreadable, Some(1), "outside");
        }
        // The one that is run too.
        let error = project.run("linked.luau").unwrap_err();
        assert_error(&error, ScriptErrorKind::Unreadable, None, "outside");
        // A file that never ends.
        symlink("/dev/zero", inside.join("endless.luau")).unwrap();
        assert!(project.run("endless.luau").is_err());
    }
    let error = project.run("../secret.luau").unwrap_err();
    assert_error(&error, ScriptErrorKind::Unreadable, None, "outside");
}

#[test]
fn what_scripts_share_cannot_be_changed() {
    holds(
        "local words = getmetatable('')
        local tries = {
            function() string.rep = nil end,
            function() rawset(string, 'rep', 1) end,
            function() table.clear(math) end,
            function() table.insert(table, 1) end,
            function() setmetatable(string, {}) end,
            function() table.move({ 1 }, 1, 1, 1, bit32) end,
            function() words.__index = {} end,
            function() rawset(words, '__index', {}) end,
            function() table.clear(words) end,
            function() getmetatable(vector.zero).__index = 1 end,
        }
        for at, try in tries do
            if pcall(try) then error('the try ' .. at .. ' went through') end
        end
        return string.rep('a', 2) == 'aa' and ('a'):upper() == 'A'",
    );
    // What a script hides of its own stays its own.
    let project = Project::new(&[
        (
            "main.luau",
            "string = { rep = 1 }\nmath = nil\nreturn require('other')",
        ),
        ("other.luau", "return string.rep('a', 2) .. math.abs(-1)"),
    ]);
    assert_eq!(project.run("main.luau"), Ok(Value::Text("aa1".into())));
}

/// Code already compiled is not checked by the machine that runs it.
#[test]
fn compiled_code_is_not_run() {
    let project = Project::new(&[]);
    let compiled = mlua::chunk::Compiler::new().compile("return 1").unwrap();
    project.write("main.luau", &compiled);
    let error = project.run("main.luau").unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::NotUnderstood, "{error}");
    project.write("asks.luau", b"return require('main')");
    let error = project.run("asks.luau").unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::NotUnderstood, "{error}");
}

#[test]
fn an_error_that_is_not_a_text_is_said() {
    for script in [
        "error()",
        "error({})",
        "error(function() end)",
        "error(coroutine.create(function() end))",
        "error(vector.one)",
        "error(setmetatable({}, { __tostring = function() return {} end }))",
        "error(setmetatable({}, { __tostring = function() error({}) end }))",
        "error(setmetatable({}, { __metatable = false }))",
        "error('\\0\\27[31m\\n\\xff')",
        "error('\\nstack traceback:\\n\\t@9:9: in function')",
        "error('@4000000000:99999999999: a', 0)",
        "xpcall(error, function() error({}) end) error(select(2, pcall(require, 'a')))",
        "xpcall(error, error) error(string.rep('a', 5e7))",
    ] {
        let error = error_of(script);
        println!("{error}");
        assert_ne!(error.kind, ScriptErrorKind::NotRun, "{script}: {error}");
        assert!(!error.what.is_empty(), "{script}");
        assert!(error.what.len() < 2000, "{script}");
        assert!(!error.what.contains("0x"), "{script}: {error}");
        assert!(!error.what.contains(char::is_control), "{script}: {error}");
    }
}

/// The machine of Luau, its reader and what surrounds them all take a stack.
#[test]
fn recursion_ends_with_an_error() {
    for (script, what) in [
        (
            "local function f() return 1 + f() end return f()",
            "stack overflow",
        ),
        (
            "local t = {} setmetatable(t, { __index = function(_, k) return t[k] end }) return t.a",
            "overflow",
        ),
        (
            "local t = {} setmetatable(t, { __index = t }) return t.a",
            "loop",
        ),
        (
            "local function f() return coroutine.wrap(f)() end return f()",
            "overflow",
        ),
        (
            "local function f(s) return string.gsub(s, 'a', f) end return f('a')",
            "overflow",
        ),
        (
            "local function f() table.sort({ 1, 2 }, f) end f()",
            "overflow",
        ),
        (
            "return string.match(string.rep('a', 1e3), string.rep('a?', 1e5) .. 'b')",
            "too complex",
        ),
        ("return #{ table.unpack(table.create(5e6, 0)) }", "too many"),
    ] {
        let error = error_of(script);
        assert_eq!(error.kind, ScriptErrorKind::Failed, "{script}: {error}");
        assert!(error.what.contains(what), "{script}: {error}");
    }
    // As deep as the size of a script lets it be.
    let deep = |before: &str, open: &str, middle: &str, close: &str| {
        let depth = 1_000_000 / (open.len() + close.len());
        format!(
            "{before}{}{middle}{}",
            open.repeat(depth),
            close.repeat(depth)
        )
    };
    let nested = |open: &str, close: &str| deep("return ", open, "1", close);
    for script in [
        nested("(", ")"),
        nested("{", "}"),
        nested("- ", ""),
        nested("not ", ""),
        nested("function() return ", " end"),
        nested("1 .. ", ""),
        nested("2 ^ ", ""),
        nested("`{", "}`"),
        nested("if a then 1 else ", ""),
        deep("local a: ", "{", "number", "}"),
        deep("", "do ", "", "end "),
        deep("return a", ".a", "", ""),
        deep("return a", "()", "", ""),
    ] {
        let error = error_of(&script);
        println!("{error}");
        assert!(
            matches!(
                error.kind,
                ScriptErrorKind::NotUnderstood | ScriptErrorKind::Failed
            ),
            "{error}"
        );
    }
    // One that is caught goes on.
    holds("local function f() return 1 + f() end return not pcall(f)");
}

/// Nothing sees the stop inside a function of the machine: none may last.
#[test]
fn one_long_call_is_stopped_too() {
    let long = "local a = string.rep('a', 6e7) local b = string.rep('a', 3e7) .. 'b' ";
    for script in [
        // Each place of the text is compared with all that is looked for.
        "return string.find(a, b, 1, true)",
        "return string.find(a, b)",
        "return string.match(a, b)",
        "return string.gsub(a, b, '')",
        "return string.split(a, b)",
        "for _ in string.gmatch(a, b) do end",
        "return a:find(b, 1, true)",
        // Patterns that try everything.
        "return string.find(a, '.-.-.-.-.-b')",
        "return string.find(a, '(.*)(.*)(.*)(.*)b')",
        "return string.match(a, '[' .. string.rep('b', 1e4) .. ']*c')",
        "return string.match(a, '%f[b]%f[b]b')",
        "return string.find(string.rep('(', 1e7), '%b()')",
        // Texts that differ by their end only, compared by a sort.
        "local all = {} for at = 1, 2e6 do all[at] = if at % 2 == 0 then a else a .. '' end
         all[1] = string.sub(a, 1, -2) .. 'b' table.sort(all)",
        // Very many small texts, and ranges of nothing.
        "for _ = 1, 1e3 do string.split(string.sub(a, 1, 1e7), 'a') end",
        "for _ = 1, 1e4 do table.move({}, 1, 2147483646, 1, {}) end",
        "for _ = 1, 1e4 do table.concat({}, '', 1, 0) utf8.len(a) string.reverse(a) end",
        "local t = table.create(1e7, 1) while true do table.sort(t) end",
        "local t = table.create(4e6, 1) while true do table.insert(t, 1, 1) table.remove(t, 1) end",
    ] {
        let mut project = Project::new(&[("main.luau", &format!("{long}{script}"))]);
        project.limits.time = Duration::from_millis(1500);
        let start = Instant::now();
        let ended = project.run("main.luau");
        let took = start.elapsed();
        let how = ended.map_err(|error| error.kind);
        println!("{took:?}, {:?} for: {script}", how.as_ref().err());
        assert_ne!(how, Err(ScriptErrorKind::NotRun), "{script}");
        // Under the time after which its thread would have been left to itself.
        assert!(took < Duration::from_millis(3000), "{took:?}: {script}");
    }
}

#[test]
fn nothing_is_run_after_the_script() {
    holds(
        "local called = false
        local function mark() called = true end
        for _ = 1, 1e5 do setmetatable({}, { __gc = mark, __close = mark, __mode = 'k' }) end
        return not called",
    );
}

#[test]
fn a_place_outside_a_buffer_is_an_error() {
    holds(
        "local b = buffer.create(8)
        local tries = {
            function() buffer.readu8(b, 8) end,
            function() buffer.readf64(b, 1) end,
            function() buffer.readu8(b, -1) end,
            function() buffer.writeu32(b, 4294967295, 1) end,
            function() buffer.readu8(b, 0 / 0) end,
            function() buffer.fill(b, 4, 0, 5) end,
            function() buffer.copy(b, 0, b, 4, 8) end,
            function() buffer.readstring(b, 0, 2147483647) end,
            function() buffer.create(-1) end,
            function() buffer.readbits(b, 60, 32) end,
        }
        for at, try in tries do
            if pcall(try) then error('the try ' .. at .. ' went through') end
        end
        return true",
    );
}

/// What Kassets puts between a script and Luau behaves as what it replaces.
#[test]
fn the_functions_that_are_replaced_do_the_same() {
    holds(
        "local function same(a, b) return table.concat(a, '|') == b end
        assert(same(string.split('a,b,,c'), 'a|b||c'))
        assert(same(string.split('a, b', ', '), 'a|b'))
        assert(same(string.split('abc', ''), 'a|b|c'))
        assert(same(string.split('', ','), ''))
        assert(#string.split('', '') == 0 and #string.split('') == 1)
        assert(same({ string.find('a.b', '.', 2, true) }, '2|2'))
        assert(same({ string.find('abc', '(b)(c)') }, '2|3|b|c'))
        assert(same({ ('abc'):match('^(a)(b)') }, 'a|b'))
        assert(same({ string.gsub('aaa', 'a', 'b', 2) }, 'bba|2'))
        assert(string.gsub('abc', '%w', { a = '1', b = false }) == '1bc')
        assert(string.gsub('abc', '%w', string.upper) == 'ABC')
        local all = {}
        for key, value in string.gmatch('a=1, b=2', '(%w+)=(%w+)') do table.insert(all, key .. value) end
        assert(same(all, 'a1|b2'))
        local list = { 3, 1, 2 }
        table.sort(list) assert(same(list, '1|2|3'))
        table.sort(list, function(a, b) return a > b end) assert(same(list, '3|2|1'))
        assert(not pcall(table.sort, { 1, 'a' }) and not pcall(string.split, {}))
        assert(tostring(1) == '1' and tostring(nil) == 'nil' and tostring('a') == 'a')
        assert(tostring(setmetatable({}, { __tostring = function() return 'leg' end })) == 'leg')
        assert(string.format('%d %s %5.2f %q %*', 1, 'a', 2.5, 'b', nil) == '1 a  2.50 \"b\" nil')
        return true",
    );
    assert!(value_of("return tostring()").is_err());
}
