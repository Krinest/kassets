//! The types of the functions, for the tools that read Luau.

use std::fmt::Write;

use super::{DETAILS, Entry, FUNCTIONS, Function, Gives, Kind, On, TEXTURES, VERSION, XYZ};
use crate::library::NAME;

/// A file of definitions of Luau: what `ka api --luau` writes.
pub fn types() -> String {
    let mut text = format!(
        "\
-- The functions of a script of Kassets, version {VERSION}, as `ka api --luau` writes them.
-- For the tools that check Luau: it is given to them as a file of definitions, and is no script.

-- As \"#8a5a3c\".
export type Colour = string
-- Of a file, from the folder of the script: \"./textures/oak.png\".
export type Path = string
export type Axis = {}
export type Detail = {}
-- Three numbers: {{ x, y, z }}.
export type Way = {{ number }}
-- As many numbers as the function asks for, in metres.
export type Point = {{ number }}
export type Ring = {{ Point }}
-- What `make` is given: a value for each setting, by its name, and `detail`. Their names are not known here.
export type Settings = any
-- Those that `:make` is given.
export type Values = {{ [string]: any }}
",
        one_of(&XYZ),
        one_of(&DETAILS),
    );
    for (name, on) in [
        ("Material", None),
        ("Matter", None),
        ("Setting", None),
        ("Motion", None),
        ("Shape", Some(On::Shape)),
        ("Part", Some(On::Part)),
        ("Model", Some(On::Model)),
    ] {
        let _ = write!(text, "\ndeclare extern type {name} with\n");
        for function in FUNCTIONS
            .iter()
            .filter(|it| on.is_some_and(|on| it.is_on(on)))
        {
            let says = function.says;
            let takes = match takes(function) {
                takes if takes.is_empty() => takes,
                takes => format!(", {takes}"),
            };
            let gives = match function.gives {
                Gives::Same => name,
                other => type_of(other),
            };
            let _ = write!(
                text,
                "\t-- {says}\n\tfunction {}(self{takes}): {gives}\n",
                function.name
            );
        }
        text.push_str("end\n");
    }
    text.push_str("\n-- What a part holds.\nexport type Thing = Shape | Part\n");
    let _ = write!(text, "\ndeclare {NAME}: {{\n");
    for function in FUNCTIONS.iter().filter(|it| it.on == On::Ka) {
        let (says, takes, gives) = (function.says, takes(function), type_of(function.gives));
        let _ = write!(
            text,
            "\t-- {says}\n\t{}: ({takes}) -> {gives},\n",
            function.name
        );
    }
    text.push_str("}\n");
    text
}

fn type_of(gives: Gives) -> &'static str {
    match gives {
        Gives::Model => "Model",
        Gives::Setting => "Setting",
        Gives::Motion => "Motion",
        Gives::Part => "Part",
        Gives::Material => "Material",
        Gives::Matter => "Matter",
        Gives::Shape => "Shape",
        Gives::ShapeOrNil => "Shape?",
        Gives::Points => "Ring",
        Gives::Place => "Way",
        Gives::Number => "number",
        Gives::Same => "Thing",
    }
}

fn one_of(words: &[&str]) -> String {
    let words: Vec<_> = words.iter().map(|word| format!("{word:?}")).collect();
    words.join(" | ")
}

/// A table that holds these and nothing else: Luau says nothing of another name otherwise.
fn only(entries: &[String]) -> String {
    format!("{{ {}, [string]: nil }}", entries.join(", "))
}

fn takes(function: &Function) -> String {
    let mut takes: Vec<_> = function.takes.iter().map(named).collect();
    if !function.options.is_empty() {
        let options: Vec<_> = function.options.iter().map(named).collect();
        let is_needed = function.options.iter().any(|it| it.needed);
        let mark = if is_needed { "" } else { "?" };
        takes.push(format!("options: {}{mark}", only(&options)));
    }
    takes.join(", ")
}

fn named(entry: &Entry) -> String {
    let name = match entry.name {
        // A word of Luau.
        "function" => "f",
        name => name,
    };
    let of = match entry.kind {
        Kind::Number { .. } | Kind::Whole { .. } => "number".to_owned(),
        Kind::Numbers { .. } => "number | { number }".to_owned(),
        Kind::Switch => "boolean".to_owned(),
        Kind::Word(words) if *words == XYZ => "Axis".to_owned(),
        Kind::Word(words) => one_of(words),
        Kind::Name | Kind::Key | Kind::Text => "string".to_owned(),
        Kind::Colour => "Colour".to_owned(),
        Kind::Way => "Way".to_owned(),
        Kind::Points { .. } => "{ Point }".to_owned(),
        Kind::Rings => "{ Ring }".to_owned(),
        // As `{ Thing }`, the new checker refuses a list that holds parts only: a shape could be added
        // to it. Nothing that says better is read by both.
        Kind::Things => "{ any }".to_owned(),
        Kind::Settings => "{ Setting }".to_owned(),
        Kind::Motions => "{ Motion }".to_owned(),
        Kind::Words => "{ string }".to_owned(),
        Kind::Colours => "{ [string]: Colour }".to_owned(),
        Kind::Textures => {
            let files = TEXTURES.iter().map(|name| format!("{name}: Path?"));
            only(&files.collect::<Vec<_>>())
        }
        Kind::Material => "Material".to_owned(),
        Kind::Matter => "Matter".to_owned(),
        Kind::ImageOrMaterial => "Path | Material".to_owned(),
        Kind::Point => "Part".to_owned(),
        Kind::ShapeOrSize { .. } => "Shape | number".to_owned(),
        Kind::Function if entry.name == "make" => "(s: Settings) -> Part".to_owned(),
        Kind::Function => {
            "(x: number, y: number, z: number) -> (number, number, number)".to_owned()
        }
        Kind::Values => "Values".to_owned(),
        Kind::Picture => {
            "{ density: number, settings: { Values }?, distances: number? }".to_owned()
        }
    };
    match (entry.needed, of.contains(" | ")) {
        (true, _) => format!("{name}: {of}"),
        (false, true) => format!("{name}: ({of})?"),
        (false, false) => format!("{name}: {of}?"),
    }
}
