//! The export of a script that asks for one picture, by the command and by the window alike: see
//! `docs/one-picture.md`.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use kassets_core::changes::{Changes, Piece, Places};
use kassets_core::export::{self, Seen, one};
use kassets_core::layout;
use kassets_core::model::{Model, TextureSource};
use kassets_core::pictures;
use kassets_core::solids::Detail;
use kassets_core::{Folder, Limits};
use kassets_script::{Asked, Files, Given, Made, Shared, Shown};

/// Said when a script without one picture gives a material a number for the engine.
pub const NO_NUMBERS: &str =
    "a number for the engine is written in one picture only: `picture` in ka.model asks for it";

/// Said when an image laid with `:sign` has an alpha: without one picture it is not mixed with what is
/// under it.
pub const NO_ALPHA: &str =
    "an image laid with :sign hides all that is under it: its alpha is not looked at";

/// Whether an image laid on a model of a script with `:sign` has an alpha. Only the colour of a sign is
/// read on the second set of coordinates there.
pub fn has_sign_with_alpha(model: &Model) -> bool {
    let colours = model
        .materials
        .iter()
        .filter_map(|it| it.base_color_map.as_ref());
    let mut signs = colours.filter(|map| map.uv_set == 1);
    signs.any(|map| {
        let Some(TextureSource::File(path)) = model.textures.get(map.texture).map(|it| &it.source)
        else {
            return false;
        };
        let Ok(file) = File::open(path) else {
            return false;
        };
        pictures::header_in(BufReader::new(file), false).is_ok_and(|header| header.alpha)
    })
}

/// The files that go beside a GLB or an FBX, in the folder of its pictures, by their names.
pub type Beside = Vec<(String, Vec<u8>)>;

/// The runs of the settings that share the picture of a script, before anything is painted.
pub struct Runs {
    shared: Shared,
    /// What they read, and what they did not find: an export of one of them is made from all.
    pub files: Files,
}

impl Runs {
    /// None when the script asks for no picture: `picture` and `sharing` are what it asks. `run`
    /// gives the model of each setting, at `detail`, and the files it read.
    pub fn of<E: fmt::Display>(
        (picture, sharing): (Option<layout::Asked>, &[BTreeMap<String, Given>]),
        detail: Detail,
        mut run: impl FnMut(&Asked) -> Result<(Made, Files), E>,
    ) -> Option<Self> {
        let wanted = picture?;
        let mut files = Files::default();
        let shared = Shared::with_models(wanted, sharing, detail, |asked| -> Result<_, E> {
            let (made, read) = run(asked)?;
            files.also(&read);
            Ok(made)
        });
        Some(Self { shared, files })
    }

    /// What they read and did not find, after `before`, each once.
    pub fn files_after(&self, before: &[PathBuf]) -> Vec<PathBuf> {
        let mut all = before.to_vec();
        for file in self.files.read().chain(&self.files.missing) {
            if !all.contains(file) {
                all.push(file.clone());
            }
        }
        all
    }

    /// The model `shown` as a file holds it: in the picture, with its changes, in one material named
    /// `name` and one beside it for each way a material is seen through or cut out, and the picture of
    /// its distances, which goes beside it. What it does not hold is in its `lost`. Takes seconds for a
    /// large model: away from the window. An error says in a sentence why it is not made.
    pub fn seen(
        mut self,
        shown: Shown,
        name: &str,
        changes: &Changes,
        folder: &Folder,
        still_wanted: &dyn Fn() -> bool,
    ) -> Result<(Seen, Beside), String> {
        let limits = Limits::default();
        let laid = self.shared.in_picture(shown, name, &limits, still_wanted)?;
        let mut said = laid.said;
        let model = &laid.model;
        if changes.zones().next().is_some() {
            said.push(
                "the zones of a variant are not in one picture yet: it is painted as the script \
                 made it"
                    .to_owned(),
            );
        }
        let looks = Places::of(model).looks(changes);
        let (mut is_changed, mut is_layered) = (false, false);
        for (part, it) in model.parts.iter().enumerate() {
            let Some(mesh) = it.mesh.and_then(|mesh| model.meshes.get(mesh)) else {
                continue;
            };
            for surface in &mesh.surfaces {
                let piece = Piece {
                    part,
                    material: surface.material,
                };
                let look = looks.of(piece);
                is_layered |= !look.layers.is_empty() || !looks.given_layers(piece).is_empty();
                is_changed |= look.texture.is_some()
                    || look.pattern.is_some()
                    || look.tint.is_some()
                    || look.roughness.is_some()
                    || look.metallic.is_some();
            }
        }
        if is_changed {
            said.push(
                "what a variant changes in a material is not in one picture yet: it is painted as \
                 the script made it"
                    .to_owned(),
            );
        }
        if is_layered {
            said.push("the layers are not painted in one picture yet".to_owned());
        }
        // What hides parts, and nothing else: a change of a material would lay its pattern in the
        // sets of the picture.
        let seen = export::as_seen(model, &looks.hiding_only(), folder, &limits);
        let mut seen = seen.map_err(|error| error.to_string())?;
        seen.say_labels(shown.made_of);
        let mut pictures = laid.pictures;
        let distances = std::mem::take(&mut pictures.distances);
        one::dress(&mut seen, name, pictures);
        said.append(&mut seen.lost);
        seen.lost = said;
        let file = one::distances_file(name, &distances);
        Ok((seen, vec![(file, distances)]))
    }
}
