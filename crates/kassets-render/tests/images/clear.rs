//! A material of a script that is seen through, or cut out by its picture: drawn, then written to a
//! GLB and to an FBX and read again.

use std::fs;
use std::path::Path;

use glam::Vec3;
use kassets_core::changes::{Changes, Places, Said, Settings, Target, Tint};
use kassets_core::export::as_seen;
use kassets_core::model::{Channel, Material, TextureSource, Transparency};
use kassets_core::trust::Runnable;
use kassets_core::{Folder, Limits, Model, fbx, glb, read_model};
use kassets_render::{Picture, Prepared, Request};
use kassets_script::{Asked, Files, Stop};
use tempfile::TempDir;

use crate::model::{in_front, pixel};
use crate::parts::with;
use crate::shapes::texture;

/// A pane before a red wall, of a material that says these options, beside the picture `mesh.png`:
/// blue, with a hole of 8 pixels in each 16.
fn board(options: &str) -> (TempDir, Folder, Model) {
    let script = format!(
        "local wall = ka.material('wall', {{ tint = '#c02020' }})
        local pane = ka.material('pane', {{ {options} }})
        return ka.model({{ version = 1, make = function()
            return ka.part('board', {{
                ka.part('wall', {{ ka.box(1.2, 1.2, 0.05):move(0, 0.5, -0.3):paint(wall) }}),
                ka.part('pane', {{ ka.box(0.6, 0.6, 0.01):move(0, 0.5, 0):paint(pane) }}),
            }})
        end }})"
    );
    let home = tempfile::tempdir().unwrap();
    let holed = texture(64, |x, _| [40, 60, 200, if x % 16 < 8 { 0 } else { 255 }]);
    let TextureSource::Embedded(bytes) = holed.source else {
        unreachable!("it is made in memory")
    };
    fs::write(home.path().join("mesh.png"), bytes.as_slice()).unwrap();
    fs::write(home.path().join("board.kasset"), script).unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let script = Runnable::named(&folder, &folder.root().join("board.kasset")).unwrap();
    let limits = kassets_script::Limits::default();
    let (asked, stop) = (Asked::default(), Stop::default());
    let made = kassets_script::model(&script, &asked, &limits, &stop, &mut Files::default());
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    (home, folder, made.reading.model)
}

/// The board from the front, with its changes, as the window wears them.
fn seen(folder: &Folder, model: &Model, changes: &Changes) -> Picture {
    let prepared = Prepared::new(folder, model, &Limits::default());
    assert_eq!(prepared.findings, []);
    let mut request = Request::new(in_front(Vec3::new(0.0, 0.5, 0.0), 3.0), 96, 96);
    request.shadow = false;
    let looks = Places::of(model).looks(changes);
    assert_eq!(looks.waiting(), []);
    with(&prepared, |renderer, scene| {
        scene.wear(&looks);
        renderer.picture(scene, &request).unwrap()
    })
}

/// The middle row of the pane, inside its edges.
fn across(picture: &Picture) -> Vec<[u8; 4]> {
    (36..60).map(|x| pixel(picture, x, 48)).collect()
}

fn is_red([r, g, b, _]: [u8; 4]) -> bool {
    r > g.saturating_add(40) && r > b.saturating_add(40)
}

/// The material `pane` of the model that is read from a file.
fn pane_of(folder: &Folder, path: &Path) -> Material {
    let reading = read_model(folder, path, &Limits::default()).unwrap();
    let mut materials = reading.model.materials.into_iter();
    materials.find(|it| it.name == "pane").unwrap()
}

fn holds(file: &Path, word: &str) -> bool {
    let bytes = fs::read(file).unwrap();
    bytes.windows(word.len()).any(|it| it == word.as_bytes())
}

/// The pane as it is read again from a GLB and from an FBX.
fn written(folder: &Folder, model: &Model) -> [(std::path::PathBuf, Material); 2] {
    let [as_glb, as_fbx] = ["board.glb", "board.fbx"].map(|name| folder.root().join(name));
    glb::write(model, &as_glb, &glb::Options::default()).unwrap();
    fbx::write(model, &as_fbx, false).unwrap();
    [as_glb, as_fbx].map(|path| {
        let pane = pane_of(folder, &path);
        (path, pane)
    })
}

#[test]
fn a_script_makes_glass() {
    let (_home, folder, glass) = board("tint = '#9fb8b4', opacity = 0.3, roughness = 0.1");
    let (_other, opaque_folder, opaque) = board("tint = '#9fb8b4', roughness = 0.1");
    let pane = glass.materials.iter().find(|it| it.name == "pane").unwrap();
    assert_eq!(pane.transparency, Transparency::Blend);
    assert_eq!(pane.opacity, 0.3);

    // The red of the wall is seen through the glass, and not through the same pane that is opaque.
    let redness = |[r, g, ..]: [u8; 4]| i32::from(r) - i32::from(g);
    let behind = pixel(&seen(&folder, &glass, &Changes::default()), 48, 48);
    let before = pixel(&seen(&opaque_folder, &opaque, &Changes::default()), 48, 48);
    assert!(
        redness(behind) > redness(before) + 30,
        "{behind:?} through the glass, {before:?} on the opaque pane"
    );

    let [(as_glb, in_glb), (_, in_fbx)] = written(&folder, &glass);
    assert!(holds(&as_glb, "\"alphaMode\":\"BLEND\""));
    for (file, pane) in [("glb", in_glb), ("fbx", in_fbx)] {
        assert_eq!(pane.transparency, Transparency::Blend, "{file}");
        assert!(
            (pane.opacity - 0.3).abs() < 1e-6,
            "{file}: {}",
            pane.opacity
        );
    }
}

#[test]
fn a_script_cuts_a_picture_out() {
    let (_home, folder, model) = board("texture = { color = './mesh.png' }, cutout = 0.5");
    let pane = model.materials.iter().find(|it| it.name == "pane").unwrap();
    assert_eq!(pane.transparency, Transparency::Cutout(0.5));
    assert_eq!(pane.opacity, 1.0);
    let (colour, holes) = (pane.base_color_map.as_ref(), pane.opacity_map.as_ref());
    let (colour, holes) = (colour.unwrap(), holes.unwrap());
    assert_eq!(holes.channel, Channel::Alpha);
    assert_eq!(holes.texture, colour.texture);
    assert_eq!(holes.uv_transform, colour.uv_transform);

    // The wall is seen through the holes, and the blue of the picture between them.
    let row = across(&seen(&folder, &model, &Changes::default()));
    let red = row.iter().filter(|it| is_red(**it)).count();
    let blue = row
        .iter()
        .filter(|[r, _, b, _]| *b > r.saturating_add(40))
        .count();
    assert!(red > 3 && blue > 3, "{row:?}");

    let [(as_glb, in_glb), (_, in_fbx)] = written(&folder, &model);
    assert!(holds(&as_glb, "\"alphaMode\":\"MASK\""));
    let in_glb_holes = in_glb.opacity_map.as_ref().map(|it| it.channel);
    assert_eq!(in_glb_holes, Some(Channel::Alpha));
    for (file, pane) in [("glb", in_glb), ("fbx", in_fbx)] {
        assert_eq!(pane.transparency, Transparency::Cutout(0.5), "{file}");
    }
}

#[test]
fn a_tint_keeps_the_holes() {
    let (_home, folder, model) = board("texture = { color = './mesh.png' }, cutout = 0.5");
    let pane = model.materials.iter().position(|it| it.name == "pane");
    let mut changes = Changes::default();
    let tint = Settings {
        tint: Some(Said::To(Tint([40, 170, 50]))),
        ..Settings::default()
    };
    changes.put(Target::Material(model.material_key(pane.unwrap())), tint);

    // In the window: the wall through the holes, the tint between them.
    let row = across(&seen(&folder, &model, &changes));
    let red = row.iter().filter(|it| is_red(**it)).count();
    let green = row
        .iter()
        .filter(|[r, g, b, _]| *g > r.saturating_add(40) && *g > *b);
    let green = green.count();
    assert!(red > 3 && green > 3, "{row:?}");

    // In what is exported, the holes are in the tinted picture.
    let looks = Places::of(&model).looks(&changes);
    let exported = as_seen(&model, &looks, &folder, &Limits::default())
        .unwrap()
        .model;
    let pane = exported
        .materials
        .iter()
        .find(|it| it.name.starts_with("pane"));
    let pane = pane.unwrap();
    assert_eq!(pane.transparency, Transparency::Cutout(0.5));
    let (colour, holes) = (pane.base_color_map.as_ref(), pane.opacity_map.as_ref());
    let (colour, holes) = (colour.unwrap(), holes.unwrap());
    assert_eq!(
        (holes.texture, holes.channel),
        (colour.texture, Channel::Alpha)
    );
}
