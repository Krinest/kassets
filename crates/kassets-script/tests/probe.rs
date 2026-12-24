//! Temporary: what the checker of types can find.
use std::process::Command;
use std::{env, fs};

#[test]
fn probe() {
    let Some(checker) = env::var_os("KASSETS_LUAU_LSP") else {
        return;
    };
    let around = tempfile::tempdir().unwrap();
    let mut definitions = vec![("plain", kassets_script::api::types_now())];
    let nil = kassets_script::api::types_now().replace("? }?)", "?, [string]: nil }?)");
    definitions.push(("nil indexer", nil));
    let known = kassets_script::api::types_now()
        .replace(
            "declare extern type Setting with\nend",
            "export type Setting<N> = { __name: N }",
        )
        .replace("length: (name: string", "length: <N>(name: N")
        .replace(
            "note: string? }) -> Setting,",
            "note: string? }) -> Setting<N>,",
        )
        .replace(
            "note: string? }?) -> Setting,",
            "note: string? }?) -> Setting<string>,",
        );
    let known = format!(
        "{known}\ntype function named(list)\n\tlocal made = types.newtable()\n\tprint(tostring(list.tag))\n\tlocal of = list:indexer() if of then print(of.readresult.tag) end\n\treturn made\nend\ndeclare model: <S>(options: {{ settings: S, make: (s: named<S>) -> Part }}) -> Model\n"
    );
    definitions.push(("type function", known));
    let head = "--!strict\n";
    let model = |s: &str, body: &str| {
        format!(
            "{head}return ka.model({{ version = 1, settings = {{ ka.length('width', 1, {{ min = 0, max = 2 }}), ka.switch('arms', true) }},\nmake = function({s})\n{body}\nreturn ka.part('a', {{ ka.box(1, 1, 1) }})\nend }})\n"
        )
    };
    let scripts = [
        ("right", model("s", "local _ = s.width")),
        ("widht", model("s", "local _ = s.widht")),
        (
            "widht typed",
            model("s: { width: number, arms: boolean }", "local _ = s.widht"),
        ),
        (
            "right typed",
            model("s: { width: number, arms: boolean }", "local _ = s.width"),
        ),
        (
            "typed calculation",
            model(
                "s: { width: number, arms: boolean }",
                "local _ = s.arms * 2",
            ),
        ),
        ("bxo", format!("{head}local _ = ka.bxo(1, 1, 1)")),
        (
            "rond",
            format!("{head}local _ = ka.box(1, 1, 1, {{ rond = 0.1 }})"),
        ),
        (
            "round is a text",
            format!("{head}local _ = ka.box(1, 1, 1, {{ round = 'a' }})"),
        ),
        (
            "round right",
            format!("{head}local _ = ka.box(1, 1, 1, {{ round = 0.1 }})"),
        ),
        ("no depth", format!("{head}local _ = ka.box(1, 1)")),
        (
            "no min",
            format!("{head}local _ = ka.length('a', 1, {{ max = 1 }})"),
        ),
        (
            "paint a text",
            format!("{head}local _ = ka.box(1, 1, 1):paint('#fff')"),
        ),
        (
            "paint a setting",
            format!("{head}local _ = ka.box(1, 1, 1):paint(ka.switch('a', true))"),
        ),
        (
            "named a shape",
            format!("{head}local _ = ka.box(1, 1, 1):named('a')"),
        ),
        (
            "turn up",
            format!("{head}local _ = ka.box(1, 1, 1):turn('up', 90)"),
        ),
        (
            "open",
            format!("{head}local _ = ka.skin({{}}, {{ open = 'top' }})"),
        ),
        (
            "move with a dot",
            format!("{head}local _ = ka.box(1, 1, 1).move(1, 1, 1)"),
        ),
        (
            "make gives a shape",
            format!(
                "{head}return ka.model({{ version = 1, make = function(s) return ka.box(1, 1, 1) end }})"
            ),
        ),
        (
            "no version",
            format!("{head}return ka.model({{ make = function(s) return ka.point('a') end }})"),
        ),
        (
            "two numbers",
            format!(
                "{head}local _ = ka.swept({{ {{ 1, 2 }} }}, {{ side = {{ 1, 0, 0 }}, width = 1, height = 1 }})"
            ),
        ),
        ("print", format!("{head}print(os.clock())")),
        (
            "warp gives two",
            format!("{head}local _ = ka.box(1, 1, 1):warp(function(x, y, z) return x, y end)"),
        ),
        (
            "mixed",
            format!(
                "{head}local t = {{}}\ntable.insert(t, ka.box(1, 1, 1))\ntable.insert(t, ka.point('a'))\nlocal _ = ka.part('a', t)"
            ),
        ),
        (
            "function model",
            format!(
                "{head}return model({{ settings = {{ ka.length('width', 1, {{ min = 0, max = 2 }}) }}, make = function(s) local _ = s.widht return ka.point('a') end }})"
            ),
        ),
        (
            "own type",
            format!("{head}type Point = {{ x: number }}\nlocal p: Point = {{ x = 1 }}\nreturn p"),
        ),
    ];
    for (which, text) in &definitions {
        println!("== {which}");
        let file = around.path().join("ka.d.luau");
        fs::write(&file, text).unwrap();
        for new in [false, true] {
            for (name, script) in &scripts {
                let path = around.path().join("it.luau");
                fs::write(&path, script).unwrap();
                let out = Command::new(&checker)
                    .current_dir(around.path())
                    .args(["analyze", "--platform=standard"])
                    .arg(format!("--flag:LuauSolverV2={new}"))
                    .arg(format!("--definitions={}", file.display()))
                    .arg("it.luau")
                    .output()
                    .unwrap();
                let text = [out.stdout, out.stderr].concat();
                println!(
                    "-- new={new} {name}: {:?}\n{}",
                    out.status.code(),
                    String::from_utf8_lossy(&text)
                );
            }
        }
    }
}
