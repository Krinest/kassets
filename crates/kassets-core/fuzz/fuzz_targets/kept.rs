#![no_main]
//! Reads the bytes as what a movement kept in the cache of the user holds, past the sum of its entry:
//! what its runs read, then what was noted of a crank. What is read is written back to the byte, and
//! plays. The reader lives in the binary: it is taken from there as it is.

#[allow(dead_code)]
#[path = "../../../kassets/src/kept_motions.rs"]
mod kept_motions;

use std::fs;
use std::sync::OnceLock;

use kassets_core::trust::Runnable;
use kassets_core::{Folder, Model};
use kassets_script::{Asked, Files, Limits, Stop, model};
use tempfile::TempDir;

use kept_motions::{Left, put_noted};

/// Many moments, and parts that do not move.
const CRANK: &str = "return ka.model({ version = 1,
    settings = { ka.angle('turn', 0, { min = 0, max = 360 }) },
    motions = { ka.motion('turn', 'turn', 0, 360, { seconds = 2 }) },
    make = function(s)
        local arm = ka.part('arm', { ka.box(0.3, 0.05, 0.05):move(0.15, 0, 0) }):move(0.2, 0, 0):turn('z', s.turn)
        return ka.part('frame', { ka.part('post', { ka.box(0.1, 1, 0.1) }), arm:move(0, 1, 0) })
    end })";

static AT_REST: OnceLock<(TempDir, Folder, Model)> = OnceLock::new();

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    let (_, folder, at_rest) = AT_REST.get_or_init(|| {
        let around = tempfile::tempdir().unwrap();
        let folder = Folder::open(around.path()).unwrap();
        let path = folder.root().join("crank.kasset");
        fs::write(&path, CRANK).unwrap();
        let script = Runnable::named(&folder, &path).unwrap();
        let (limits, stop) = (Limits::default(), Stop::default());
        let made = model(&script, &Asked::default(), &limits, &stop, &mut Files::default());
        let at_rest = made.unwrap().reading.model;
        (around, folder, at_rest)
    });
    let mut left = Left(bytes);
    if left.proof(folder.root()).is_none() {
        return;
    }
    let from = left.0;
    let Some(noted) = left.noted(at_rest) else {
        return;
    };
    let mut again = Vec::new();
    put_noted(&mut again, at_rest, &noted);
    assert_eq!(again, from[..from.len() - left.0.len()]);
    for at in [-1.0, 0.0, 0.3, 1.0, 2.0, 1e30] {
        assert_eq!(noted.at(at).count(), noted.tracks.len());
    }
    let became: Vec<Option<usize>> = (0..at_rest.parts.len()).map(Some).collect();
    let _ = noted.of_parts(&became);
});
