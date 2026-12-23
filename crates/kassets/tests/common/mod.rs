//! What the tests of the commands share: the binary in a home of its own, and small models.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};
use tempfile::TempDir;

/// Three corners of a triangle, as the data of a buffer.
pub const TRIANGLE: &str =
    "data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAA";

pub fn demo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo")
}

/// The command in a home of its own, so that nothing of the machine is read.
pub fn command(program: &Path, from: &Path, home: &TempDir) -> Command {
    let mut command = Command::new(program);
    command.current_dir(from).env_clear();
    for name in [
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
    ] {
        command.env(name, home.path());
    }
    // How CI sets the driver that draws with the processor (tools/ci-software-driver.sh).
    if let Some(width) = std::env::var_os("LP_NATIVE_VECTOR_WIDTH") {
        command.env("LP_NATIVE_VECTOR_WIDTH", width);
    }
    command
}

pub fn run<S: AsRef<OsStr>>(from: &Path, args: &[S]) -> Output {
    let home = TempDir::new().unwrap();
    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    let output = command(binary, from, &home).args(args).output();
    output.expect("kassets starts")
}

/// The whole standard output as one JSON document: anything beside it fails.
pub fn document(output: &Output) -> Value {
    let text = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}: {text:?}"))
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8")
}

/// A glTF of one triangle, with the given nodes and whatever else is given.
pub fn gltf(nodes: Value, more: Value) -> String {
    let mut root = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": nodes,
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
        "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}],
        "bufferViews": [{"buffer": 0, "byteLength": 36}],
        "buffers": [{"byteLength": 36, "uri": TRIANGLE}],
    });
    for (key, value) in more.as_object().unwrap() {
        root[key] = value.clone();
    }
    root.to_string()
}
