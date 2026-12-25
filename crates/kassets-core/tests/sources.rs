//! What a model is made of, told so that something made from it can be kept.

use std::fs;
use std::path::{Path, PathBuf};

use kassets_core::{
    Folder, Limits, ReadError, Sources, pictures_named, read_with_sources, same_pictures,
};
use serde_json::json;

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// Reads a glTF of the folder, which is opened again as a window does after a change.
fn read(root: &Path) -> (Folder, Result<(), ReadError>, Sources) {
    let folder = Folder::open(root).unwrap();
    let mut sources = Sources::default();
    let path = folder.root().join("chairs/chair.gltf");
    let read = read_with_sources(&folder, &path, &Limits::default(), &mut sources);
    (folder, read.map(drop), sources)
}

#[test]
fn what_a_model_is_made_of_is_told() {
    let home = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(home.path()).unwrap();
    let chair = root.join("chairs/chair.gltf");
    let texture = |index: usize| json!({ "baseColorTexture": { "index": index } });
    let model = json!({
        "asset": { "version": "2.0" },
        "buffers": [{ "uri": "chair%201.bin", "byteLength": 4 }],
        "images": [{ "uri": "Seat.png" }, { "uri": "../gone/Legs.png" }],
        "textures": [{ "source": 0 }, { "source": 1 }],
        "materials": [
            { "name": "seat", "pbrMetallicRoughness": texture(0) },
            { "name": "legs", "pbrMetallicRoughness": texture(1) },
            { "name": "M_Back" },
        ],
    });
    write(
        &root.join("chairs/chair.gltf"),
        model.to_string().as_bytes(),
    );
    write(&root.join("chairs/Seat.png"), b"a picture");

    // Its geometry is not there: the model is not read further.
    let (_, result, sources) = read(&root);
    assert!(!result.unwrap_err().is_not_there());
    assert_eq!(sources.missing, ["chair%201.bin"]);
    assert_eq!(sources.files, [] as [PathBuf; 0]);

    write(&root.join("chairs/chair 1.bin"), &[0; 4]);
    let (folder, result, sources) = read(&root);
    result.unwrap();
    assert_eq!(sources.missing, [] as [&str; 0]);
    let files = ["chairs/Seat.png", "chairs/chair 1.bin"].map(|file| root.join(file));
    assert_eq!(sources.files, files);
    assert_eq!(sources.names, ["back", "legs", "mback"]);
    assert_eq!(
        pictures_named(&folder, &chair, &sources.names),
        [] as [PathBuf; 0]
    );

    // One that a name says, one that a role says, and one that says nothing of this model.
    for file in ["else/legs.PNG", "else/back_normal.png", "else/lamp.png"] {
        write(&root.join(file), b"a picture");
    }
    // What was listed is not listed again.
    assert_eq!(
        pictures_named(&folder, &chair, &sources.names),
        [] as [PathBuf; 0]
    );
    assert!(same_pictures(
        &folder,
        &folder.clone(),
        &chair,
        &sources.names
    ));
    let again = folder.listed_again();
    assert!(!same_pictures(&folder, &again, &chair, &sources.names));
    // Nothing of what came has one of these names.
    assert!(same_pictures(&folder, &again, &chair, &["seat".to_owned()]));
    let folder = again;
    let come = ["else/back_normal.png", "else/legs.PNG"].map(|file| root.join(file));
    assert_eq!(pictures_named(&folder, &chair, &sources.names), come);

    // Once found, they are files of the model, still looked for by the same names.
    let (_, _, found) = read(&root);
    assert_eq!(found.names, sources.names);
    assert!(come.iter().all(|file| found.files.contains(file)));

    // A model comes beside them: the one that this one does not name is no longer its own.
    write(&root.join("else/lamp.glb"), b"a model");
    let again = folder.listed_again();
    assert!(!same_pictures(&folder, &again, &chair, &sources.names));
    let named = pictures_named(&again, &chair, &sources.names);
    assert_eq!(named, [root.join("else/legs.PNG")]);
}

#[test]
fn a_model_that_is_gone_is_told_from_one_that_lacks_a_file() {
    let home = tempfile::tempdir().unwrap();
    let (_, result, sources) = read(home.path());
    assert!(result.unwrap_err().is_not_there());
    assert_eq!(sources, Sources::default());
}

#[test]
fn a_picture_that_was_not_downloaded_is_one_of_the_files() {
    let home = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(home.path()).unwrap();
    let model = json!({
        "asset": { "version": "2.0" },
        "images": [{ "uri": "seat.png" }],
    });
    write(
        &root.join("chairs/chair.gltf"),
        model.to_string().as_bytes(),
    );
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:0\nsize 9\n";
    write(&root.join("chairs/seat.png"), pointer);
    let (_, result, sources) = read(&root);
    result.unwrap();
    assert_eq!(sources.files, [root.join("chairs/seat.png")]);
}
