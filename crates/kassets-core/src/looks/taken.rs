//! The look of a part, once nothing of it needs the model any more: what the model says is said, and a
//! picture that is inside it is a file of the project.

use std::collections::BTreeMap;

use glam::Vec3;

use super::{FOLDERS, KeptLook, KeptLooks, LookError};
use crate::changes::{
    Appearance, Look, Looks, Piece, Said, Settings, Share, TextureFile, Tint, Worn,
};
use crate::export::material_of;
use crate::fbx::write::pictures::{OCCLUSION, pictured};
use crate::glb::WriteError;
use crate::glb::materials::in_range;
use crate::glb::pictures::{Format, Images};
use crate::kept::{self, slug};
use crate::model::{Channel, Map, Material, Model, TextureSource, Transparency};
use crate::report::quoted;
use crate::variants::{Copied, Shelf};
use crate::{Role, is_texture};

/// The look of a part.
#[derive(Clone, Debug)]
pub struct Taken {
    /// The pictures go from the opened folder.
    pub look: Appearance,
    /// The textures that were written in the project for it, and were not there.
    pub written: Vec<Copied>,
    /// What it does not hold, one sentence each.
    pub lost: Vec<String>,
}

/// What the look of a part is kept as.
#[derive(Clone, Copy, Debug)]
pub enum KeptAs<'a> {
    /// A new one, of this name.
    New(&'a str),
    /// It takes the place of this one.
    Over(&'a KeptLook),
}

impl From<WriteError> for LookError {
    fn from(error: WriteError) -> Self {
        Self::Model(error.to_string())
    }
}

impl KeptLooks {
    /// The look of a piece as it is seen: what was changed on it, and for the rest what the model says.
    /// Its holes and the light it gives off are of the model, and stay there.
    ///
    /// `looks` are those of this very model, with their paths from the opened folder.
    pub fn take(&self, model: &Model, looks: &Looks, piece: Piece) -> Result<Taken, LookError> {
        let own = material_of(model, piece.material);
        let look = looks.of(piece);
        let files = look.texture.as_ref().map(|worn| worn.files().clone());
        let mut files = files.unwrap_or_default();
        let mut lost = Vec::new();
        let mut rest = in_range(&left_of(own, &look), &mut lost)?;
        if rest.normal_map.is_some() && rest.normal_scale != 1.0 {
            lost.push("how strong the bumps are stays with the model".to_owned());
        }
        self.wear_files(model, &mut rest, &mut files);

        let mut images = Images::new(model);
        let (rest, pictures) = pictured(&mut images, rest)?;
        lost.append(&mut images.lost);
        let name = slug(&own.name, "look");
        let mut made = BTreeMap::new();
        for it in pictures {
            let role = match it.property {
                "DiffuseColor" => Role::Colour,
                "NormalMap" => Role::Normal,
                "ShininessExponent" => Role::Roughness,
                "ReflectionFactor" => Role::Metallic,
                OCCLUSION => Role::Occlusion,
                _ => continue,
            };
            let picture = &images.list[it.image];
            if matches!(picture.format, Format::Webp) {
                let what = "is a WebP, which is not worn";
                lost.push(format!("the picture {} {what}", quoted(&picture.name)));
                continue;
            }
            let file = format!("{name}_{}.{}", role.key(), picture.format.extension());
            made.insert(role, (file, picture.bytes.clone()));
        }

        let mut written = Vec::new();
        if !made.is_empty() {
            let new = kept::not_there(self.root(), &FOLDERS);
            let shelf = Shelf(&self.project);
            let worn = shelf.with_made(made, &mut written);
            let worn = worn.inspect_err(|_| kept::remove_empty(&new))?;
            let worn = worn.rebased(&self.root, &self.from);
            files.extend(worn.files().clone());
        }
        let worn = Worn::new(files);
        let has = |role| worn.as_ref().is_some_and(|worn| worn.map(role).is_some());
        // What a picture does not give is a number, whatever the part that takes it says.
        let number = |said: Option<Share>, role, value| match said {
            None if !has(role) => Share::new(value),
            said => said,
        };
        let tint = look.tint;
        let colour = || Tint::of_linear(rest.base_color).filter(|_| !has(Role::Colour));
        let settings = Settings {
            tint: tint.or_else(colour).map(Said::To),
            roughness: number(look.roughness, Role::Roughness, rest.roughness).map(Said::To),
            metallic: number(metal_of(own, &look), Role::Metallic, rest.metallic).map(Said::To),
            pattern: look.pattern.map(Said::To),
            texture: worn.map(Said::To),
            hidden: false,
        };
        Ok(Taken {
            look: Appearance::new(settings, looks.layers(piece).iter().cloned()),
            written,
            lost,
        })
    }

    /// Keeps the look of a piece at once: see [`take`](Self::take) and [`keep`](Self::keep). What it
    /// does not hold is said beside it, one sentence each. The textures that are written for it are
    /// taken back with it, and after an error.
    pub fn keep_taken(
        &self,
        kept_as: KeptAs<'_>,
        model: &Model,
        looks: &Looks,
        piece: Piece,
    ) -> Result<(KeptLook, Vec<String>), LookError> {
        let made = kept::not_there(self.root(), &FOLDERS);
        let taken = self.take(model, looks, piece)?;
        let kept = match kept_as {
            KeptAs::New(name) => self.keep(name, &taken.look),
            KeptAs::Over(before) => self.keep_over(before, &taken.look),
        };
        match kept {
            Ok(mut kept) => {
                kept.copied.extend(taken.written);
                Ok((KeptLook { made, ..kept }, taken.lost))
            }
            Err(why) => {
                Shelf(&self.project).remove_copies(&taken.written, &[]);
                kept::remove_empty(&made);
                Err(why)
            }
        }
    }

    /// The pictures of the material that are files and can be worn as they are: they are not written
    /// again.
    fn wear_files(
        &self,
        model: &Model,
        rest: &mut Material,
        files: &mut BTreeMap<Role, TextureFile>,
    ) {
        let file_of = |map: &Map| match &model.textures.get(map.texture)?.source {
            TextureSource::File(path) if is_texture(path) => {
                TextureFile::chosen(&self.opened, path)
            }
            _ => None,
        };
        let alone = |map: &Option<Map>, role: Role| {
            let map = map.as_ref().filter(|it| it.channel == role.channel(false));
            map.and_then(file_of)
        };
        if let Some(packed) = packed_in(rest).and_then(file_of) {
            files.insert(Role::Packed, packed);
            (rest.roughness_map, rest.metallic_map) = (None, None);
            rest.occlusion_map = None;
        }
        let is_whole = rest.base_color == Vec3::ONE;
        for (role, map, is_whole) in [
            (Role::Colour, &mut rest.base_color_map, is_whole),
            (Role::Normal, &mut rest.normal_map, true),
            (
                Role::Roughness,
                &mut rest.roughness_map,
                rest.roughness == 1.0,
            ),
            (Role::Metallic, &mut rest.metallic_map, rest.metallic == 1.0),
            (Role::Occlusion, &mut rest.occlusion_map, true),
        ] {
            if let Some(file) = alone(map, role).filter(|_| is_whole) {
                files.insert(role, file);
                *map = None;
            }
        }
    }
}

/// What the look says of the metal: a glass keeps its own.
fn metal_of(own: &Material, look: &Look) -> Option<Share> {
    look.metallic.filter(|_| own.transmission == 0.0)
}

/// What is still seen of a material under its changes, as the renderer draws it.
fn left_of(own: &Material, look: &Look) -> Material {
    let mut left = own.clone();
    left.transparency = Transparency::Opaque;
    (left.opacity_map, left.emissive_map) = (None, None);
    left.emissive = Vec3::ZERO;
    let worn = look.texture.as_ref();
    if worn.is_some() {
        // Made for the pictures that are gone.
        (left.normal_map, left.occlusion_map) = (None, None);
    }
    let is_worn = |role| worn.is_some_and(|worn| worn.map(role).is_some());
    if is_worn(Role::Colour) {
        left.base_color_map = None;
    }
    if look.tint.is_some() || is_worn(Role::Colour) {
        // It takes the place of what the picture is multiplied by.
        left.base_color = Vec3::ONE;
    }
    if look.roughness.is_some() || is_worn(Role::Roughness) {
        left.roughness_map = None;
    }
    let is_glass = own.transmission > 0.0;
    if metal_of(own, look).is_some() || (is_worn(Role::Metallic) && !is_glass) {
        left.metallic_map = None;
    }
    left
}

/// The map of a picture that holds the occlusion, the roughness and the metal of a material, as they
/// are, each in its channel.
fn packed_in(material: &Material) -> Option<&Map> {
    let occlusion = material.occlusion_map.as_ref()?;
    let all = [
        (occlusion, Role::Occlusion),
        (material.roughness_map.as_ref()?, Role::Roughness),
        (material.metallic_map.as_ref()?, Role::Metallic),
    ];
    let is_whole = material.roughness == 1.0 && material.metallic == 1.0;
    let is_there = |(map, role): &(&Map, Role)| {
        map.texture == occlusion.texture && map.channel == role.channel(true)
    };
    (is_whole && all.iter().all(is_there) && occlusion.channel == Channel::Red).then_some(occlusion)
}
