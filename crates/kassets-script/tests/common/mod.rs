//! A folder of scripts that lasts as long as its test.

// Each file of tests is built with its own copy.
#![allow(dead_code)]

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::time::Duration;
use std::{env, fs};

use kassets_core::Folder;
use kassets_core::folder::FolderError;
use kassets_core::trust::Runnable;
use kassets_script::{
    Asked, Files, Limits, Made, ScriptError, ScriptErrorKind, Stop, Value, model, run,
};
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

    /// The files of a folder, which are no scripts.
    pub fn copy_folder(&self, from: &Path, name: &str) {
        let to = self.around.path().join("project").join(name);
        fs::create_dir_all(&to).unwrap();
        for file in fs::read_dir(from).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), to.join(file.file_name())).unwrap();
        }
    }

    pub fn folder(&self) -> Folder {
        Folder::open(&self.around.path().join("project")).unwrap()
    }

    pub fn run(&self, name: &str) -> Result<Value, ScriptError> {
        self.run_until(name, &Stop::default())
    }

    pub fn run_until(&self, name: &str, stop: &Stop) -> Result<Value, ScriptError> {
        run(&self.script(name)?, &self.limits, stop)
    }

    pub fn model(&self, name: &str) -> Result<Made, ScriptError> {
        self.model_with(name, &Asked::default()).0
    }

    pub fn model_with(&self, name: &str, asked: &Asked) -> (Result<Made, ScriptError>, Files) {
        let mut files = Files::default();
        let script = match self.script(name) {
            Ok(script) => script,
            Err(error) => return (Err(error), files),
        };
        let made = model(&script, asked, &self.limits, &Stop::default(), &mut files);
        (made, files)
    }

    /// As one that is named on the command line. Whoever names it says what is wrong with the path:
    /// here as an error of a script, for the tests to read one kind of them.
    pub fn script(&self, name: &str) -> Result<Runnable, ScriptError> {
        let folder = self.folder();
        let error = |error: FolderError| ScriptError {
            kind: ScriptErrorKind::Unreadable,
            file: name.into(),
            line: None,
            what: error.to_string(),
            placed: None,
        };
        Runnable::named(&folder, &folder.root().join(name)).map_err(error)
    }
}

/// A model of one script, whose `make` gives what is written.
pub fn made(make: &str) -> Result<Made, ScriptError> {
    let script = format!("return ka.model({{ version = 1, make = function(s)\n{make}\nend }})");
    Project::new(&[("main.kasset", &script)]).model("main.kasset")
}

/// A part that holds what is written.
pub fn holding(thing: &str) -> Result<Made, ScriptError> {
    made(&format!("return ka.part('thing', {{ {thing} }})"))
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

/// A PNG of that many pixels, all black: only what it begins with is read here.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    // Eight bits of grey, as it is simplest.
    let raw = vec![0_u8; (width as usize + 1) * height as usize];
    png_of(width, height, 0, &raw)
}

/// A PNG of that many pixels, each red, green, blue and alpha as `pixel` says, from the upper left.
pub fn rgba_png(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..height {
        // Each row says how it is filtered: not at all.
        raw.push(0);
        for x in 0..width {
            raw.extend(pixel(x, y));
        }
    }
    png_of(width, height, 6, &raw)
}

/// Its rows as they are, `kind` the colours of the PNG: 0 grey, 6 red, green, blue and alpha.
fn png_of(width: u32, height: u32, kind: u8, raw: &[u8]) -> Vec<u8> {
    fn crc(bytes: &[u8]) -> u32 {
        let mut crc = u32::MAX;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
    fn chunk(file: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        file.extend((data.len() as u32).to_be_bytes());
        let start = file.len();
        file.extend(kind);
        file.extend(data);
        let crc = crc(&file[start..]);
        file.extend(crc.to_be_bytes());
    }
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, kind, 0, 0, 0]);
    chunk(&mut file, b"IHDR", &header);
    // Kept in blocks that are not packed.
    let mut packed = vec![0x78, 0x01];
    for (index, block) in raw.chunks(0xffff).enumerate() {
        let last = (index + 1) * 0xffff >= raw.len();
        packed.push(u8::from(last));
        let length = block.len() as u16;
        packed.extend(length.to_le_bytes());
        packed.extend((!length).to_le_bytes());
        packed.extend(block);
    }
    let (mut a, mut b) = (1_u32, 0_u32);
    for &byte in raw {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    packed.extend(((b << 16) | a).to_be_bytes());
    chunk(&mut file, b"IDAT", &packed);
    chunk(&mut file, b"IEND", &[]);
    file
}
