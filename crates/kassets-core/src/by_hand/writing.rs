//! What a hand does, written in the text of the places. Only the table of its piece changes: the
//! comments, the order and the way the others are written stay, to the byte.

use std::path::{Path, PathBuf};

use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, RawString, Table, Value};

use super::{
    AIR, AT, GONE, KEY, MEANT, MODEL, PLACED, SAID, SETTINGS, TURN, VARIANT, VERSION, WAS, is_word,
    number, piece, place,
};
use crate::Folder;
use crate::changes::text::{
    VERSION_KEY, choices, given, on_one_line, parsed, put, put_choices, put_tried_variant,
};
use crate::changes::{Choices, PieceTried, TriedVariant};
use crate::facts::relative;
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
        /// Where the script puts it. Only for a piece of the script.
        was: Option<[f64; 3]>,
    },
    /// A piece of the script is not there any more.
    TakesAway {
        /// Where the script puts it.
        was: Option<[f64; 3]>,
    },
    /// One more, of the model at this path from the folder of the script.
    Adds {
        model: String,
        at: [f64; 3],
        turn: Option<f64>,
        /// Those that it is given, and its variant, as `:make` takes them.
        settings: Choices,
        variant: Option<String>,
    },
    /// It is made with these settings and this variant, over those that the text says already: each setting
    /// alone. A piece without a table gets one that moves nothing.
    Keeps {
        with: PieceTried,
        /// Where the script itself puts it, which nothing that is kept moves. A table that has a place keeps what
        /// it says of that.
        was: Option<[f64; 3]>,
    },
    /// It is right that it meets this, a path or [`AIR`](super::AIR): one word more in
    /// [`meant`](super::Piece::meant). A piece without a table gets one that moves nothing.
    Means(String),
    /// It is not right any more that it meets this: the word leaves [`meant`](super::Piece::meant).
    TakesBack(String),
    /// The setting of this name is as the script says, whether its model has it or not: it leaves `settings`.
    /// A table that then puts its piece where its script does, made as it says, goes as with [`Gesture::Returns`].
    GivesBack {
        name: String,
        /// Where the script itself puts it: a `was` that the table keeps says that, as what was kept may
        /// have raised it.
        was: Option<[f64; 3]>,
    },
    /// A gesture brought it back where its script puts it, and as turned: its table goes, unless it says
    /// something else than a place. That stays, in a table that moves nothing.
    Returns {
        /// Where the script itself puts it. It stays beside what the piece is made with.
        was: Option<[f64; 3]>,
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

/// A turn as it is written: to a tenth of a degree.
pub fn to_tenth(degrees: f64) -> f64 {
    // Without the sign of a zero.
    (degrees * 10.0).round() / 10.0 + 0.0
}

/// The text once this is done with the piece of this key. An empty one is that of a file that is not
/// there. An error is one of the text as a whole.
pub fn written(text: &str, key: &str, gesture: &Gesture) -> Result<String, String> {
    written_all(text, &[(key.to_owned(), gesture.clone())])
}

/// The same for several pieces, one after the other: the text is read and printed once.
pub fn written_all(text: &str, gestures: &[(String, Gesture)]) -> Result<String, String> {
    let shown = typed::shown(text);
    super::read(&shown)?;
    let document = parsed(&shown).map_err(|error| error.to_string())?;
    let mut document = document.into_mut();
    // What is written on one line is an empty list, or was refused as it was read.
    let mut tables: Vec<Table> = match document.get(PLACED) {
        Some(Item::ArrayOfTables(tables)) => tables.iter().cloned().collect(),
        _ => Vec::new(),
    };
    let mut is_same = true;
    for (key, gesture) in gestures {
        is_same &= !write(&mut document, &mut tables, key, gesture);
    }
    if is_same {
        return Ok(text.to_owned());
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

/// Writes a gesture among the tables of a text. Whether there was something to write. Once there is no table,
/// or a first one, what the document had of them goes.
fn write(
    document: &mut DocumentMut,
    tables: &mut Vec<Table>,
    key: &str,
    gesture: &Gesture,
) -> bool {
    let is_it = |table: &Table| is_of(table, key);
    match (gesture, table_of(tables, key)) {
        (
            Gesture::Leaves
            | Gesture::Returns { .. }
            | Gesture::TakesBack(_)
            | Gesture::GivesBack { .. },
            None,
        ) => return false,
        (Gesture::Means(word), Some(at)) => return means(&mut tables[at], word),
        (Gesture::TakesBack(word), Some(at)) => return takes_back(&mut tables[at], word),
        (Gesture::GivesBack { name, was }, Some(at)) => {
            if !gives_back(&mut tables[at], name) {
                return false;
            }
            if tables[at].contains_key(WAS) {
                put_place(&mut tables[at], WAS, *was);
            }
            if is_home(&tables[at]) {
                write(document, tables, key, &Gesture::Returns { was: None });
            }
        }
        (Gesture::Returns { .. }, Some(at)) if says_more(&tables[at]) => {
            change(&mut tables[at], gesture);
        }
        (Gesture::Leaves | Gesture::Returns { .. }, Some(_)) => {
            // All of them: another one would be read in its place.
            while let Some(at) = tables.iter().position(is_it) {
                take_away(document, tables, at);
            }
            if tables.is_empty() {
                document.remove(PLACED);
            }
        }
        (_, Some(at)) => change(&mut tables[at], gesture),
        (_, None) => {
            let mut table = Table::new();
            put(&mut table, KEY, Some(on_one_line(key)));
            change(&mut table, gesture);
            if tables.is_empty() {
                if document.is_empty() {
                    document.insert(VERSION_KEY, Item::Value(VERSION.into()));
                }
                table.decor_mut().set_prefix(above_the_first(document));
                document.remove(PLACED);
                tables.push(table);
            } else {
                add(tables, key, table);
            }
        }
    }
    true
}

fn is_of(table: &Table, key: &str) -> bool {
    table.get(KEY).and_then(Item::as_str) == Some(key)
}

/// Which table is that of a piece.
fn table_of(tables: &[Table], key: &str) -> Option<usize> {
    // Of several, the reader takes the first one that says something it understands.
    let is_read = |table: &Table| is_of(table, key) && piece(table, &mut Vec::new()).is_ok();
    let found = tables.iter().position(is_read);
    found.or_else(|| tables.iter().position(|table| is_of(table, key)))
}

/// Whether a table says something else than a place: any other key, or a comment on it. The movements that are right
/// so are of its place, as [`stays_meant`] says.
fn says_more(table: &Table) -> bool {
    let is_place = |name: &str| [KEY, AT, TURN, WAS, GONE].contains(&name);
    let is_more = |(name, item): (&str, &Item)| match name {
        MEANT => item
            .as_array()
            .is_none_or(|all| all.iter().any(stays_meant)),
        name => !is_place(name),
    };
    let has_more = table.iter().any(is_more);
    let key = table.get(KEY).and_then(Item::as_value);
    let beside = [
        table.decor().suffix(),
        key.and_then(|key| key.decor().suffix()),
    ];
    has_more
        || !parted(&above(table)).1.trim().is_empty()
        || beside.into_iter().any(|it| said(it).contains('#'))
}

/// Whether what is right so still is once the piece is back where its script puts it: the path of what it meets, or
/// that it meets nothing. Not the name of a movement, which the piece goes along again there.
fn stays_meant(word: &Value) -> bool {
    word.as_str()
        .is_none_or(|word| word.contains('/') || word == AIR)
}

/// What a text has in the place of the paths that a piece may meet and that is none, as it is written:
/// [`Gesture::Means`] takes it out.
pub fn not_words(text: &str, key: &str) -> Vec<String> {
    let shown = typed::shown(text);
    let Ok(document) = parsed(&shown) else {
        return Vec::new();
    };
    let document = document.into_mut();
    let tables = document.get(PLACED).and_then(Item::as_array_of_tables);
    let tables: Vec<Table> = tables.into_iter().flatten().cloned().collect();
    let meant = table_of(&tables, key).and_then(|at| tables[at].get(MEANT));
    let bare = |value: &Value| {
        let mut value = value.clone();
        value.decor_mut().clear();
        value.to_string()
    };
    match meant {
        None => Vec::new(),
        Some(Item::Value(Value::Array(list))) => {
            let wrong = list.iter().filter(|it| !is_a_word(it));
            wrong.map(bare).collect()
        }
        Some(Item::Value(value)) => vec![bare(value)],
        Some(other) => vec![other.to_string().trim().to_owned()],
    }
}

/// Writes a gesture in the table of its piece. A number that says the same already stays as it is.
fn change(table: &mut Table, gesture: &Gesture) {
    let (at, turn) = match gesture {
        Gesture::Moves { at, turn, .. } => (*at, *turn),
        Gesture::Adds {
            model, at, turn, ..
        } => {
            put(table, MODEL, Some(on_one_line(model)));
            (Some(*at), *turn)
        }
        Gesture::TakesAway { was } => {
            // It was there with what was kept of its settings, which may move its root and go with it: its script
            // alone may put it elsewhere, and would be said to have moved it.
            let is_made = table.contains_key(SETTINGS) || table.contains_key(VARIANT);
            let was = was.filter(|_| !is_made);
            for name in [AT, TURN, SETTINGS, VARIANT] {
                table.remove(name);
            }
            put(table, GONE, Some(true.into()));
            if was.is_none() {
                table.remove(WAS);
            }
            put_place(table, WAS, was);
            return;
        }
        Gesture::Returns { was } => {
            for name in [GONE, AT] {
                table.remove(name);
            }
            if let Some(all) = table.get_mut(MEANT).and_then(Item::as_array_mut)
                && take_out(all, |word| !stays_meant(word))
                && all.is_empty()
            {
                table.remove(MEANT);
            }
            let is_turned = number(table.get(TURN).and_then(Item::as_value)) != Some(0.0);
            // A table that says nothing of its piece is not read.
            let is_made = table.contains_key(SETTINGS) || table.contains_key(VARIANT);
            if is_turned && is_made {
                table.remove(TURN);
            } else if is_turned {
                put(table, TURN, Some(written_number(0.0)));
            }
            // Its settings go to another piece too, when the script gives its key to one.
            let was = was.filter(|_| is_made);
            if was.is_none() {
                table.remove(WAS);
            }
            put_place(table, WAS, was);
            return;
        }
        Gesture::Keeps { with, was } => {
            table.remove(GONE);
            keeps(table, with);
            // With a place, it is said of the place, which the script may have left since.
            let turn = number(table.get(TURN).and_then(Item::as_value));
            if !table.contains_key(AT) && turn.unwrap_or_default() == 0.0 {
                put_place(table, WAS, *was);
            }
            return;
        }
        Gesture::Means(word) => {
            means(table, word);
            return;
        }
        // None is of a place.
        Gesture::Leaves | Gesture::TakesBack(_) | Gesture::GivesBack { .. } => return,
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
    if let Gesture::Adds {
        settings, variant, ..
    } = gesture
    {
        let all = settings.iter().map(|(name, value)| (name, given(value)));
        let all = (!settings.is_empty()).then(|| InlineTable::from_iter(all).into());
        put(table, SETTINGS, all);
        put(table, VARIANT, variant.as_deref().map(on_one_line));
    }
}

/// Puts settings and a variant over those of a table: the others stay, as they are written.
fn keeps(table: &mut Table, with: &PieceTried) {
    let is_table = table.get(SETTINGS).is_some_and(Item::is_table_like);
    if !(is_table || with.settings.is_empty()) {
        // On the line of its name: a piece has few of them.
        table.insert(SETTINGS, Item::Value(InlineTable::new().into()));
    }
    if let Some(old) = table.get_mut(SETTINGS).and_then(Item::as_inline_table_mut) {
        let new = with.settings.iter();
        let new: Vec<_> = new.filter(|(name, _)| !old.contains_key(name)).collect();
        if !new.is_empty()
            && let Some((_, last)) = old.iter_mut().last()
            && said(last.decor().suffix()).trim().is_empty()
        {
            // What parts the last one from the end of the line is not to stay between two of them.
            last.decor_mut().set_suffix("");
        }
        for (name, value) in new {
            let mut value = given(value);
            if old.trailing_comma() {
                value.decor_mut().set_suffix("");
            }
            old.insert(name, value);
        }
    }
    if let Some(there) = table.get(SETTINGS).and_then(Item::as_table_like) {
        let mut settings = choices(there, &mut Vec::new());
        for (name, value) in with.settings.iter() {
            settings.put(name, Some(value.clone()), &[]);
        }
        put_choices(table, &settings);
    }
    match with.variant {
        TriedVariant::AsPlaced => {}
        // The script gives none to one that a hand put down.
        TriedVariant::Without if table.contains_key(MODEL) => drop(table.remove(VARIANT)),
        _ => put_tried_variant(table, &with.variant),
    }
}

/// Takes a setting out of a table. Whether it was there. Settings that say nothing more go, and a comment on
/// their line goes to the line of the key, where it keeps the table.
fn gives_back(table: &mut Table, name: &str) -> bool {
    let is_inline = table.get(SETTINGS).is_some_and(Item::is_inline_table);
    let settings = table.get_mut(SETTINGS).and_then(Item::as_table_like_mut);
    let Some(settings) = settings else {
        return false;
    };
    let is_last = settings.iter().last().is_some_and(|(last, _)| last == name);
    let Some(gone) = settings.remove(name) else {
        return false;
    };
    // What parts the last one from the end of the line is of the last value: the one that is last now takes it.
    if is_inline
        && is_last
        && let Some(gone) = gone.as_value()
        && let Some((_, last)) = settings.iter_mut().last()
        && let Some(last) = last.as_value_mut()
        && said(last.decor().suffix()).trim().is_empty()
    {
        last.decor_mut().set_suffix(said(gone.decor().suffix()));
    }
    if !settings.is_empty() {
        return true;
    }
    let settings = table.remove(SETTINGS);
    let line = settings.as_ref().and_then(Item::as_value);
    let comment = line.map_or("", |it| said(it.decor().suffix()));
    if comment.contains('#')
        && let Some(key) = table.get_mut(KEY).and_then(Item::as_value_mut)
    {
        let beside = format!("{}{comment}", said(key.decor().suffix()).trim_end());
        key.decor_mut().set_suffix(beside);
    }
    true
}

/// Whether a table puts its piece where its script does, made as it says.
fn is_home(table: &Table) -> bool {
    let is_turned = table
        .get(TURN)
        .is_some_and(|turn| number(turn.as_value()) != Some(0.0));
    let mut says = [AT, SETTINGS, VARIANT, GONE, MODEL].iter();
    !is_turned && !says.any(|name| table.contains_key(name))
}

/// Adds a word to what a piece may meet. Whether something changed. What is no word leaves its list, which
/// is not read with it, and what is no list gives its place to a new one.
fn means(table: &mut Table, word: &str) -> bool {
    // A table that says nothing else is not read, and a turn of nothing over that of the script keeps the
    // piece where it is.
    let mut whole = SAID.iter().chain(&[GONE, MODEL]);
    let is_whole = whole.any(|name| table.contains_key(name));
    if !is_whole {
        put(table, TURN, Some(written_number(0.0)));
    }
    let Some(list) = table.get_mut(MEANT).and_then(Item::as_array_mut) else {
        let list = Array::from_iter([on_one_line(word)]);
        put(table, MEANT, Some(list.into()));
        return true;
    };
    let is_cleaned = take_out(list, |it| !is_a_word(it));
    if list.iter().any(|it| it.as_str() == Some(word)) {
        return is_cleaned || !is_whole;
    }
    let mut value = on_one_line(word);
    let end = said(Some(list.trailing())).to_owned();
    if end.contains('#')
        && let Some((_, indent)) = end.rsplit_once('\n')
    {
        // A comment after the last comma is of the word before it.
        value.decor_mut().set_prefix(format!("{end}  "));
        list.set_trailing(format!("\n{indent}"));
        list.push_formatted(value);
    } else {
        list.push(value);
    }
    true
}

/// Takes a word away from what a piece may meet. Whether it was there. A list that says nothing more goes,
/// as an empty one is a mistake of the text.
fn takes_back(table: &mut Table, word: &str) -> bool {
    let Some(list) = table.get_mut(MEANT).and_then(Item::as_array_mut) else {
        return false;
    };
    if !take_out(list, |it| it.as_str() == Some(word)) {
        return false;
    }
    if list.is_empty() {
        table.remove(MEANT);
    }
    true
}

/// As it is read.
fn is_a_word(value: &Value) -> bool {
    value.as_str().is_some_and(is_word)
}

/// Takes some values out of a list. Whether there was one. The others keep their lines and their comments: the
/// end of the line of a value is written before the next one, or at the end of the list.
fn take_out(list: &mut Array, is_out: impl Fn(&Value) -> bool) -> bool {
    let before = list.len();
    loop {
        let at = list.iter().position(&is_out);
        let Some(at) = at else {
            return list.len() < before;
        };
        let out = list.remove(at);
        let above = said(out.decor().prefix());
        let next = match list.get(at) {
            Some(next) => said(next.decor().prefix()),
            None => said(Some(list.trailing())),
        };
        let after = format!("{}{next}", said(out.decor().suffix()));
        let is_last = at == list.len();
        let left = match (above.rfind('\n'), after.find('\n')) {
            // It was alone on its line, which goes with its comment.
            (Some(end), Some(start)) => format!("{}{}", &above[..end], &after[start..]),
            // Others are on its line: the comment there may be of them.
            (None, Some(_)) => after,
            (_, None) if is_last && !above.contains('#') => after,
            (_, None) => above.to_owned(),
        };
        match list.get_mut(at) {
            Some(next) => next.decor_mut().set_prefix(left),
            None => list.set_trailing(left),
        }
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

/// What is written above the first table of a text: the comments that were on its empty list, or at its
/// end, as nothing else has them. An empty line parts them from the table, which may go without them.
fn above_the_first(document: &mut DocumentMut) -> String {
    let mut above = String::new();
    if let Some((name, list)) = document.get_key_value(PLACED) {
        above.push_str(said(name.leaf_decor().prefix()));
        let inside = list.as_array().map(|list| list.trailing());
        let after = list.as_value().and_then(|list| list.decor().suffix());
        for line in said(inside).lines().chain(said(after).lines()) {
            if !line.trim().is_empty() {
                above.push_str(line.trim());
                above.push('\n');
            }
        }
    }
    above.push_str(said(Some(document.trailing())));
    document.set_trailing("");
    if !above.is_empty() && !above.ends_with('\n') {
        above.push('\n');
    }
    if above.is_empty() || !parted(&above).1.is_empty() {
        above.push('\n');
    }
    above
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
    said(table.decor().prefix()).to_owned()
}

fn said(raw: Option<&RawString>) -> &str {
    raw.and_then(RawString::as_str).unwrap_or_default()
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

/// The path of a file from a folder of the same project, as a script writes it.
pub fn from_folder(folder: &Path, file: &Path) -> String {
    let both = folder.components().zip(file.components());
    let common = both.take_while(|(one, other)| one == other).count();
    let up = folder.components().count() - common;
    let start = match up {
        0 => "./".to_owned(),
        up => "../".repeat(up),
    };
    let down = file.components().skip(common);
    let down = down.map(|step| step.as_os_str().to_string_lossy().into_owned());
    start + &down.collect::<Vec<_>>().join("/")
}

/// Why one more piece of a model does not go in the model of a script: it would hold itself. It is known
/// from the files that the first one read as it was made, before the second one is made with it. None when
/// it can go there. The paths are real ones.
pub fn holds_itself<'a>(
    folder: &Folder,
    (model, read): (&Path, impl IntoIterator<Item = &'a PathBuf>),
    script: &Path,
) -> Option<String> {
    let mut read = read.into_iter();
    let is_in = model == script || read.any(|it| it == script);
    is_in.then(|| {
        let [script, model] = [script, model].map(|it| relative(folder, it));
        format!("{script} is in {model} already: it would hold itself")
    })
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

/// Why files are not written.
#[derive(Debug)]
pub struct NotWritten {
    /// The one that stopped them all.
    pub path: PathBuf,
    pub why: NotSaved,
    /// Those that were written before it and could not be put back.
    pub left: Vec<PathBuf>,
}

impl NotWritten {
    /// Why, and each file that is not as it was, by the name that `name` gives it.
    pub fn said(&self, name: impl Fn(&Path) -> String) -> String {
        let left = self.left.iter();
        let left = left.map(|path| format!(". {} could not be put back", name(path)));
        format!("{}{}", self.why, left.collect::<String>())
    }
}

/// Writes them all, or none: when one is not what was read, nothing is written over it.
pub fn save(changes: &[Change]) -> Result<(), NotWritten> {
    save_while(changes, |_| {})
}

/// `meanwhile` is what happens just before a file takes its place: nothing, but for a test.
fn save_while(changes: &[Change], meanwhile: impl FnMut(&Path)) -> Result<(), NotWritten> {
    let steps = changes.iter().map(|change| Step {
        path: change.path.clone(),
        before: change.before.as_ref().map(|text| text.clone().into()),
        after: Some(change.after.clone().into()),
    });
    let steps: Vec<Step> = steps.collect();
    rewrite::all_with(&steps, meanwhile).map_err(|stopped| NotWritten {
        path: stopped.path,
        why: match stopped.why {
            Why::Changed => NotSaved::Changed,
            Why::Io(error) => NotSaved::Io(error),
        },
        left: stopped.left,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes::Given;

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
    fn what_is_meant_is_one_word_more() {
        let means = |text: &str, word: &str| {
            let gesture = Gesture::Means(word.to_owned());
            done(text, "yard/crate_2", &gesture)
        };
        let once = means(TEXT, "yard/slab");
        let line = "yard/fence\"\n";
        let expected = TEXT.replace(line, &format!("{line}meant = [\"yard/slab\"]\n"));
        assert_eq!(once, expected);
        // It is said once, and the others stay.
        assert_eq!(means(&once, "yard/slab"), once);
        let twice = means(&once, "air");
        let expected = once.replace("[\"yard/slab\"]", "[\"yard/slab\", \"air\"]");
        assert_eq!(twice, expected);
        let read = super::super::read(&twice).unwrap();
        assert_eq!(*read.pieces[0].meant, ["yard/slab", "air"]);
        // A move leaves it, and it goes with its table.
        let moved = done(&twice, "yard/crate_2", &moves([2.0, 0.05, 0.3]));
        assert!(
            moved.contains("meant = [\"yard/slab\", \"air\"]"),
            "{moved}"
        );
    }

    #[test]
    fn a_piece_without_a_table_gets_one_that_moves_nothing() {
        let gesture = Gesture::Means("air".to_owned());
        let after = done(TEXT, "yard/crate_5", &gesture);
        let table = "[[placed]]\nkey = \"yard/crate_5\"\nturn = 0\nmeant = [\"air\"]\n";
        let seventh = "[[placed]]\nkey = \"yard/crate_7\"";
        assert_eq!(after, TEXT.replace(seventh, &format!("{table}\n{seventh}")));
        let read = super::super::read(&after).unwrap();
        let piece = read
            .pieces
            .iter()
            .find(|it| it.key == "yard/crate_5")
            .unwrap();
        let still = super::super::Moved {
            at: None,
            turn: 0.0,
            ..super::super::Moved::default()
        };
        assert_eq!(piece.does, super::super::Does::Moves(still));
        assert_eq!(*piece.meant, ["air"]);
        // Nothing of it is wrong: only what the text had.
        let before = super::super::read(TEXT).unwrap().wrong;
        let what = |wrong: &[super::super::Wrong]| {
            wrong.iter().map(|it| it.what.clone()).collect::<Vec<_>>()
        };
        assert_eq!(what(&read.wrong), what(&before));
        // So is the first one.
        let first = done("", "yard/crate_5", &gesture);
        assert_eq!(first, format!("version = 1\n\n{table}"));
    }

    #[test]
    fn what_a_piece_is_made_with_goes_in_its_table() {
        let keeps = |settings: &[(&str, f64)], variant: TriedVariant| {
            let mut with = PieceTried::from(variant);
            for (name, value) in settings {
                let value = Some(Given::Number(*value));
                with.settings.put(name, value, &[]);
            }
            Gesture::Keeps { with, was: None }
        };
        let worn = TriedVariant::Named("worn-2k4p".to_owned());
        let high = keeps(&[("high", 4.0)], TriedVariant::AsPlaced);
        let first = done("", "yard/lamp_2", &high);
        let table = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\nsettings = { high = 4 }\n";
        assert_eq!(first, table);
        assert_eq!(done(&first, "yard/lamp_2", &high), first);
        // One setting at a time, and the others stay.
        let wide = keeps(&[("wide", 0.5)], worn);
        let both = done(&first, "yard/lamp_2", &wide);
        let expected = table.replace("4 }\n", "4, wide = 0.5 }\nvariant = \"worn-2k4p\"\n");
        assert_eq!(both, expected);
        let without = done(&both, "yard/lamp_2", &keeps(&[], TriedVariant::Without));
        assert_eq!(without, both.replace("\"worn-2k4p\"", "false"));
        // They stay with a move, and go with a piece that is taken away.
        let moved = done(&both, "yard/lamp_2", &moves([2.0, 0.0, 0.0]));
        assert_eq!(
            moved,
            format!("{both}at = [2, 0, 0]\nwas = [0.6, 0.05, 0]\n")
        );
        let away = done(&both, "yard/lamp_2", &Gesture::TakesAway { was: None });
        assert_eq!(super::super::read(&away).unwrap().wrong.len(), 0);
        assert!(
            !away.contains("settings") && !away.contains("variant"),
            "{away}"
        );
        // The table of one that a hand put down takes them too, and `false` is no variant of its own.
        let added = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_k7m2\"\n\
                     model = \"./lamp.kasset\"\nvariant = \"red-1a2b\"\n";
        let kept = done(added, "yard/lamp_k7m2", &keeps(&[], TriedVariant::Without));
        assert_eq!(kept, added.replace("variant = \"red-1a2b\"\n", ""));
        // A piece that is only kept as it is made is said to meet something without a turn.
        let air = done(&first, "yard/lamp_2", &Gesture::Means("air".to_owned()));
        assert_eq!(air, format!("{first}meant = [\"air\"]\n"));
    }

    #[test]
    fn a_setting_that_is_given_back_leaves_its_table() {
        let table = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\n";
        let both = format!("{table}settings = {{ high = 4, wide = 0.5 }}\nwas = [2, 0, 0]\n");
        let back = |text: &str, name: &str| {
            let was = Some([2.0, 0.0, 0.0]);
            let name = name.to_owned();
            done(text, "yard/lamp_2", &Gesture::GivesBack { name, was })
        };
        let wide = back(&both, "high");
        assert_eq!(
            wide,
            format!("{table}settings = {{ wide = 0.5 }}\nwas = [2, 0, 0]\n")
        );
        assert_eq!(back(&wide, "high"), wide);
        // Nothing is left of it: the piece is where its script puts it.
        assert_eq!(back(&wide, "wide"), "version = 1\n");
        // What else the table says stays, read.
        let meant = wide.replace("was = [2, 0, 0]\n", "meant = [\"air\"]\n");
        let read = format!("{table}meant = [\"air\"]\nturn = 0\n");
        assert_eq!(back(&meant, "wide"), read);
        let at = format!("{wide}at = [1, 0, 0]\n");
        assert_eq!(
            back(&at, "wide"),
            format!("{table}was = [2, 0, 0]\nat = [1, 0, 0]\n")
        );
        // Where the setting raised it is not where the script puts it any more.
        let raised = at.replace("was = [2, 0, 0]", "was = [2, 1, 0]");
        assert_eq!(back(&raised, "wide"), back(&at, "wide"));
    }

    #[test]
    fn the_last_setting_given_back_leaves_the_space_before_the_brace() {
        let table = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\n";
        let both = format!("{table}settings = {{ high = 4, wide = 0.5, deep = 1 }}\n");
        let back = |name: &str| {
            let (name, was) = (name.to_owned(), None);
            done(&both, "yard/lamp_2", &Gesture::GivesBack { name, was })
        };
        let high = format!("{table}settings = {{ high = 4, wide = 0.5 }}\n");
        assert_eq!(back("deep"), high);
        let deep = format!("{table}settings = {{ high = 4, deep = 1 }}\n");
        assert_eq!(back("wide"), deep);
    }

    #[test]
    fn a_comment_on_the_line_of_the_settings_keeps_its_table() {
        let table = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_2\"\n";
        let text = format!("{table}settings = {{ high = 4 }} # the tall one\nwas = [2, 0, 0]\n");
        let (name, was) = ("high".to_owned(), None);
        let back = done(&text, "yard/lamp_2", &Gesture::GivesBack { name, was });
        // Read still, and moving nothing.
        assert!(
            back.contains("# the tall one")
                && back.contains("turn = 0\n")
                && !back.contains("high"),
            "{back}"
        );
        assert_eq!(super::super::read(&back).map(|it| it.pieces.len()), Ok(1));
    }

    #[test]
    fn what_is_kept_leaves_the_comments_and_the_lines_of_the_others() {
        let mut with = PieceTried::default();
        with.settings.put("high", Some(Given::Number(5.0)), &[]);
        with.settings.put("lit", Some(Given::Switch(false)), &[]);
        let keeps = Gesture::Keeps { with, was: None };
        let start = "version = 1\n\n[[placed]]\nkey = 'yard/lamp_2'\n";
        for (before, after) in [
            (
                "settings = {\n  \"high\" = 4, # as the neighbour's\n  wide = 2.50,\n}\n",
                "settings = {\n  \"high\" = 5, # as the neighbour's\n  wide = 2.50, lit = false,\n}\n",
            ),
            (
                "settings = { high = 4, wide = 2.50 } # mine\n",
                "settings = { high = 5, wide = 2.50, lit = false } # mine\n",
            ),
            // What is not understood stays too.
            (
                "\n[placed.settings]\n# As the neighbour's.\nhigh = 4 # for now\nodd = [1]\n",
                "\n[placed.settings]\n# As the neighbour's.\nhigh = 5 # for now\nlit = false\nodd = [1]\n",
            ),
        ] {
            let both = [before, after].map(|it| format!("{start}{it}"));
            assert_eq!(done(&both[0], "yard/lamp_2", &keeps), both[1]);
            let both = both.map(|it| it.replace('\n', "\r\n"));
            assert_eq!(done(&both[0], "yard/lamp_2", &keeps), both[1]);
        }
    }

    #[test]
    fn what_is_not_meant_any_more_is_one_word_less() {
        let back = |text: &str, word: &str| {
            let gesture = Gesture::TakesBack(word.to_owned());
            done(text, "yard/crate_7", &gesture)
        };
        let both = TEXT.replace(
            "turn = 1.50e1\n",
            "turn = 1.50e1\nmeant = [\"yard/slab\", \"air\"]\n",
        );
        let one = back(&both, "yard/slab");
        assert_eq!(one, both.replace("[\"yard/slab\", \"air\"]", "[\"air\"]"));
        // What is not there, and a table that is not there, change nothing.
        assert_eq!(back(&one, "yard/slab"), one);
        assert_eq!(back(TEXT, "air"), TEXT);
        let gesture = Gesture::TakesBack("air".to_owned());
        assert_eq!(done(TEXT, "yard/crate_5", &gesture), TEXT);
        // The last one takes the line with it: an empty list is a mistake.
        assert_eq!(back(&one, "air"), TEXT);
    }

    /// The text with this list in the table of the seventh crate.
    fn with_meant(list: &str) -> String {
        TEXT.replace(
            "turn = 1.50e1\n",
            &format!("turn = 1.50e1\nmeant = {list}\n"),
        )
    }

    #[test]
    fn the_comments_of_what_is_still_meant_stay() {
        let slab = "  \"yard/slab\", # sunk\n";
        let shed = "  # Until spring.\n  \"yard/shed\", # against its wall\n";
        let both = with_meant(&format!("[\n{slab}{shed}]"));
        let crate_7 = |gesture: Gesture| done(&both, "yard/crate_7", &gesture);
        let back = |word: &str| crate_7(Gesture::TakesBack(word.to_owned()));
        assert_eq!(back("yard/slab"), with_meant(&format!("[\n{shed}]")));
        // What is above a word may be of more than it.
        let left = format!("[\n{slab}  # Until spring.\n]");
        assert_eq!(back("yard/shed"), with_meant(&left));
        // Nor does the comment of one word go to the next one.
        let more = format!("[\n{slab}{shed}  \"air\",\n]");
        assert_eq!(crate_7(Gesture::Means("air".to_owned())), with_meant(&more));

        // Without a last comma, and with two words on one line.
        for (list, word, left) in [
            (
                "[\n  \"a\", # one\n  \"b\" # two\n]",
                "b",
                "[\n  \"a\" # one\n]",
            ),
            ("[\n  \"a\", # one\n  \"b\"]", "b", "[\n  \"a\" # one\n  ]"),
            ("[\n  \"a\", \"b\", # both\n]", "b", "[\n  \"a\", # both\n]"),
            ("[\n  \"a\", \"b\", # both\n]", "a", "[\n  \"b\", # both\n]"),
            ("[\"a\", \"b\", \"a\"]", "a", "[\"b\"]"),
        ] {
            let gesture = Gesture::TakesBack(word.to_owned());
            let after = done(&with_meant(list), "yard/crate_7", &gesture);
            assert_eq!(after, with_meant(left));
            super::super::read(&after).unwrap();
        }
    }

    #[test]
    fn what_is_no_path_leaves_what_is_meant() {
        let list = "[\n  \"yard/slab\", # sunk\n  \"\", # what?\n  3,\n]";
        let text = with_meant(list);
        assert_eq!(not_words(&text, "yard/crate_7"), ["\"\"", "3"]);
        let means = |text: &str, word: &str| {
            let gesture = Gesture::Means(word.to_owned());
            done(text, "yard/crate_7", &gesture)
        };
        // One that is there already is read then, and one more goes beside it.
        let clean = with_meant("[\n  \"yard/slab\", # sunk\n]");
        assert_eq!(means(&text, "yard/slab"), clean);
        let read = super::super::read(&means(&text, "air")).unwrap();
        assert_eq!(*read.pieces[1].meant, ["yard/slab", "air"]);
        assert!(not_words(&clean, "yard/crate_7").is_empty());
        assert!(not_words(&text, "yard/crate_2").is_empty());
        // What is no list is not one of paths.
        let text = with_meant("\"yard/slab\" # sunk");
        assert_eq!(not_words(&text, "yard/crate_7"), ["\"yard/slab\""]);
        assert_eq!(means(&text, "air"), with_meant("[\"air\"] # sunk"));
    }

    #[test]
    fn a_table_that_says_only_what_is_meant_is_made_whole() {
        let text = "version = 1\n\n[[placed]]\nkey = \"yard/a\"\nmeant = [\"air\"]\n";
        let gesture = Gesture::Means("air".to_owned());
        let after = done(text, "yard/a", &gesture);
        assert_eq!(after, format!("{text}turn = 0\n"));
        assert_eq!(done(&after, "yard/a", &gesture), after);
    }

    #[test]
    fn a_table_goes_where_its_key_says() {
        let first = "[[placed]]\nkey = \"yard/crate_1\"\ngone = true\n";
        let between = first.replace("crate_1", "crate_5");
        let last = first.replace("crate_1", "crate_9");
        let gone = |key: &str| done(TEXT, key, &Gesture::TakesAway { was: None });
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
            let add =
                |text: String, key: &&str| done(&text, key, &Gesture::TakesAway { was: None });
            keys.iter().fold(TEXT.to_owned(), add)
        };
        assert_eq!(all(&keys), all(&[keys[2], keys[0], keys[1]]));
        // And each goes as it came.
        for key in keys {
            assert_eq!(done(&gone(key), key, &Gesture::Leaves), TEXT, "{key}");
        }
    }

    #[test]
    fn a_piece_that_comes_back_home_keeps_what_else_its_table_says() {
        let place = "at = [1.5, 0, 0]\nturn = 15\nwas = [1, 0, 0]\n";
        let text = |table: &str| format!("version = 1\n\n{table}");
        let returns = |table: &str| done(&text(table), "yard/a", &Gesture::Returns { was: None });
        // What Kassets wrote alone goes, with its table.
        let bare = "[[placed]]\nkey = \"yard/a\"\n";
        for does in [place, "gone = true\n", "turn = 5\nwas = [1, 0, 0]\n"] {
            assert_eq!(returns(&format!("{bare}{does}")), "version = 1\n", "{does}");
        }
        // What a person wrote stays, whatever it is: a word that is not known here too.
        for (above, key, more) in [
            ("", "", "meant = [\"yard/slab\"]\n"),
            ("", "", "onto = \"yard/fence\"\n"),
            ("# Sunk on purpose, ask before moving.\n", "", ""),
            ("", " # the red one", ""),
        ] {
            let table = |does: &str| {
                format!("{above}[[placed]]\nkey = \"yard/a\"{key}\nturn = {does}{more}")
            };
            let left = text(&table("0\n"));
            let moved = table("15\nat = [1.5, 0, 0]\nwas = [1, 0, 0]\n");
            assert_eq!(returns(&moved), left, "{moved}");
            assert_eq!(returns(&table("0\n")), left);
            // Only a person asks for all of it to go.
            let gone = done(&left, "yard/a", &Gesture::Leaves);
            assert!(!gone.contains("yard/a"), "{gone}");
        }
        // So does what it is made with, which is enough for its table to be read.
        let made = format!("{bare}settings = {{ high = 4 }}\nvariant = \"worn-2k4p\"\n");
        assert_eq!(returns(&format!("{made}{place}")), text(&made));
        // One without a table has nothing to lose.
        let returns = Gesture::Returns { was: None };
        assert_eq!(done(TEXT, "yard/crate_5", &returns), TEXT);
    }

    #[test]
    fn a_piece_back_where_its_script_puts_it_has_no_table() {
        let text =
            |table: &str| format!("version = 1\n\n[[placed]]\nkey = \"yard/rider\"\n{table}");
        let returns =
            |table: &str| done(&text(table), "yard/rider", &Gesture::Returns { was: None });
        // It goes along the movement again: that it does not was right of its other place alone.
        let meant = "meant = [\"roll\"]\n";
        let moved = format!("at = [0, 0, 0.2]\n{meant}turn = 0\n");
        assert_eq!(returns(&moved), "version = 1\n");
        assert_eq!(returns(&format!("{meant}turn = 0\n")), "version = 1\n");
        // What it meets is right there too.
        let both = text("meant = [\"roll\", \"yard/slab\"]\nturn = 0\n");
        let left = done(&both, "yard/rider", &Gesture::Returns { was: None });
        assert!(
            left.contains("\"yard/slab\"]") && !left.contains("roll"),
            "{left}"
        );
        // What it is made with stays, without the movement.
        let made = "settings = { high = 4 }\n";
        assert_eq!(returns(&format!("{made}meant = [\"roll\"]\n")), text(made));
    }

    #[test]
    fn a_table_says_where_its_script_had_the_piece() {
        let was = Some([-1.5, 0.0, 1.2]);
        let away = done("", "yard/a", &Gesture::TakesAway { was });
        let table = "version = 1\n\n[[placed]]\nkey = \"yard/a\"\n";
        assert_eq!(away, format!("{table}gone = true\nwas = [-1.5, 0, 1.2]\n"));
        // The same again says where it is since.
        let was = Some([2.0, 0.0, 1.2]);
        let again = done(&away, "yard/a", &Gesture::TakesAway { was });
        assert_eq!(again, away.replace("[-1.5,", "[2,"));
        assert_eq!(done(&again, "yard/a", &Gesture::TakesAway { was }), again);
        let turned = Gesture::Moves {
            at: None,
            turn: Some(15.0),
            was,
        };
        let text = done("", "yard/a", &turned);
        assert_eq!(text, format!("{table}turn = 15\nwas = [2, 0, 1.2]\n"));
        assert!(super::super::read(&text).unwrap().wrong.is_empty());
    }

    #[test]
    fn what_a_piece_is_made_with_says_where_its_script_had_it() {
        let keeps = |high: f64, was: [f64; 3]| {
            let mut with = PieceTried::default();
            with.settings.put("high", Some(Given::Number(high)), &[]);
            let was = Some(was);
            Gesture::Keeps { with, was }
        };
        let first = done("", "yard/a", &keeps(4.0, [1.0, 0.0, 0.0]));
        let table = "version = 1\n\n[[placed]]\nkey = \"yard/a\"\nsettings = { high = 4 }\n";
        assert_eq!(first, format!("{table}was = [1, 0, 0]\n"));
        assert!(super::super::read(&first).unwrap().wrong.is_empty());
        // The same again says where it is since.
        let again = done(&first, "yard/a", &keeps(4.0, [2.0, 0.0, 0.0]));
        assert_eq!(again, first.replace("[1,", "[2,"));
        // One with a place goes on saying where the script put it as it was moved.
        for place in ["at = [5, 0, 0]\n", "turn = 15\n"] {
            let moved = format!("{first}{place}");
            let kept = done(&moved, "yard/a", &keeps(5.0, [2.0, 0.0, 0.0]));
            assert_eq!(kept, moved.replace("high = 4", "high = 5"));
            // Back home, it is said of what it is made with.
            let was = Some([2.0, 0.0, 0.0]);
            let home = done(&moved, "yard/a", &Gesture::Returns { was });
            assert_eq!(home, again);
        }
    }

    #[test]
    fn several_gestures_are_written_as_one_after_the_other() {
        let turned = Gesture::Moves {
            at: None,
            turn: Some(30.0),
            was: None,
        };
        let all = [
            ("yard/crate_9", Gesture::TakesAway { was: None }),
            ("yard/crate_2", moves([2.0, 0.05, 0.3])),
            ("yard/crate_9", Gesture::Leaves),
            ("yard/crate_7", Gesture::Leaves),
            ("yard/crate_2", Gesture::Leaves),
            ("yard/crate_5", moves([1.0, 0.0, 0.0])),
            ("yard/crate_1", turned.clone()),
            ("yard/crate_5", turned),
        ];
        let all = all.map(|(key, gesture)| (key.to_owned(), gesture));
        for text in [
            TEXT,
            "",
            "# North side\nplaced = [] # none yet\n# The end.\n",
        ] {
            for count in 0..=all.len() {
                let some = &all[..count];
                let one =
                    |text: String, (key, gesture): &(String, Gesture)| done(&text, key, gesture);
                let expected = some.iter().fold(text.to_owned(), one);
                assert_eq!(written_all(text, some).unwrap(), expected, "{some:?}");
            }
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
        let away = done(&text, "yard/crate_7", &Gesture::TakesAway { was: None });
        let table = "version = 1\n\n[[placed]]\nkey = \"yard/crate_7\"\n";
        assert_eq!(away, format!("{table}gone = true\n"));
        assert_eq!(done(&away, "yard/crate_7", &gesture), expected);
        // A list without any is one as well.
        let added = Gesture::Adds {
            model: "./crate.kasset".to_owned(),
            at: [0.0, 0.8, 0.0],
            turn: None,
            settings: Choices::default(),
            variant: None,
        };
        let text = done("placed = []\nversion = 1\n", "yard/crate_k7m2", &added);
        assert_eq!(
            text,
            "version = 1\n\n[[placed]]\nkey = \"yard/crate_k7m2\"\nmodel = \"./crate.kasset\"\n\
             at = [0, 0.8, 0]\n"
        );
    }

    #[test]
    fn the_comments_of_a_text_without_a_table_stay_above_the_first() {
        let first = "[[placed]]\nkey = \"yard/a\"\ngone = true\n";
        for (text, above) in [
            ("# North side\nplaced = []\n", "# North side\n\n"),
            (
                "version = 1\n\n# North side\nplaced = [] # none yet\n# The end.\n",
                "version = 1\n\n# North side\n# none yet\n# The end.\n\n",
            ),
            ("placed = [\n  # none yet\n]\n", "# none yet\n\n"),
            ("# The yard.\n", "version = 1\n# The yard.\n\n"),
            ("version = 1\n# The yard.", "version = 1\n# The yard.\n\n"),
            (
                "version = 1\n\n# The yard.\n\n",
                "version = 1\n\n# The yard.\n\n",
            ),
        ] {
            let away = done(text, "yard/a", &Gesture::TakesAway { was: None });
            assert_eq!(away, format!("{above}{first}"), "{text}");
            // They are of the text, and not of its first table: they stay when it goes.
            assert_eq!(done(&away, "yard/a", &Gesture::Leaves), above, "{text}");
        }
    }

    #[test]
    fn of_two_tables_of_one_key_the_one_that_is_read_changes() {
        // The first one says nothing that is understood.
        let text = "\
version = 1

[[placed]]
key = \"yard/a\"
at = [1, 2]

[[placed]]
key = \"yard/a\"
turn = 5

[[placed]]
key = \"yard/b\"
turn = 6
";
        let turned = Gesture::Moves {
            at: None,
            turn: Some(15.0),
            was: None,
        };
        let after = done(text, "yard/a", &turned);
        assert_eq!(after, text.replace("turn = 5", "turn = 15"));
        // Both go: the other one would be read in its place.
        let left = done(text, "yard/a", &Gesture::Leaves);
        let expected = "version = 1\n\n[[placed]]\nkey = \"yard/b\"\nturn = 6\n";
        assert_eq!(left, expected);
        let both = text.replace("at = [1, 2]", "turn = 4");
        assert_eq!(done(&both, "yard/a", &Gesture::Leaves), expected);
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
    fn a_model_that_would_hold_itself_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let place = |name: &str| folder.root().join(name);
        let yard = place("yard.kasset");
        let refused = |model: &str, read: &[&str]| {
            let read: Vec<PathBuf> = read.iter().map(|name| place(name)).collect();
            holds_itself(&folder, (&place(model), &read), &yard)
        };
        // However deep it is there: the files are those of all that it places.
        let town = ["town.kasset", "street.kasset", "yard.kasset", "wood.png"];
        assert_eq!(
            refused("town.kasset", &town).as_deref(),
            Some("yard.kasset is in town.kasset already: it would hold itself")
        );
        // A script that was not run yet is known to hold itself all the same.
        assert_eq!(
            refused("yard.kasset", &[]).as_deref(),
            Some("yard.kasset is in yard.kasset already: it would hold itself")
        );
        assert_eq!(refused("crate.kasset", &["crate.kasset"]), None);
        assert_eq!(refused("crate.glb", &[]), None);
    }

    #[test]
    fn a_model_is_named_from_the_folder_of_the_script() {
        for (folder, file, expected) in [
            ("/p", "/p/crate.kasset", "./crate.kasset"),
            ("/p", "/p/parts/crate.kasset", "./parts/crate.kasset"),
            ("/p/yards", "/p/parts/crate.kasset", "../parts/crate.kasset"),
            ("/p/a/b", "/p/crate.glb", "../../crate.glb"),
        ] {
            let found = from_folder(Path::new(folder), Path::new(file));
            assert_eq!(found, expected);
        }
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
        let stopped = save(&stale).unwrap_err();
        assert!(stopped.path.ends_with("yard.kasset") && matches!(stopped.why, NotSaved::Changed));
        assert_eq!(text("yard.placed.toml"), None);

        save(&[places, change("yard.kasset", Some("one"))]).unwrap();
        assert_eq!(text("yard.placed.toml").as_deref(), Some("two"));
        assert_eq!(text("yard.kasset").as_deref(), Some("two"));
    }

    #[test]
    fn each_file_that_is_not_put_back_is_named() {
        let home = tempfile::tempdir().unwrap();
        let place = |name: &str| home.path().join(name);
        let changes = ["yard.placed.toml", "yard.kasset"].map(|name| Change {
            path: place(name),
            before: Some("one".to_owned()),
            after: "two".to_owned(),
        });
        let said = |mine: &[&str]| {
            for change in &changes {
                std::fs::write(&change.path, "one").unwrap();
            }
            // Somebody else writes just before the script takes its place.
            let stopped = save_while(&changes, |path| {
                if path.ends_with("yard.kasset") {
                    for name in mine {
                        std::fs::write(place(name), "mine").unwrap();
                    }
                }
            });
            let name = |path: &Path| path.file_name().unwrap().to_string_lossy().into_owned();
            stopped.unwrap_err().said(name)
        };
        let changed = "the file was changed by something else";
        assert_eq!(said(&["yard.kasset"]), changed);
        assert_eq!(
            said(&["yard.kasset", "yard.placed.toml"]),
            format!("{changed}. yard.placed.toml could not be put back")
        );
    }
}
