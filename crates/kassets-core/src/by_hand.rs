//! The places that a hand gives to the pieces of a model: a text beside its script, which asks for it
//! with `placed`. `docs/assemblies.md` says how it is written. Nothing here knows the model: what a key
//! names, and whether it is there, is for whoever puts the places on.

pub mod carrying;
pub mod ground;
pub mod joining;
pub mod lining;
pub mod repeating;
pub mod sliding;
pub mod standing;
pub mod writing;

use std::collections::HashSet;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use toml_edit::{Document, Item, Table, Value};

use crate::changes::text::{TextError, VERSION_KEY, check_version, choices, parsed, tried_variant};
use crate::changes::{Choices, MOST_CHOICES, PieceTried, TriedVariant};
use crate::declared::{plain, quoted};
use crate::solids::{FARTHEST, grouped};

/// What the name of such a text ends with.
pub const ENDING: &str = ".placed.toml";

/// Some ten thousand pieces.
pub const MOST_BYTES: u64 = 1 << 20;

/// The pieces of one text. Each may have something to say, and is looked for each time the model is made.
pub const MOST_PIECES: usize = 10_000;

/// What is said of one text at most: the rest is counted. One of these bytes may hold a hundred thousand
/// keys that are not known, and each reader compares what is said.
pub const MOST_SAID: usize = 100;

/// What a piece is said to go through when it is right that it touches nothing. The path of a part begins with
/// the name of the model, so only a model that has this name and draws something itself has it as a path: the
/// word then says both.
pub const AIR: &str = "air";

/// It is raised when an older Kassets would take a text for something else without a word. A table that it leaves
/// out, or a part of one, and says so, does not raise it.
const VERSION: i64 = 1;

/// The letters of a key, of a path and of a name of variant, those of a name and those of a label: the
/// last two as `:named` takes them.
const LONGEST: usize = 4_096;
const LONGEST_NAME: usize = 100;
const LONGEST_LABEL: usize = 300;

const PLACED: &str = "placed";
const KEY: &str = "key";
const AT: &str = "at";
const TURN: &str = "turn";
const WAS: &str = "was";
const GONE: &str = "gone";
const MODEL: &str = "model";
const SETTINGS: &str = "settings";
const VARIANT: &str = "variant";
const LABEL: &str = "label";
const ID: &str = "id";
const MEANT: &str = "meant";
const KNOWN: [&str; 11] = [
    KEY, AT, TURN, WAS, GONE, MODEL, SETTINGS, VARIANT, LABEL, ID, MEANT,
];

/// What the table of a piece of the script says of it, when it is there: one of them at least.
const SAID: [&str; 4] = [AT, TURN, SETTINGS, VARIANT];

/// Whether a file holds such places: by its name alone.
pub fn is_by_hand(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| name.ends_with(ENDING))
}

/// What a text says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ByHand {
    /// In its order, each key once.
    pub pieces: Vec<Piece>,
    /// The first [`MOST_SAID`].
    pub wrong: Vec<Wrong>,
    /// How many more there are.
    pub more: usize,
}

impl ByHand {
    fn say(&mut self, line: usize, is_left_out: bool, what: impl FnOnce() -> String) {
        if self.wrong.len() == MOST_SAID {
            self.more += 1;
            return;
        }
        self.wrong.push(Wrong {
            line,
            is_left_out,
            what: what(),
        });
    }
}

/// One table.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// Where it is in the text, from 1.
    pub line: usize,
    /// The path of its part, from the root of the model.
    pub key: String,
    pub does: Does,
    /// What it is right that it goes through, by the paths of their parts, and [`AIR`] when it is right
    /// that it touches nothing. It changes nothing in the model.
    pub meant: Arc<[String]>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Does {
    Moves(Moved),
    /// The script places it, and it is not there.
    TakesAway {
        /// Where the script put it when it was taken away.
        was: Option<[f64; 3]>,
    },
    /// One more, that the script does not place.
    Adds(Box<Added>),
}

/// Another place for a piece of the script, or other settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moved {
    /// Where its pivot is in what holds it, in metres. None when it is where the script puts it.
    pub at: Option<[f64; 3]>,
    /// In degrees, over the turn that it has.
    pub turn: f64,
    /// Where the script put it when it was moved, or turned.
    pub was: Option<[f64; 3]>,
    /// What it is made with, over what its script gives it: as a trial says it.
    pub with: PieceTried,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    /// As it is written: a path from the folder of the script.
    pub model: String,
    /// None when it is where its model leaves it.
    pub at: Option<[f64; 3]>,
    pub turn: f64,
    pub settings: Choices,
    pub variant: Option<String>,
    pub label: Option<String>,
    pub id: Option<String>,
}

/// Something that is not taken as it is written. The rest is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrong {
    pub line: usize,
    /// Whether the whole table is left out: its piece is as if it was not there.
    pub is_left_out: bool,
    pub what: String,
}

/// Reads a text. An error is of the text as a whole: nothing of it is known.
pub fn read(text: &str) -> Result<ByHand, String> {
    read_in(&document_of(text)?, text)
}

#[cfg(test)]
thread_local! {
    /// How many texts were parsed.
    static PARSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Not as it is said of the changes of a model.
fn why_not(error: TextError) -> String {
    match error {
        TextError::NotUnderstood(what) => what,
        other => other.to_string(),
    }
}

fn document_of(text: &str) -> Result<Document<&str>, String> {
    #[cfg(test)]
    PARSED.set(PARSED.get() + 1);
    parsed(text).map_err(|error| conflict(text).unwrap_or_else(|| why_not(error)))
}

/// Reads a text whose document is this one.
fn read_in(document: &Document<&str>, text: &str) -> Result<ByHand, String> {
    check_version(document.get(VERSION_KEY), VERSION).map_err(why_not)?;
    let lines = Lines::of(text);
    let mut read = ByHand::default();
    if let Some(table) = document.as_item().as_table() {
        unknown(table, &[VERSION_KEY, PLACED], &lines, &mut read);
    }
    let list = match document.get(PLACED) {
        None => return Ok(read),
        Some(item) if item.as_array().is_some_and(|list| list.is_empty()) => return Ok(read),
        Some(item) => item.as_array_of_tables(),
    };
    let list = list.ok_or("`placed` is not a list of pieces, each under a line [[placed]]")?;
    if list.len() > MOST_PIECES {
        let count = list.len();
        return Err(format!(
            "it has {} pieces: {} at most",
            grouped(count as u64),
            grouped(MOST_PIECES as u64)
        ));
    }
    let mut known: HashSet<&str> = HashSet::new();
    for table in list.iter() {
        let first = || table.get(KEY).and_then(Item::span);
        let line = lines.at(table.span().or_else(first));
        unknown(table, &KNOWN, &lines, &mut read);
        let mut left = Vec::new();
        let piece = piece(table, &mut left).and_then(|(key, does)| {
            if known.insert(key) {
                Ok((key, does))
            } else {
                Err("a table before it has its `key`".to_owned())
            }
        });
        let meant = match &piece {
            Ok((_, does)) => meant(table, does, &mut left),
            Err(_) => Arc::default(),
        };
        for what in left {
            read.say(line, false, || what);
        }
        match piece {
            Ok((key, does)) => read.pieces.push(Piece {
                line,
                key: key.to_owned(),
                does,
                meant,
            }),
            Err(why) => read.say(line, true, || {
                format!("{why}, so this table changes nothing")
            }),
        }
    }
    Ok(read)
}

/// What is said of a text that Git left with both sides of a conflict. None when no line begins as its marks.
fn conflict(text: &str) -> Option<String> {
    let marks = ["<<<<<<<", "=======", ">>>>>>>"];
    let is_mark = |line: &str| marks.iter().any(|mark| line.starts_with(mark));
    let line = text.lines().position(is_mark)? + 1;
    Some(format!(
        "line {line}: a conflict that Git left. Each table is a piece: keep those of both sides, each \
         under its own [[placed]], and take away the lines that begin with <<<<<<<, ======= and >>>>>>>"
    ))
}

/// The text without what is [meant](Piece::meant) in it, which changes nothing in the model. None when it
/// says none, and when it is not understood.
pub fn without_meant(text: &str) -> Option<String> {
    let mut document = parsed(text).ok()?.into_mut();
    let tables = document.get_mut(PLACED)?.as_array_of_tables_mut()?;
    let mut is_said = false;
    for table in tables.iter_mut() {
        is_said |= table.remove(MEANT).is_some();
    }
    is_said.then(|| document.to_string())
}

/// Where each line of a text ends: ten thousand tables do not read it ten thousand times.
struct Lines(Vec<usize>);

impl Lines {
    fn of(text: &str) -> Self {
        Self(text.match_indices('\n').map(|(at, _)| at).collect())
    }

    /// The line that a place starts in, from 1.
    fn at(&self, place: Option<Range<usize>>) -> usize {
        let start = place.map_or(0, |place| place.start);
        self.0.partition_point(|end| *end < start) + 1
    }
}

/// Says each key that is not known here. It stays in the file, and changes nothing.
fn unknown(table: &Table, known: &[&str], lines: &Lines, read: &mut ByHand) {
    for (name, _) in table.iter().filter(|(name, _)| !known.contains(name)) {
        let place = table.key(name).and_then(|key| key.span());
        read.say(lines.at(place), false, || {
            format!(
                "{} is not known here, so it is kept and changes nothing",
                quoted(name)
            )
        });
    }
}

/// The key of a table and what it does, or why it does nothing. What goes in `left` is not taken, and the
/// rest is.
fn piece<'a>(table: &'a Table, left: &mut Vec<String>) -> Result<(&'a str, Does), String> {
    let key = word(table, KEY)?.ok_or("it does not say its `key`")?;
    let at = place(table, AT)?;
    let turn = match table.get(TURN) {
        None => 0.0,
        Some(item) => within(TURN, number(item.as_value()))?,
    };
    let was = place(table, WAS)?;
    let is_gone = match table.get(GONE).map(Item::as_bool) {
        None | Some(Some(false)) => false,
        Some(Some(true)) => true,
        Some(None) => return Err("`gone` is not true".to_owned()),
    };
    if is_gone {
        let mut other = [MODEL, AT, TURN].into_iter();
        if let Some(other) = other.find(|it| table.contains_key(it)) {
            return Err(format!(
                "it is `gone` and has `{other}`: it says one of them"
            ));
        }
        // Kassets itself left them beside `gone` once: the piece is not to come back for it.
        for name in [SETTINGS, VARIANT] {
            if table.contains_key(name) {
                left.push(format!(
                    "`{name}` is for a piece that is there: with `gone`, it changes nothing"
                ));
            }
        }
    }
    if let Some(model) = word(table, MODEL)? {
        let name = key.rsplit_once('/').map(|(_, name)| name);
        if !name.is_some_and(is_name) {
            return Err(format!(
                "the key {} is not that of a new piece: it is the path of what holds it, \"/\" and a name",
                quoted(key)
            ));
        }
        if was.is_some() {
            left.push(
                "`was` is for a piece that the script places, so it changes nothing".to_owned(),
            );
        }
        let added = Added {
            model: model.to_owned(),
            at,
            turn,
            settings: settings(table, left)?,
            variant: word(table, VARIANT)?.map(str::to_owned),
            label: label(table)?,
            id: id(table)?,
        };
        return Ok((key, Does::Adds(Box::new(added))));
    }
    for name in [LABEL, ID] {
        if table.contains_key(name) {
            left.push(format!(
                "`{name}` goes with `model`: on a piece that the script places, it changes nothing"
            ));
        }
    }
    let is_said = SAID.iter().any(|name| table.contains_key(name));
    if !is_gone && !is_said {
        let what = "it has none of `at`, `turn`, `gone`, `settings`, `variant` and `model`";
        return Err(what.to_owned());
    }
    if is_gone {
        return Ok((key, Does::TakesAway { was }));
    }
    let with = PieceTried {
        settings: settings(table, left)?,
        variant: match table.get(VARIANT).map(tried_variant) {
            None => TriedVariant::AsPlaced,
            Some(Some(variant)) => variant,
            Some(None) => {
                let what = "`variant` is neither a name nor false, so it changes nothing";
                left.push(what.to_owned());
                TriedVariant::AsPlaced
            }
        },
    };
    let moved = Moved {
        at,
        turn,
        was,
        with,
    };
    Ok((key, Does::Moves(moved)))
}

/// A text that is there: one line that is not empty.
fn word<'a>(table: &'a Table, name: &str) -> Result<Option<&'a str>, String> {
    let Some(item) = table.get(name) else {
        return Ok(None);
    };
    let word = item.as_str().filter(|word| is_word(word));
    let word = word.ok_or_else(|| format!("`{name}` is not one line of text"))?;
    Ok(Some(word))
}

/// What a path is written as: one line that is not empty, nor too long.
pub fn is_word(word: &str) -> bool {
    (1..=LONGEST).contains(&word.len()) && !word.contains(char::is_control)
}

/// What a piece may meet, for one that is there.
fn meant(table: &Table, does: &Does, left: &mut Vec<String>) -> Arc<[String]> {
    let Some(item) = table.get(MEANT) else {
        return Arc::default();
    };
    // It is kept for when the piece comes back. Kassets leaves it there itself, and does not warn about it.
    if matches!(does, Does::TakesAway { .. }) {
        return Arc::default();
    }
    let words = item.as_array().filter(|list| !list.is_empty());
    let words = words.and_then(|list| {
        let words = list
            .iter()
            .map(|value| value.as_str().filter(|word| is_word(word)));
        words
            .map(|word| word.map(str::to_owned))
            .collect::<Option<Vec<String>>>()
    });
    match words {
        Some(words) => words.into(),
        None => {
            left.push(
                "`meant` is not a list of paths, as [\"yard/slab\"], so it changes nothing"
                    .to_owned(),
            );
            Arc::default()
        }
    }
}

fn number(value: Option<&Value>) -> Option<f64> {
    let whole = || value?.as_integer().map(|whole| whole as f64);
    value?.as_float().or_else(whole)
}

/// A number as the functions of a script take one: what is farther is a mistake.
fn within(name: &str, number: Option<f64>) -> Result<f64, String> {
    let number = number.filter(|number| number.is_finite());
    let number = number.ok_or_else(|| format!("`{name}` holds what is not a number"))?;
    if number.abs() > FARTHEST {
        let (number, most) = (plain(number), plain(FARTHEST));
        let unit = if name == TURN { "degrees" } else { "metres" };
        return Err(format!(
            "`{name}` holds {number}: from -{most} to {most} {unit}"
        ));
    }
    Ok(number)
}

fn place(table: &Table, name: &str) -> Result<Option<[f64; 3]>, String> {
    let Some(item) = table.get(name) else {
        return Ok(None);
    };
    let list = item.as_array().filter(|list| list.len() == 3);
    let list = list.ok_or_else(|| format!("`{name}` is not three numbers, as [1.5, 0, -2]"))?;
    let mut place = [0.0; 3];
    for (into, value) in place.iter_mut().zip(list.iter()) {
        *into = within(name, number(Some(value)))?;
    }
    Ok(Some(place))
}

/// Those of a variant are read in the same way.
fn settings(table: &Table, left: &mut Vec<String>) -> Result<Choices, String> {
    let Some(item) = table.get(SETTINGS) else {
        return Ok(Choices::default());
    };
    let settings = item.as_table_like();
    let settings = settings.ok_or("`settings` is not a table, as { width = 0.5 }")?;
    if settings.len() > MOST_CHOICES {
        return Err(format!(
            "it has more than {} settings",
            grouped(MOST_CHOICES as u64)
        ));
    }
    let mut wrong = Vec::new();
    let choices = choices(settings, &mut wrong);
    left.extend(wrong.iter().map(ToString::to_string));
    Ok(choices)
}

/// Whether a part may be named so: what a path is written with is in no name.
fn is_name(name: &str) -> bool {
    let is_short = name.chars().count() <= LONGEST_NAME;
    is_short && !name.trim().is_empty() && !name.contains(['/', '#', '~'])
}

fn label(table: &Table) -> Result<Option<String>, String> {
    let label = word(table, LABEL)?;
    let is_right = |label: &str| !label.trim().is_empty() && label.chars().count() <= LONGEST_LABEL;
    if label.is_some_and(|label| !is_right(label)) {
        return Err(format!(
            "`label` is not one line of 1 to {LONGEST_LABEL} letters"
        ));
    }
    Ok(label.map(str::to_owned))
}

fn id(table: &Table) -> Result<Option<String>, String> {
    let id = word(table, ID)?;
    if id.is_some_and(|id| !is_name(id)) {
        return Err(format!(
            "`id` is not a name of 1 to {LONGEST_NAME} letters, without \"/\", \"#\" nor \"~\""
        ));
    }
    Ok(id.map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes::Given;

    #[track_caller]
    fn wrong(table: &str) -> Vec<(usize, bool, String)> {
        let text = format!("version = 1\n\n[[placed]]\n{table}\n");
        let read = read(&text).unwrap_or_else(|error| panic!("{error}: {text}"));
        let wrong = read.wrong.into_iter();
        wrong.map(|it| (it.line, it.is_left_out, it.what)).collect()
    }

    #[test]
    fn a_text_says_what_a_hand_did() {
        let text = "\
version = 1

[[placed]]
key = \"yard/crate_7\"
at = [-1.9, 0, 1.2]
turn = 15
was = [-1.5, 0, 1.2]

# Not needed any more.
[[placed]]
key = \"yard/crate_9\"
gone = true

[[placed]]
key = \"yard/crate_k7m2\"
model = \"./crate.kasset\"
at = [-0.3, 0.8, 0]
settings = { wide = 0.5, lid = false }
variant = \"worn-2k4p\"
label = \"By the door\"
";
        let read = read(text).unwrap();
        assert_eq!(read.wrong, []);
        let lines: Vec<(usize, &str)> = read.pieces.iter().map(|it| (it.line, &*it.key)).collect();
        let expected = [
            (3, "yard/crate_7"),
            (10, "yard/crate_9"),
            (14, "yard/crate_k7m2"),
        ];
        assert_eq!(lines, expected);
        let moved = Moved {
            at: Some([-1.9, 0.0, 1.2]),
            turn: 15.0,
            was: Some([-1.5, 0.0, 1.2]),
            ..Moved::default()
        };
        assert_eq!(read.pieces[0].does, Does::Moves(moved));
        assert_eq!(read.pieces[1].does, Does::TakesAway { was: None });
        let Does::Adds(added) = &read.pieces[2].does else {
            panic!("{:?}", read.pieces[2]);
        };
        assert_eq!(added.model, "./crate.kasset");
        assert_eq!(added.settings.get("wide"), Some(&Given::Number(0.5)));
        assert_eq!(added.settings.get("lid"), Some(&Given::Switch(false)));
        assert_eq!(added.variant.as_deref(), Some("worn-2k4p"));
        assert_eq!(added.label.as_deref(), Some("By the door"));
    }

    #[test]
    fn what_is_wrong_in_a_table_leaves_it_out() {
        for (table, what) in [
            ("at = [0, 0, 0]", "it does not say its `key`"),
            ("key = ''\nat = [0, 0, 0]", "`key` is not one line of text"),
            ("key = 'yard/a'", "it has none of `at`, `turn`, `gone`"),
            ("key = 'yard/a'\nat = [0, 0]", "`at` is not three numbers"),
            (
                "key = 'yard/a'\nat = [0, nan, 0]",
                "`at` holds what is not a number",
            ),
            (
                "key = 'yard/a'\nat = [0, 'a', 0]",
                "`at` holds what is not a number",
            ),
            (
                "key = 'yard/a'\nturn = inf",
                "`turn` holds what is not a number",
            ),
            (
                "key = 'yard/a'\nat = [0, 2e6, 0]",
                "`at` holds 2000000: from -1000000 to 1000000 metres",
            ),
            (
                "key = 'yard/a'\ngone = true\nat = [0, 0, 0]",
                "it is `gone` and has `at`",
            ),
            ("key = 'yard/a'\nsettings = 4", "`settings` is not a table"),
            ("key = 'yard/a'\ngone = 'yes'", "`gone` is not true"),
            (
                "key = 'crate'\nmodel = './a.kasset'",
                "the key \"crate\" is not that of a new piece",
            ),
            (
                "key = 'yard/a#2'\nmodel = './a.kasset'",
                "the key \"yard/a#2\" is not",
            ),
            (
                "key = 'yard/a'\nmodel = './a.kasset'\nid = 'a/b'",
                "`id` is not a name",
            ),
        ] {
            let found = wrong(table);
            let [(3, true, said)] = &found[..] else {
                panic!("{table}: {found:?}");
            };
            assert!(said.starts_with(what), "{table}: {said}");
        }
    }

    #[test]
    fn what_is_not_known_is_said_and_the_rest_is_taken() {
        let text = "\
version = 1
layer = 3

[[placed]]
key = \"yard/a\"
turn = 5
onto = \"yard/b\"
label = \"By the door\"

[[placed]]
key = \"yard/a\"
turn = 6
";
        let read = read(text).unwrap();
        assert_eq!(read.pieces.len(), 1);
        let said: Vec<(usize, bool, &str)> = read
            .wrong
            .iter()
            .map(|it| (it.line, it.is_left_out, &*it.what))
            .collect();
        let kept =
            |name: &str| format!("{name:?} is not known here, so it is kept and changes nothing");
        let (layer, onto) = (kept("layer"), kept("onto"));
        let expected = [
            (2, false, &*layer),
            (7, false, &*onto),
            (
                4,
                false,
                "`label` goes with `model`: on a piece that the script places, it changes nothing",
            ),
            (
                10,
                true,
                "a table before it has its `key`, so this table changes nothing",
            ),
        ];
        assert_eq!(said, expected);
    }

    #[test]
    fn a_piece_of_the_script_has_its_settings_and_its_variant() {
        let with = |table: &str| {
            let read = read(&format!("[[placed]]\nkey = 'yard/a'\n{table}\n")).unwrap();
            let Does::Moves(moved) = &read.pieces[0].does else {
                panic!("{:?}", read.pieces);
            };
            (moved.clone(), read.wrong.len())
        };
        let (moved, wrong) = with("settings = { high = 4, lit = false }\nvariant = 'worn-2k4p'");
        assert_eq!((moved.at, moved.turn, wrong), (None, 0.0, 0));
        assert_eq!(moved.with.settings.get("high"), Some(&Given::Number(4.0)));
        assert_eq!(moved.with.settings.get("lit"), Some(&Given::Switch(false)));
        let worn = TriedVariant::Named("worn-2k4p".to_owned());
        assert_eq!(moved.with.variant, worn);
        let (moved, wrong) = with("at = [1, 0, 0]\nvariant = false");
        assert_eq!((moved.at, wrong), (Some([1.0, 0.0, 0.0]), 0));
        assert_eq!(moved.with, PieceTried::from(TriedVariant::Without));
        // What is not understood is said, and the rest is taken.
        let (moved, wrong) = with("turn = 5\nvariant = 3\nsettings = { high = [4], wide = 2 }");
        assert_eq!((moved.turn, wrong), (5.0, 2));
        assert_eq!(moved.with.variant, TriedVariant::AsPlaced);
        assert_eq!(moved.with.settings.len(), 1);
    }

    #[test]
    fn a_piece_that_is_gone_stays_away_whatever_it_was_made_with() {
        for (name, value) in [("settings", "{ high = 4 }"), ("variant", "'worn-2k4p'")] {
            let table = format!("key = 'yard/a'\n{name} = {value}\ngone = true");
            let what =
                format!("`{name}` is for a piece that is there: with `gone`, it changes nothing");
            assert_eq!(wrong(&table), [(3, false, what)]);
            let read = read(&format!("[[placed]]\n{table}\n")).unwrap();
            assert_eq!(read.pieces[0].does, Does::TakesAway { was: None });
        }
    }

    #[test]
    fn a_was_goes_with_all_that_a_hand_does() {
        let was = Some([1.0, 0.0, 0.0]);
        let (at, turn) = (Some([2.0, 0.0, 0.0]), 5.0);
        let moved = |at, turn| {
            Does::Moves(Moved {
                at,
                turn,
                was,
                ..Moved::default()
            })
        };
        for (table, does) in [
            ("gone = true", Does::TakesAway { was }),
            ("turn = 5", moved(None, turn)),
            ("at = [2, 0, 0]", moved(at, 0.0)),
        ] {
            let text = format!("[[placed]]\nkey = 'yard/a'\nwas = [1, 0, 0]\n{table}\n");
            let read = read(&text).unwrap();
            assert!(read.wrong.is_empty(), "{table}: {:?}", read.wrong);
            assert_eq!(read.pieces[0].does, does);
        }
        // The table is left out, and that alone is said.
        assert_eq!(wrong("key = 'yard/a'\nwas = [1, 0, 0]").len(), 1);
    }

    #[test]
    fn what_is_meant_is_read_for_a_piece_that_is_there() {
        let text = "[[placed]]\nkey = 'yard/a'\nturn = 5\nmeant = ['yard/slab', 'air']\n";
        let read = read(text).unwrap();
        assert_eq!(read.wrong, []);
        assert_eq!(*read.pieces[0].meant, ["yard/slab", "air"]);
        // One that was taken away keeps the word for when it comes back, and nothing is said of it.
        let away = "key = 'yard/a'\ngone = true\nmeant = ['yard/slab']";
        assert!(wrong(away).is_empty());
        let list = "`meant` is not a list of paths, as [\"yard/slab\"], so it changes nothing";
        for (table, what) in [
            ("turn = 5\nmeant = 'yard/slab'", list),
            ("turn = 5\nmeant = ['yard/slab', 3]", list),
            ("turn = 5\nmeant = []", list),
        ] {
            let found = wrong(&format!("key = 'yard/a'\n{table}"));
            assert_eq!(found, [(3, false, what.to_owned())], "{table}");
        }
    }

    #[test]
    fn a_text_is_the_same_without_what_is_meant() {
        let text = "version = 1\n\n# Mine.\n[[placed]]\nkey = 'yard/a'\nturn = 5\n\n[[placed]]\n\
                    key = 'yard/b'\ngone = true\n";
        let meant = text.replace("turn = 5\n", "turn = 5\nmeant = ['yard/slab']\n");
        assert_eq!(without_meant(&meant).as_deref(), Some(text));
        assert_eq!(without_meant(text), None);
        assert_eq!(without_meant("[[placed]\n"), None);
    }

    #[test]
    fn a_text_says_a_hundred_things_and_counts_the_others() {
        // Of the text, of a table, and tables that are left out.
        let unknown: String = (0..90).map(|at| format!("a{at} = 1\n")).collect();
        let tables = "[[placed]]\nonto = 1\n".repeat(20);
        let read = read(&format!("{unknown}{tables}")).unwrap();
        assert_eq!((read.wrong.len(), read.more), (MOST_SAID, 30));
        assert_eq!(read.wrong[MOST_SAID - 1].line, 99);
        // Every other table does what it says.
        let last = format!("{unknown}{tables}[[placed]]\nkey = 'yard/a'\nturn = 1\n");
        assert_eq!(super::read(&last).unwrap().pieces.len(), 1);
    }

    #[test]
    fn a_text_that_is_not_one_is_an_error() {
        for (text, what) in [
            ("version = 1\n[[placed]\n", "line 2: "),
            ("version = 2\n", "it is of version 2, later than"),
            ("version = 'a'\n", "`version` is not one"),
            ("placed = 3\n", "`placed` is not a list of pieces"),
        ] {
            let error = read(text).unwrap_err();
            assert!(error.starts_with(what), "{text}: {error}");
        }
        assert_eq!(read(""), Ok(ByHand::default()));
        assert_eq!(read("placed = []\n"), Ok(ByHand::default()));
    }

    #[test]
    fn a_conflict_that_git_left_is_said() {
        let side = |z: u32| format!("[[placed]]\nkey = 'yard/{z}'\nat = [0, 0, {z}]\n");
        let text = format!(
            "version = 1\n\n<<<<<<< HEAD\n{}=======\n{}>>>>>>> other\n",
            side(1),
            side(2)
        );
        let error = read(&text).unwrap_err();
        let start =
            "line 3: a conflict that Git left. Each table is a piece: keep those of both sides";
        assert!(error.starts_with(start), "{error}");
        // What it says to do is enough.
        let kept = text
            .lines()
            .filter(|line| !line.starts_with(['<', '=', '>']));
        let kept: Vec<&str> = kept.collect();
        assert_eq!(read(&kept.join("\n")).unwrap().pieces.len(), 2);
        // Another mistake is said as it is, and a mark in a text that is right is none.
        let error = read("version = 1\n[[placed]\n").unwrap_err();
        assert!(error.starts_with("line 2: "), "{error}");
        assert!(read("layer = \"\"\"\n=======\n\"\"\"\n").is_ok());
    }

    #[test]
    fn a_text_of_a_million_letters_is_refused_or_read_in_the_end() {
        let many = "[[placed]]\n".repeat(MOST_BYTES as usize / 11);
        let error = read(&many).unwrap_err();
        assert!(error.ends_with("pieces: 10,000 at most"), "{error}");
        let most: String = (0..MOST_PIECES)
            .map(|at| format!("[[placed]]\nkey = 'yard/{at}'\nturn = 1\n"))
            .collect();
        let read = read(&most).unwrap();
        assert_eq!(read.pieces.len(), MOST_PIECES);
        assert_eq!(read.pieces[MOST_PIECES - 1].line, 3 * (MOST_PIECES - 1) + 1);
    }
}
