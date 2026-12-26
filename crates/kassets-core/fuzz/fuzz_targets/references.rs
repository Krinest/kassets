#![no_main]
//! Reads the bytes as the picture of a reference, then as its text.

use std::path::Path;

use kassets_core::pictures::photo;
use kassets_core::references::understood;

/// Far less than what a file may take, so that many are read.
const MOST: u64 = 64 << 20;

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    match photo(bytes, MOST) {
        Ok(photo) => {
            let size = photo.width as usize * photo.height as usize * 4;
            assert!(size > 0 && size as u64 <= MOST && photo.rgba.len() == size);
        }
        Err(why) => assert!(!why.is_empty() && !why.contains(char::is_control)),
    }
    let root = Path::new("/project");
    match understood(root, "photo", bytes.to_vec()) {
        Ok(reference) => {
            assert!(reference.model.starts_with(root));
            assert!(!reference.picture.contains('/'));
            assert_eq!(reference.stood.check(), Ok(()));
            for scale in [1e-6, 1.0, 1e6] {
                assert_eq!(reference.stood.at(scale).check(), Ok(()));
            }
            assert_eq!(reference.placed.check(), Ok(()));
        }
        Err(why) => assert!(!why.to_string().is_empty()),
    }
});
