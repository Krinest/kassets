//! What a script finds under `ka`, and what can be done with what it gives. The names, the limits and
//! the sentences of this table are those that are checked, and those that are shown to whoever writes
//! a script: nothing says them a second time.

mod find;
mod types;

use kassets_core::matters::SMALLEST_PIECE;
use kassets_core::motions::LONGEST_SECONDS;

use crate::library::{self, Does};
use crate::words::plain;

pub use find::find;
pub use types::types;

/// The version of the functions: a script says the one it was written for.
pub const VERSION: f64 = 1.0;

/// Metres, farther than which a number is a mistake: that of the shapes.
const FAR: f64 = 1e6;
/// The smallest side of something, in metres.
const SMALLEST: f64 = 1e-5;
/// Whole numbers are given as they are up to there.
const MOST_WHOLE: f64 = 1e9;
/// The largest seed: no whole number is missing up to there.
const MOST_SEED: f64 = 9_007_199_254_740_991.0;

/// A small script that is right, for whoever starts from nothing.
pub const START: &str = include_str!("api/examples/start.kasset");

/// One function.
#[derive(Debug)]
pub struct Function {
    /// `box`, for `ka.box` or `:box`.
    pub name: &'static str,
    pub on: On,
    pub group: Group,
    /// What it takes, in this order.
    pub takes: &'static [Entry],
    /// What it takes after that, by name, between `{ }`.
    pub options: &'static [Entry],
    pub gives: Gives,
    pub says: &'static str,
    /// The mistakes that are easily made.
    pub errors: &'static [Mistake],
    /// A whole script that calls it.
    pub example: &'static str,
    pub(crate) does: Does,
}

/// What a function is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Model,
    Settings,
    Parts,
    Materials,
    Shapes,
    Numbers,
    /// What is done with a shape or a part.
    Things,
}

impl Group {
    pub const ALL: [Self; 7] = [
        Self::Model,
        Self::Settings,
        Self::Parts,
        Self::Materials,
        Self::Shapes,
        Self::Numbers,
        Self::Things,
    ];
}

/// What a function gives back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gives {
    Model,
    Setting,
    /// A movement, for `motions` of a model.
    Motion,
    Part,
    Material,
    Matter,
    Shape,
    /// A shape, or nil when nothing is left of it.
    ShapeOrNil,
    /// A list of `{ x, y, z }`.
    Points,
    /// One `{ x, y, z }`.
    Place,
    Number,
    /// What it was called on, a shape or a part.
    Same,
}

impl Gives {
    pub fn says(self) -> &'static str {
        match self {
            Self::Model => "a model",
            Self::Setting => "a setting",
            Self::Motion => "a movement",
            Self::Part => "a part",
            Self::Material => "a material",
            Self::Matter => "a matter",
            Self::Shape => "a shape",
            Self::ShapeOrNil => "a shape, or nil when nothing is left",
            Self::Points => "a list of { x, y, z }",
            Self::Place => "{ x, y, z }",
            Self::Number => "a number",
            Self::Same => "another shape, or another part",
        }
    }
}

/// Something that is wrong, and what is said of it.
#[derive(Debug)]
pub struct Mistake {
    /// An expression.
    pub writes: &'static str,
    pub says: &'static str,
}

/// What a function is called on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// `ka.box(…)`
    Ka,
    /// `shape:paint(…)`
    Shape,
    /// `part:named(…)`
    Part,
    /// `:move(…)`, on a shape or on a part.
    Both,
    /// `model:make(…)`
    Model,
}

/// One thing that a function takes.
#[derive(Debug)]
pub struct Entry {
    pub name: &'static str,
    pub kind: Kind,
    pub needed: bool,
    /// What is used when it is left out.
    pub without: Without,
    pub says: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Without {
    /// It is needed, or nothing takes its place.
    Nothing,
    Number(f64),
    /// In a few words.
    Says(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Metres,
    Degrees,
    None,
}

/// What a value has to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Number {
        unit: Unit,
        min: f64,
        max: f64,
    },
    /// A number for all of a line, or a list of them along it.
    Numbers {
        unit: Unit,
        min: f64,
        max: f64,
    },
    Whole {
        min: f64,
        max: f64,
    },
    Switch,
    /// One of these.
    Word(&'static [&'static str]),
    /// The name of a part, of a material or of a matter.
    Name,
    /// The name of a setting: letters, digits and `_`.
    Key,
    /// One line for whoever reads.
    Text,
    /// `#rrggbb`
    Colour,
    /// Three numbers.
    Way,
    /// A list of points, each a list of these numbers. Those after the first `least` may be left out.
    Points {
        numbers: &'static [&'static str],
        least: usize,
        unit: Unit,
    },
    /// A list of rings, each a list of `{ x, y, z }`.
    Rings,
    /// A list of shapes and of parts.
    Things,
    /// A list of what `ka.length` and the others give.
    Settings,
    /// A list of what `ka.motion` gives.
    Motions,
    /// A list of words.
    Words,
    /// A colour for some words, by the word.
    Colours,
    /// Files, by what they are for: see [`TEXTURES`].
    Textures,
    Material,
    /// What `ka.matter` gives.
    Matter,
    /// The path of an image, or a material.
    ImageOrMaterial,
    /// What `ka.point` or `:point` gives.
    Point,
    /// A shape, or the first side of a box, in metres.
    ShapeOrSize {
        min: f64,
        max: f64,
    },
    Function,
    /// Values for the settings of a model, by their names, and `detail`.
    Values,
    /// What a model asks of its one picture: `{ density = 512, settings = { { lid = true } }, distances = 128 }`.
    Picture,
}

/// What a picture of a material may be for.
pub const TEXTURES: &[&str] = &[
    "color",
    "normal",
    "roughness",
    "metallic",
    "occlusion",
    "occlusion_roughness_metallic",
];

/// The two values of `s.detail`.
pub const DETAILS: [&str; 2] = ["fine", "light"];

impl Kind {
    /// What is asked for, in a sentence.
    pub fn says(&self) -> &'static str {
        match self {
            Self::Number { .. } => "a number",
            Self::Numbers { .. } => "a number, or a list of numbers",
            Self::Whole { .. } => "a whole number",
            Self::Switch => "true or false",
            Self::Word(_) => "a word",
            Self::Name | Self::Key => "a name",
            Self::Text => "a text",
            Self::Colour => "a colour as \"#8a5a3c\"",
            Self::Way => "{ x, y, z }",
            Self::Points { .. } => "a list of points",
            Self::Rings => "a list of rings",
            Self::Things => "a list of shapes and parts",
            Self::Settings => "a list of settings",
            Self::Motions => "a list of movements",
            Self::Words => "a list of words",
            Self::Colours => "colours by word, as { oak = \"#b98f5d\" }",
            Self::Textures => "a list of files, as { color = \"./textures/oak.png\" }",
            Self::Material => "a material",
            Self::Matter => "a matter",
            Self::ImageOrMaterial => "the path of an image, or a material",
            Self::Point => "a point",
            Self::ShapeOrSize { .. } => "a shape, or a number",
            Self::Function => "a function",
            Self::Values => "a list of settings, as { width = 0.5 }",
            Self::Picture => "{ density = 512, settings = { { lid = true } }, distances = 128 }",
        }
    }

    pub fn unit(&self) -> Unit {
        match *self {
            Self::Number { unit, .. } | Self::Numbers { unit, .. } | Self::Points { unit, .. } => {
                unit
            }
            // Those of `ka.skin`.
            Self::Rings | Self::ShapeOrSize { .. } => Unit::Metres,
            _ => Unit::None,
        }
    }

    /// The smallest and the largest number.
    pub fn limits(&self) -> Option<(f64, f64)> {
        match *self {
            Self::Number { min, max, .. }
            | Self::Numbers { min, max, .. }
            | Self::Whole { min, max }
            | Self::ShapeOrSize { min, max } => Some((min, max)),
            _ => None,
        }
    }

    /// How a point is written: `{ x, y, z }`, with what may be added.
    pub fn point(&self) -> Option<String> {
        let (numbers, least) = match *self {
            Self::Points { numbers, least, .. } => (numbers, least),
            Self::Rings => (&XYZ[..], XYZ.len()),
            _ => return None,
        };
        let forms = (least..=numbers.len()).map(|count| numbers[..count].join(", "));
        let forms: Vec<_> = forms.map(|form| format!("{{ {form} }}")).collect();
        Some(forms.join(" or "))
    }

    /// The names or the words that it takes, when they are known.
    pub fn words(&self) -> &'static [&'static str] {
        match self {
            Self::Word(all) => all,
            Self::Textures => TEXTURES,
            _ => &[],
        }
    }

    /// What it takes, in a few words, with its unit and its limits.
    pub fn takes(&self) -> String {
        let of = match self {
            Self::Number { unit, .. } => match unit {
                Unit::Metres => "metres",
                Unit::Degrees => "degrees",
                Unit::None => "a number",
            },
            Self::Numbers { unit, .. } => match unit {
                Unit::Metres => "metres, or a list of them",
                Unit::Degrees => "degrees, or a list of them",
                Unit::None => self.says(),
            },
            Self::ShapeOrSize { .. } => "a shape, or metres",
            Self::Word(all) => {
                let all: Vec<_> = all.iter().map(|word| format!("{word:?}")).collect();
                return all.join(" or ");
            }
            Self::Textures => {
                return format!(
                    "files, as {{ {} = \"./oak.png\" }}, under {}",
                    TEXTURES[0],
                    TEXTURES.join(", ")
                );
            }
            Self::Points { .. } | Self::Rings => {
                let point = self.point().unwrap_or_default();
                return match self {
                    Self::Rings => format!("a list of lists of {point}"),
                    _ => format!("a list of {point}"),
                };
            }
            _ => self.says(),
        };
        // A limit that only stops a mistake is not worth a word.
        let far = if matches!(self, Self::Whole { .. }) {
            MOST_WHOLE
        } else {
            FAR
        };
        let (min, max) = self.limits().unwrap_or((-far, far));
        match (min > -far, max < far) {
            (true, true) => format!("{of}, {} to {}", plain(min), plain(max)),
            (true, false) if min == SMALLEST => format!("{of}, above 0"),
            (true, false) => format!("{of}, {} at least", plain(min)),
            (false, true) => format!("{of}, {} at most", plain(max)),
            (false, false) => of.to_owned(),
        }
    }
}

const PLACE: Kind = Kind::Number {
    unit: Unit::Metres,
    min: -FAR,
    max: FAR,
};
const SIZE: Kind = Kind::Number {
    unit: Unit::Metres,
    min: SMALLEST,
    max: FAR,
};
const SIZES: Kind = Kind::Numbers {
    unit: Unit::Metres,
    min: SMALLEST,
    max: FAR,
};
const RADIUS: Kind = Kind::Number {
    unit: Unit::Metres,
    min: 0.0,
    max: FAR,
};
const ANGLE: Kind = Kind::Number {
    unit: Unit::Degrees,
    min: -FAR,
    max: FAR,
};
const NUMBER: Kind = Kind::Number {
    unit: Unit::None,
    min: -FAR,
    max: FAR,
};
/// Any one that is finite.
const ANY: Kind = Kind::Number {
    unit: Unit::None,
    min: f64::MIN,
    max: f64::MAX,
};
const WHOLE: Kind = Kind::Whole {
    min: -MOST_WHOLE,
    max: MOST_WHOLE,
};
const SHARE: Kind = Kind::Number {
    unit: Unit::None,
    min: 0.0,
    max: 1.0,
};
const SEED: Kind = Kind::Whole {
    min: 0.0,
    max: MOST_SEED,
};
/// How long a movement takes: a thousandth of a second is past what is seen.
const SECONDS: Kind = Kind::Number {
    unit: Unit::None,
    min: 0.001,
    max: LONGEST_SECONDS,
};
const SIDES: Kind = Kind::Whole {
    min: 3.0,
    max: 10_000.0,
};
const XYZ: [&str; 3] = ["x", "y", "z"];
const AXIS: Kind = Kind::Word(&XYZ);
const RING: Kind = Kind::Points {
    numbers: &XYZ,
    least: 3,
    unit: Unit::Metres,
};

const fn needed(name: &'static str, kind: Kind, says: &'static str) -> Entry {
    Entry {
        name,
        kind,
        needed: true,
        without: Without::Nothing,
        says,
    }
}

const fn may(name: &'static str, kind: Kind, says: &'static str) -> Entry {
    Entry {
        name,
        kind,
        needed: false,
        without: Without::Nothing,
        says,
    }
}

/// One that has something in its place when it is left out.
const fn or(name: &'static str, kind: Kind, without: Without, says: &'static str) -> Entry {
    Entry {
        name,
        kind,
        needed: false,
        without,
        says,
    }
}

const fn mistake(writes: &'static str, says: &'static str) -> Mistake {
    Mistake { writes, says }
}

const KEY: Entry = needed("name", Kind::Key, "How the script reads it: s.name");
const GROUP: Entry = may("group", Kind::Text, "The title it is shown under");
const NOTE: Entry = may("note", Kind::Text, "One line, shown when it is pointed at");
/// What an engine holds a part, a material or a matter by.
const ID: Entry = or(
    "id",
    Kind::Name,
    Without::Says("its name"),
    "The name it had, once it is renamed: what an engine holds it by, which stays",
);
/// What a point or a volume is for. Kassets reads no meaning in it.
const ROLE: Entry = may(
    "role",
    Kind::Name,
    "What it is for, in a word of yours, as \"socket\": the description for an engine says it, and no other file",
);
const ROUND: Entry = or(
    "round",
    RADIUS,
    Without::Number(0.0),
    "The radius of its edges",
);

const SETTINGS_EXAMPLE: &str = include_str!("api/examples/settings.kasset");
const PARTS_EXAMPLE: &str = include_str!("api/examples/parts.kasset");
const POINTS_EXAMPLE: &str = include_str!("api/examples/points.kasset");
const HOLDS_EXAMPLE: &str = include_str!("api/examples/holds.kasset");
const SKIN_EXAMPLE: &str = include_str!("api/examples/skin.kasset");
const MATERIAL_EXAMPLE: &str = include_str!("api/examples/material.kasset");

pub const FUNCTIONS: &[Function] = &[
    Function {
        name: "model",
        on: On::Ka,
        group: Group::Model,
        takes: &[],
        options: &[
            needed(
                "version",
                WHOLE,
                "The version of these functions the script is written for: 1",
            ),
            or(
                "id",
                Kind::Text,
                Without::Says(
                    "the path of its script from the root of the project, without its extension",
                ),
                "The path its script had, as \"parts/lamp\", once it is moved or renamed: what an engine holds it by, which stays",
            ),
            or(
                "settings",
                Kind::Settings,
                Without::Says("none"),
                "What can be chosen",
            ),
            or(
                "kind",
                Kind::Word(&["asset", "assembly"]),
                Without::Says("either, or both"),
                "An asset draws and places no other model, an assembly places others and draws nothing: what it is not is an error",
            ),
            or(
                "standalone",
                Kind::Switch,
                Without::Says("false"),
                "true says that the model is of use alone though others place it, as a chair that is also in a room: nothing that is made changes",
            ),
            or(
                "motions",
                Kind::Motions,
                Without::Says("none"),
                "Its movements, as ka.motion gives them, in their order. A model that places it has none of them",
            ),
            or(
                "clips",
                Kind::Word(&["file"]),
                Without::Says("none"),
                "Where an export writes its movements as clips: \"file\", in the GLB of the model, each under its name. Without it, the file is the same as without movements",
            ),
            may(
                "placed",
                Kind::Text,
                "The places that a hand gave to the pieces that make places, in a text beside the script: \"./yard.placed.toml\". They are put on once make has given its part, which knows nothing of them, with the settings and the variant that the text says for a piece",
            ),
            may(
                "picture",
                Kind::Picture,
                "One picture for all its materials, of so many texels by metre, from 16 to 4096, shared by the script as written and by settings, 16 at most: ka inspect lays it and ka validate judges it. distances, from 1 to 4096, are the texels by metre of the picture of how far each place is from an edge and a hollow, shared the same way: a quarter of density without it. A GLB or an FBX is written in it, with the picture of the distances beside",
            ),
            needed(
                "make",
                Kind::Function,
                "Takes the settings, and gives one part: the model",
            ),
        ],
        gives: Gives::Model,
        says: "What a script gives back at its end.",
        errors: &[
            mistake(
                "ka.model({ version = 1 })",
                "ka.model needs \"make\" between { }: a function",
            ),
            mistake(
                "ka.model({ version = 1, picture = { density = 8 }, make = function(s) return ka.point(\"a\") end })",
                "\"density\" of \"picture\" of ka.model is 8: from 16 to 4096",
            ),
            mistake(
                "ka.model({ version = 1, clips = \"file\", make = function(s) return ka.point(\"a\") end })",
                "\"clips\" of ka.model writes its movements, and \"motions\" names none",
            ),
            mistake(
                "ka.model({ version = 1, placed = \"./yard.toml\", make = function(s) return ka.point(\"a\") end })",
                "\"placed\" of ka.model is \"./yard.toml\": a file whose name ends with \".placed.toml\" is asked for",
            ),
            mistake(
                "ka.model({ version = 1, make = function(s) return ka.box(1, 1, 1) end }):make()",
                "\"make\" gives back a shape: one part is asked for, as ka.part(\"chair\", { … })",
            ),
            mistake(
                "ka.model({ id = \"parts/lamp.kasset\", version = 1, make = function(s) return ka.point(\"a\") end })",
                "\"id\" of ka.model is \"parts/lamp.kasset\": the path of a script from the root of the project, without its extension, as \"parts/lamp\"",
            ),
        ],
        example: START,
        does: library::model,
    },
    Function {
        name: "motion",
        on: On::Ka,
        group: Group::Model,
        takes: &[
            needed(
                "name",
                Kind::Key,
                "What it is called, as a setting is: open",
            ),
            needed(
                "setting",
                Kind::Key,
                "The setting that goes: a length, an angle or a number of the model",
            ),
            needed("from", NUMBER, "Its value at the start, within its limits"),
            needed(
                "to",
                NUMBER,
                "Its value at the end, within its limits: another one",
            ),
        ],
        options: &[needed(
            "seconds",
            SECONDS,
            "How long it takes: the setting goes evenly from one value to the other",
        )],
        gives: Gives::Motion,
        says: "A movement of the model, for its \"motions\": one setting goes from a value to another, and only the places of the parts change. Kassets notes them when it is asked for, and plays what it noted.",
        errors: &[
            mistake(
                "ka.motion(\"open\", \"open\", 0, 90, { seconds = 0 })",
                "\"seconds\" of ka.motion is 0: from 0.001 to 3600",
            ),
            mistake(
                "ka.motion(\"open\", \"open\", 90, 90, { seconds = 2 })",
                "the movement \"open\" goes from 90 to 90: it goes from a value to another",
            ),
            mistake(
                "ka.model({ version = 1, motions = { ka.motion(\"open\", \"open\", 0, 90, { seconds = 2 }) }, make = function(s) return ka.point(\"a\") end })",
                "the movement \"open\" goes along \"open\", which is no setting of the model: there is none",
            ),
            mistake(
                "ka.model({ version = 1, settings = { ka.switch(\"lit\", false) }, motions = { ka.motion(\"on\", \"lit\", 0, 1, { seconds = 2 }) }, make = function(s) return ka.point(\"a\") end })",
                "the movement \"on\" goes along \"lit\", a switch: a movement goes along a length, an angle or a number",
            ),
            mistake(
                "ka.model({ version = 1, settings = { ka.angle(\"open\", 0, { min = 0, max = 90 }) }, motions = { ka.motion(\"open\", \"open\", 0, 120, { seconds = 2 }) }, make = function(s) return ka.point(\"a\") end })",
                "the movement \"open\" reaches 120, and \"open\" goes from 0 to 90",
            ),
        ],
        example: include_str!("api/examples/motion.kasset"),
        does: library::motion,
    },
    Function {
        name: "make",
        on: On::Model,
        group: Group::Model,
        takes: &[or(
            "settings",
            Kind::Values,
            Without::Says("as its script says"),
            "Those that change, and detail, which is else the one around",
        )],
        options: &[may(
            "variant",
            Kind::Text,
            "One of the variants of the script that gives the model back: the name of its file, without .toml. The settings come over its own",
        )],
        gives: Gives::Part,
        says: "The part of a model, of another script too, as many times as wanted.",
        errors: &[
            mistake(
                "ka.model({ version = 1, make = function(s) return ka.point(\"a\") end }):make({ size = 1 })",
                "there is no setting \"size\": there are \"detail\"",
            ),
            mistake(
                "ka.model({ version = 1, make = function(s) return ka.point(\"a\") end }):make({}, { variant = \"blue\" })",
                "this model has no variant: only the one that a script gives back has some",
            ),
            mistake(
                "ka.model({ version = 1, make = function(s) return ka.point(\"a\") end }):make({}, { matter = ka.matter(\"oak\") })",
                ":make has no option \"matter\": a model that is placed has the matter that its own script says",
            ),
        ],
        example: include_str!("api/examples/make.kasset"),
        does: library::make,
    },
    Function {
        name: "file",
        on: On::Ka,
        group: Group::Model,
        takes: &[needed(
            "path",
            Kind::Text,
            "A .glb, .gltf or .fbx file of the project, from the folder of the script: ./bench.glb",
        )],
        options: &[],
        gives: Gives::Model,
        says: "A model of no settings that is a file: its part, as many times as wanted, has the size that the project corrected, and its materials are named after the file.",
        errors: &[mistake(
            "ka.file(\"./bench.kasset\")",
            "ka.file reads a .glb, .gltf or .fbx file: a script is asked for with require",
        )],
        example: include_str!("api/examples/file.kasset"),
        does: library::file,
    },
    Function {
        name: "length",
        on: On::Ka,
        group: Group::Settings,
        takes: &[KEY, needed("value", PLACE, "The one of the script")],
        options: &[
            needed("min", PLACE, "The smallest one"),
            needed("max", PLACE, "The largest one"),
            GROUP,
            NOTE,
        ],
        gives: Gives::Setting,
        says: "A setting in metres.",
        errors: &[
            mistake(
                "ka.length(\"back height\", 0.5, { min = 0.3, max = 0.7 })",
                "the name of ka.length is \"back height\": only letters, digits and \"_\", as back_height",
            ),
            mistake(
                "ka.length(\"width\", 2, { min = 0.4, max = 1 })",
                "the setting \"width\" is 2: from 0.4 to 1 metres, by its own limits",
            ),
            mistake(
                "ka.length(\"width\", 0.5)",
                "ka.length needs \"min\" between { }: a number",
            ),
        ],
        example: SETTINGS_EXAMPLE,
        does: library::length,
    },
    Function {
        name: "angle",
        on: On::Ka,
        group: Group::Settings,
        takes: &[KEY, needed("value", ANGLE, "The one of the script")],
        options: &[
            needed("min", ANGLE, "The smallest one"),
            needed("max", ANGLE, "The largest one"),
            GROUP,
            NOTE,
        ],
        gives: Gives::Setting,
        says: "A setting in degrees.",
        errors: &[],
        example: SETTINGS_EXAMPLE,
        does: library::angle,
    },
    Function {
        name: "number",
        on: On::Ka,
        group: Group::Settings,
        takes: &[KEY, needed("value", NUMBER, "The one of the script")],
        options: &[
            needed("min", NUMBER, "The smallest one"),
            needed("max", NUMBER, "The largest one"),
            GROUP,
            NOTE,
        ],
        gives: Gives::Setting,
        says: "A setting that is a number without a unit.",
        errors: &[],
        example: SETTINGS_EXAMPLE,
        does: library::number,
    },
    Function {
        name: "whole",
        on: On::Ka,
        group: Group::Settings,
        takes: &[KEY, needed("value", WHOLE, "The one of the script")],
        options: &[
            or("min", WHOLE, Without::Says("no limit"), "The smallest one"),
            or("max", WHOLE, Without::Says("no limit"), "The largest one"),
            GROUP,
            NOTE,
        ],
        gives: Gives::Setting,
        says: "A setting that is a whole number: how many of something.",
        errors: &[mistake(
            "ka.whole(\"boards\", 2.5)",
            "the value of ka.whole is 2.5: a whole number is asked for",
        )],
        example: SETTINGS_EXAMPLE,
        does: library::whole,
    },
    Function {
        name: "switch",
        on: On::Ka,
        group: Group::Settings,
        takes: &[KEY, needed("value", Kind::Switch, "The one of the script")],
        options: &[GROUP, NOTE],
        gives: Gives::Setting,
        says: "A setting that is true or false.",
        errors: &[],
        example: SETTINGS_EXAMPLE,
        does: library::switch,
    },
    Function {
        name: "choice",
        on: On::Ka,
        group: Group::Settings,
        takes: &[
            KEY,
            needed("value", Kind::Text, "The one of the script"),
            needed(
                "choices",
                Kind::Words,
                "All of them, the one of the script too",
            ),
        ],
        options: &[
            may(
                "colours",
                Kind::Colours,
                "A colour for some of its words, by the word: only for the eye",
            ),
            GROUP,
            NOTE,
        ],
        gives: Gives::Setting,
        says: "A setting that is one of some words, as { \"star\", \"legs\" }.",
        errors: &[
            mistake(
                "ka.choice(\"base\", \"star\", { \"legs\", \"wheels\" })",
                "the setting \"base\" is \"star\": one of \"legs\", \"wheels\" is asked for, by its own limits",
            ),
            mistake(
                "ka.choice(\"wood\", \"oak\", { \"oak\", \"walnut\" }, { colours = { pine = \"#d9b77e\" } })",
                "\"colours\" of ka.choice has \"pine\", which is no choice of \"wood\": there are \"oak\", \"walnut\"",
            ),
        ],
        example: SETTINGS_EXAMPLE,
        does: library::choice,
    },
    Function {
        name: "part",
        on: On::Ka,
        group: Group::Parts,
        takes: &[
            needed("name", Kind::Name, "What it is found by, once exported too"),
            needed("things", Kind::Things, "The shapes and the parts it holds"),
        ],
        options: &[
            or(
                "apart",
                SIZE,
                Without::Says("the limit apart of the project"),
                "How far, in metres, a piece of it, or of what it holds, may be from the nearest one: the limit apart is this length there",
            ),
            ID,
            or(
                "matter",
                Kind::Matter,
                Without::Says("that of the part that holds it"),
                "What it is made of, and what it holds that says no other, but for a model that is placed: that one has what its own script says",
            ),
        ],
        gives: Gives::Part,
        says: "A piece of the model that has a name.",
        errors: &[
            mistake(
                "ka.part(\"seat\", ka.box(1, 1, 1))",
                "the things of ka.part is a shape: a list of shapes and parts is asked for",
            ),
            mistake(
                "ka.part(\"leg/left\", {})",
                "the name of ka.part is \"leg/left\": a name has no \"/\", \"#\" nor \"~\"",
            ),
            mistake(
                "ka.part(\"wheel\", {}, { apart = 0 })",
                "\"apart\" of ka.part is 0: from 0.00001 to 1000000 metres",
            ),
            mistake(
                "ka.part(\"gate\", { ka.point(\"hook\"), ka.point(\"ring\", { id = \"hook\" }) })",
                "in the part \"gate\", two parts have the identity \"hook\", given at main.luau:1 and at main.luau:1: each says its own with id",
            ),
            mistake(
                "ka.part(\"wall\", {}, { matter = ka.material(\"oak\") })",
                "\"matter\" of ka.part is a material: a matter is asked for",
            ),
        ],
        example: PARTS_EXAMPLE,
        does: library::part,
    },
    Function {
        name: "point",
        on: On::Ka,
        group: Group::Parts,
        takes: &[needed("name", Kind::Name, "Its name")],
        options: &[ID, ROLE],
        gives: Gives::Part,
        says: "A part that holds nothing: a place to attach something to. It faces +Z, as the front of a model does.",
        errors: &[],
        example: PARTS_EXAMPLE,
        does: library::point,
    },
    Function {
        name: "volume",
        on: On::Ka,
        group: Group::Parts,
        takes: &[
            needed("name", Kind::Name, "Its name, as a file holds it"),
            needed(
                "shape",
                Kind::ShapeOrSize {
                    min: SMALLEST,
                    max: FAR,
                },
                "A shape, or the width of a box along X",
            ),
            or(
                "height",
                SIZE,
                Without::Says("only for a box"),
                "Of a box, along Y",
            ),
            or(
                "depth",
                SIZE,
                Without::Says("only for a box"),
                "Of a box, along Z",
            ),
        ],
        options: &[
            or(
                "convex",
                Kind::Switch,
                Without::Says("the shape as it is"),
                "true carries the smallest convex form around the shape, of 255 corners at most, as an engine asks for",
            ),
            ID,
            ROLE,
        ],
        gives: Gives::Part,
        says: "A point that carries a shape, or a box around it when it is given three lengths, which is not drawn.",
        errors: &[
            mistake(
                "ka.volume(\"reach\", 1, 2, 3, { convex = true })",
                "ka.volume: \"convex\" is only for a shape: a box is convex already",
            ),
            mistake(
                "ka.volume(\"reach\", 1, 2)",
                "ka.volume: a box is given its width, its height and its depth",
            ),
            mistake(
                "ka.volume(\"reach\", ka.box(1, 1, 1), 2)",
                "ka.volume: a shape is given alone: its height and its depth are its own",
            ),
        ],
        example: PARTS_EXAMPLE,
        does: library::volume,
    },
    Function {
        name: "matter",
        on: On::Ka,
        group: Group::Parts,
        takes: &[needed(
            "name",
            Kind::Name,
            "What a game finds its own numbers by. Two matters of one name are one for it, however each breaks",
        )],
        options: &[
            ID,
            or(
                "pieces",
                Kind::Number {
                    unit: Unit::Metres,
                    min: SMALLEST_PIECE,
                    max: FAR,
                },
                Without::Says("a name only"),
                "The size of the pieces that a part of it is broken into, where the project turns destruction on. Larger than each shape of the part, it takes it apart shape by shape, each whole: a crate, board by board",
            ),
            or(
                "into",
                Kind::Word(&["splinters"]),
                Without::Says("lumps, as concrete"),
                "Splinters are long along the longest side of the shape as it was made, and as wide as pieces says: only with pieces",
            ),
            or(
                "inside",
                Kind::Material,
                Without::Says("that of the shape"),
                "The material of the faces inside, which a break shows: only with pieces",
            ),
            or(
                "seed",
                SEED,
                Without::Says("0, so always the same pieces"),
                "Another one gives other pieces: only with pieces",
            ),
        ],
        gives: Gives::Matter,
        says: "What a part is made of, which its materials do not say: a wall is concrete, painted or not.",
        errors: &[
            mistake(
                "ka.matter(\"oak\", { pieces = 0 })",
                "\"pieces\" of ka.matter is 0: from 0.01 to 1000000 metres",
            ),
            mistake(
                "ka.matter(\"oak\", { pieces = 0.04, into = \"splinter\" })",
                "\"into\" of ka.matter is \"splinter\": \"splinters\"?",
            ),
            mistake(
                "ka.matter(\"oak\", { pieces = 0.04, into = \"lumps\" })",
                "\"into\" of ka.matter is \"lumps\": leave it out, and the pieces are lumps",
            ),
            mistake(
                "ka.matter(\"oak\", { seed = 3 })",
                "the matter \"oak\" has \"seed\" and no \"pieces\": it is broken only once their size is said",
            ),
            mistake(
                "{ ka.matter(\"oak\"), ka.matter(\"oak\", { id = \"wood\" }) }",
                "there is another matter \"oak\" at main.luau:1: \"id\" is not the same. One of them needs another name",
            ),
            mistake(
                "{ ka.matter(\"oak\"), ka.matter(\"oak_dark\", { id = \"oak\" }) }",
                "the matter \"oak_dark\" has the identity \"oak\", as the matter \"oak\" at main.luau:1 has: one of them says another with id",
            ),
        ],
        example: include_str!("api/examples/matter.kasset"),
        does: library::matter,
    },
    Function {
        name: "material",
        on: On::Ka,
        group: Group::Materials,
        takes: &[needed(
            "name",
            Kind::Name,
            "Two materials of one name are one, and say the same",
        )],
        options: &[
            ID,
            may(
                "texture",
                Kind::Textures,
                "Its pictures, by their paths from the folder of the script",
            ),
            or(
                "pattern",
                Kind::Number {
                    unit: Unit::Metres,
                    min: 0.001,
                    max: 1000.0,
                },
                Without::Number(1.0),
                "How long the picture is on the shape",
            ),
            or(
                "tint",
                Kind::Colour,
                Without::Says("a light grey"),
                "Its colour, when it has no picture for it",
            ),
            or(
                "roughness",
                SHARE,
                Without::Number(0.7),
                "0 shines, 1 is dull, when it has no picture for it",
            ),
            or(
                "metallic",
                SHARE,
                Without::Number(0.0),
                "1 is a metal, when it has no picture for it",
            ),
            or(
                "opacity",
                SHARE,
                Without::Says("opaque"),
                "How much of what is behind it is hidden, the same all over",
            ),
            may(
                "cutout",
                SHARE,
                "Over 0: a point is there when the alpha of the picture color is at least this",
            ),
            may(
                "glow",
                Kind::Colour,
                "The colour of the light it gives off, as a lamp or a screen does",
            ),
            or(
                "strength",
                Kind::Number {
                    unit: Unit::None,
                    min: 0.0,
                    max: 1000.0,
                },
                // Not a number that is the same as saying nothing: it is an error without a glow.
                Without::Says("1"),
                "How strong that light is, over 1 for one that dazzles: only with glow",
            ),
            or(
                "engine",
                SHARE,
                Without::Number(1.0),
                "A number for the shader of an engine, which one picture writes in the alpha of its occlusion, roughness and metal, and Kassets never reads",
            ),
        ],
        gives: Gives::Material,
        says: "What a shape is painted with.",
        errors: &[
            mistake(
                "ka.material(\"oak\", { tint = \"brown\" })",
                "\"tint\" of ka.material is \"brown\": a colour is written \"#8a5a3c\"",
            ),
            mistake(
                "ka.material(\"oak\", { texture = { colour = \"./oak.png\" } })",
                "\"texture\" of ka.material has no \"colour\": \"color\"?",
            ),
            mistake(
                "{ ka.material(\"oak\"), ka.material(\"oak_dark\", { id = \"oak\" }) }",
                "the material \"oak_dark\" has the identity \"oak\", as the material \"oak\" at main.luau:1 has: one of them says another with id",
            ),
        ],
        example: MATERIAL_EXAMPLE,
        does: library::material,
    },
    Function {
        name: "box",
        on: On::Ka,
        group: Group::Shapes,
        takes: &[
            needed("width", SIZE, "Along X"),
            needed("height", SIZE, "Along Y"),
            needed("depth", SIZE, "Along Z"),
        ],
        options: &[ROUND],
        gives: Gives::Shape,
        says: "A box around the origin, which is its middle.",
        errors: &[
            mistake(
                "ka.box(0.1, 0.1, 0.1, { round = 0.2 })",
                "ka.box: \"round\" is 0.2, and there is room for 0.05",
            ),
            mistake(
                "ka.box(0.1, 0.1, 0.1, { rond = 0.01 })",
                "ka.box has no option \"rond\": \"round\"?",
            ),
        ],
        example: include_str!("api/examples/box.kasset"),
        does: library::cuboid,
    },
    Function {
        name: "turned",
        on: On::Ka,
        group: Group::Shapes,
        takes: &[needed(
            "points",
            Kind::Points {
                numbers: &["radius", "height", "round"],
                least: 2,
                unit: Unit::Metres,
            },
            "The line that is turned. round is the radius of the corner there",
        )],
        options: &[or(
            "sides",
            SIDES,
            Without::Says("round"),
            "To see them: 6 are a nut",
        )],
        gives: Gives::Shape,
        says: "A line turned around Y, closed flat at both ends.",
        errors: &[mistake(
            "ka.turned({ { 0.1, 0 }, { 0.1, 0.2, 0.3 }, { 0, 0.2 } })",
            "ka.turned: the radius of point 2 is 0.3, and there is room for 0.2",
        )],
        example: include_str!("api/examples/turned.kasset"),
        does: library::turned,
    },
    Function {
        name: "swept",
        on: On::Ka,
        group: Group::Shapes,
        takes: &[needed(
            "points",
            Kind::Points {
                numbers: &["x", "y", "z", "round"],
                least: 3,
                unit: Unit::Metres,
            },
            "The line it follows. round is the radius of the corner there",
        )],
        options: &[
            needed("side", Kind::Way, "The way its width goes, across the line"),
            needed("width", SIZES, "Along side. A list goes along the line"),
            needed("height", SIZES, "Across side. A list goes along the line"),
            ROUND,
            or(
                "ends",
                RADIUS,
                Without::Number(0.0),
                "How far its round ends go past the line. 0 is flat",
            ),
        ],
        gives: Gives::Shape,
        says: "A bar along a line.",
        errors: &[mistake(
            "ka.swept({ { 0, 0, 0 }, { 0, 1, 0 } }, { side = { 0, 1, 0 }, width = 0.1, height = 0.1 })",
            "ka.swept: the line goes the way of its side: the side is the way the width goes, across the line",
        )],
        example: include_str!("api/examples/swept.kasset"),
        does: library::swept,
    },
    Function {
        name: "rope",
        on: On::Ka,
        group: Group::Shapes,
        takes: &[needed(
            "points",
            Kind::Points {
                numbers: &["x", "y", "z"],
                least: 2,
                unit: Unit::Metres,
            },
            "It goes through each of them, and hangs between two along -Y",
        )],
        options: &[
            needed("width", SIZE, "Across it"),
            or(
                "length",
                SIZES,
                Without::Says("taut, straight from each point to the next"),
                "At rest, never shorter than its way. One for the whole, or a list, one from each point to the next",
            ),
        ],
        gives: Gives::Shape,
        says: "A round tube along a line that hangs, which only pulls: a cable, a stay, a cord. Its ends are the fixings that hold it.",
        errors: &[mistake(
            "ka.rope({ { 0, 0, 0 }, { 3, 0, 0 } }, { width = 0.01, length = 2.9 })",
            "ka.rope: it is 2.9 m long, and its points are 3 m apart: a rope only pulls, and is never shorter than its way",
        )],
        example: include_str!("api/examples/rope.kasset"),
        does: library::rope,
    },
    Function {
        name: "extruded",
        on: On::Ka,
        group: Group::Shapes,
        takes: &[
            needed(
                "ring",
                RING,
                "The outline, all at one height, as ka.ring gives too",
            ),
            needed("height", SIZE, "How thick it is, upwards"),
        ],
        options: &[
            or(
                "holes",
                Kind::Rings,
                Without::Says("none"),
                "Rings in the plane of the outline, whichever way they turn, that go through it. round rounds their rims too: they are wider at the ends",
            ),
            ROUND,
        ],
        gives: Gives::Shape,
        says: "A flat outline, made thick, with its holes.",
        errors: &[
            mistake(
                "ka.extruded({ { 0, 0, 0 }, { 1, 0, 0 }, { 1, 1, 0 } }, 0.1)",
                "ka.extruded: the outline is not flat: point 1 is at the height 0 and point 3 at 1",
            ),
            mistake(
                "ka.extruded(ka.ring(1, 1, 0), 0.1, { holes = { ka.ring(2, 0.5, 0) } })",
                "ka.extruded: hole 1 crosses the outline",
            ),
        ],
        example: include_str!("api/examples/extruded.kasset"),
        does: library::extruded,
    },
    Function {
        name: "skin",
        on: On::Ka,
        group: Group::Shapes,
        takes: &[needed(
            "rings",
            Kind::Rings,
            "From one end to the other, all of as many points, as ka.ring gives",
        )],
        options: &[
            or(
                "open",
                Kind::Word(&["start", "end", "both"]),
                Without::Says("both are closed"),
                "The ends that are left open",
            ),
            or(
                "flip",
                Kind::Switch,
                Without::Says("the side that its volume says"),
                "On a skin left open, true takes its other side as its outside",
            ),
        ],
        gives: Gives::Shape,
        says: "A skin over rings, whose outside is the side that its volume says once each open end is closed flat.",
        errors: &[
            mistake(
                "ka.skin({ ka.ring(1, 1, 0, { sides = 8 }), ka.ring(1, 1, 1, { sides = 12 }) })",
                "ka.skin: the rings have as many points as each other: the first has 8, and ring 2 has 12",
            ),
            mistake(
                "ka.skin({ ka.ring(1, 1, 0), ka.ring(1, 1, 1) }, { flip = true })",
                "ka.skin: \"flip\" is only for a skin that is left open: the outside of a closed one is that of its volume",
            ),
        ],
        example: SKIN_EXAMPLE,
        does: library::skin,
    },
    Function {
        name: "ring",
        on: On::Ka,
        group: Group::Shapes,
        takes: &[
            needed("width", SIZE, "Along X"),
            needed("depth", SIZE, "Along Z"),
            needed("y", PLACE, "Its height"),
        ],
        options: &[
            or(
                "soft",
                Kind::Number {
                    unit: Unit::None,
                    min: 1.0,
                    max: 100.0,
                },
                Without::Number(2.0),
                "2 is an ellipse. Above, a rectangle with round corners",
            ),
            or(
                "taper",
                Kind::Number {
                    unit: Unit::None,
                    min: -0.99,
                    max: 0.99,
                },
                Without::Number(0.0),
                "The share by which it is wider in front",
            ),
            or(
                "sides",
                SIDES,
                Without::Says("64, or 20 in light"),
                "How many points",
            ),
        ],
        gives: Gives::Points,
        says: "The points of a ring around Y, for ka.skin and ka.extruded.",
        errors: &[mistake(
            "ka.ring(1, 1, 0, { soft = 0.5 })",
            "\"soft\" of ka.ring is 0.5: from 1 to 100",
        )],
        example: SKIN_EXAMPLE,
        does: library::ring,
    },
    Function {
        name: "random",
        on: On::Ka,
        group: Group::Numbers,
        takes: &[
            needed(
                "seed",
                SEED,
                "Another one changes all the numbers: a setting of the script",
            ),
            needed(
                "name",
                Kind::Text,
                "What the number is for, 300 letters at most",
            ),
            needed("min", ANY, "The smallest one"),
            needed("max", ANY, "It is never reached, unless min is the same"),
        ],
        options: &[],
        gives: Gives::Number,
        says: "A number from min up to max, the same for the same four, whatever else is asked for.",
        errors: &[
            mistake(
                "ka.random(1.5, \"book_1\", 0, 1)",
                "the seed of ka.random is 1.5: a whole number is asked for",
            ),
            mistake(
                "ka.random(1, \"book_1\", 5, 2)",
                "ka.random goes from 5 to 2: \"min\" is the smallest",
            ),
        ],
        example: include_str!("api/examples/random.kasset"),
        does: library::random,
    },
    Function {
        name: "move",
        on: On::Both,
        group: Group::Things,
        takes: &[
            needed("x", PLACE, "To the right of who looks at the front"),
            needed("y", PLACE, "Up"),
            needed("z", PLACE, "To the front"),
        ],
        options: &[],
        gives: Gives::Same,
        says: "Moved by so much.",
        errors: &[mistake(
            "ka.box(1, 1, 1).move(0, 1, 0)",
            "move is called on a shape or a part, with \":\", as thing:move(…)",
        )],
        example: include_str!("api/examples/box.kasset"),
        does: library::moved,
    },
    Function {
        name: "turn",
        on: On::Both,
        group: Group::Things,
        takes: &[
            needed("axis", AXIS, "What it turns around, through the origin"),
            needed("degrees", ANGLE, "By the right hand"),
        ],
        options: &[],
        gives: Gives::Same,
        says: "Turned around an axis, \"x\", \"y\" or \"z\", through the origin.",
        errors: &[mistake(
            "ka.box(1, 1, 1):turn(\"up\", 90)",
            "the axis of :turn is \"up\": there are \"x\", \"y\", \"z\"",
        )],
        example: include_str!("api/examples/turn.kasset"),
        does: library::turn,
    },
    Function {
        name: "mirror",
        on: On::Both,
        group: Group::Things,
        takes: &[needed(
            "axis",
            AXIS,
            "The axis whose numbers change their sign",
        )],
        options: &[],
        gives: Gives::Same,
        says: "As in a mirror at the origin: \"x\" makes the left one of the right one.",
        errors: &[],
        example: PARTS_EXAMPLE,
        does: library::mirror,
    },
    Function {
        name: "paint",
        on: On::Shape,
        group: Group::Things,
        takes: &[needed("material", Kind::Material, "What ka.material gives")],
        options: &[],
        gives: Gives::Shape,
        says: "The same shape, of that material.",
        errors: &[mistake(
            "ka.box(1, 1, 1):paint(\"#8a5a3c\")",
            "the material of :paint is a text: a material is asked for",
        )],
        example: MATERIAL_EXAMPLE,
        does: library::paint,
    },
    Function {
        name: "warp",
        on: On::Shape,
        group: Group::Things,
        takes: &[needed(
            "function",
            Kind::Function,
            "Takes x, y and z, and gives back three numbers. It makes no shape",
        )],
        options: &[],
        gives: Gives::Shape,
        says: "Each point goes where the function says. A box has points at its edges only.",
        errors: &[mistake(
            "ka.box(1, 1, 1):warp(function(x, y, z) return x, y end)",
            ":warp: the function gives back a number, a number, nothing: three numbers are asked for, x, y and z",
        )],
        example: include_str!("api/examples/warp.kasset"),
        does: library::warp,
    },
    Function {
        name: "cut",
        on: On::Shape,
        group: Group::Things,
        takes: &[
            needed("point", Kind::Way, "A point of the plane that cuts it"),
            needed(
                "way",
                Kind::Way,
                "Across the plane: what is on the side it points to is taken off",
            ),
        ],
        options: &[may(
            "inside",
            Kind::Material,
            "The material of the faces where it is cut. Without it, that of the shape",
        )],
        gives: Gives::ShapeOrNil,
        says: "What is left of the shape on one side of a plane, closed again there by a flat face. Nil when nothing is left.",
        errors: &[mistake(
            "ka.box(1, 1, 1):cut({ 0, 0, 0 }, { 0, 0, 0 })",
            ":cut: the way goes nowhere: its three numbers are 0",
        )],
        example: include_str!("api/examples/cut.kasset"),
        does: library::cut,
    },
    Function {
        name: "sign",
        on: On::Shape,
        group: Group::Things,
        takes: &[
            needed(
                "image",
                Kind::ImageOrMaterial,
                "A .png or .jpg file of the project, from the folder of the script: ./signs/12.png. Or what ka.material gives, for a picture that an engine gives: it covers the whole of it",
            ),
            needed("point", Kind::Way, "Where its middle is, on the shape"),
            needed("way", Kind::Way, "Where it is seen from"),
            needed(
                "width",
                SIZE,
                "In metres: the height of an image follows, and each of its pixels is a texel",
            ),
        ],
        options: &[
            may(
                "height",
                SIZE,
                "In metres, for a material, which needs it: that of an image is its own",
            ),
            or(
                "turn",
                ANGLE,
                Without::Says("0"),
                "Degrees, the other way to a clock as it is seen",
            ),
        ],
        gives: Gives::Shape,
        says: "The same shape, with an image, or a material of its own, laid at a place of it: its outline is cut in the faces, on a flat face or around a turned shape. Its top goes up, or away on a face that looks up or down, or along the axis of a turned shape. Before :warp, which bends it with the rest.",
        errors: &[
            mistake(
                "ka.box(1, 1, 1):sign(\"./door.gif\", { 0, 0, 0.5 }, { 0, 0, 1 }, 0.2)",
                ":sign: the image \"./door.gif\" is not a PNG or a JPEG: a .png, .jpg or .jpeg file is asked for",
            ),
            mistake(
                "ka.box(1, 1, 1):sign(ka.material(\"number\"), { 0, 0, 0.5 }, { 0, 0, 1 }, 0.2)",
                ":sign: a material has no image to read the height from: give it, as { height = 0.1 }",
            ),
        ],
        example: include_str!("api/examples/sign.kasset"),
        does: library::sign,
    },
    Function {
        name: "divided",
        on: On::Shape,
        group: Group::Things,
        takes: &[needed(
            "length",
            SIZE,
            "The longest a side of a triangle may be, in metres, whatever s.detail is",
        )],
        options: &[],
        gives: Gives::Shape,
        says: "The same shape, with points enough for :warp to bend it: no side of a triangle is longer than the length.",
        errors: &[mistake(
            "ka.box(1, 1, 1):divided(0)",
            "the length of :divided is 0: from 0.00001 to 1000000 metres",
        )],
        example: include_str!("api/examples/divided.kasset"),
        does: library::divided,
    },
    Function {
        name: "lay",
        on: On::Shape,
        group: Group::Things,
        takes: &[],
        options: &[
            or(
                "at",
                Kind::Way,
                Without::Says("where the shape starts it"),
                "Where the pattern starts: a corner, for the faces that share it to start there whatever the lengths are. Out of the shape, a flat face goes on to it",
            ),
            or(
                "turn",
                ANGLE,
                Without::Says("0"),
                "Degrees, around where the pattern starts, the other way to a clock as each face is seen",
            ),
        ],
        gives: Gives::Shape,
        says: "The same shape, with the pattern of its material moved and turned on it: nothing is stretched, and no point is made. One of the two options is needed, and a second call takes the place of the first.",
        errors: &[
            mistake(
                "ka.box(1, 1, 1):lay()",
                ":lay: nothing is asked: give where the pattern starts, as { at = { 0, 0, 0 } }, how it is turned, as { turn = 90 }, or both",
            ),
            mistake(
                "ka.box(1, 1, 1):lay({ at = 0.5 })",
                "\"at\" of :lay is a number: { x, y, z } is asked for",
            ),
        ],
        example: include_str!("api/examples/lay.kasset"),
        does: library::lay,
    },
    Function {
        name: "named",
        on: On::Part,
        group: Group::Things,
        takes: &[needed("name", Kind::Name, "The new one")],
        options: &[
            may(
                "label",
                Kind::Text,
                "What is read beside the name, 300 letters at most. No change holds on to it",
            ),
            ID,
        ],
        gives: Gives::Part,
        says: "The same part under another name, for a copy.",
        errors: &[
            mistake(
                "ka.box(1, 1, 1):named(\"lid\")",
                "a shape has no \"named\": there are \"move\", \"turn\", \"mirror\", \"paint\", \"warp\", \"cut\", \"sign\", \"divided\", \"lay\"",
            ),
            mistake(
                "ka.point(\"lamp\"):named(\"lamp_1\", { label = \"\" })",
                "\"label\" of :named is \"\": it is empty",
            ),
        ],
        example: PARTS_EXAMPLE,
        does: library::named,
    },
    Function {
        name: "point",
        on: On::Part,
        group: Group::Things,
        takes: &[needed(
            "path",
            Kind::Text,
            "Its name, or the names from the part down to it, with \"/\" between them, when several have it",
        )],
        options: &[],
        gives: Gives::Part,
        says: "A point that the part holds, where the part is as it is placed. Moving the part later does not move what was read.",
        errors: &[
            mistake(
                "ka.part(\"pipe\", { ka.point(\"out\") }):point(\"outt\")",
                "the part \"pipe\" has no point \"outt\": \"out\"?",
            ),
            mistake(
                "ka.part(\"rack\", { ka.part(\"left\", { ka.point(\"in\") }), ka.part(\"right\", { ka.point(\"in\") }) }):point(\"in\")",
                "the part \"rack\" has 2 points \"in\": the path tells which, as \"left/in\" or \"right/in\"",
            ),
            mistake(
                "ka.part(\"rail\", { ka.point(\"end\"), ka.point(\"end\"):move(1, 0, 0) }):point(\"end\")",
                "the part \"rail\" has 2 points \"end\": only their order tells them apart, give each a name of its own",
            ),
        ],
        example: POINTS_EXAMPLE,
        does: library::point_of,
    },
    Function {
        name: "onto",
        on: On::Part,
        group: Group::Things,
        takes: &[
            needed("name", Kind::Text, "Its own point, as :point finds it"),
            needed("point", Kind::Point, "Where it goes, as :point gives it"),
        ],
        options: &[
            may(
                "facing",
                Kind::Switch,
                "true turns it by half a circle around the +Y of the point, for two faces that look at each other",
            ),
            or(
                "turn",
                ANGLE,
                Without::Says("0"),
                "Degrees, around the +Y of the point, as a door on its hinge",
            ),
        ],
        gives: Gives::Part,
        says: "Placed so that its own point is on the other: same place, same +Z, same +Y.",
        errors: &[mistake(
            "ka.part(\"tap\", { ka.point(\"in\") }):onto(\"in\", ka.part(\"pipe\", { ka.point(\"out\") }))",
            "the point of :onto is a part: a point is asked for",
        )],
        example: POINTS_EXAMPLE,
        does: library::onto,
    },
    Function {
        name: "xyz",
        on: On::Part,
        group: Group::Things,
        takes: &[],
        options: &[],
        gives: Gives::Place,
        says: "The place of a point, to count with. Of another part, that of its pivot.",
        errors: &[mistake(
            "ka.point(\"out\").xyz()",
            "xyz is called on a part, with \":\", as thing:xyz(…)",
        )],
        example: POINTS_EXAMPLE,
        does: library::xyz,
    },
    Function {
        name: "holds",
        on: On::Part,
        group: Group::Things,
        takes: &[
            needed(
                "one",
                Kind::Text,
                "The part that it holds, as :point finds a point: its name, or the names from the part that the point is put in, with \"/\" between them",
            ),
            or(
                "other",
                Kind::Text,
                Without::Says("the part that the point is put in"),
                "The part that it is held to, found in the same way",
            ),
        ],
        options: &[],
        gives: Gives::Part,
        says: "The same point, that says that two parts are held together there, under its name. They are looked for once it is put in a part, and each is one that draws.",
        errors: &[
            mistake(
                "ka.part(\"gate\", { ka.part(\"leaf\", { ka.box(1, 1, 1) }), ka.box(1, 1, 1), ka.point(\"hinge\"):holds(\"laef\") })",
                "the fixing \"hinge\" holds \"laef\", and the part \"gate\" has no part \"laef\": \"leaf\"?",
            ),
            mistake(
                "ka.part(\"leaf\", {}):holds(\"post\")",
                ":holds is for a point, and \"leaf\" is a part: put a point in it, or beside it",
            ),
            mistake(
                "ka.part(\"gate\", { ka.part(\"leaf\", { ka.box(1, 1, 1) }), ka.point(\"hinge\"):holds(\"leaf\", \"leaf\") })",
                "the fixing \"hinge\" holds \"leaf\" and itself: a fixing is between two parts",
            ),
        ],
        example: HOLDS_EXAMPLE,
        does: library::holds,
    },
    Function {
        name: "anchors",
        on: On::Part,
        group: Group::Things,
        takes: &[or(
            "part",
            Kind::Text,
            Without::Says("the part that the point is put in"),
            "The part that is held, found as :holds finds it",
        )],
        options: &[],
        gives: Gives::Part,
        says: "The same point, that says that a part is held there by something that is not in the model, as the ground.",
        errors: &[mistake(
            "ka.part(\"fence\", { ka.part(\"post\", { ka.box(1, 1, 1) }), ka.point(\"foot\"):anchors() })",
            "the anchor \"foot\" holds the part that it is in, \"fence\", which draws nothing itself: name a part that it holds",
        )],
        example: HOLDS_EXAMPLE,
        does: library::anchors,
    },
];
impl Function {
    /// As it is called: `ka.box`, `:move`.
    pub fn called(&self) -> String {
        match self.on {
            On::Ka => format!("ka.{}", self.name),
            _ => format!(":{}", self.name),
        }
    }

    /// As it is written, with all it takes: `ka.box(width, height, depth, { round? })`.
    pub fn written(&self) -> String {
        let named = |entry: &Entry| {
            let mark = if entry.needed { "" } else { "?" };
            format!("{}{mark}", entry.name)
        };
        let mut takes: Vec<_> = self.takes.iter().map(named).collect();
        if !self.options.is_empty() {
            let options: Vec<_> = self.options.iter().map(named).collect();
            takes.push(format!("{{ {} }}", options.join(", ")));
        }
        format!("{}({})", self.called(), takes.join(", "))
    }

    /// All it takes, by order then by name.
    pub fn entries(&self) -> impl Iterator<Item = &'static Entry> + use<> {
        self.takes.iter().chain(self.options)
    }

    /// Whether it can be called on this.
    pub(crate) fn is_on(&self, on: On) -> bool {
        self.on == on || self.on == On::Both && matches!(on, On::Shape | On::Part)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is shown to whoever writes a script says everything, once.
    #[test]
    fn the_table_says_each_function_once() {
        for (index, function) in FUNCTIONS.iter().enumerate() {
            let called = function.called();
            assert!(
                !function.says.is_empty() && function.example.contains(&format!("{called}(")),
                "{called}"
            );
            let same = |other: &Function| other.name == function.name && other.on == function.on;
            assert!(!FUNCTIONS[index + 1..].iter().any(same), "{called} twice");
            let all = || function.entries();
            for entry in all() {
                assert!(!entry.says.is_empty(), "{called}: {}", entry.name);
                let same = all().filter(|other| other.name == entry.name);
                assert_eq!(same.count(), 1, "{called}: {}", entry.name);
            }
            // What may be left out comes after what may not.
            let takes = function.takes.iter().map(|entry| entry.needed);
            assert!(takes.is_sorted_by(|one, next| one >= next), "{called}");
        }
    }
}
