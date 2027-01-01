#![no_main]
//! Reads the bytes as the pieces of a wall kept in the cache of the user, and takes them as a build does: made up
//! whole, cut, or as changes to a real entry, which the fuzzing would hardly find alone. What is taken is drawn,
//! and looked at as a command does.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

use kassets_core::engine::breaks::{
    Break, KeptPieces, Together, Unbroken, hardly_breaks, in_several,
};
use kassets_core::fixings::Near;
use kassets_core::matters::{Breakable, Painted};
use kassets_core::solids::{Budget, Detail, cuboid};
use kassets_core::user_cache::Store;
use tempfile::TempDir;

/// What `user_cache.rs` writes before the number that says an entry is whole.
const MAGIC: &[u8] = b"kassets entry\n";

struct Kept {
    _folder: TempDir,
    kept: Arc<KeptPieces>,
    /// The same folder, to write the entries.
    store: Store,
    /// A wall that is worth an entry: one that is not taken is broken, as a command does. A part that would be
    /// refused at once is not looked for.
    wall: Break,
    key: Vec<u8>,
    /// What breaking it kept.
    real: Vec<u8>,
}

static KEPT: OnceLock<Kept> = OnceLock::new();

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    let kept = kept();
    let Some((&how, bytes)) = bytes.split_first() else {
        return;
    };
    let real = || kept.real.clone();
    let payload = match how % 3 {
        0 => bytes.to_vec(),
        // Each five bytes change one of a real entry: where, then how.
        1 => {
            let mut payload = real();
            let count = payload.len();
            for change in bytes.chunks_exact(5) {
                let at = u32::from_le_bytes(change[..4].try_into().unwrap()) as usize;
                payload[at % count] ^= change[4];
            }
            payload
        }
        // Cut where its first four bytes say.
        _ => {
            let mut payload = real();
            let first = bytes.iter().take(4);
            let at = first.fold(0_usize, |at, &byte| at << 8 | usize::from(byte));
            payload.truncate(at % payload.len());
            payload
        }
    };
    assert!(kept.store.keep(kept.wall.of, &kept.key, &payload));
    let mut together = Together::keeping(Some(Arc::clone(&kept.kept)));
    match together.pieces(&kept.wall, &|| true) {
        Ok(broken) => {
            let count = broken.pieces.len();
            assert!(count > 0);
            for piece in &broken.pieces {
                assert!(piece.volume > 0.0 && !piece.bits.is_empty());
            }
            for contact in &broken.contacts {
                assert!(contact.pieces.iter().all(|&piece| (piece as usize) < count));
            }
            let _ = (broken.group_count(), broken.mean_size());
            let _ = (in_several(&broken), hardly_breaks(&broken));
            let _ = Near::of_broken(&broken);
        }
        Err(Unbroken::Alone(why)) => assert!(!why.what.is_empty()),
        Err(Unbroken::Together | Unbroken::Heavy(_) | Unbroken::Stopped) => {}
    }
});

/// A wall of 3 x 2 x 0.2 m in pieces of 20 cm: some 150 cells.
fn wall() -> Break {
    let size = 0.2;
    let shape = cuboid([3.0, 2.0, 0.2], 0.0, Detail::Fine, &mut Budget::default()).unwrap();
    let painted = Painted {
        shape: shape.clone(),
        faces: Vec::new(),
        paint: None,
    };
    Break {
        breakable: Arc::new(Breakable {
            shapes: vec![painted],
            inside: None,
        }),
        from: shape.broken_from(size, 1),
        of: 0,
        shapes: vec![shape],
        size,
        into: None,
        seed: 1,
    }
}

/// Breaks the wall once, for its entry and its key.
fn kept() -> &'static Kept {
    KEPT.get_or_init(|| {
        let folder = tempfile::tempdir().unwrap();
        let pieces = folder.path().join("pieces");
        let program = b"fuzz".to_vec();
        let kept = Arc::new(KeptPieces::new(pieces.clone(), program.clone()));
        let wall = wall();
        let mut together = Together::keeping(Some(Arc::clone(&kept)));
        together.pieces(&wall, &|| true).unwrap();
        let entries = fs::read_dir(pieces.join("2")).unwrap();
        let entries: Vec<PathBuf> = entries.map(|it| it.unwrap().path()).collect();
        let [entry] = &entries[..] else {
            panic!("{entries:?}");
        };
        let bytes = fs::read(entry).unwrap();
        assert!(bytes.starts_with(MAGIC), "{entry:?}");
        // Then the number, the length of the key, the key and what is kept.
        let rest = &bytes[MAGIC.len() + 32..];
        let (length, rest) = rest.split_first_chunk::<4>().unwrap();
        let (key, payload) = rest.split_at(u32::from_le_bytes(*length) as usize);
        assert!(key.starts_with(&program), "{entry:?}");
        let store = Store::new(pieces, 2, (2 << 30, 256 << 20), SystemTime::now);
        Kept {
            _folder: folder,
            kept,
            store,
            wall,
            key: key.to_vec(),
            real: payload.to_vec(),
        }
    })
}
