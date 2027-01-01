//! What the files of a build say, and what they are called: `docs/engine.md` says it for whoever reads
//! them.

use std::collections::BTreeMap;

use serde::{Serialize, Serializer};
use serde_json::Value;

use super::EngineError;
use crate::content;
use crate::fixings::Reason;
use crate::kept::slug;

/// The version of the format. A reader refuses one that it does not know.
pub(super) const VERSION: u32 = 1;

/// The letters of an identity that is the name of a file as it is.
const LONGEST: usize = 80;

/// The digits of the number of an identity in the name of a file.
const DIGITS: usize = 10;

/// What Windows takes for something else than a file, whatever follows the first point.
const RESERVED: [&str; 4] = ["con", "prn", "aux", "nul"];

/// A number with the fewest digits that give it back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Number(pub f32);

impl Serialize for Number {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        /// Every whole number is exact up to there.
        const LARGEST: f32 = 16_777_216.0;
        // -0 is 0.
        if self.0.fract() == 0.0 && self.0.abs() <= LARGEST {
            serializer.serialize_i64(self.0 as i64)
        } else {
            serializer.serialize_f32(self.0)
        }
    }
}

pub(super) fn numbers<const N: usize>(all: [f32; N]) -> [Number; N] {
    all.map(Number)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(super) struct Material {
    pub id: String,
    pub name: String,
    pub color: [Number; 4],
    pub metallic: Number,
    pub roughness: Number,
    pub emissive: [Number; 3],
    pub transparency: &'static str,
    pub cutoff: Option<Number>,
    pub double_sided: bool,
    pub maps: Maps,
}

/// The pictures of a material, by their identities.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(super) struct Maps {
    pub color: Option<String>,
    pub normal: Option<String>,
    pub orm: Option<String>,
    pub emissive: Option<String>,
}

/// What the numbers of a picture are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Holds {
    Color,
    Normal,
    Data,
}

#[derive(Serialize)]
pub(super) struct PictureLine<'a> {
    pub id: &'a str,
    pub file: &'a str,
    pub content: &'a str,
    pub holds: Holds,
}

/// What parts are made of. A game finds its own numbers by it.
#[derive(Serialize)]
pub(super) struct MatterLine<'a> {
    pub id: &'a str,
    pub name: &'a str,
}

/// What the models have and the project does not want, by the module that would have made it: the identities
/// of the outputs.
#[derive(Serialize)]
pub(super) struct LeftOutLine<'a> {
    /// Those with something to break.
    pub destruction: &'a [String],
    /// Those with a point that holds something. Only there when there is one.
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    pub fixings: &'a [String],
}

/// What a point holds. One that is anchored has no list of ends: nobody takes it for a fixing that lost one.
#[derive(Serialize)]
pub(super) struct FixingLine<'a> {
    pub id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub between: Option<&'a [EndLine]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchored: Option<&'a EndLine>,
}

#[derive(Serialize)]
pub(super) struct EndLine {
    /// The identities of the nodes down to the part, one more for each output that is gone through.
    pub path: Vec<String>,
    pub position: [Number; 3],
    pub rotation: [Number; 4],
    /// Only there when the part is broken.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub piece: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made_from: Option<String>,
}

/// What the pieces of two parts rest on. The first part is the first one in the order of the nodes.
#[derive(Serialize)]
pub(super) struct RestLine<'a> {
    pub between: [RestEnd<'a>; 2],
    /// For each two pieces: their numbers in their parts, the area, the centre and the direction from the first
    /// to the second, in the space of the first part.
    pub pieces: &'a [[Number; 9]],
}

#[derive(Serialize)]
pub(super) struct RestEnd<'a> {
    pub path: &'a [String],
    pub made_from: &'a str,
}

/// What does not hold, and why.
#[derive(Serialize)]
pub(super) struct NotHeldLine<'a> {
    pub id: &'a str,
    pub reason: Reason,
    pub what: &'a str,
}

/// The file of the pieces of an output.
#[derive(Serialize)]
pub(super) struct PiecesLine<'a> {
    pub file: &'a str,
    pub content: &'a str,
}

#[derive(Serialize)]
pub(super) struct OutputLine<'a> {
    pub id: &'a str,
    pub file: &'a str,
    pub content: &'a str,
    pub asked: &'static str,
    pub needed_by: &'a [String],
}

/// Where an output comes from. It identifies nothing.
#[derive(Serialize)]
pub(super) struct SourceLine<'a> {
    /// None for a file of the project.
    pub script: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub variant: Option<&'a str>,
    /// Those that its script read, on their grids.
    pub settings: BTreeMap<&'a str, Value>,
    pub detail: &'static str,
}

#[derive(Serialize)]
pub(super) struct Node<'a> {
    pub id: &'a str,
    pub parent: Option<&'a str>,
    pub name: &'a str,
    /// Only there when its node in the FBX has another name: a clip moves that one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fbx_name: Option<&'a str>,
    pub label: Option<&'a str>,
    pub kind: crate::made_of::PartKind,
    /// Only there for a point and for a volume, which may say none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<Option<&'a str>>,
    /// Only there for an occurrence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<&'a str>,
    /// Only there for a part that is made of one, in a project that turns `destruction` on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matter: Option<&'a str>,
    pub position: [Number; 3],
    pub rotation: [Number; 4],
    pub scale: [Number; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mesh: Option<MeshLine<'a>>,
    /// Only there for a volume that is a box.
    #[serde(rename = "box", skip_serializing_if = "Option::is_none")]
    pub sides: Option<[Number; 3]>,
}

#[derive(Serialize)]
pub(super) struct MeshLine<'a> {
    /// The path of its node in the FBX.
    pub node: &'a str,
    /// In the order of that file.
    pub materials: Vec<&'a str>,
    /// The box around it, in the space of the node: its least corner, then its greatest one.
    pub bounds: Option<[Number; 6]>,
}

#[derive(Serialize)]
pub(super) struct MovementLine<'a> {
    pub name: &'a str,
    pub seconds: Number,
    pub clip: &'a str,
    pub nodes: Vec<&'a str>,
}

/// A value on one line.
pub(super) fn line<T: Serialize>(value: &T) -> Result<String, EngineError> {
    serde_json::to_string(value).map_err(|error| EngineError::Model(error.to_string()))
}

/// What a field of a file holds, once each value is on a line.
pub(super) enum Field {
    One(String),
    /// A list, with a line for each thing.
    List(Vec<String>),
}

/// The text of a file: a line for each field, and for each thing of a list.
pub(super) fn document(fields: &[(&str, Field)]) -> String {
    let mut text = "{\n".to_owned();
    for (at, (name, field)) in fields.iter().enumerate() {
        if at > 0 {
            text.push_str(",\n");
        }
        text.push_str(&format!("  \"{name}\": "));
        match field {
            Field::One(value) => text.push_str(value),
            Field::List(all) if all.is_empty() => text.push_str("[]"),
            Field::List(all) => {
                text.push_str("[\n    ");
                text.push_str(&all.join(",\n    "));
                text.push_str("\n  ]");
            }
        }
    }
    text.push_str("\n}\n");
    text
}

/// The name of the file of an identity, without its extension: `parts.lamp` for `parts/lamp`. One that a
/// disk could take for another, or refuse, has a number of the identity: `slab-long-6-1f0c9a53de`. It
/// goes by the identity alone, whatever else the build has.
pub(super) fn file_name(id: &str) -> String {
    match is_plain(id) {
        true => id.replace('/', "."),
        false => numbered(id),
    }
}

/// The same for a picture, which has the extension of what it holds. One that has it already does not
/// say it twice.
pub(super) fn picture_name(id: &str, extension: &str) -> String {
    let base = id
        .strip_suffix(extension)
        .and_then(|it| it.strip_suffix('.'));
    match base.filter(|base| is_plain(base)) {
        Some(base) => format!("{}.{extension}", base.replace('/', ".")),
        None => format!("{}.{extension}", numbered(id)),
    }
}

fn numbered(id: &str) -> String {
    let mut number = content::Number::default();
    number.add(id.as_bytes());
    format!("{}-{}", slug(id, "output"), &number.digits()[..DIGITS])
}

/// Whether it may be the name of a file anywhere once its folders are parted by points: no other
/// identity has then the same one, letter case aside.
fn is_plain(id: &str) -> bool {
    let is_kept = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_');
    let is_step = |step: &str| !step.is_empty() && step.chars().all(is_kept);
    let first = id.split('/').next().unwrap_or_default();
    let port = ["com", "lpt"].iter().find_map(|it| first.strip_prefix(it));
    let is_port =
        port.is_some_and(|it| it.len() == 1 && it.starts_with(|c: char| c.is_ascii_digit()));
    id.len() <= LONGEST && id.split('/').all(is_step) && !is_port && !RESERVED.contains(&first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_has_the_fewest_digits_that_give_it_back() {
        for (number, wanted) in [
            (0.1_f32, "0.1"),
            (1.0, "1"),
            (-0.0, "0"),
            (-3.5, "-3.5"),
            (std::f32::consts::FRAC_1_SQRT_2, "0.70710677"),
        ] {
            let text = line(&Number(number)).unwrap();
            assert_eq!(text, wanted);
            assert_eq!(text.parse::<f32>().unwrap(), number);
        }
    }

    #[test]
    fn a_name_is_safe_on_any_disk_and_goes_by_the_identity_alone() {
        assert_eq!(file_name("yard"), "yard");
        assert_eq!(file_name("parts/lamp_2"), "parts.lamp_2");
        let long = "long/".repeat(40);
        let numbered: [&str; 9] = [
            "parts/slab#long=6,wide=4",
            "Yard",
            "yard.old",
            "con",
            "com1/lamp",
            "",
            "été",
            "a//b",
            &long,
        ];
        for id in numbered {
            let name = file_name(id);
            let (start, number) = name.rsplit_once('-').unwrap();
            assert_eq!(number.len(), DIGITS, "{name}");
            assert!(!start.is_empty() && name.len() < 60, "{name}");
            let is_safe = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
            assert!(name.chars().all(is_safe), "{name}");
        }
        let long = file_name("parts/slab#long=6,wide=4");
        assert!(long.starts_with("parts-slab-long-6-wide-4-"), "{long}");
        // Two that differ by their case alone are two files.
        assert_ne!(file_name("Yard"), file_name("YARD"));
        assert_eq!(picture_name("textures/oak.png", "png"), "textures.oak.png");
        assert!(picture_name("textures/oak.tga", "png").starts_with("textures-oak-tga-"));
        assert!(picture_name("oak~orm", "png").starts_with("oak-orm-"));
    }

    #[test]
    fn a_file_has_a_line_for_each_thing() {
        let list = Field::List(vec!["{\"id\":\"a\"}".into(), "{\"id\":\"b\"}".into()]);
        let fields = [
            ("version", Field::One("1".into())),
            ("nodes", list),
            ("movements", Field::List(Vec::new())),
        ];
        let wanted = "{\n  \"version\": 1,\n  \"nodes\": [\n    {\"id\":\"a\"},\n    {\"id\":\"b\"}\n  ],\n  \"movements\": []\n}\n";
        assert_eq!(document(&fields), wanted);
    }
}
