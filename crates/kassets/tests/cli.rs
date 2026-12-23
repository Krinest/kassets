use std::process::{Command, Output};

fn kassets(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kassets"))
        .args(args)
        .output()
        .expect("kassets starts")
}

#[test]
fn version_is_printed() {
    let output = kassets(&["--version"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("kassets {} (local)\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn an_unknown_argument_is_an_error() {
    let output = kassets(&["--nothing"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}

#[test]
fn a_local_build_is_not_updated() {
    let output = kassets(&["update", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let document = String::from_utf8_lossy(&output.stdout);
    assert!(document.contains("\"local_build\""), "{document}");
}

#[test]
fn an_unknown_channel_is_a_wrong_command() {
    for args in [
        &["update", "--channel", "nightly"][..],
        &["update", "--channel", "beta", "--version", "0.1.0"],
    ] {
        assert_eq!(kassets(args).status.code(), Some(2));
    }
}

/// `kassets` alone, where no window can open. It is stopped if it waits.
fn window_without_a_screen(args: &[&str], screen: &[(&str, &str)]) -> Output {
    let home = tempfile::TempDir::new().unwrap();
    let mut command = Command::new("/usr/bin/timeout");
    command.args(["60", env!("CARGO_BIN_EXE_kassets")]);
    command.args(args).env_clear();
    for name in [
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
        "XDG_RUNTIME_DIR",
    ] {
        command.env(name, home.path());
    }
    command.envs(screen.iter().copied());
    command.output().expect("kassets starts")
}

#[test]
fn no_screen_is_a_sentence_and_a_code() {
    let screens = [
        &[][..],
        &[("WAYLAND_DISPLAY", ""), ("DISPLAY", "")],
        // Named, but nobody is there.
        &[("WAYLAND_DISPLAY", "wayland-of-nobody")],
        &[("DISPLAY", ":4242")],
    ];
    for screen in screens {
        let output = window_without_a_screen(&[], screen);
        let said = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(4), "{screen:?}: {said}");
        assert!(output.stdout.is_empty());
        assert_eq!(said.lines().count(), 1, "{screen:?}: {said}");
        assert!(said.starts_with("error: "), "{screen:?}: {said}");
    }
}

#[test]
fn json_goes_with_a_command() {
    let output = window_without_a_screen(&["--json"], &[]);
    assert_eq!(output.status.code(), Some(2));
    let document = String::from_utf8_lossy(&output.stdout);
    assert!(document.contains("\"usage\""), "{document}");
}
