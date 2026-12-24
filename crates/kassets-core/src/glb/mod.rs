//! Writes a model as a GLB.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::Model;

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
}

/// What was written.
#[derive(Debug, Default)]
pub struct Written {
    /// What the file does not hold as the model does, one sentence each.
    pub lost: Vec<String>,
}

/// Why nothing was written.
#[derive(Debug)]
pub enum WriteError {
    /// The model cannot be a GLB.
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
            Self::Io(path, error) => write!(f, "{}: {error}", path.display()),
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

/// `meanwhile` is what happens just before a file takes its name: nothing, but for a test.
fn write_with(
    model: &Model,
    path: &Path,
    options: &Options,
    meanwhile: impl FnMut(&Path) -> io::Result<()>,
) -> Result<Written, WriteError> {
    let _ = (model, options, meanwhile);
    Err(WriteError::Model(format!(
        "{}: writing is not done yet",
        path.display()
    )))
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
                source: TextureSource::Embedded(picture),
                found: None,
            }],
            animated: false,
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
