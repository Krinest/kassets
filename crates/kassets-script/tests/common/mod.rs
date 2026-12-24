//! A folder of scripts that lasts as long as its test.

// Each file of tests is built with its own copy.
#![allow(dead_code)]

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::time::Duration;
use std::{env, fs};

use kassets_core::Folder;
use kassets_script::{Limits, ScriptError, ScriptErrorKind, Stop, Value, run};
use tempfile::TempDir;

pub struct Project {
    pub around: TempDir,
    pub limits: Limits,
}

impl Project {
    /// The scripts of a folder, which has a parent to go out to.
    pub fn new(scripts: &[(&str, &str)]) -> Self {
        let around = tempfile::tempdir().unwrap();
        fs::create_dir(around.path().join("project")).unwrap();
        let project = Self {
            around,
            limits: Limits {
                time: Duration::from_secs(5),
                ..Limits::default()
            },
        };
        for (name, text) in scripts {
            project.write(name, text.as_bytes());
        }
        project
    }

    pub fn write(&self, name: &str, bytes: &[u8]) {
        let path = self.around.path().join("project").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
        keep_as_seed(bytes);
    }

    pub fn folder(&self) -> Folder {
        Folder::open(&self.around.path().join("project")).unwrap()
    }

    pub fn run(&self, name: &str) -> Result<Value, ScriptError> {
        self.run_until(name, &Stop::default())
    }

    pub fn run_until(&self, name: &str, stop: &Stop) -> Result<Value, ScriptError> {
        let folder = self.folder();
        run(&folder, &folder.root().join(name), 7, &self.limits, stop)
    }
}

pub fn value_of(script: &str) -> Result<Value, ScriptError> {
    Project::new(&[("main.luau", script)]).run("main.luau")
}

pub fn error_of(script: &str) -> ScriptError {
    match value_of(script) {
        Err(error) => error,
        Ok(value) => panic!("no error, but {value:?}, from: {script}"),
    }
}

/// A script that says itself what is wrong gives back true when nothing is.
pub fn holds(script: &str) {
    assert_eq!(value_of(script), Ok(Value::Bool(true)), "{script}");
}

pub fn assert_error(error: &ScriptError, kind: ScriptErrorKind, line: Option<u32>, what: &str) {
    let said = (error.kind, error.line);
    assert!(
        said == (kind, line) && error.what.contains(what),
        "wanted {kind:?} {line:?} {what:?}, got {error:?}"
    );
}

/// The scripts of the tests are what the fuzzing starts from: `tools/fuzz.sh` asks for them.
fn keep_as_seed(bytes: &[u8]) {
    let Some(folder) = env::var_os("KASSETS_SEEDS") else {
        return;
    };
    let folder = Path::new(&folder).join("script");
    if bytes.len() > 64 << 10 || !folder.is_dir() {
        return;
    }
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    fs::write(folder.join(format!("{:016x}", hasher.finish())), bytes).unwrap();
}
