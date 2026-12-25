#![no_main]
//! Reads the bytes as the text of some changes, and writes them again.

use kassets_core::changes::text::{TextError, read, write};

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    let Ok(text) = str::from_utf8(bytes) else {
        return;
    };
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
});
