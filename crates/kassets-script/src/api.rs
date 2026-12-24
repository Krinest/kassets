//! What a script finds under `ka`, and what can be done with what it gives. The names, the limits and
//! the sentences of this table are those that are checked, and those that are shown to whoever writes
//! a script: nothing says them a second time.

use crate::library::{self, Does};

/// The version of the functions: a script says the one it was written for.
pub const VERSION: f64 = 1.0;

/// Metres, farther than which a number is a mistake: that of the shapes.
const FAR: f64 = 1e6;
/// The smallest side of something, in metres.
const SMALLEST: f64 = 1e-5;
/// Whole numbers are given as they are up to there.
const MOST_WHOLE: f64 = 1e9;

/// One function.
#[derive(Debug)]
pub struct Function {
    /// `box`, for `ka.box` or `:box`.
    pub name: &'static str,
    pub on: On,
    /// What it takes, in this order.
    pub takes: &'static [Entry],
    /// What it takes after that, by name, between `{ }`.
    pub options: &'static [Entry],
    pub gives: &'static str,
    pub says: &'static str,
    pub(crate) does: Does,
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
    pub says: &'static str,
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
    /// The name of a part or of a material.
    Name,
    /// The name of a setting: letters, digits and `_`.
    Key,
    /// One line for whoever reads.
    Text,
    /// `#rrggbb`
    Colour,
    /// Three numbers.
    Way,
    /// A list of points of `least` to `most` numbers, written so.
    Points {
        each: &'static str,
        least: usize,
        most: usize,
        unit: Unit,
    },
    /// A list of rings, each a list of `{ x, y, z }`.
    Rings,
    /// A list of shapes and of parts.
    Things,
    /// A list of what `ka.length` and the others give.
    Settings,
    /// A list of words.
    Words,
    /// Files, by what they are for: see [`TEXTURES`].
    Textures,
    Material,
    Function,
    /// Values for the settings of a model, by their names, and `detail`.
    Values,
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
            Self::Words => "a list of words",
            Self::Textures => "a list of files, as { color = \"./textures/oak.png\" }",
            Self::Material => "a material",
            Self::Function => "a function",
            Self::Values => "a list of settings, as { width = 0.5 }",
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
const WHOLE: Kind = Kind::Whole {
    min: -MOST_WHOLE,
    max: MOST_WHOLE,
};
const SHARE: Kind = Kind::Number {
    unit: Unit::None,
    min: 0.0,
    max: 1.0,
};
const SIDES: Kind = Kind::Whole {
    min: 3.0,
    max: 10_000.0,
};
const AXIS: Kind = Kind::Word(&["x", "y", "z"]);
const RING: Kind = Kind::Points {
    each: "{ x, y, z }",
    least: 3,
    most: 3,
    unit: Unit::Metres,
};

const fn needed(name: &'static str, kind: Kind, says: &'static str) -> Entry {
    Entry {
        name,
        kind,
        needed: true,
        says,
    }
}

const fn may(name: &'static str, kind: Kind, says: &'static str) -> Entry {
    Entry {
        name,
        kind,
        needed: false,
        says,
    }
}

const KEY: Entry = needed("name", Kind::Key, "How the script reads it: s.name");
const GROUP: Entry = may("group", Kind::Text, "The title it is shown under");
const NOTE: Entry = may("note", Kind::Text, "One line, shown when it is pointed at");
const ROUND: Entry = may(
    "round",
    RADIUS,
    "The radius of its edges. 0 when it is absent",
);

pub const FUNCTIONS: &[Function] = &[
    Function {
        name: "model",
        on: On::Ka,
        takes: &[],
        options: &[
            needed(
                "version",
                WHOLE,
                "The version of these functions the script is written for: 1",
            ),
            may("settings", Kind::Settings, "What can be chosen"),
            needed(
                "make",
                Kind::Function,
                "Takes the settings, and gives one part: the model",
            ),
        ],
        gives: "a model",
        says: "What a script gives back at its end.",
        does: library::model,
    },
    Function {
        name: "length",
        on: On::Ka,
        takes: &[KEY, needed("value", PLACE, "The one of the script")],
        options: &[
            needed("min", PLACE, "The smallest one"),
            needed("max", PLACE, "The largest one"),
            GROUP,
            NOTE,
        ],
        gives: "a setting",
        says: "A setting in metres.",
        does: library::length,
    },
    Function {
        name: "angle",
        on: On::Ka,
        takes: &[KEY, needed("value", ANGLE, "The one of the script")],
        options: &[
            needed("min", ANGLE, "The smallest one"),
            needed("max", ANGLE, "The largest one"),
            GROUP,
            NOTE,
        ],
        gives: "a setting",
        says: "A setting in degrees.",
        does: library::angle,
    },
    Function {
        name: "number",
        on: On::Ka,
        takes: &[KEY, needed("value", NUMBER, "The one of the script")],
        options: &[
            needed("min", NUMBER, "The smallest one"),
            needed("max", NUMBER, "The largest one"),
            GROUP,
            NOTE,
        ],
        gives: "a setting",
        says: "A setting that is a number without a unit.",
        does: library::number,
    },
    Function {
        name: "whole",
        on: On::Ka,
        takes: &[KEY, needed("value", WHOLE, "The one of the script")],
        options: &[
            may("min", WHOLE, "The smallest one"),
            may("max", WHOLE, "The largest one"),
            GROUP,
            NOTE,
        ],
        gives: "a setting",
        says: "A setting that is a whole number: how many of something.",
        does: library::whole,
    },
    Function {
        name: "switch",
        on: On::Ka,
        takes: &[KEY, needed("value", Kind::Switch, "The one of the script")],
        options: &[GROUP, NOTE],
        gives: "a setting",
        says: "A setting that is true or false.",
        does: library::switch,
    },
    Function {
        name: "choice",
        on: On::Ka,
        takes: &[
            KEY,
            needed("value", Kind::Text, "The one of the script"),
            needed(
                "choices",
                Kind::Words,
                "All of them, the one of the script too",
            ),
        ],
        options: &[GROUP, NOTE],
        gives: "a setting",
        says: "A setting that is one of a list of words.",
        does: library::choice,
    },
    Function {
        name: "part",
        on: On::Ka,
        takes: &[
            needed("name", Kind::Name, "What a change is put on it by"),
            needed("things", Kind::Things, "The shapes and the parts it holds"),
        ],
        options: &[],
        gives: "a part",
        says: "A piece of the model that has a name.",
        does: library::part,
    },
    Function {
        name: "point",
        on: On::Ka,
        takes: &[needed("name", Kind::Name, "Its name")],
        options: &[],
        gives: "a part",
        says: "A part that holds nothing: a place to attach something to.",
        does: library::point,
    },
    Function {
        name: "material",
        on: On::Ka,
        takes: &[needed(
            "name",
            Kind::Name,
            "Two materials of one name are one, and say the same",
        )],
        options: &[
            may(
                "texture",
                Kind::Textures,
                "Its pictures, by what they are for, each by its path from the folder of the script",
            ),
            may(
                "pattern",
                Kind::Number {
                    unit: Unit::Metres,
                    min: 0.001,
                    max: 1000.0,
                },
                "How long the picture is on the shape. 1 when it is absent",
            ),
            may(
                "tint",
                Kind::Colour,
                "Its colour, when it has no picture for it",
            ),
            may(
                "roughness",
                SHARE,
                "When it has no picture for it. 0.7 when it is absent",
            ),
            may(
                "metallic",
                SHARE,
                "When it has no picture for it. 0 when it is absent",
            ),
        ],
        gives: "a material",
        says: "What a shape is painted with.",
        does: library::material,
    },
    Function {
        name: "box",
        on: On::Ka,
        takes: &[
            needed("width", SIZE, "Along X"),
            needed("height", SIZE, "Along Y"),
            needed("depth", SIZE, "Along Z"),
        ],
        options: &[ROUND],
        gives: "a shape",
        says: "A box around its middle.",
        does: library::cuboid,
    },
    Function {
        name: "turned",
        on: On::Ka,
        takes: &[needed(
            "points",
            Kind::Points {
                each: "{ radius, height } or { radius, height, round }",
                least: 2,
                most: 3,
                unit: Unit::Metres,
            },
            "The line that is turned. The last number is the radius of the corner",
        )],
        options: &[may(
            "sides",
            SIDES,
            "To see them: 6 are a nut. It is round when they are absent",
        )],
        gives: "a shape",
        says: "A line turned around Y, closed flat at both ends.",
        does: library::turned,
    },
    Function {
        name: "swept",
        on: On::Ka,
        takes: &[needed(
            "points",
            Kind::Points {
                each: "{ x, y, z } or { x, y, z, round }",
                least: 3,
                most: 4,
                unit: Unit::Metres,
            },
            "The line it follows. The last number is the radius of the corner",
        )],
        options: &[
            needed("side", Kind::Way, "The way its width goes, across the line"),
            needed(
                "width",
                SIZES,
                "One for all of it, or a list along the line",
            ),
            needed(
                "height",
                SIZES,
                "One for all of it, or a list along the line",
            ),
            ROUND,
            may(
                "ends",
                RADIUS,
                "How far its round ends go past the line. Flat when it is absent",
            ),
        ],
        gives: "a shape",
        says: "A bar along a line.",
        does: library::swept,
    },
    Function {
        name: "extruded",
        on: On::Ka,
        takes: &[
            needed("ring", RING, "The outline, all at one height"),
            needed("height", SIZE, "How thick it is, upwards"),
        ],
        options: &[ROUND],
        gives: "a shape",
        says: "A flat outline, made thick.",
        does: library::extruded,
    },
    Function {
        name: "skin",
        on: On::Ka,
        takes: &[needed(
            "rings",
            Kind::Rings,
            "From one end to the other, all of as many points",
        )],
        options: &[may(
            "open",
            Kind::Word(&["start", "end", "both"]),
            "The ends that are left open. Both are closed when it is absent",
        )],
        gives: "a shape",
        says: "A skin over rings.",
        does: library::skin,
    },
    Function {
        name: "ring",
        on: On::Ka,
        takes: &[
            needed("width", SIZE, "Along X"),
            needed("depth", SIZE, "Along Z"),
            needed("y", PLACE, "Its height"),
        ],
        options: &[
            may(
                "soft",
                Kind::Number {
                    unit: Unit::None,
                    min: 1.0,
                    max: 100.0,
                },
                "2 for an ellipse, as when it is absent. Above, a rectangle with round corners",
            ),
            may(
                "taper",
                Kind::Number {
                    unit: Unit::None,
                    min: -0.99,
                    max: 0.99,
                },
                "The share by which it is wider in front",
            ),
            may(
                "sides",
                SIDES,
                "How many points. 64 when it is absent, 20 in light",
            ),
        ],
        gives: "a list of points",
        says: "The points of a ring around Y.",
        does: library::ring,
    },
    Function {
        name: "move",
        on: On::Both,
        takes: &[
            needed("x", PLACE, "To the right of who looks at the front"),
            needed("y", PLACE, "Up"),
            needed("z", PLACE, "To the front"),
        ],
        options: &[],
        gives: "the same, elsewhere",
        says: "Moved by so much.",
        does: library::moved,
    },
    Function {
        name: "turn",
        on: On::Both,
        takes: &[
            needed("axis", AXIS, "What it turns around, through the origin"),
            needed("degrees", ANGLE, "By the right hand"),
        ],
        options: &[],
        gives: "the same, turned",
        says: "Turned around the origin.",
        does: library::turn,
    },
    Function {
        name: "mirror",
        on: On::Both,
        takes: &[needed(
            "axis",
            AXIS,
            "The axis whose numbers change their sign",
        )],
        options: &[],
        gives: "the same, mirrored",
        says: "As in a mirror that stands at the origin. Its picture is not reversed.",
        does: library::mirror,
    },
    Function {
        name: "paint",
        on: On::Shape,
        takes: &[needed("material", Kind::Material, "What ka.material gives")],
        options: &[],
        gives: "a shape",
        says: "The same shape, of that material.",
        does: library::paint,
    },
    Function {
        name: "warp",
        on: On::Shape,
        takes: &[needed(
            "function",
            Kind::Function,
            "Takes x, y and z, and gives back three numbers. It makes no shape",
        )],
        options: &[],
        gives: "a shape",
        says: "Each point of the shape goes where the function says.",
        does: library::warp,
    },
    Function {
        name: "named",
        on: On::Part,
        takes: &[needed("name", Kind::Name, "The new one")],
        options: &[],
        gives: "a part",
        says: "The same part under another name, for a copy.",
        does: library::named,
    },
    Function {
        name: "make",
        on: On::Model,
        takes: &[may(
            "settings",
            Kind::Values,
            "Those that are not as written, and detail. The detail is else the one around",
        )],
        options: &[],
        gives: "a part",
        says: "The part of another script, as many times as wanted.",
        does: library::make,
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
                !function.says.is_empty() && !function.gives.is_empty(),
                "{called}"
            );
            let same = |other: &Function| other.name == function.name && other.on == function.on;
            assert!(!FUNCTIONS[index + 1..].iter().any(same), "{called} twice");
            let all = || function.takes.iter().chain(function.options);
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
