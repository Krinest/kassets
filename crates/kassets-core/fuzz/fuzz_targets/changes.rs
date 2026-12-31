#![no_main]
//! Reads the bytes as the text of some changes, then as that of a trial and as a look that is pasted, and
//! writes them again.

use std::path::Path;
use std::sync::LazyLock;

use kassets_core::Folder;
use kassets_core::changes::text::{Read, TextError, read, read_trial, write};
use kassets_core::looks::KeptLooks;

static LOOKS: LazyLock<KeptLooks> =
    LazyLock::new(|| KeptLooks::of(&Folder::open(Path::new(".")).unwrap()).unwrap());

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    let Ok(text) = str::from_utf8(bytes) else {
        return;
    };
    look(text);
    changes(text, read);
    changes(text, read_trial);
});

fn changes(text: &str, read: fn(&str) -> Result<Read, TextError>) {
    let first = match read(text) {
        Ok(read) => read,
        Err(error) => return assert!(!error.to_string().is_empty()),
    };
    for wrong in &first.wrong {
        assert!(!wrong.to_string().contains(char::is_control));
    }
    let written = match write(&first.changes, &first.unknown) {
        Ok(written) => written,
        Err(error) => return assert_eq!(error, TextError::TooLarge),
    };
    // The same changes are read back, and nothing moves any more.
    let second = read(&written).unwrap_or_else(|error| panic!("{error}, in: {written}"));
    assert_eq!(second.changes, first.changes, "{written}");
    let again = write(&second.changes, &second.unknown).unwrap();
    assert_eq!(again, written);
}

fn look(text: &str) {
    let start = "# A look, copied by Kassets\nfolder = \"/a\"\n";
    let Some(look) = LOOKS.of_text(&format!("{start}{text}")) else {
        return;
    };
    let written = LOOKS.to_text(&look).unwrap();
    // Longer once it is written, it may be too long to be read.
    if written.len() < 64 << 10 {
        assert_eq!(LOOKS.of_text(&written), Some(look), "{written}");
    }
}
