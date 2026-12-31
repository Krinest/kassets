//! `ka api`: the functions of a script, for whoever writes one.

use kassets_script::api::{
    Entry, FUNCTIONS, Function, Group, Kind, On, START, Unit, VERSION, Without,
};
use kassets_script::{Limits, api};
use serde::Serialize;
use serde_json::Value;

use crate::output::{self, Code, Failure};

#[derive(clap::Args)]
pub struct Options {
    /// One function, with what it takes and a script that uses it: `box`, `ka.box` or `move`
    name: Option<String>,
    /// Write the types of all of them, for the tools that check Luau
    #[arg(long, conflicts_with = "name")]
    luau: bool,
}

pub fn run(options: &Options, json: bool) -> Result<Code, Failure> {
    if options.luau {
        if json {
            return Err(Failure::usage("`--luau` goes without `--json`"));
        }
        return Ok(output::print(&api::types(), Code::Done));
    }
    let one = match &options.name {
        Some(name) => Some(api::find(name).map_err(Failure::usage)?),
        None => None,
    };
    if json {
        let functions = FUNCTIONS
            .iter()
            .filter(|it| one.is_none_or(|one| one.name == it.name && one.on == it.on));
        let document = Document {
            functions_version: VERSION as u32,
            functions: functions.map(FunctionFacts::from).collect(),
        };
        return Ok(output::print_document(&document, Code::Done));
    }
    let text = match one {
        Some(function) => text_of(function),
        None => page(),
    };
    Ok(output::print(&text, Code::Done))
}

/// Described in `docs/cli.md`.
#[derive(Serialize)]
struct Document {
    functions_version: u32,
    functions: Vec<FunctionFacts>,
}

#[derive(Serialize)]
struct FunctionFacts {
    name: &'static str,
    called: String,
    written: String,
    on: &'static [&'static str],
    group: &'static str,
    says: &'static str,
    takes: Vec<EntryFacts>,
    options: Vec<EntryFacts>,
    gives: &'static str,
    errors: Vec<MistakeFacts>,
    example: &'static str,
}

#[derive(Serialize)]
struct EntryFacts {
    name: &'static str,
    kind: &'static str,
    needed: bool,
    says: &'static str,
    unit: Option<&'static str>,
    min: Option<Value>,
    max: Option<Value>,
    words: Option<&'static [&'static str]>,
    point: Option<String>,
    default: Option<f64>,
    without: Option<&'static str>,
}

#[derive(Serialize)]
struct MistakeFacts {
    writes: &'static str,
    message: &'static str,
}

impl From<&Function> for FunctionFacts {
    fn from(function: &Function) -> Self {
        let entries = |all: &[Entry]| all.iter().map(EntryFacts::from).collect();
        let errors = function.errors.iter().map(|it| MistakeFacts {
            writes: it.writes,
            message: it.says,
        });
        Self {
            name: function.name,
            called: function.called(),
            written: function.written(),
            on: match function.on {
                On::Ka => &[],
                On::Shape => &["shape"],
                On::Part => &["part"],
                On::Both => &["shape", "part"],
                On::Model => &["model"],
            },
            group: match function.group {
                Group::Model => "model",
                Group::Settings => "settings",
                Group::Parts => "parts",
                Group::Materials => "materials",
                Group::Shapes => "shapes",
                Group::Numbers => "numbers",
                Group::Things => "things",
            },
            says: function.says,
            takes: entries(function.takes),
            options: entries(function.options),
            gives: match function.gives {
                api::Gives::Model => "model",
                api::Gives::Setting => "setting",
                api::Gives::Motion => "motion",
                api::Gives::Part => "part",
                api::Gives::Material => "material",
                api::Gives::Matter => "matter",
                api::Gives::Shape => "shape",
                api::Gives::ShapeOrNil => "shape or nil",
                api::Gives::Points => "points",
                api::Gives::Place => "place",
                api::Gives::Number => "number",
                api::Gives::Same => "same",
            },
            errors: errors.collect(),
            example: function.example,
        }
    }
}

impl From<&Entry> for EntryFacts {
    fn from(entry: &Entry) -> Self {
        let limits = entry.kind.limits();
        let limit = |number: f64| match entry.kind {
            Kind::Whole { .. } => Value::from(number as i64),
            _ => Value::from(number),
        };
        let words = entry.kind.words();
        let (default, without) = match entry.without {
            Without::Nothing => (None, None),
            Without::Number(number) => (Some(number), None),
            Without::Says(says) => (None, Some(says)),
        };
        Self {
            name: entry.name,
            kind: kind(&entry.kind),
            needed: entry.needed,
            says: entry.says,
            unit: match entry.kind.unit() {
                Unit::Metres => Some("m"),
                Unit::Degrees => Some("degrees"),
                Unit::None => None,
            },
            min: limits.map(|(min, _)| limit(min)),
            max: limits.map(|(_, max)| limit(max)),
            words: (!words.is_empty()).then_some(words),
            point: entry.kind.point(),
            default,
            without,
        }
    }
}

fn kind(kind: &Kind) -> &'static str {
    match kind {
        Kind::Number { .. } => "number",
        Kind::Numbers { .. } => "numbers",
        Kind::Whole { .. } => "whole",
        Kind::Switch => "switch",
        Kind::Word(_) => "word",
        Kind::Name => "name",
        Kind::Key => "key",
        Kind::Text => "text",
        Kind::Colour => "colour",
        Kind::Way => "way",
        Kind::Points { .. } => "points",
        Kind::Rings => "rings",
        Kind::Things => "things",
        Kind::Settings => "settings",
        Kind::Motions => "motions",
        Kind::Words => "words",
        Kind::Colours => "colours",
        Kind::Textures => "textures",
        Kind::Material => "material",
        Kind::Matter => "matter",
        Kind::ImageOrMaterial => "image or material",
        Kind::Point => "point",
        Kind::ShapeOrSize { .. } => "shape or size",
        Kind::Function => "function",
        Kind::Values => "values",
        Kind::Picture => "picture",
    }
}

/// One function. The script comes last: from its first line to the end, it is a file.
fn text_of(function: &Function) -> String {
    let mut lines = vec![
        function.written(),
        format!("{} Gives {}.", function.says, function.gives.says()),
        String::new(),
    ];
    entries(&mut lines, function, "  ");
    if !function.errors.is_empty() {
        lines.extend([String::new(), "What goes wrong:".to_owned()]);
        for mistake in function.errors {
            lines.push(format!("  {}", mistake.writes));
            lines.push(format!("    {}", mistake.says));
        }
    }
    lines.extend([String::new(), "A whole script:".to_owned(), String::new()]);
    format!("{}\n{}", lines.join("\n"), function.example)
}

/// What it takes, a line each: what it is, what may be written, and what is used without it.
fn entries(lines: &mut Vec<String>, function: &Function, inside: &str) {
    let name = |entry: &Entry| {
        let mark = if entry.needed { "" } else { "?" };
        format!("{}{mark}", entry.name)
    };
    let width = function.entries().map(|entry| name(entry).len());
    let width = width.max().unwrap_or_default();
    for entry in function.entries() {
        let takes = entry.kind.takes();
        let mut letters = takes.chars();
        let first = letters.next().map(|it| it.to_ascii_uppercase());
        let takes: String = first.into_iter().chain(letters).collect();
        let without = match entry.without {
            Without::Nothing => String::new(),
            Without::Number(number) => format!(" Without it: {number}."),
            Without::Says(says) => format!(" Without it: {says}."),
        };
        let (name, says) = (name(entry), entry.says);
        lines.push(format!("{inside}{name:width$}  {says}. {takes}.{without}"));
    }
}

/// All that has to be known to write a script.
fn page() -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut say = |text: &str| lines.extend(text.lines().map(str::to_owned));
    say(&format!(
        "\
A script is a .kasset file, in the language Luau, that gives back one model. Version {VERSION} of its functions.
This one is whole:

"
    ));
    for line in START.lines() {
        say(&if line.is_empty() {
            "\n".to_owned()
        } else {
            format!("    {line}")
        });
    }
    say("
Units       Metres and degrees. math.sin and the others of Luau take radians: math.rad(90).
Axes        Y is up, the front is towards +Z, and X goes to the right of who looks at the front.
            Build up from the ground, y = 0.
Settings    make reads each by its name: s.width is a number, a switch is true or false, a choice is
            a text. s.detail is always there: \"fine\", or \"light\" when fewer triangles are wanted.
            group is the title a setting is shown under, note a line about it.
Values      Nothing is changed by what is done to it: :move gives another shape. What is done is done in
            the order it is written: thing:turn(…):move(…).
Names       A part is found by its name, once exported too: give each its own.

A name with ? may be left out. What is between { } is given by name: { round = 0.002 }.");
    for group in Group::ALL {
        let title = match group {
            Group::Model => "The model",
            Group::Settings => "Settings",
            Group::Parts => "Parts",
            Group::Materials => "Materials",
            Group::Shapes => "Shapes",
            Group::Numbers => "Numbers",
            Group::Things => "On a shape or a part",
        };
        lines.extend([String::new(), title.to_owned()]);
        let functions = || FUNCTIONS.iter().filter(|it| it.group == group);
        let width = functions().map(|it| it.written().chars().count());
        let width = width.max().unwrap_or_default();
        for function in functions() {
            let (written, says) = (function.written(), function.says);
            // What the shapes take cannot be told from its name.
            if matches!(group, Group::Materials | Group::Shapes) {
                lines.push(format!("  {written}  {says}"));
                entries(&mut lines, function, "      ");
            } else {
                let only = match function.on {
                    On::Shape => " A shape only.",
                    On::Part => " A part only.",
                    _ => "",
                };
                lines.push(format!("  {written:width$}  {says}{only}"));
            }
        }
    }
    let limits = Limits::default();
    let seconds = limits.time.as_secs();
    let [made, shown] = [limits.shapes.triangles, limits.shown].map(|most| most / 1_000_000);
    let mut say = |text: &str| lines.extend(text.lines().map(str::to_owned));
    say(&format!("
What there is beside
  The language, with math, string, table, utf8, bit32, buffer, vector and coroutine. A repeat is a for,
  a thing that is there or not is an if.
  require(\"./wheel.kasset\") gives the model of wheel.kasset: wheel:make({{ size = 0.05 }}). A .luau file is a
  helper, which gives what scripts share and no model: require(\"./common\") gives what common.luau gives back.

What a script cannot do
  Read or write a file, use the network, know the time, print. error(\"…\") shows a text, and stops.
  Last more than {seconds} s, make more than {made} million triangles, or show more than {shown} million. A
  part that is kept in a name and put in ten places is made once, and shown ten times.
  math.random gives the same numbers each time.

Next
  ka new stool.kasset                         a script that runs, to start from
  ka api <name>                               one function: what it takes, what goes wrong, a whole script
  ka inspect stool.kasset                     run it, and say its size, its settings and its parts
  ka render stool.kasset --output stool.png   see it. --set width=0.4 gives a setting
  ka render stool.kasset --set width=0.4 --beside stool.kasset --output both.png
                                              the same beside the stool as it is written
  ka validate stool.kasset                    try every setting at its limits
  ka export stool.kasset                      write stool.glb beside it
  ka export stool.kasset --engine             write what a game engine gets of it, in kassets/build
  ka place yard.kasset yard/crate --by 1,0,0  move one piece of a model that places others
An error says the line, and what may be right."));
    lines.push(String::new());
    lines.join("\n")
}
