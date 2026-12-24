//! What a picture is for, told by the end of its name. The same words serve a model that names no
//! picture and the files that go together: `docs/textures.md` holds the table.

use std::path::Path;

use crate::has_extension;
use crate::model::Channel;

/// The kinds of picture a name is looked for among.
pub(crate) const PICTURES: [&str; 11] = [
    "png", "jpg", "jpeg", "tga", "tif", "tiff", "bmp", "webp", "dds", "exr", "hdr",
];

/// Those that are decoded, by `pixels.rs` of `kassets-render`.
const READ: [&str; 4] = ["png", "jpg", "jpeg", "tga"];

/// Whether a file is a picture Kassets reads, judged on its name alone.
pub fn is_texture(path: &Path) -> bool {
    READ.iter().any(|kind| has_extension(path, kind))
}

/// What a picture is for in a material, in the order they are written and shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    Colour,
    /// Green goes up (OpenGL).
    Normal,
    Roughness,
    Metallic,
    Occlusion,
    Height,
    Emissive,
    Opacity,
    /// Occlusion, roughness and metal, in red, green and blue: the order of glTF.
    Packed,
}

impl Role {
    pub const ALL: [Self; 9] = [
        Self::Colour,
        Self::Normal,
        Self::Roughness,
        Self::Metallic,
        Self::Occlusion,
        Self::Height,
        Self::Emissive,
        Self::Opacity,
        Self::Packed,
    ];

    /// How the files of Kassets write it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Colour => "color",
            Self::Normal => "normal",
            Self::Roughness => "roughness",
            Self::Metallic => "metallic",
            Self::Occlusion => "occlusion",
            Self::Height => "height",
            Self::Emissive => "emissive",
            Self::Opacity => "opacity",
            Self::Packed => "occlusion_roughness_metallic",
        }
    }

    pub(crate) fn of_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.key() == key)
    }

    pub(crate) fn is_in_packed(self) -> bool {
        matches!(self, Self::Occlusion | Self::Roughness | Self::Metallic)
    }

    /// Where it is in its picture, which may be a packed one.
    pub(crate) fn channel(self, packed: bool) -> Channel {
        match self {
            Self::Colour | Self::Normal | Self::Emissive | Self::Packed => Channel::Rgb,
            Self::Roughness if packed => Channel::Green,
            Self::Metallic if packed => Channel::Blue,
            Self::Roughness | Self::Metallic | Self::Occlusion | Self::Height | Self::Opacity => {
                Channel::Red
            }
        }
    }
}

/// What a name says a picture holds.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Holds {
    For(Role),
    /// Something that is not read.
    Not(&'static str),
}

/// The end of a name, in lowercase and without its separators, and what it says. The same table is
/// in `docs/textures.md`.
pub(crate) fn holds(end: &str) -> Option<Holds> {
    use Holds::{For, Not};
    Some(match end {
        "basecolor" | "basecolour" | "albedo" | "diffuse" | "diff" | "color" | "colour" | "col"
        | "bc" | "albedotransparency" | "basemap" => For(Role::Colour),
        "normal" | "normals" | "normalgl" | "normalogl" | "normalopengl" | "nrm" | "nrmgl"
        | "nor" | "norgl" | "n" => For(Role::Normal),
        "roughness" | "rough" | "rgh" => For(Role::Roughness),
        "metallic" | "metalness" => For(Role::Metallic),
        "ao" | "occlusion" | "ambientocclusion" => For(Role::Occlusion),
        "height" | "heightmap" | "displacement" | "disp" => For(Role::Height),
        "emissive" | "emission" | "emit" => For(Role::Emissive),
        "opacity" | "alpha" => For(Role::Opacity),
        "orm" | "arm" | "occlusionroughnessmetallic" => For(Role::Packed),
        "gloss" | "glossiness" => Not("it holds gloss, and only roughness is read"),
        "smoothness" | "smooth" | "metallicsmoothness" | "metalsmoothness" => {
            Not("it holds smoothness, and only roughness is read")
        }
        "normaldx" | "normaldirectx" | "nrmdx" | "nordx" => {
            Not("it is a normal map of DirectX, and only those of OpenGL are read")
        }
        "mask" | "maskmap" | "rma" | "mra" => Not("its name does not say what each channel holds"),
        "specular" | "spec" => Not("specular pictures are not read"),
        "bump" => Not("bump pictures are not read"),
        _ => return None,
    })
}

pub(crate) fn is_separator(c: char) -> bool {
    matches!(c, '_' | '-' | ' ' | '.')
}
