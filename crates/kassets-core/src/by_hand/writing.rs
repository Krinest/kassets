//! What a hand does, written in the text of the places. Only the table of its piece changes: the
//! comments, the order and the way the others are written stay, to the byte.

use std::path::{Path, PathBuf};

use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, Value};

use super::{AT, GONE, KEY, MODEL, PLACED, TURN, VERSION, WAS, number, place};
use crate::changes::text::{VERSION_KEY, on_one_line, parsed, put};
use crate::kept::{TRIES, drawn};
use crate::rewrite::{self, Step, Why};
use crate::typed::{self, NotSaved};

/// The letters that the name of a model gives to the key of one more piece.
const MOST_OF_A_MODEL: usize = 80;

/// What is done with one piece.
#[derive(Clone, Debug, PartialEq)]
pub enum Gesture {
    /// It is put elsewhere, or turned. What is None stays as the text says.
    Moves {
        at: Option<[f64; 3]>,
        turn: Option<f64>,
        /// Where the script puts it. Only with `at`, and for a piece of the script.
        was: Option<[f64; 3]>,
    },
    /// A piece of the script is not there any more.
    TakesAway,
    /// One more, of the model at this path from the folder of the script.
    Adds {
        model: String,
        at: [f64; 3],
        turn: Option<f64>,
    },
    /// Nothing is said of it any more: a piece of the script is where it puts it, and one that a hand
    /// put down is gone.
    Leaves,
}

/// A place as it is written: to the millimetre.
pub fn to_millimetre(at: [f64; 3]) -> [f64; 3] {
    // Without the sign of a zero.
    at.map(|v| (v * 1e3).round() / 1e3 + 0.0)
}

/// The text once this is done with the piece of this key. An empty one is that of a file that is not
/// there. An error is one of the text as a whole.
pub fn written(text: &str, key: &str, gesture: &Gesture) -> Result<String, String> {
    let shown = typed::shown(text);
    super::read(&shown)?;
    let document = parsed(&shown).map_err(|error| error.to_string())?;
    let mut document = document.into_mut();
    if document.is_empty() {
        document.insert(VERSION_KEY, Item::Value(VERSION.into()));
    }
    // What is written on one line is an empty list, or was refused as it was read.
    let mut tables: Vec<Table> = match document.get(PLACED) {
        Some(Item::ArrayOfTables(tables)) => tables.iter().cloned().collect(),
        _ => Vec::new(),
    };
    let is_it = |table: &Table| table.get(KEY).and_then(Item::as_str) == Some(key);
    let found = tables.iter().position(is_it);
    match (gesture, found) {
        (Gesture::Leaves, None) => return Ok(text.to_owned()),
        (Gesture::Leaves, Some(at)) => take_away(&mut document, &mut tables, at),
        (_, Some(at)) => change(&mut tables[at], gesture),
        (_, None) => {
            let mut table = Table::new();
            put(&mut table, KEY, Some(on_one_line(key)));
            change(&mut table, gesture);
            add(&mut tables, key, table);
        }
    }
    let is_list = document
        .get(PLACED)
        .is_some_and(|it| it.is_array_of_tables());
    if tables.is_empty() || !is_list {
        document.remove(PLACED);
    }
    if !tables.is_empty() {
        let tables = Item::ArrayOfTables(ArrayOfTables::from_iter(tables));
        // One that is there keeps the way its name is written.
        if let Some(there) = document.get_mut(PLACED) {
            *there = tables;
        } else {
            document.insert(PLACED, tables);
        }
    }
    Ok(typed::written(text, &document.to_string()))
}

/// Writes a gesture in the table of its piece. A number that says the same already stays as it is.
fn change(table: &mut Table, gesture: &Gesture) {
    let (at, turn) = match gesture {
        Gesture::Moves { at, turn, .. } => (*at, *turn),
        Gesture::Adds { model, at, turn } => {
            put(table, MODEL, Some(on_one_line(model)));
            (Some(*at), *turn)
        }
        Gesture::TakesAway => {
            for name in [AT, TURN, WAS] {
                table.remove(name);
            }
            put(table, GONE, Some(true.into()));
            return;
        }
        Gesture::Leaves => return,
    };
    table.remove(GONE);
    put_place(table, AT, at);
    let before = number(table.get(TURN).and_then(Item::as_value));
    if let Some(turn) = turn.filter(|turn| before != Some(*turn)) {
        put(table, TURN, Some(written_number(turn)));
    }
    if let Gesture::Moves { was, .. } = gesture {
        put_place(table, WAS, *was);
    }
}

fn put_place(table: &mut Table, name: &str, new: Option<[f64; 3]>) {
    if new.is_some() && place(table, name) != Ok(new) {
        let list = new.into_iter().flatten().map(written_number);
        put(table, name, Some(Array::from_iter(list).into()));
    }
}

/// A whole number is written as one.
fn written_number(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() < 1e15 {
        Value::from(number as i64)
    } else {
        Value::from(number)
    }
}

/// Puts a table before the first one whose key comes after its own: where it goes depends on nothing but
/// the keys, so that two branches that add two pieces write in two places.
fn add(tables: &mut Vec<Table>, key: &str, mut table: Table) {
    let is_after = |it: &Table| {
        let other = it.get(KEY).and_then(Item::as_str);
        other.is_some_and(|other| other > key)
    };
    let at = tables.iter().position(is_after);
    match at {
        None => {
            table.decor_mut().set_prefix("\n");
            tables.push(table);
        }
        Some(at) => {
            // The lines of comments that are on the next one stay on it, and those above stay above.
            let above = above(&tables[at]);
            let (before, own) = parted(&above);
            table.decor_mut().set_prefix(before);
            tables[at].decor_mut().set_prefix(format!("\n{own}"));
            tables.insert(at, table);
        }
    }
}

/// Takes a table away with the lines of comments that are on it. Those that an empty line parts from it
/// stay.
fn take_away(document: &mut DocumentMut, tables: &mut Vec<Table>, at: usize) {
    let above_it = above(&tables.remove(at));
    let (before, _) = parted(&above_it);
    if before.is_empty() {
        return;
    }
    if let Some(next) = tables.get_mut(at) {
        let own = above(next);
        let own = own.strip_prefix('\n').unwrap_or(&own);
        next.decor_mut().set_prefix(format!("{before}{own}"));
    } else if !before.trim().is_empty() {
        let end = document.trailing().as_str().unwrap_or_default();
        let end = format!("{before}{end}");
        document.set_trailing(end);
    }
}

/// The lines before a table, with its comments.
fn above(table: &Table) -> String {
    let above = table.decor().prefix().and_then(|raw| raw.as_str());
    above.unwrap_or_default().to_owned()
}

/// What is before a table, up to the last empty line, and what is right on it.
fn parted(above: &str) -> (&str, &str) {
    let (mut at, mut end) = (0, 0);
    for line in above.split_inclusive('\n') {
        at += line.len();
        if line.ends_with('\n') && line.trim().is_empty() {
            end = at;
        }
    }
    above.split_at(end)
}

/// The key of one more piece in `holder`, of the model at this path: its name and four letters or digits
/// of chance, that no other branch will draw. None when `is_taken` says that all are.
pub fn free_key(holder: &str, model: &Path, is_taken: impl Fn(&str) -> bool) -> Option<String> {
    free_key_of(holder, model, is_taken, drawn)
}

fn free_key_of(
    holder: &str,
    model: &Path,
    is_taken: impl Fn(&str) -> bool,
    mut draw: impl FnMut() -> String,
) -> Option<String> {
    let name = model.file_stem().unwrap_or_default().to_string_lossy();
    // What a path is written with is in no name.
    let is_of_no_name = |letter: char| letter.is_control() || matches!(letter, '/' | '#' | '~');
    let name = name.replace(is_of_no_name, "_");
    let name: String = name.chars().take(MOST_OF_A_MODEL).collect();
    let mut keys = (0..TRIES).map(|_| format!("{holder}/{name}_{}", draw()));
    keys.find(|key| !is_taken(key))
}

/// A file of the project, as it was read and as it is to be.
#[derive(Clone, Debug)]
pub struct Change {
    /// Its real path.
    pub path: PathBuf,
    /// None when it was not there.
    pub before: Option<String>,
    pub after: String,
}

/// Files that were written together, with what puts them back.
#[derive(Debug)]
pub struct Saved(Vec<Step>);

/// Writes them all, or none: when one is not what was read, nothing is written over it. The error says
/// which file, and why.
pub fn save(changes: &[Change]) -> Result<Saved, (PathBuf, NotSaved)> {
    let steps = changes.iter().map(|change| Step {
        path: change.path.clone(),
        before: change.before.as_ref().map(|text| text.clone().into()),
        after: Some(change.after.clone().into()),
    });
    let steps: Vec<Step> = steps.collect();
    all(&steps)?;
    Ok(Saved(steps))
}

impl Saved {
    /// Puts back what was there before, unless something else wrote one of them since.
    pub fn undo(&self) -> Result<(), (PathBuf, NotSaved)> {
        let steps: Vec<Step> = self.0.iter().rev().map(Step::reversed).collect();
        all(&steps)
    }
}

fn all(steps: &[Step]) -> Result<(), (PathBuf, NotSaved)> {
    rewrite::all(steps).map_err(|stopped| {
        let why = match stopped.why {
            Why::Changed => NotSaved::Changed,
            Why::Io(error) => NotSaved::Io(error),
        };
        (stopped.path, why)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "\
# The yard, as it was on the day of the visit.
version = 1

# Against the fence.
[[placed]]
key = 'yard/crate_2' # the red one
at = [1.0, 0.050, 0.3]   # not nearer
onto = \"yard/fence\"

[[placed]]
key = \"yard/crate_7\"
turn = 1.50e1
# The end.
";

    fn moves(at: [f64; 3]) -> Gesture {
        Gesture::Moves {
            at: Some(at),
            turn: None,
            was: Some([0.6, 0.05, 0.0]),
        }
    }

    #[track_caller]
    fn done(text: &str, key: &str, gesture: &Gesture) -> String {
        written(text, key, gesture).unwrap_or_else(|error| panic!("{error}: {text}"))
    }

    #[test]
    fn a_line_that_is_not_touched_keeps_its_bytes() {
        let moved = done(TEXT, "yard/crate_2", &moves([2.0, 0.05, 0.3]));
        let expected = TEXT
            .replace("[1.0, 0.050, 0.3]", "[2, 0.05, 0.3]")
            .replace("yard/fence\"\n", "yard/fence\"\nwas = [0.6, 0.05, 0]\n");
        assert_eq!(moved, expected);

        // What is said already is not written in another way.
        let same = Gesture::Moves {
            at: Some([1.0, 0.05, 0.3]),
            turn: None,
            was: None,
        };
        assert_eq!(done(TEXT, "yard/crate_2", &same), TEXT);
        let same = Gesture::Moves {
            at: None,
            turn: Some(15.0),
            was: None,
        };
        assert_eq!(done(TEXT, "yard/crate_7", &same), TEXT);

        // The ends of the lines are those of the file, and so is what some editors write before it.
        let windows = |text: &str| format!("\u{feff}{}", text.replace('\n', "\r\n"));
        let moved = done(&windows(TEXT), "yard/crate_2", &moves([2.0, 0.05, 0.3]));
        assert_eq!(moved, windows(&expected));
    }

    #[test]
    fn a_table_goes_where_its_key_says() {
        let first = "[[placed]]\nkey = \"yard/crate_1\"\ngone = true\n";
        let between = first.replace("crate_1", "crate_5");
        let last = first.replace("crate_1", "crate_9");
        let gone = |key: &str| done(TEXT, key, &Gesture::TakesAway);
        let expected = TEXT.replace("# Against", &format!("{first}\n# Against"));
        assert_eq!(gone("yard/crate_1"), expected);
        let seventh = "[[placed]]\nkey = \"yard/crate_7\"";
        let expected = TEXT.replace(seventh, &format!("{between}\n{seventh}"));
        assert_eq!(gone("yard/crate_5"), expected);
        let expected = TEXT.replace("# The end", &format!("\n{last}# The end"));
        assert_eq!(gone("yard/crate_9"), expected);
        // Whatever was added first.
        let keys = ["yard/crate_1", "yard/crate_5", "yard/crate_9"];
        let all = |keys: &[&str]| {
            let add = |text: String, key: &&str| done(&text, key, &Gesture::TakesAway);
            keys.iter().fold(TEXT.to_owned(), add)
        };
        assert_eq!(all(&keys), all(&[keys[2], keys[0], keys[1]]));
        // And each goes as it came.
        for key in keys {
            assert_eq!(done(&gone(key), key, &Gesture::Leaves), TEXT, "{key}");
        }
    }

    #[test]
    fn a_table_that_goes_takes_only_its_own_comments() {
        let text = "version = 1\n\n# The yard.\n\n# The red one.\n[[placed]]\nkey = 'yard/a'\ngone = true\n";
        let left = done(text, "yard/a", &Gesture::Leaves);
        assert_eq!(left, "version = 1\n\n# The yard.\n\n");
        assert_eq!(done(&left, "yard/a", &Gesture::Leaves), left);
        let both = format!("{text}\n# The blue one.\n[[placed]]\nkey = 'yard/b'\ngone = true\n");
        assert_eq!(
            done(&both, "yard/a", &Gesture::Leaves),
            "version = 1\n\n# The yard.\n\n# The blue one.\n[[placed]]\nkey = 'yard/b'\ngone = true\n"
        );
    }

    #[test]
    fn the_first_gesture_writes_the_whole_text() {
        let gesture = Gesture::Moves {
            at: Some([-1.9, 0.0, 1.2]),
            turn: Some(15.0),
            was: Some([-1.5, 0.0, 1.2]),
        };
        let text = done("", "yard/crate_7", &gesture);
        let expected = "version = 1\n\n[[placed]]\nkey = \"yard/crate_7\"\nat = [-1.9, 0, 1.2]\n\
                        turn = 15\nwas = [-1.5, 0, 1.2]\n";
        assert_eq!(text, expected);
        let read = super::super::read(&text).unwrap();
        assert_eq!((read.pieces.len(), read.wrong), (1, vec![]));
        // Then it is taken away, and comes back.
        let away = done(&text, "yard/crate_7", &Gesture::TakesAway);
        let table = "version = 1\n\n[[placed]]\nkey = \"yard/crate_7\"\n";
        assert_eq!(away, format!("{table}gone = true\n"));
        assert_eq!(done(&away, "yard/crate_7", &gesture), expected);
        // A list without any is one as well.
        let added = Gesture::Adds {
            model: "./crate.kasset".to_owned(),
            at: [0.0, 0.8, 0.0],
            turn: None,
        };
        let text = done("placed = []\nversion = 1\n", "yard/crate_k7m2", &added);
        assert_eq!(
            text,
            "version = 1\n\n[[placed]]\nkey = \"yard/crate_k7m2\"\nmodel = \"./crate.kasset\"\n\
             at = [0, 0.8, 0]\n"
        );
    }

    #[test]
    fn one_more_piece_never_takes_a_key_that_was_there() {
        let taken = ["yard/crate_aaaa", "yard/crate_bbbb"];
        let is_taken = |key: &str| taken.contains(&key);
        let model = Path::new("parts/crate.kasset");
        let mut drawn = ["aaaa", "bbbb", "cccc"].into_iter();
        let draw = || drawn.next().unwrap().to_owned();
        let key = free_key_of("yard", model, is_taken, draw);
        assert_eq!(key.as_deref(), Some("yard/crate_cccc"));
        let none = free_key_of("yard", model, is_taken, || "aaaa".to_owned());
        assert_eq!(none, None);
        let key = free_key("yard", Path::new("a#b~c.glb"), |_| false).unwrap();
        assert!(key.starts_with("yard/a_b_c_"), "{key}");
        assert_eq!(key.len(), "yard/a_b_c_".len() + 4);
    }

    #[test]
    fn nothing_is_written_over_a_change_that_was_not_read() {
        let home = tempfile::tempdir().unwrap();
        let place = |name: &str| home.path().join(name);
        let text = |name: &str| std::fs::read_to_string(place(name)).ok();
        std::fs::write(place("yard.kasset"), "one").unwrap();
        let change = |name: &str, before: Option<&str>| Change {
            path: place(name),
            before: before.map(str::to_owned),
            after: "two".to_owned(),
        };
        let places = change("yard.placed.toml", None);
        let stale = [places.clone(), change("yard.kasset", Some("zero"))];
        let (path, why) = save(&stale).unwrap_err();
        assert!(path.ends_with("yard.kasset") && matches!(why, NotSaved::Changed));
        assert_eq!(text("yard.placed.toml"), None);

        let saved = save(&[places, change("yard.kasset", Some("one"))]).unwrap();
        assert_eq!(text("yard.placed.toml").as_deref(), Some("two"));
        assert_eq!(text("yard.kasset").as_deref(), Some("two"));
        saved.undo().unwrap();
        assert_eq!(text("yard.placed.toml"), None);
        assert_eq!(text("yard.kasset").as_deref(), Some("one"));
    }
}
