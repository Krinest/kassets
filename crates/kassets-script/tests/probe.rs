//! Temporary.
use std::process::Command;
use std::{env, fs};
#[test]
fn probe() {
    let Some(checker) = env::var_os("KASSETS_LUAU_LSP") else { return };
    let around = tempfile::tempdir().unwrap();
    let now = kassets_script::api::types();
    let with = |of: &str| now.replace("part: (name: string, things: Things) -> Part", &format!("part: {of}"));
    let ways = [
        ("overloads", with("((name: string, things: { Thing }) -> Part) & ((name: string, things: { Part }) -> Part) & ((name: string, things: { Shape }) -> Part)")),
        ("read", with("(name: string, things: { read Thing }) -> Part")),
        ("read number", with("(name: string, things: { read [number]: Thing }) -> Part")),
        ("generic", with("<T>(name: string, things: { T & Thing }) -> Part")),
        ("any", with("(name: string, things: { any }) -> Part")),
        ("any or", with("(name: string, things: { Thing } | { any }) -> Part")),
    ];
    let scripts = [
        ("+ mixed", "local _ = ka.part('a', { ka.box(1, 1, 1), ka.point('b') })"),
        ("+ empty", "local _ = ka.part('a', {})"),
        ("+ parts", "local all = { ka.point('b') }\ntable.insert(all, ka.point('c'))\nlocal _ = ka.part('a', all)"),
        ("+ shapes", "local all = { ka.box(1, 1, 1) }\nlocal _ = ka.part('a', all)"),
        ("+ things", "local all: { Thing } = {}\ntable.insert(all, ka.point('c'))\nlocal _ = ka.part('a', all)"),
        ("- a shape", "local _ = ka.part('a', ka.box(1, 1, 1))"),
        ("- a text in it", "local _ = ka.part('a', { ka.box(1, 1, 1), 'b' })"),
        ("- a setting in it", "local _ = ka.part('a', { ka.switch('b', true) })"),
    ];
    for (way, text) in &ways {
        assert!(*text != now);
        let file = around.path().join("ka.d.luau");
        fs::write(&file, text).unwrap();
        for new in [false, true] {
            for (name, script) in &scripts {
                fs::write(around.path().join("it.luau"), format!("--!strict\n{script}\n")).unwrap();
                let out = Command::new(&checker).current_dir(around.path())
                    .args(["analyze", "--platform=standard"])
                    .arg(format!("--flag:LuauSolverV2={new}"))
                    .arg(format!("--definitions={}", file.display()))
                    .arg("it.luau").output().unwrap();
                let said = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
                let is_bad = out.status.success() != name.starts_with('+');
                println!("@@ {way} new={new} {name}: {}", if is_bad { "BAD" } else { "ok" });
                if is_bad { println!("{}", said.lines().skip(1).take(3).collect::<Vec<_>>().join(" / ")); }
            }
        }
    }
}
