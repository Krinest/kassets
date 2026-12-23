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
