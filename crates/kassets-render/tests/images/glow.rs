//! A material of a script that gives off light: drawn, then written to a GLB and to an FBX and read
//! again.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use glam::Vec3;
use kassets_core::model::Material;
use kassets_core::trust::Runnable;
use kassets_core::{Folder, Limits, Model, fbx, glb, read_model};
use kassets_render::{Picture, Prepared, Request};
use kassets_script::{Asked, Files, Given, Stop};
use tempfile::TempDir;

use crate::model::{in_front, pixel};
use crate::parts::with;

/// A lamp that is on or off as the script is asked, whose light has this strength.
fn lamp(is_lit: bool, strength: f64) -> (TempDir, Folder, Model) {
    let script = format!(
        "local on = ka.material('lamp', {{ tint = '#402000', glow = '#ff9a20', strength = {strength} }})
        local off = ka.material('lamp off', {{ tint = '#402000' }})
        return ka.model({{ version = 1,
            settings = {{ ka.switch('lit', true) }},
            make = function(s)
                return ka.part('lamp', {{ ka.box(0.6, 0.6, 0.1):move(0, 0.5, 0):paint(s.lit and on or off) }})
            end }})"
    );
    let home = tempfile::tempdir().unwrap();
    fs::write(home.path().join("lamp.kasset"), script).unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let script = Runnable::named(&folder, &folder.root().join("lamp.kasset")).unwrap();
    let asked = Asked {
        settings: BTreeMap::from([("lit".to_owned(), Given::Switch(is_lit))]),
        ..Asked::default()
    };
    let limits = kassets_script::Limits::default();
    let made = kassets_script::model(
        &script,
        &asked,
        &limits,
        &Stop::default(),
        &mut Files::default(),
    );
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    (home, folder, made.reading.model)
}

/// The lamp from the front.
fn seen(folder: &Folder, model: &Model) -> Picture {
    let prepared = Prepared::new(folder, model, &Limits::default());
    assert_eq!(prepared.findings, []);
    let mut request = Request::new(in_front(Vec3::new(0.0, 0.5, 0.0), 3.0), 96, 96);
    request.shadow = false;
    with(&prepared, |renderer, scene| {
        renderer.picture(scene, &request).unwrap()
    })
}

/// The material that gives off light, as it is read again from a file.
fn lamp_of(folder: &Folder, path: &Path) -> Material {
    let reading = read_model(folder, path, &Limits::default()).unwrap();
    let mut materials = reading.model.materials.into_iter();
    materials.find(|it| it.name == "lamp").unwrap()
}

#[test]
fn a_script_makes_a_lamp() {
    let (_home, folder, lit) = lamp(true, 2.0);
    let (_other, off_folder, off) = lamp(false, 2.0);

    // A colour that is neither grey nor full, in linear numbers, times its strength.
    let [red, green, blue] = [1.0, 0.323_143, 0.014_444];
    let wanted = Vec3::new(red, green, blue) * 2.0;
    let shining = lit.materials.iter().find(|it| it.name == "lamp").unwrap();
    assert!(
        shining.emissive.abs_diff_eq(wanted, 1e-4),
        "{}",
        shining.emissive
    );
    assert!(off.materials.iter().all(|it| it.emissive == Vec3::ZERO));

    // The same pane is brighter, and orange, when it is on.
    let glows = pixel(&seen(&folder, &lit), 48, 48);
    let dark = pixel(&seen(&off_folder, &off), 48, 48);
    let (r, g) = (
        i32::from(glows[0]) - i32::from(dark[0]),
        i32::from(glows[1]) - i32::from(dark[1]),
    );
    assert!(r > 60 && g > 60, "{glows:?} on, {dark:?} off");
    assert!(glows[0] > glows[1] && glows[1] > glows[2], "{glows:?}");

    // Read again from both files, with a light weaker than 1, stronger, and the strongest.
    for strength in [0.5, 2.0, 1000.0] {
        let (_home, folder, model) = lamp(true, strength);
        let [as_glb, as_fbx] = ["lamp.glb", "lamp.fbx"].map(|name| folder.root().join(name));
        glb::write(&model, &as_glb, &glb::Options::default()).unwrap();
        fbx::write(&model, &as_fbx, false).unwrap();
        let wanted = Vec3::new(red, green, blue) * strength as f32;
        for (file, path) in [("glb", &as_glb), ("fbx", &as_fbx)] {
            let read = lamp_of(&folder, path).emissive;
            let near = read.abs_diff_eq(wanted, 1e-4 * strength as f32);
            assert!(
                near,
                "{file} with a strength of {strength}: {read} for {wanted}"
            );
        }
    }
    // Over 1, a GLB says it in the extension that is made for it.
    let (_home, folder, model) = lamp(true, 2.0);
    let as_glb = folder.root().join("lamp.glb");
    glb::write(&model, &as_glb, &glb::Options::default()).unwrap();
    let bytes = fs::read(&as_glb).unwrap();
    let word = "KHR_materials_emissive_strength";
    assert!(bytes.windows(word.len()).any(|it| it == word.as_bytes()));
}
