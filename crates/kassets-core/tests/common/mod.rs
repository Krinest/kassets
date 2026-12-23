//! What several files of tests share.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::{env, fs};

/// The small models of the tests are what the fuzzing starts from: `tools/fuzz.sh` asks for them.
pub fn keep_as_seed(path: &Path, bytes: &[u8]) {
    let (Some(folder), Some(kind)) = (env::var_os("KASSETS_SEEDS"), path.extension()) else {
        return;
    };
    let folder = Path::new(&folder).join(kind);
    if bytes.len() > 64 << 10 || !folder.is_dir() {
        return;
    }
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    fs::write(folder.join(format!("{:016x}", hasher.finish())), bytes).unwrap();
}
