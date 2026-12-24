//! Temporary: what the checker of types can find.
use std::process::Command;
use std::{env, fs};

#[test]
fn probe() {
    let Some(checker) = env::var_os("KASSETS_LUAU_LSP") else {
        return;
    };
    let around = tempfile::tempdir().unwrap();
    let keep = "declare keep: <N>(name: N) -> N\ndeclare pair: <N>(name: N) -> { name: N, value: number }\n";
    let definitions = [
        ("generic", keep.to_owned()),
        (
            "type function",
            format!(
                "{keep}type function same(of)\n\treturn of\nend\ndeclare through: <N>(name: N) -> same<N>\n"
            ),
        ),
        ("options", kassets_script::api::types_now()),
    ];
    let scripts = [
        ("keep", "--!strict\nlocal x: number = keep('width')\nreturn x".to_owned()),
        ("pair", "--!strict\nlocal x: number = pair('width').name\nreturn x".to_owned()),
        ("through", "--!strict\nlocal x: number = through('width')\nreturn x".to_owned()),
        ("options in a variable", "--!strict\nlocal soft = { round = 0.1 }\nreturn ka.box(1, 1, 1, soft)".to_owned()),
        ("options of a type", "--!strict\nlocal soft: { round: number } = { round = 0.1 }\nreturn ka.box(1, 1, 1, soft)".to_owned()),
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
