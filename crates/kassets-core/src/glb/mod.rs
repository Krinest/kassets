//! Writes a model as a GLB: glTF 2.0 in one file, which other tools read too.
//!
//! What is read again from it is the same model. What cannot be is said in [`Written::lost`].

mod clips;
pub(crate) mod disk;
pub(crate) mod geometry;
pub(crate) mod materials;
pub(crate) mod pictures;

use std::collections::HashMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::{Mat4, Vec3, Vec4};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Map as Object, Value, json};

use self::disk::Document;
use self::geometry::{Buffer, check_size};
use self::materials::Materials;
use crate::Model;
use crate::model::{Part, Volume, VolumeShape};
use crate::motions::Clip;
use crate::own_file::refusal;

pub use crate::model::Volumes;
use crate::report::quoted;

/// What stays as it is in the address of a file beside.
const IN_ADDRESS: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'/');

/// What the `extras` of a node say its volume with: see [`Part::volume`].
pub(crate) const VOLUME: &str = "kassets_volume";

/// Where the pictures of the model go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pictures {
    /// In the file.
    #[default]
    Inside,
    /// In a folder beside it, `<name>_textures`.
    Beside,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub pictures: Pictures,
    /// Whether a file that Kassets did not write may be replaced.
    pub replace: bool,
    pub volumes: Volumes,
}

/// Said once when a volume that is not a box is written as its name alone.
pub(crate) const VOLUME_NAMED: &str = "a volume that is not a box is written as its name alone: \
                                        `volumes = \"meshes\"` in `[export]` writes it as a mesh";

/// What was written.
#[derive(Debug, Default)]
pub struct Written {
    /// What the file does not hold as the model does, one sentence each.
    pub lost: Vec<String>,
}

/// Why nothing was written.
#[derive(Debug)]
pub enum WriteError {
    /// The model cannot be such a file.
    Model(String),
    /// Kassets did not write this file, and was not told to replace it.
    Foreign(PathBuf),
    Io(PathBuf, io::Error),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Model(what) => f.write_str(what),
            Self::Foreign(path) => {
                write!(f, "{}: Kassets did not write this file", path.display())
            }
            Self::Io(path, error) => write!(f, "{}: {}", path.display(), refusal(error)),
        }
    }
}

impl std::error::Error for WriteError {}

/// Writes a model as a GLB. The same model gives the same bytes.
///
/// The file is written beside, then renamed: it is the one of before or the new one. With
/// [`Pictures::Beside`], the pictures are written first, under names that hold a number of their
/// content, so that the file of before keeps its own.
pub fn write(model: &Model, path: &Path, options: &Options) -> Result<Written, WriteError> {
    write_with(model, path, options, |_| Ok(()))
}

/// The same, with these files in the folder of the pictures beside it, by their names: the
/// distances of one picture. And with these movements, each an animation under its name, of the
/// parts of this model.
pub fn write_beside(
    model: &Model,
    path: &Path,
    options: &Options,
    beside: &[(String, Vec<u8>)],
    clips: &[Clip],
) -> Result<Written, WriteError> {
    let make = |folder: &str| {
        let mut document = build(model, options.pictures, folder, options.volumes, clips)?;
        for (name, bytes) in beside {
            if document.beside.iter().all(|(known, _)| known != name) {
                document.beside.push((name.clone(), bytes.clone()));
            }
        }
        Ok(document)
    };
    disk::write(path, options.replace, disk::is_ours, make, |_| Ok(()))
}

/// The file with its pictures inside, for whoever writes it together with another one.
pub(crate) fn document(
    model: &Model,
    volumes: Volumes,
    clips: &[Clip],
) -> Result<Document, WriteError> {
    build(model, Pictures::Inside, "", volumes, clips)
}

/// What the file of a model would not hold as the model does, for whoever says it before. As long to
/// know as the file is to make.
pub fn lost(model: &Model, volumes: Volumes) -> Result<Vec<String>, WriteError> {
    Ok(document(model, volumes, &[])?.lost)
}

/// `meanwhile` is what happens just before a file takes its name: nothing, but for a test.
fn write_with(
    model: &Model,
    path: &Path,
    options: &Options,
    meanwhile: impl FnMut(&Path) -> io::Result<()>,
) -> Result<Written, WriteError> {
    let make = |folder: &str| build(model, options.pictures, folder, options.volumes, &[]);
    disk::write(path, options.replace, disk::is_ours, make, meanwhile)
}

fn build(
    model: &Model,
    pictures: Pictures,
    folder: &str,
    volumes: Volumes,
    clips: &[Clip],
) -> Result<Document, WriteError> {
    let mut materials = Materials::of(model)?;
    let mut buffer = Buffer::default();

    let mut meshes: Vec<Value> = Vec::new();
    // By mesh of the model: it is written once, however many parts use it.
    let mut written: Vec<Option<Option<usize>>> = vec![None; model.meshes.len()];
    // The same for the shapes of the volumes, which several parts may share.
    let mut shapes: HashMap<*const VolumeShape, Option<usize>> = HashMap::new();
    let mut is_named = false;
    let mut nodes: Vec<Object<String, Value>> = Vec::with_capacity(model.parts.len());
    let mut roots = Vec::new();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); model.parts.len()];
    for (index, part) in model.parts.iter().enumerate() {
        match part.parent {
            None => roots.push(index),
            Some(parent) if parent < index => children[parent].push(index),
            Some(_) => {
                let what = "a part comes before the one that holds it";
                return Err(WriteError::Model(what.into()));
            }
        }
        let mut node = place(part)?;
        if !part.name.is_empty() {
            node.insert("name".into(), json!(part.name));
        }
        match (&part.volume, volumes) {
            (Some(volume), Volumes::Meshes) if part.mesh.is_none() => {
                let shape = match volume {
                    Volume::Shape(shape) => Some(Arc::as_ptr(shape)),
                    Volume::Box(_) => None,
                };
                let known = shape.and_then(|shape| shapes.get(&shape).copied());
                let at = match known {
                    Some(at) => at,
                    None => {
                        let new = buffer.mesh(&volume.mesh(&part.name), &materials)?;
                        let at = new.map(|new| {
                            meshes.push(new);
                            meshes.len() - 1
                        });
                        if let Some(shape) = shape {
                            shapes.insert(shape, at);
                        }
                        at
                    }
                };
                // A shape without a triangle has no mesh to mark: its name alone is written.
                match at {
                    Some(at) => {
                        node.insert("mesh".into(), json!(at));
                        node.insert("extras".into(), json!({ VOLUME: true }));
                    }
                    None => is_named = true,
                }
            }
            (Some(Volume::Box(sides)), _) => {
                let volume = json!({ VOLUME: sides.to_array() });
                node.insert("extras".into(), volume);
            }
            (Some(Volume::Shape(_)), _) => is_named = true,
            (None, _) => {}
        }
        if let Some(mesh) = part.mesh {
            let Some(&known) = written.get(mesh) else {
                let what = format!("a part uses mesh {mesh}, which does not exist");
                return Err(WriteError::Model(what));
            };
            let known = match known {
                Some(known) => known,
                None => {
                    let new = buffer.mesh(&model.meshes[mesh], &materials)?;
                    let at = new.map(|new| {
                        meshes.push(new);
                        meshes.len() - 1
                    });
                    written[mesh] = Some(at);
                    at
                }
            };
            if let Some(at) = known {
                node.insert("mesh".into(), json!(at));
            }
        }
        nodes.push(node);
    }
    for (node, children) in nodes.iter_mut().zip(children) {
        if !children.is_empty() {
            node.insert("children".into(), json!(children));
        }
    }
    let (animations, mut not_moved) = clips::animations(clips, model, &mut nodes, &mut buffer)?;

    let mut images = Vec::new();
    let mut beside: Vec<(String, Vec<u8>)> = Vec::new();
    for image in std::mem::take(&mut materials.images.list) {
        let mut written = Object::new();
        if !image.name.is_empty() {
            written.insert("name".into(), json!(image.name));
        }
        match pictures {
            Pictures::Inside => {
                let view = buffer.view(&image.bytes, None)?;
                written.insert("bufferView".into(), json!(view));
                written.insert("mimeType".into(), json!(image.format.mime()));
            }
            Pictures::Beside => {
                let name = image.file_name();
                let address = format!("{folder}/{name}");
                let address = utf8_percent_encode(&address, IN_ADDRESS).to_string();
                written.insert("uri".into(), json!(address));
                if beside.iter().all(|(known, _)| *known != name) {
                    beside.push((name, image.bytes));
                }
            }
        }
        images.push(Value::from(written));
    }

    let mut root = Object::new();
    root.insert(
        "asset".into(),
        json!({ "version": "2.0", "generator": disk::GENERATOR }),
    );
    root.insert("scene".into(), json!(0));
    let scene = if roots.is_empty() {
        json!({})
    } else {
        json!({ "nodes": roots })
    };
    root.insert("scenes".into(), json!([scene]));
    let buffers = if buffer.bytes.is_empty() {
        Vec::new()
    } else {
        vec![json!({ "byteLength": buffer.bytes.len() })]
    };
    let used = materials.used.iter().map(|&name| json!(name));
    let required = materials.required.iter().map(|&name| json!(name));
    // glTF has no empty list.
    for (key, list) in [
        ("nodes", nodes.into_iter().map(Value::from).collect()),
        ("meshes", meshes),
        ("animations", animations),
        ("materials", materials.materials),
        ("textures", materials.textures),
        ("images", images),
        ("samplers", materials.samplers),
        ("accessors", buffer.accessors),
        ("bufferViews", buffer.views),
        ("buffers", buffers),
        ("extensionsUsed", used.collect()),
        ("extensionsRequired", required.collect::<Vec<_>>()),
    ] {
        if !list.is_empty() {
            root.insert(key.into(), list.into());
        }
    }

    let glb = glb(&Value::from(root), buffer.bytes)?;
    let mut lost = materials.images.lost;
    if is_named {
        lost.push(VOLUME_NAMED.to_owned());
    }
    lost.append(&mut not_moved);
    Ok(Document {
        bytes: glb,
        beside,
        lost,
    })
}

/// The header, the JSON and the binary part.
fn glb(json: &Value, mut binary: Vec<u8>) -> Result<Vec<u8>, WriteError> {
    let mut text = json.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    binary.resize(binary.len().next_multiple_of(4), 0);
    let chunk = |bytes: &[u8]| if bytes.is_empty() { 0 } else { 8 + bytes.len() };
    let length = 12 + chunk(&text) + chunk(&binary);
    check_size(length as u64)?;
    let mut glb = Vec::with_capacity(length);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2_u32.to_le_bytes());
    glb.extend_from_slice(&(length as u32).to_le_bytes());
    for (kind, bytes) in [(b"JSON", &text), (b"BIN\0", &binary)] {
        if !bytes.is_empty() {
            glb.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            glb.extend_from_slice(kind);
            glb.extend_from_slice(bytes);
        }
    }
    Ok(glb)
}

/// Where a part is, from the one that holds it, as a node says it.
fn place(part: &Part) -> Result<Object<String, Value>, WriteError> {
    let wrong = |what: &str| {
        let name = quoted(&part.name);
        WriteError::Model(format!("the place of the part {name} {what}"))
    };
    let local = part.local;
    if !local.is_finite() {
        return Err(wrong("is not a number"));
    }
    if !local.row(3).abs_diff_eq(Vec4::W, 1e-5) {
        return Err(wrong("is not one of a place, a turn and a size"));
    }
    let [x, y, z] = [local.x_axis, local.y_axis, local.z_axis].map(Vec4::truncate);
    let moved = local.w_axis.truncate();
    let mut node = Object::new();
    let is_straight = [x.y, x.z, y.x, y.z, z.x, z.y].iter().all(|&v| v == 0.0);
    if is_straight {
        if moved != Vec3::ZERO {
            node.insert("translation".into(), json!(moved.to_array()));
        }
        let mut size = Vec3::new(x.x, y.y, z.z);
        // Two sizes below 0 are half a turn around the third axis. An engine would keep them as they are
        // written, and give a mirror to a collider that is put under the part.
        let below = size.cmplt(Vec3::ZERO);
        if below.bitmask().count_ones() == 2 {
            let around = Vec3::select(below, Vec3::ZERO, Vec3::ONE);
            node.insert("rotation".into(), json!(around.extend(0.0).to_array()));
            size = size.abs();
        }
        if size != Vec3::ONE {
            node.insert("scale".into(), json!(size.to_array()));
        }
        return Ok(node);
    }
    // A turned part is written as its matrix, bit for bit. Its axes have to be across each other.
    let across = |a: Vec3, b: Vec3| a.dot(b).abs() <= 1e-4 * a.length() * b.length();
    if [x, y, z].contains(&Vec3::ZERO) || !(across(x, y) && across(y, z) && across(z, x)) {
        return Err(wrong("is sheared or flattened, which glTF cannot say"));
    }
    let straight = Mat4::from_cols(
        x.extend(0.0),
        y.extend(0.0),
        z.extend(0.0),
        moved.extend(1.0),
    );
    node.insert("matrix".into(), json!(straight.to_cols_array().to_vec()));
    Ok(node)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use glam::{Mat4, Vec3};

    use super::*;
    use crate::model::{Channel, Map, Material, Mesh, Part, Surface, Texture, TextureSource, Wrap};

    /// A triangle with a picture. The picture holds the number: it is another for each.
    fn model(number: u8) -> Model {
        let mut picture = Vec::new();
        image::RgbImage::from_pixel(2, 2, image::Rgb([number; 3]))
            .write_to(&mut io::Cursor::new(&mut picture), image::ImageFormat::Png)
            .unwrap();
        let map = Map {
            texture: 0,
            channel: Channel::Rgb,
            uv_set: 0,
            uv_transform: glam::Affine2::IDENTITY,
            wrap: [Wrap::Repeat; 2],
        };
        Model {
            parts: vec![Part {
                name: format!("part {number}"),
                rank: 1,
                parent: None,
                local: Mat4::IDENTITY,
                world: Mat4::IDENTITY,
                mesh: Some(0),
                volume: None,
            }],
            meshes: vec![Mesh {
                name: String::new(),
                surfaces: vec![Surface {
                    material: Some(0),
                    positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
                    normals: vec![Vec3::Z; 3],
                    triangles: vec![[0, 1, 2]],
                    ..Surface::default()
                }],
            }],
            materials: vec![Material {
                base_color_map: Some(map),
                ..Material::default()
            }],
            textures: vec![Texture {
                name: "colour".into(),
                source: TextureSource::Embedded(picture.into()),
                found: None,
            }],
            animated: false,
            zones: None,
            dressed: Vec::new(),
        }
    }

    fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut next = vec![folder.to_owned()];
        while let Some(at) = next.pop() {
            for entry in fs::read_dir(at).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    next.push(path);
                } else {
                    found.insert(path.clone(), fs::read(&path).unwrap());
                }
            }
        }
        found
    }

    #[test]
    fn a_write_that_stops_leaves_the_file_before() {
        for pictures in [Pictures::Inside, Pictures::Beside] {
            let options = Options {
                pictures,
                replace: false,
                volumes: Volumes::Points,
            };
            let home = tempfile::tempdir().unwrap();
            let path = home.path().join("model.glb");
            write(&model(1), &path, &options).unwrap();
            let before = files(home.path());

            // It stops before the first file takes its name, then before the second, and so on.
            let mut stops = 0;
            loop {
                let mut named = 0;
                let written = write_with(&model(2), &path, &options, |_| {
                    named += 1;
                    if named > stops {
                        return Err(io::Error::other("stop"));
                    }
                    Ok(())
                });
                if written.is_ok() {
                    break;
                }
                assert!(matches!(written, Err(WriteError::Io(..))), "{written:?}");
                assert_eq!(files(home.path()), before, "after {stops} files");
                stops += 1;
            }
            let in_all = if pictures == Pictures::Beside { 2 } else { 1 };
            assert_eq!(stops, in_all);
        }
    }
}
