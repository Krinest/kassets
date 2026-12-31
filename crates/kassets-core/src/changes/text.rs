//! The changes of a model as text: TOML that a person can read. Its shape is written in
//! `docs/changes.md`.
//!
//! Which file holds it is not known here. Who keeps one may add keys of its own beside those of
//! the changes: like all that is not known here, they are kept as they are.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::path::Path;
use std::{fmt, iter, mem};

use glam::Vec3;
use toml_edit::{
    Array, ArrayOfTables, Decor, Document, DocumentMut, InlineTable, Item, Table, TableLike, Value,
};

use super::choices::is_name;
use super::{
    Appearance, Changes, Choices, Given, Giving, Layer, LayerId, Layers, Length, MOST_CHOICES,
    MOST_PLACED, Mask, PieceTried, Said, Setting, Settings, Share, Target, TextureFile, Tint,
    TriedVariant, Worn, is_zone_name,
};
use crate::Role;
use crate::content::Number;
use crate::solids::grouped;
use crate::toml_text::{self, Refused};
use crate::zones::{MOST_ZONES, Step, Steps};

/// The version written. It is raised when what is known here changes its meaning, and only then:
/// what is added is kept by who does not know it.
pub(crate) const VERSION: i64 = 1;

pub(crate) const VERSION_KEY: &str = "version";
/// The settings of the script.
const SETTINGS: &str = "settings";
/// What is tried on single pieces of an assembly: a trial has it, and nothing else.
const PLACED: &str = "placed";
/// The path of the part of a piece.
const KEY: &str = "key";
/// The variant that a piece is seen with: the name of its file, or `false` for none.
const VARIANT: &str = "variant";
/// The bytes of the name of a file, at the most.
const LONGEST_FILE: usize = 255;
const CHANGE: &str = "change";
const ON: &str = "on";
/// What makes a zone.
const STEPS: &str = "steps";
const TEXTURE: &str = "texture";
const PATTERN: &str = "pattern";
const TINT: &str = "tint";
const ROUGHNESS: &str = "roughness";
const METALLIC: &str = "metallic";
const HIDDEN: &str = "hidden";
const WITHOUT: &str = "without";
const LAYER: &str = "layer";
/// In the order they are written.
const KNOWN: [&str; 10] = [
    ON, STEPS, TEXTURE, PATTERN, TINT, ROUGHNESS, METALLIC, HIDDEN, WITHOUT, LAYER,
];

const ID: &str = "id";
const NAME: &str = "name";
const STRENGTH: &str = "strength";
const MASK: &str = "mask";
/// What a layer says, in the order it is written.
const OF_LAYER: [&str; 10] = [
    ID, NAME, STRENGTH, MASK, TEXTURE, PATTERN, TINT, ROUGHNESS, METALLIC, HIDDEN,
];
/// What a look says, in the order it is written.
const OF_LOOK: [&str; 6] = [TEXTURE, PATTERN, TINT, ROUGHNESS, METALLIC, LAYER];
/// What is written for a mask that is not known, when what was read is not there any more.
const NOT_KNOWN: &str = "not known";

const ON_MODEL: &str = "model";
const OBJECT: &str = "object";
const MATERIAL: &str = "material";
const ZONE: &str = "zone";
const REGION: &str = "region";
const REACH: &str = "reach";
const PAINT: &str = "paint";
const ERASE: &str = "erase";
const RADIUS: &str = "radius";
const AS_OPENED: &str = "as opened";
/// In place of a path from the opened folder: a whole one, that may lead anywhere on the disk.
const ELSEWHERE: &str = "elsewhere";

/// Some forty thousand changes. Once parsed, a text of this size made for harm takes about a
/// hundred times more.
pub const MOST_BYTES: usize = 8 << 20;

/// Why a text is not read, or not written. A file whose text is not read is to be left as it is.
#[derive(Debug, PartialEq, Eq)]
pub enum TextError {
    TooLarge,
    /// From a later Kassets, in which what is known here means something else.
    Newer(i64),
    /// What is wrong in it.
    NotUnderstood(String),
    /// Nothing is said of the text: the system gives no thread to read it, or that thread did not
    /// end.
    NoThread,
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => write!(
                f,
                "the changes take more than {} bytes",
                grouped(MOST_BYTES as u64)
            ),
            Self::Newer(version) => write!(f, "it is {}", later(*version)),
            Self::NotUnderstood(what) => write!(f, "the changes are not understood: {what}"),
            Self::NoThread => f.write_str("the system gives no thread to read the changes"),
        }
    }
}

impl std::error::Error for TextError {}

/// What was read.
#[derive(Clone, Debug, Default)]
pub struct Read {
    pub changes: Changes,
    /// To be given back to [`write`].
    pub unknown: Unknown,
    pub wrong: Vec<Wrong>,
}

/// Something wrong in one change, or in one setting of the script. The rest is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrong {
    pub at: At,
    pub what: &'static str,
}

/// Where something is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum At {
    /// The rank of the change in the text, from 1.
    Change(usize),
    /// A setting of the script, by its name. Unlike what is wrong in a change, it stays in the file.
    Setting(String),
    /// The settings of the script, as a whole.
    Settings,
    /// What is tried on a piece, by its rank in the text, from 1. It stays in the file too.
    Piece(usize),
    /// A look, which is of no place.
    Look,
}

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        /// The letters of a name that are said: it may be anything.
        const SHOWN: usize = 60;
        match &self.at {
            At::Change(change) => write!(f, "change {change}: ")?,
            At::Setting(name) => match name.char_indices().nth(SHOWN) {
                Some((end, _)) => write!(f, "setting {:?}…: ", &name[..end])?,
                None => write!(f, "setting {name:?}: ")?,
            },
            At::Settings => f.write_str("settings: ")?,
            At::Piece(piece) => write!(f, "piece {piece}: ")?,
            At::Look => {}
        }
        f.write_str(self.what)
    }
}

/// What a text holds that is not known here, and its comments.
#[derive(Clone, Debug, Default)]
pub struct Unknown {
    /// Without the changes.
    document: DocumentMut,
    /// The changes that hold something of it, without their layers.
    by_target: BTreeMap<Target, Table>,
    /// The layers that hold something of it, by their place.
    layers: BTreeMap<(Target, LayerId), Table>,
    /// Those whose place is not understood, in their order.
    others: Vec<Table>,
    /// What was read of the pieces of a trial, by their keys.
    placed: BTreeMap<String, Table>,
    /// Those that change nothing, in their order. With the key of the piece that is tried and that has it
    /// first: once nothing is tried on that one, they go with it, or they would be read in its place.
    other_pieces: Vec<(Option<String>, Table)>,
}

impl Read {
    /// Gives a part to another one, as [`Changes::given`], with all that is not known here: what is
    /// beside the changes of the part, and the changes of something in it. Two keys that are not
    /// known and that both parts have stay each where it is. False when nothing is on that part.
    pub(crate) fn give(&mut self, giving: &Giving) -> bool {
        let before = self.changes.clone();
        let stay = self.changes.give(giving);
        let mut is_touched = self.changes != before;

        let layers = mem::take(&mut self.unknown.layers);
        let mut moved = Vec::new();
        for (place, table) in layers {
            match giving.target(&place.0) {
                Some(to) if !stay.contains(&place) => moved.push(((to, place.1), table)),
                _ => {
                    self.unknown.layers.insert(place, table);
                }
            }
        }
        for (place, table) in moved {
            // Two layers that say the same are one: that of the part that is there.
            self.unknown.layers.entry(place).or_insert(table);
        }

        let tables = &mut self.unknown.by_target;
        let moves = tables.keys();
        let moves = moves.filter_map(|from| Some((from.clone(), giving.target(from)?)));
        for (from, to) in moves.collect::<Vec<_>>() {
            is_touched = true;
            let mut given = tables.remove(&from).unwrap_or_default();
            // What is known is said there too, for a comment not to go on another value.
            let there = tables.entry(to).or_insert_with_key(|to| {
                let mut there = Table::new();
                put_settings(&mut there, &before.get(to));
                there
            });
            join(there, &mut given);
            if given.iter().any(|(key, _)| key != ON) {
                tables.insert(from, given);
            }
        }

        for table in &mut self.unknown.others {
            is_touched |= rename(table, giving).is_some();
        }

        let pieces = &mut self.unknown.placed;
        let moves = pieces.keys();
        let moves = moves.filter_map(|from| Some((from.clone(), giving.key(from)?)));
        for (from, to) in moves.collect::<Vec<_>>() {
            is_touched = true;
            // What both hold stays each where it is.
            if !pieces.contains_key(&to)
                && let Some(table) = pieces.remove(&from)
            {
                pieces.insert(to, table);
            }
        }
        is_touched
    }

    /// Takes out what these changes say too, as [`Changes::take_out`], with what was read beside each and is
    /// not known here. The keys of whoever keeps the file, its `own`, are in both. All the rest that is not
    /// known stays here.
    pub(crate) fn take_out(&mut self, of: &Changes, own: &[&str]) -> Self {
        let changes = self.changes.take_out(of);
        let mut unknown = Unknown {
            document: self.unknown.document.clone(),
            ..Unknown::default()
        };
        let is_own = |key: &str| key == SETTINGS || own.contains(&key);
        unknown.document.retain(|key, _| is_own(key));
        unknown.document.set_trailing("");
        if let Some(settings) = unknown.document.get_mut(SETTINGS) {
            keep_only(settings, &changes.choices);
        }

        for target in changes.by_target.keys() {
            if let Some(table) = self.unknown.by_target.remove(target) {
                unknown.by_target.insert(target.clone(), table);
            }
        }
        let layers = mem::take(&mut self.unknown.layers).into_iter();
        (unknown.layers, self.unknown.layers) =
            layers.partition(|((target, _), _)| changes.by_target.contains_key(target));

        for (key, tried) in &changes.placed {
            if !self.changes.placed.contains_key(key) {
                if let Some(table) = self.unknown.placed.remove(key) {
                    unknown.placed.insert(key.clone(), table);
                }
                continue;
            }
            // A part of it goes: what is not known stays with the piece.
            let Some(mut table) = self.unknown.placed.get(key).cloned() else {
                continue;
            };
            let has_variant = tried.variant != TriedVariant::AsPlaced;
            table.retain(|name, _| {
                name == KEY || name == SETTINGS || (name == VARIANT && has_variant)
            });
            if let Some(settings) = table.get_mut(SETTINGS) {
                keep_only(settings, &tried.settings);
            }
            unknown.placed.insert(key.clone(), table);
        }
        // Those of the key of a piece that leaves as a whole would be read in its place.
        let pieces = mem::take(&mut self.unknown.other_pieces).into_iter();
        let is_out = |key: &String| {
            changes.placed.contains_key(key) && !self.changes.placed.contains_key(key)
        };
        (unknown.other_pieces, self.unknown.other_pieces) =
            pieces.partition(|(first, _)| first.as_ref().is_some_and(is_out));
        Self {
            changes,
            unknown,
            wrong: Vec::new(),
        }
    }
}

/// Takes away the settings that are not among these, those that are not understood too.
fn keep_only(settings: &mut Item, choices: &Choices) {
    let Some(settings) = settings.as_table_like_mut() else {
        return;
    };
    let names = settings.iter().map(|(name, _)| name.to_owned());
    let names: Vec<String> = names.filter(|name| choices.get(name).is_none()).collect();
    for name in names {
        settings.remove(&name);
    }
}

/// Puts in a table what it does not have of another one, with its comments. What both have, and is
/// not the same, stays in the second.
fn join(there: &mut Table, given: &mut Table) {
    let keys: Vec<String> = given.iter().map(|(key, _)| key.to_owned()).collect();
    for key in keys {
        if !there.contains_key(&key) {
            if let Some((key, item)) = given.remove_entry(&key) {
                there.insert_formatted(&key, item);
            }
        } else if said_of(there, &key) == said_of(given, &key) {
            given.remove(&key);
        }
    }
    let comments = above(given);
    if comments.contains('#') {
        let comments = comments + &above(there);
        there.decor_mut().set_prefix(comments);
        given.decor_mut().clear();
    }
}

/// What is written under a key.
fn said_of(table: &Table, key: &str) -> Option<String> {
    Some(table.get(key)?.to_string().trim().to_owned())
}

/// The lines before a table, with its comments.
fn above(table: &Table) -> String {
    let above = table.decor().prefix().and_then(|raw| raw.as_str());
    above.unwrap_or_default().to_owned()
}

/// The new names of a change whose place is not understood. None when they stay.
fn rename(change: &mut Table, giving: &Giving) -> Option<()> {
    let on = change.get_mut(ON)?.as_table_like_mut()?;
    let name = |key| on.get(key).and_then(Item::as_str);
    let (object, material) = giving.names(name(OBJECT), name(MATERIAL))?;
    for (key, name) in [(OBJECT, object), (MATERIAL, material)] {
        if let (Some(name), Some(value)) = (name, on.get_mut(key).and_then(Item::as_value_mut)) {
            let decor = value.decor().clone();
            *value = name.into();
            *value.decor_mut() = decor;
        }
    }
    Some(())
}

impl Unknown {
    /// What whoever keeps the file put under a key beside the changes.
    pub(crate) fn item(&self, key: &str) -> Option<&Item> {
        self.document.get(key)
    }

    /// The same, when it is a text.
    pub(crate) fn own(&self, key: &str) -> Option<&str> {
        self.item(key)?.as_str()
    }

    /// Takes a key away, with what it holds.
    pub(crate) fn remove(&mut self, key: &str) {
        self.document.remove(key);
    }

    /// Whether nothing else than these keys would be written with it, without a change.
    pub(crate) fn holds_only(&self, own: &[(&str, Value)]) -> bool {
        let is_own = |key: &str| key == VERSION_KEY || own.iter().any(|(it, _)| *it == key);
        let document = compose(&Changes::default(), self);
        document.iter().all(|(key, _)| is_own(key))
    }
}

/// The document of a text, and else what is wrong in it and where.
pub(crate) fn parsed(text: &str) -> Result<Document<&str>, TextError> {
    toml_text::parse(text).map_err(|refused| match refused {
        Refused::NotToml(error) => {
            let what = error.message().lines().next().unwrap_or("not TOML");
            wrong_at(text, error.span().or(Some(0..0)), what)
        }
        Refused::TooDeep => TextError::NotUnderstood(refused.to_string()),
        Refused::NotRead(_) => TextError::NoThread,
    })
}

/// What is wrong in a text, with its line when it is known.
pub(crate) fn wrong_at(text: &str, at: Option<Range<usize>>, what: &str) -> TextError {
    let before = at.and_then(|at| text.get(..at.start));
    TextError::NotUnderstood(match before {
        Some(before) => format!("line {}: {what}", before.matches('\n').count() + 1),
        None => what.to_owned(),
    })
}

/// What is said of a file of a later version, once it is named.
pub(crate) fn later(version: i64) -> String {
    format!(
        "of version {version}, later than this Kassets knows: `ka update` installs one that reads it"
    )
}

/// Refuses what is of a later version than the one that is known. Without one, it is the first.
pub(crate) fn check_version(said: Option<&Item>, known: i64) -> Result<(), TextError> {
    match said.map(Item::as_integer) {
        None => Ok(()),
        Some(Some(version)) if version > known => Err(TextError::Newer(version)),
        Some(Some(version)) if version >= 1 => Ok(()),
        Some(_) => Err(TextError::NotUnderstood("`version` is not one".to_owned())),
    }
}

/// Reads all but what is tried on single pieces of an assembly. Only a trial has that: in any other text
/// it is not known, so it is kept to the letter and changes nothing.
pub fn read(text: &str) -> Result<Read, TextError> {
    read_as(text, false)
}

/// The same for the text of a trial.
pub fn read_trial(text: &str) -> Result<Read, TextError> {
    read_as(text, true)
}

fn read_as(text: &str, is_trial: bool) -> Result<Read, TextError> {
    if text.len() > MOST_BYTES {
        return Err(TextError::TooLarge);
    }
    let mut document = parsed(text)?.into_mut();
    let not_understood = |what: &str| TextError::NotUnderstood(what.to_owned());
    check_version(document.get(VERSION_KEY), VERSION)?;
    let list = tables_of(document.remove(CHANGE));
    let list = list.ok_or_else(|| not_understood("`change` is not a list of changes"))?;
    let pieces = is_trial.then(|| document.remove(PLACED)).flatten();
    let pieces = tables_of(pieces);
    let pieces = pieces.ok_or_else(|| not_understood("`placed` is not a list of pieces"))?;
    forget_positions(document.as_table_mut());

    let mut read = Read::default();
    if let Some(item) = document.get(SETTINGS) {
        let settings = item.as_table_like();
        let settings = settings.ok_or_else(|| not_understood("`settings` is not a table"))?;
        read.changes.choices = choices(settings, &mut read.wrong);
    }
    for (index, mut table) in pieces.into_iter().enumerate() {
        forget_positions(&mut table);
        keep_comments_only(&mut table);
        match piece((index + 1, &table), &read.unknown.placed, &mut read.wrong) {
            Ok((key, tried)) => {
                // One that says nothing is not written again.
                if says_something(&table) {
                    read.changes.put_placed(&key, tried);
                    read.unknown.placed.insert(key, table);
                }
            }
            Err(what) => {
                let at = At::Piece(index + 1);
                read.wrong.push(Wrong { at, what });
                let key = table.get(KEY).and_then(Item::as_str);
                let first = key.filter(|key| read.changes.placed.contains_key(*key));
                let first = first.map(str::to_owned);
                read.unknown.other_pieces.push((first, table));
            }
        }
    }
    let mut by_target: BTreeMap<Target, Table> = BTreeMap::new();
    let mut zones = 0;
    for (index, mut table) in list.into_iter().enumerate() {
        let mut say = |what| {
            let at = At::Change(index + 1);
            read.wrong.push(Wrong { at, what });
        };
        forget_positions(&mut table);
        let target = match target(table.get(ON)) {
            Ok(target) => target,
            Err(what) => {
                say(what);
                read.unknown.others.push(table);
                continue;
            }
        };
        if matches!(target, Target::Zone { .. }) {
            // One that is not understood is kept whole: without its steps, it is lost.
            let steps = match steps(table.get(STEPS)) {
                _ if by_target.contains_key(&target) => {
                    Err("a zone before it has its name, so it is kept and changes nothing")
                }
                _ if zones == MOST_ZONES => {
                    Err("there are more than 64 zones, so it is kept and changes nothing")
                }
                steps => steps,
            };
            match steps {
                Ok(steps) => read.changes.put_zone(target.clone(), Some(steps)),
                Err(what) => {
                    say(what);
                    read.unknown.others.push(table);
                    continue;
                }
            }
            zones += 1;
        }
        for key in KNOWN {
            if let Some(Err(what)) = table.get(key).map(|item| check(key, item, &target)) {
                say(what);
                table.remove(key);
            }
        }
        if let Some(item) = table.remove(LAYER)
            && let Some(layers) = checked_layers(item, &mut say)
        {
            table.insert(LAYER, Item::ArrayOfTables(layers));
        }
        match by_target.entry(target) {
            Entry::Vacant(place) => {
                place.insert(table);
            }
            Entry::Occupied(mut first) => {
                table.remove(ON);
                for (key, item) in table {
                    if first.get().contains_key(&key) {
                        say("something an earlier change says already of the same place");
                    } else {
                        first.get_mut().insert(&key, item);
                    }
                }
            }
        }
    }
    let used: BTreeSet<LayerId> = by_target.values().flat_map(ids_in).collect();
    let mut free = (1..)
        .map_while(LayerId::new)
        .filter(|id| !used.contains(id));
    for (target, mut table) in by_target {
        read.changes.put(target.clone(), settings(&table));
        let mut layers = Layers {
            list: Vec::new(),
            without: table.get(WITHOUT).and_then(ids).unwrap_or_default(),
        };
        let mut here = BTreeSet::new();
        for mut table in layer_tables(table.remove(LAYER)) {
            // A layer copied by hand with its number is another one.
            let own = table.get(ID).and_then(id).filter(|id| !here.contains(id));
            let Some(id) = own.or_else(|| free.next()) else {
                continue;
            };
            here.insert(id);
            let (layer, holds_more) = tidy_layer(id, &mut table);
            if holds_more {
                read.unknown.layers.insert((target.clone(), id), table);
            }
            layers.list.push(layer);
        }
        read.changes.put_layers(target.clone(), layers);
        tidy_texture(&mut table);
        let commented = keep_comments_only(&mut table) || table.get(STEPS).is_some_and(has_comment);
        if commented || has_unknown(&table, &KNOWN) {
            read.unknown.by_target.insert(target, table);
        }
    }
    tidy_document(&mut document);
    read.unknown.document = document;
    Ok(read)
}

/// None when it is something else than a list of tables.
fn tables_of(item: Option<Item>) -> Option<ArrayOfTables> {
    match item {
        None => Some(ArrayOfTables::new()),
        Some(item) if item.as_array().is_some_and(|list| list.is_empty()) => {
            Some(ArrayOfTables::new())
        }
        Some(item) => item.into_array_of_tables().ok(),
    }
}

/// The key of a piece and what is tried on it. One that is not understood is kept whole: it is of no piece.
fn piece(
    (rank, table): (usize, &Table),
    before: &BTreeMap<String, Table>,
    wrong: &mut Vec<Wrong>,
) -> Result<(String, PieceTried), &'static str> {
    let key = table.get(KEY).and_then(Item::as_str);
    let key = key.filter(|key| !key.is_empty());
    let key = key.ok_or("it does not say its `key`, so it is kept and changes nothing")?;
    if before.contains_key(key) {
        return Err("a piece before it has its key, so it is kept and changes nothing");
    }
    if before.len() == MOST_PLACED {
        return Err("there are more than 1,000 pieces, so it is kept and changes nothing");
    }
    let mut tried = PieceTried::default();
    if let Some(settings) = table.get(SETTINGS) {
        let settings = settings.as_table_like();
        let settings =
            settings.ok_or("its `settings` are not a table, so it is kept and changes nothing")?;
        tried.settings = choices(settings, wrong);
    }
    match table.get(VARIANT).map(tried_variant) {
        None => {}
        Some(Some(variant)) => tried.variant = variant,
        Some(None) => wrong.push(Wrong {
            at: At::Piece(rank),
            what: "its `variant` is neither a name nor false, so it is kept and changes nothing",
        }),
    }
    Ok((key.to_owned(), tried))
}

/// None when it is not understood, as a name that no file can have.
pub(crate) fn tried_variant(item: &Item) -> Option<TriedVariant> {
    if item.as_bool() == Some(false) {
        return Some(TriedVariant::Without);
    }
    let file = item.as_str()?;
    let can_be = (1..=LONGEST_FILE).contains(&file.len()) && !file.contains(char::is_control);
    if !can_be {
        return None;
    }
    Some(TriedVariant::Named(file.to_owned()))
}

/// Puts the variant of a piece in what was read of it. As for the settings, what says the same already is
/// not touched, nor is what is not understood when nothing takes its place.
pub(crate) fn put_tried_variant(piece: &mut Table, variant: &TriedVariant) {
    let read = piece.get(VARIANT).map(tried_variant);
    let is_unread = read == Some(None);
    if read.flatten().as_ref() == Some(variant) || (is_unread && *variant == TriedVariant::AsPlaced)
    {
        return;
    }
    let value = match variant {
        TriedVariant::AsPlaced => None,
        TriedVariant::Without => Some(false.into()),
        TriedVariant::Named(file) => Some(on_one_line(file)),
    };
    put(piece, VARIANT, value);
}

/// Whether there is more in a piece than its key.
fn says_something(piece: &Table) -> bool {
    let is_empty = |item: &Item| item.as_table_like().is_some_and(|it| it.is_empty());
    let mut own = piece.iter().filter(|(name, _)| *name != KEY);
    own.any(|(name, item)| name != SETTINGS || !is_empty(item))
}

/// The keys of the changes of a text, and of what they hold, that are not known here: the line of each,
/// when it is known, and what is said of it. They are kept, and one that was typed wrong looks right.
/// None in a text that is not read.
pub(crate) fn not_known(text: &str) -> Vec<(Option<usize>, String)> {
    let Ok(document) = parsed(text) else {
        return Vec::new();
    };
    // Counted once: there may be as many keys as there are lines.
    let ends: Vec<usize> = text.match_indices('\n').map(|(at, _)| at).collect();
    let mut found = Vec::new();
    let mut say = |key: &str, item: &Item, what: &str| {
        let line = start_of(item).map(|start| ends.partition_point(|end| *end < start) + 1);
        let what = format!("{key:?} is not {what}, so it is kept and changes nothing");
        found.push((line, what));
    };
    for change in tables_in(document.get(CHANGE)) {
        let layers = tables_in(change.get(LAYER)).into_iter();
        let layers = layers.map(|layer| (layer, &OF_LAYER[..], "a setting of a layer"));
        for (table, known, what) in
            iter::once((change, &KNOWN[..], "a setting of a change")).chain(layers)
        {
            for (key, item) in table.iter().filter(|(key, _)| !known.contains(key)) {
                say(key, item, what);
            }
            let texture = table.get(TEXTURE).and_then(Item::as_table_like);
            for (key, item) in texture.into_iter().flat_map(|it| it.iter()) {
                if Role::of_key(key).is_none() {
                    say(key, item, "a picture of a texture");
                }
            }
        }
    }
    found
}

/// The tables of a list, however it is written.
fn tables_in(item: Option<&Item>) -> Vec<&dyn TableLike> {
    match item {
        Some(Item::ArrayOfTables(list)) => list.iter().map(|it| it as &dyn TableLike).collect(),
        Some(Item::Value(Value::Array(list))) => {
            let tables = list.iter().filter_map(Value::as_inline_table);
            tables.map(|it| it as &dyn TableLike).collect()
        }
        _ => Vec::new(),
    }
}

/// Where what is under a key starts. A table that only a dotted key makes has no place of its own: it is
/// where the first thing in it is.
fn start_of(item: &Item) -> Option<usize> {
    let own = item.span().map(|span| span.start);
    own.or_else(|| {
        item.as_table_like()?
            .iter()
            .find_map(|(_, it)| start_of(it))
    })
}

/// One zone as a person types it: what a change says of it, with `object` in place of `on`, as
/// `{ object = "chair", steps = [{ region = [0, 0.45, 0.1] }], tint = "#3f6a8c" }`. Else, what is wrong.
pub fn read_zone(name: &str, text: &str) -> Result<Changes, String> {
    let whole = format!("{ZONE} = {text}");
    let document = parsed(&whole).map_err(|error| error.to_string())?;
    let mut document = document.into_mut();
    let table = document.remove(ZONE).and_then(|it| it.into_table().ok());
    let mut table = table
        .filter(|_| document.is_empty())
        .ok_or("a zone is written { object = \"…\", steps = [ … ] }")?;
    let object = table.remove(OBJECT);
    let object = object.as_ref().and_then(Item::as_str);
    let object = object.ok_or("it does not say its `object`")?.to_owned();
    let zone = name.to_owned();
    if !is_zone_name(name) {
        return Err("a zone has no such name".to_owned());
    }
    table.insert(ON, Item::Value(on(&Target::Zone { object, zone })));
    let mut document = DocumentMut::new();
    let list = ArrayOfTables::from_iter([table]);
    document.insert(CHANGE, Item::ArrayOfTables(list));
    let read = read(&document.to_string()).map_err(|error| error.to_string())?;
    if let Some(wrong) = read.wrong.first() {
        return Err(wrong.what.to_owned());
    }
    let Unknown {
        by_target, layers, ..
    } = &read.unknown;
    if !by_target.is_empty() || !layers.is_empty() {
        return Err("it holds something that is not known".to_owned());
    }
    Ok(read.changes)
}

/// The layer of a table that was checked, and whether the table holds something else to keep.
fn tidy_layer(id: LayerId, table: &mut Table) -> (Layer, bool) {
    let layer = layer(id, table);
    tidy_texture(table);
    let commented = keep_comments_only(table);
    let holds_more = commented || layer.mask == Mask::NotKnown || has_unknown(table, &OF_LAYER);
    (layer, holds_more)
}

fn tidy_document(document: &mut DocumentMut) {
    keep_comments_only(document);
    let end = document.trailing().as_str().unwrap_or_default();
    if !end.contains('#') {
        document.set_trailing("");
    }
}

/// A look as a text says it: what a change says, without its place.
#[derive(Clone, Debug, Default)]
pub(crate) struct One {
    pub look: Appearance,
    pub wrong: Vec<Wrong>,
    /// Without the layers.
    document: DocumentMut,
    /// The layers that hold something that is not known here.
    layers: BTreeMap<LayerId, Table>,
}

impl One {
    /// What whoever keeps the text put under a key.
    pub fn own(&self, key: &str) -> Option<&str> {
        self.document.get(key)?.as_str()
    }
}

/// Reads one look. What is wrong in it is said and left out, as in a change.
pub(crate) fn read_one(text: &str) -> Result<One, TextError> {
    let mut document = parsed(text)?.into_mut();
    check_version(document.get(VERSION_KEY), VERSION)?;
    forget_positions(document.as_table_mut());
    let mut wrong = Vec::new();
    let mut say = |what| {
        let at = At::Look;
        wrong.push(Wrong { at, what });
    };
    for key in OF_LOOK {
        let checked = document.get(key).map(|item| check_setting(key, item));
        if let Some(Err(what)) = checked {
            say(what);
            document.remove(key);
        }
    }
    let tables = document.remove(LAYER);
    let tables = tables.and_then(|item| checked_layers(item, &mut say));
    let (mut list, mut layers) = (Vec::new(), BTreeMap::new());
    let numbers = (1..).map_while(LayerId::new);
    for (id, mut table) in numbers.zip(tables.unwrap_or_default()) {
        let (layer, holds_more) = tidy_layer(id, &mut table);
        if holds_more {
            layers.insert(id, table);
        }
        list.push(layer);
    }
    let settings = settings(&document);
    tidy_texture(&mut document);
    tidy_document(&mut document);
    Ok(One {
        look: Appearance::new(settings, list),
        wrong,
        document,
        layers,
    })
}

/// Writes one look, with the keys of whoever keeps the text before it. `like` is what was read of the
/// text it takes the place of.
pub(crate) fn write_one(
    look: &Appearance,
    like: Option<&One>,
    own: &[(&str, Value)],
) -> Result<String, TextError> {
    let mut document = like.map_or_else(DocumentMut::new, |like| like.document.clone());
    put(&mut document, VERSION_KEY, Some(VERSION.into()));
    let mut keys = vec![VERSION_KEY];
    for (key, value) in own {
        put(&mut document, key, Some(value.clone()));
        keys.push(key);
    }
    put_settings(&mut document, look.settings());
    let layers = look.layers().iter().map(|layer| {
        let read = like.and_then(|like| like.layers.get(&layer.id));
        layer_table(layer, read.cloned().unwrap_or_default())
    });
    let layers: ArrayOfTables = layers.collect();
    if !layers.is_empty() {
        document.insert(LAYER, Item::ArrayOfTables(layers));
    }
    keys.extend(OF_LOOK);
    first(&mut document, &keys);
    in_limits(&document)
}

/// The same changes always give the same text. `unknown` is what was read with them, if they were.
pub fn write(changes: &Changes, unknown: &Unknown) -> Result<String, TextError> {
    in_limits(&compose(changes, unknown))
}

/// A number made from the changes alone: neither from how they were written, nor from what is not
/// known beside them.
pub(crate) fn number_of(changes: &Changes) -> String {
    let mut number = Number::default();
    // Their order is no change, and neither is what only a trial has.
    let mut changes = changes.without_placed();
    changes.choices = changes.choices.sorted();
    let text = compose(&changes, &Unknown::default()).to_string();
    number.add(text.as_bytes());
    number.digits()
}

/// The same as [`write`], with the keys of whoever keeps the file, each on one line and before all
/// but the version.
pub(crate) fn write_whole(
    changes: &Changes,
    unknown: &Unknown,
    own: &[(&str, Value)],
) -> Result<String, TextError> {
    let mut document = compose(changes, unknown);
    let mut keys = vec![VERSION_KEY];
    for (key, value) in own {
        put(&mut document, key, Some(value.clone()));
        keys.push(key);
    }
    first(&mut document, &keys);
    in_limits(&document)
}

/// A text with the ends of lines of the file it takes the place of.
pub(crate) fn with_ends_of(before: Option<&[u8]>, text: &str) -> String {
    // Those of the comments that were read are the only ones that are not `\n`.
    let text = text.replace("\r\n", "\n");
    if before.is_some_and(|before| before.windows(2).any(|it| it == b"\r\n")) {
        text.replace('\n', "\r\n")
    } else {
        text
    }
}

/// A text that was read, with other values under keys that are beside the changes. No other byte
/// changes. A key that is not there goes on the line before the first of them, which is.
pub(crate) fn with_values(text: &str, own: &[(&str, Value)]) -> Result<String, TextError> {
    let document = toml_text::parse(text).map_err(|_| TextError::NoThread)?;
    let place = |key: &str| document.get(key)?.as_value()?.span();
    let not_found = || {
        let first = own.first().map_or("", |it| it.0);
        TextError::NotUnderstood(format!("`{first}` has no place in it"))
    };
    let first = own.first().and_then(|it| place(it.0));
    let start = first.ok_or_else(not_found)?.start;
    let line = text[..start].rfind('\n').map_or(0, |end| end + 1);
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for &(key, ref value) in own {
        let value = value.to_string();
        let value = value.trim();
        edits.push(match place(key) {
            Some(place) => (place, value.to_owned()),
            None => (line..line, format!("{key} = {value}{end}")),
        });
    }
    edits.sort_by_key(|(place, _)| place.start);
    let mut new = text.to_owned();
    for (place, value) in edits.into_iter().rev() {
        new.replace_range(place, &value);
    }
    Ok(new)
}

/// Left to itself, the library writes a text that holds a line break on several lines.
pub(crate) fn on_one_line(text: &str) -> Value {
    // What JSON escapes is escaped in the same way here. It leaves one character that TOML refuses.
    let escaped = serde_json::Value::from(text).to_string();
    let escaped = escaped.replace('\u{7f}', "\\u007f");
    escaped.parse().unwrap_or_else(|_| text.into())
}

fn in_limits(document: &DocumentMut) -> Result<String, TextError> {
    let text = document.to_string();
    if text.len() > MOST_BYTES {
        // It would not be read back.
        return Err(TextError::TooLarge);
    }
    Ok(text)
}

fn compose(changes: &Changes, unknown: &Unknown) -> DocumentMut {
    let mut tables: BTreeMap<&Target, Table> = BTreeMap::new();
    for (target, table) in &unknown.by_target {
        // A zone that was taken away leaves nothing: it would not be understood without its steps.
        if !matches!(target, Target::Zone { .. }) || changes.zone(target).is_some() {
            tables.insert(target, table.clone());
        }
    }
    for (target, _) in changes.iter() {
        tables.entry(target).or_default();
    }
    // The zones come last, those of an object in their order: the later ones are over the others.
    let zones = changes.zones().map(|(zone, _)| zone);
    let zones: Vec<(&Target, Table)> = zones
        .filter_map(|zone| Some((zone, tables.remove(zone)?)))
        .collect();
    let mut list = ArrayOfTables::new();
    for (target, mut table) in tables.into_iter().chain(zones) {
        let settings = changes.get(target);
        put(&mut table, ON, Some(on(target)));
        if let Some(own) = changes.zone(target) {
            let read = table.get(STEPS).filter(|item| has_comment(item));
            if read.is_none_or(|read| steps(Some(read)).as_ref() != Ok(own)) {
                table.insert(STEPS, Item::Value(steps_value(own)));
            }
        }
        put_settings(&mut table, &settings);
        let layers = changes.layers(target);
        let without = layers.without.iter().map(|id| number(*id));
        let without = (!layers.without.is_empty()).then(|| without.collect::<Array>().into());
        put(&mut table, WITHOUT, without);
        let own = layers.list.iter().map(|layer| {
            let read = unknown.layers.get(&(target.clone(), layer.id));
            layer_table(layer, read.cloned().unwrap_or_default())
        });
        let own: ArrayOfTables = own.collect();
        if !own.is_empty() {
            table.insert(LAYER, Item::ArrayOfTables(own));
        }
        first(&mut table, &KNOWN);
        // A comment goes away with what it is about.
        if table.iter().any(|(key, _)| key != ON) {
            list.push(table);
        }
    }
    for table in &unknown.others {
        list.push(table.clone());
    }

    let mut document = unknown.document.clone();
    put(&mut document, VERSION_KEY, Some(VERSION.into()));
    first(&mut document, &[VERSION_KEY]);
    put_choices(&mut document, &changes.choices);
    let pieces = pieces_of(changes, unknown);
    if !pieces.is_empty() {
        document.insert(PLACED, Item::ArrayOfTables(pieces));
    }
    if !list.is_empty() {
        document.insert(CHANGE, Item::ArrayOfTables(list));
    }
    document
}

/// What is tried on single pieces, by their keys, on what was read of it.
fn pieces_of(changes: &Changes, unknown: &Unknown) -> ArrayOfTables {
    let mut tables = unknown.placed.clone();
    for key in changes.placed.keys() {
        tables.entry(key.clone()).or_default();
    }
    let none = PieceTried::default();
    let mut list = ArrayOfTables::new();
    for (key, mut table) in tables {
        put(&mut table, KEY, Some(on_one_line(&key)));
        if !table.contains_key(SETTINGS) {
            // On the line of its name: a piece has few of them.
            table.insert(SETTINGS, Item::Value(InlineTable::new().into()));
        }
        let tried = changes.placed.get(&key).unwrap_or(&none);
        put_choices(&mut table, &tried.settings);
        put_tried_variant(&mut table, &tried.variant);
        first(&mut table, &[KEY, VARIANT]);
        // A comment goes away with what it is about.
        if table.iter().any(|(name, _)| name != KEY) {
            list.push(table);
        }
    }
    for (first, table) in &unknown.other_pieces {
        let is_tried = |key: &String| changes.placed.contains_key(key);
        if first.as_ref().is_none_or(is_tried) {
            list.push(table.clone());
        }
    }
    list
}

/// What is read of the settings of the script, by name: a value, or what is wrong. All of them are in
/// the first ones, unless a file was made for harm.
fn said_in(settings: &dyn TableLike) -> impl Iterator<Item = (&str, Result<Given, &'static str>)> {
    let first = settings.iter().take(MOST_CHOICES);
    first.map(|(name, item)| (name, choice(name, item)))
}

fn choice(name: &str, item: &Item) -> Result<Given, &'static str> {
    if !is_name(name) {
        return Err("no setting has such a name, so it is kept and changes nothing");
    }
    let whole = || item.as_integer().map(|whole| whole as f64);
    let number = item.as_float().or_else(whole).map(Given::Number);
    let switch = || item.as_bool().map(Given::Switch);
    let word = || item.as_str().map(|word| Given::Word(word.to_owned()));
    let value = number.or_else(switch).or_else(word);
    let value = value.filter(Given::can_be_kept);
    value.ok_or("it is no number, no word, nor true or false, so it is kept and changes nothing")
}

pub(crate) fn choices(settings: &dyn TableLike, wrong: &mut Vec<Wrong>) -> Choices {
    let mut choices = Choices::default();
    for (name, value) in said_in(settings) {
        match value {
            Ok(value) => choices.put(name, Some(value), &[]),
            Err(what) => wrong.push(Wrong {
                at: At::Setting(name.to_owned()),
                what,
            }),
        }
    }
    if settings.len() > MOST_CHOICES {
        wrong.push(Wrong {
            at: At::Settings,
            what: "there are more than 1,000, so the others are kept and change nothing",
        });
    }
    choices
}

/// Puts the settings of the script in what was read of them. What says the same already is not
/// touched, nor is what is not understood.
pub(crate) fn put_choices(document: &mut Table, choices: &Choices) {
    if !document.contains_key(SETTINGS) {
        if choices.is_empty() {
            return;
        }
        document.insert(SETTINGS, Item::Table(Table::new()));
    }
    let Some(settings) = document.get_mut(SETTINGS) else {
        return;
    };
    let Some(all) = settings.as_table_like_mut() else {
        return;
    };
    let read = said_in(all).filter_map(|(name, value)| Some((name.to_owned(), value.ok()?)));
    let read: HashMap<String, Given> = read.collect();
    // A new one goes just after the one it follows, wherever that one is.
    let ranks = all.iter().zip(1..);
    let mut ranks: HashMap<String, (usize, usize)> = ranks
        .map(|((name, _), at)| (name.to_owned(), (at, 0)))
        .collect();
    let mut last = (0, 0);
    let mut has_new = false;
    for (name, value) in choices.iter() {
        if read.get(name) != Some(value) {
            put_value(all, name, given(value));
        }
        last = match ranks.get(name) {
            Some(rank) => *rank,
            None => {
                has_new = true;
                ranks.insert(name.to_owned(), (last.0, last.1 + 1));
                (last.0, last.1 + 1)
            }
        };
    }

    let stays = |name: &str| !read.contains_key(name) || choices.get(name).is_some();
    let rank = |name: &str| ranks.get(name).copied().unwrap_or((usize::MAX, 0));
    let is_empty = match settings {
        Item::Table(table) => {
            table.retain(|name, _| stays(name));
            if has_new {
                table.set_implicit(false);
                table.sort_values_by(|a, _, b, _| rank(a.get()).cmp(&rank(b.get())));
            }
            table.is_empty()
        }
        Item::Value(Value::InlineTable(table)) => {
            table.retain(|name, _| stays(name));
            if has_new {
                table.sort_values_by(|a, _, b, _| rank(a.get()).cmp(&rank(b.get())));
            }
            table.is_empty()
        }
        _ => false,
    };
    if is_empty {
        document.remove(SETTINGS);
    }
}

pub(crate) fn given(value: &Given) -> Value {
    /// Every whole number is exact up to there.
    const LARGEST: f64 = (1_u64 << 53) as f64;
    match value {
        Given::Number(number) if number.fract() == 0.0 && number.abs() <= LARGEST => {
            (*number as i64).into()
        }
        Given::Number(number) => (*number).into(),
        Given::Switch(value) => (*value).into(),
        Given::Word(word) => on_one_line(word),
    }
}

/// What a place and a layer say the same way.
fn put_settings(table: &mut Table, settings: &Settings) {
    // What is not known of a texture is kept as long as it is the one that is worn.
    let is_same = |item: &Item| {
        holds_more(item) && worn(item).is_ok_and(|(texture, _)| texture == settings.texture)
    };
    if !table.get(TEXTURE).is_some_and(is_same) {
        let texture = settings.texture.clone();
        put(table, TEXTURE, texture.map(|it| said(it, files)));
    }
    put(
        table,
        PATTERN,
        settings.pattern.map(|it| said(it, |it| it.exact().into())),
    );
    put(table, TINT, settings.tint.map(|it| said(it, tint)));
    put(
        table,
        ROUGHNESS,
        settings.roughness.map(|it| said(it, share)),
    );
    put(table, METALLIC, settings.metallic.map(|it| said(it, share)));
    put(table, HIDDEN, settings.hidden.then(|| true.into()));
}

/// A layer, on what was read of it.
fn layer_table(layer: &Layer, mut table: Table) -> Table {
    put(&mut table, ID, Some(number(layer.id)));
    put(&mut table, NAME, Some(Value::from(&*layer.name)));
    put(&mut table, STRENGTH, Some(share(layer.strength)));
    let was = table.get(MASK).map(mask);
    if layer.mask != Mask::NotKnown || was != Some(Mask::NotKnown) {
        put(&mut table, MASK, Some(mask_word(layer.mask).into()));
    }
    put_settings(&mut table, &layer.settings);
    first(&mut table, &OF_LAYER);
    table
}

fn number(id: LayerId) -> Value {
    // One that a text cannot hold is not made.
    i64::try_from(id.get()).unwrap_or(i64::MAX).into()
}

/// So that tables are written in the order they are in here, and not where they were read.
fn forget_positions(table: &mut Table) {
    table.set_position(None);
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(table) => forget_positions(table),
            Item::ArrayOfTables(list) => list.iter_mut().for_each(forget_positions),
            Item::None | Item::Value(_) => {}
        }
    }
}

/// A place with something not known in it is not taken for a wider one: a change made for a piece
/// of an object would be put on the whole of it.
fn target(on: Option<&Item>) -> Result<Target, &'static str> {
    const WRONG: &str = "its place is not understood, so it is kept and changes nothing";
    let on = on.ok_or("it does not say what it is on, so it is kept and changes nothing")?;
    if on.as_str() == Some(ON_MODEL) {
        return Ok(Target::Model);
    }
    let on = on.as_table_like().ok_or(WRONG)?;
    let (mut object, mut material, mut zone) = (None, None, None);
    for (key, item) in on.iter() {
        let name = item.as_str().ok_or(WRONG)?.to_owned();
        match key {
            OBJECT => object = Some(name),
            MATERIAL => material = Some(name),
            ZONE => zone = Some(name),
            _ => return Err(WRONG),
        }
    }
    if let Some(zone) = zone {
        return match (object, material) {
            (Some(object), None) if is_zone_name(&zone) => Ok(Target::Zone { object, zone }),
            _ => Err(WRONG),
        };
    }
    Target::of_names(object, material).ok_or(WRONG)
}

fn on(target: &Target) -> Value {
    if *target == Target::Model {
        return ON_MODEL.into();
    }
    if let Target::Zone { object, zone } = target {
        let names = [(OBJECT, object.as_str()), (ZONE, zone.as_str())];
        return names.into_iter().collect::<InlineTable>().into();
    }
    let (object, material) = target.names();
    let names = [(OBJECT, object), (MATERIAL, material)];
    let names = names
        .into_iter()
        .filter_map(|(key, name)| Some((key, name?)));
    names.collect::<InlineTable>().into()
}

/// What is wrong in the value of a known key.
fn check(key: &str, item: &Item, target: &Target) -> Result<(), &'static str> {
    match key {
        HIDDEN => match item.as_bool() {
            None => Err("`hidden` is neither true nor false"),
            Some(true) if *target == Target::Model => Err("the whole model is not hidden"),
            Some(_) => Ok(()),
        },
        STEPS if !matches!(target, Target::Zone { .. }) => Err("`steps` are those of a zone"),
        WITHOUT if ids(item).is_none() => Err("`without` does not give the `id` of layers"),
        _ => check_setting(key, item),
    }
}

/// The same for what a layer has too.
fn check_setting(key: &str, item: &Item) -> Result<(), &'static str> {
    match key {
        TEXTURE => worn(item).map(|_| ()),
        PATTERN if setting(key, item).is_none() => Err("`pattern` is not from 0.001 to 1000"),
        TINT if setting(key, item).is_none() => Err("`tint` is not a colour like \"#8a5a3c\""),
        ROUGHNESS if setting(key, item).is_none() => Err("`roughness` is not from 0 to 1"),
        METALLIC if setting(key, item).is_none() => Err("`metallic` is not from 0 to 1"),
        _ => Ok(()),
    }
}

/// What makes a zone. One step that is not understood, or that says more than what is known, and
/// none is: the zone would be another one.
fn steps(item: Option<&Item>) -> Result<Steps, &'static str> {
    const WRONG: &str =
        "the `steps` of a zone are not understood, so it is kept and changes nothing";
    let item = item.ok_or("a zone does not say its `steps`, so it is kept and changes nothing")?;
    let steps = item.as_array().ok_or(WRONG)?.iter().map(step);
    Steps::new(steps.collect::<Option<_>>().ok_or(WRONG)?)
}

fn step(value: &Value) -> Option<Step> {
    let table = value.as_inline_table()?;
    let number = |value: &Value| {
        let whole = || value.as_integer().map(|whole| whole as f64);
        Some(value.as_float().or_else(whole)? as f32)
    };
    let place = |value: &Value| {
        let numbers = value.as_array()?.iter().map(number);
        let numbers: Vec<f32> = numbers.collect::<Option<_>>()?;
        Some(Vec3::from_array(numbers.try_into().ok()?))
    };
    let places = |value: &Value| {
        let places = value.as_array()?.iter().map(place);
        places.collect::<Option<Vec<Vec3>>>()
    };
    let radius = || table.get(RADIUS).and_then(number);
    let (step, known) = if let Some(at) = table.get(REGION) {
        let reach = table.get(REACH);
        let said = reach.map(number);
        let step = Step::Region {
            at: place(at)?,
            reach: match said {
                Some(reach) => Some(reach?),
                None => None,
            },
        };
        (step, 1 + usize::from(reach.is_some()))
    } else if let Some(stroke) = table.get(PAINT) {
        let (places, radius) = (places(stroke)?, radius()?);
        (Step::Paint { places, radius }, 2)
    } else {
        let (places, radius) = (places(table.get(ERASE)?)?, radius()?);
        (Step::Erase { places, radius }, 2)
    };
    (table.len() == known).then_some(step)
}

/// Each step on its line: one that is added is one line of a Git diff.
fn steps_value(steps: &Steps) -> Value {
    // As short as it can be, and the same once it is read.
    let number = |value: f32| -> Value {
        let short = value.to_string().parse::<f64>();
        (short.unwrap_or(f64::from(value)) + 0.0).into()
    };
    let place = |at: &Vec3| at.to_array().into_iter().map(number).collect::<Array>();
    let stroke = |key, places: &[Vec3], radius| {
        let places: Value = places.iter().map(place).collect::<Array>().into();
        [(key, places), (RADIUS, number(radius))]
            .into_iter()
            .collect::<InlineTable>()
    };
    let mut lines = Array::new();
    for step in steps.list() {
        let step = match step {
            Step::Region { at, reach } => {
                let reach = reach.map(|reach| (REACH, number(reach)));
                let at: Value = place(at).into();
                [(REGION, at)]
                    .into_iter()
                    .chain(reach)
                    .collect::<InlineTable>()
            }
            Step::Paint { places, radius } => stroke(PAINT, places, *radius),
            Step::Erase { places, radius } => stroke(ERASE, places, *radius),
        };
        lines.push_formatted(Value::from(step).decorated("\n    ", ""));
    }
    lines.set_trailing("\n");
    lines.set_trailing_comma(true);
    lines.into()
}

/// Of steps, which hold no text: nothing else in them has that sign.
fn has_comment(steps: &Item) -> bool {
    steps.to_string().contains('#')
}

/// The layers of one change, without what is wrong in them. None when there is none.
fn checked_layers(item: Item, say: &mut impl FnMut(&'static str)) -> Option<ArrayOfTables> {
    if item.as_array().is_some_and(Array::is_empty) {
        return None;
    }
    let Ok(mut layers) = item.into_array_of_tables() else {
        say("`layer` is not a list of layers");
        return None;
    };
    for table in layers.iter_mut() {
        for key in OF_LAYER {
            if let Some(Err(what)) = table.get(key).map(|item| check_layer(key, item)) {
                say(what);
                table.remove(key);
            }
        }
        if table.get(MASK).map(mask) == Some(Mask::NotKnown) {
            say("the mask of a layer is not known, so the layer is kept and changes nothing");
        }
    }
    Some(layers)
}

/// What is wrong in the value of a known key of a layer.
fn check_layer(key: &str, item: &Item) -> Result<(), &'static str> {
    match key {
        ID if id(item).is_none() => Err("the `id` of a layer is not a whole number from 1"),
        NAME if item.as_str().is_none() => Err("the `name` of a layer is not a text"),
        STRENGTH if share_of(item).is_none() => Err("`strength` is not from 0 to 1"),
        ID | NAME | STRENGTH | MASK => Ok(()),
        _ if item.as_str() == Some(AS_OPENED) => {
            Err("a layer leaves out what it does not change: it has nothing \"as opened\"")
        }
        HIDDEN if item.as_bool().is_none() => Err("`hidden` is neither true nor false"),
        HIDDEN => Ok(()),
        _ => check_setting(key, item),
    }
}

/// Of a layer that was checked.
fn layer(id: LayerId, table: &Table) -> Layer {
    let strength = table.get(STRENGTH).and_then(share_of);
    Layer {
        id,
        name: table.get(NAME).and_then(Item::as_str).unwrap_or("").into(),
        strength: strength.unwrap_or(Share(1000)),
        mask: table.get(MASK).map_or(Mask::Everywhere, mask),
        settings: settings(table),
    }
}

fn layer_tables(item: Option<Item>) -> ArrayOfTables {
    let layers = item.and_then(|item| item.into_array_of_tables().ok());
    layers.unwrap_or_default()
}

fn id(item: &Item) -> Option<LayerId> {
    LayerId::new(u64::try_from(item.as_integer()?).ok()?)
}

fn ids(item: &Item) -> Option<BTreeSet<LayerId>> {
    let ids = item.as_array()?.iter();
    let ids = ids.map(|value| LayerId::new(u64::try_from(value.as_integer()?).ok()?));
    ids.collect()
}

/// The numbers of layers that a change that was checked gives.
fn ids_in(table: &Table) -> BTreeSet<LayerId> {
    let mut all = table.get(WITHOUT).and_then(ids).unwrap_or_default();
    let layers = table.get(LAYER).and_then(Item::as_array_of_tables);
    let layers = layers.into_iter().flat_map(ArrayOfTables::iter);
    all.extend(layers.filter_map(|layer| id(layer.get(ID)?)));
    all
}

/// One given another way, with a number for instance, is not known here.
fn mask(item: &Item) -> Mask {
    let known = Mask::ALL.into_iter();
    let mut known = known.filter(|mask| item.as_str() == Some(mask_word(*mask)));
    known.next().unwrap_or(Mask::NotKnown)
}

fn mask_word(mask: Mask) -> &'static str {
    match mask {
        Mask::Everywhere => "everywhere",
        Mask::Edges => "edges",
        Mask::Hollows => "hollows",
        Mask::FromAbove => "from above",
        Mask::Patches => "patches",
        Mask::NotKnown => NOT_KNOWN,
    }
}

fn decimal(item: &Item) -> Option<f32> {
    let whole = || item.as_integer().map(|whole| whole as f64);
    Some(item.as_float().or_else(whole)? as f32)
}

fn share_of(item: &Item) -> Option<Share> {
    Share::new(decimal(item)?)
}

/// None when the value is wrong.
fn setting(key: &str, item: &Item) -> Option<Setting> {
    fn read<T>(item: &Item, to: impl Fn(&Item) -> Option<T>) -> Option<Said<T>> {
        if item.as_str() == Some(AS_OPENED) {
            return Some(Said::AsOpened);
        }
        to(item).map(Said::To)
    }
    Some(match key {
        TEXTURE => Setting::Texture(worn(item).ok()?.0?),
        PATTERN => Setting::Pattern(read(item, |item| Length::new(decimal(item)?))?),
        TINT => Setting::Tint(read(item, |item| Tint::parse(item.as_str()?))?),
        ROUGHNESS => Setting::Roughness(read(item, share_of)?),
        METALLIC => Setting::Metallic(read(item, share_of)?),
        _ => return None,
    })
}

/// What is said of the texture, and whether there is something in it that is not known: what a
/// picture is for, or how its place is given. That is left out, and the rest is worn.
fn worn(item: &Item) -> Result<(Option<Said<Worn>>, bool), &'static str> {
    const WRONG: &str = "`texture` does not give pictures for what they are for";
    if item.as_str() == Some(AS_OPENED) {
        return Ok((Some(Said::AsOpened), false));
    }
    let mut files = BTreeMap::new();
    let mut has_more = false;
    for (key, item) in item.as_table_like().ok_or(WRONG)?.iter() {
        let Some(role) = Role::of_key(key) else {
            has_more = true;
            continue;
        };
        if let Some(path) = item.as_str() {
            let file = TextureFile::inside(Path::new(path));
            let file = file.ok_or("`texture` holds a path that is not one of a picture inside")?;
            files.insert(role, file);
            continue;
        }
        let place = item.as_table_like().ok_or(WRONG)?;
        has_more |= place.iter().any(|(key, _)| key != ELSEWHERE);
        if let Some(path) = place.get(ELSEWHERE) {
            let file = path.as_str().map(Path::new);
            let file = file.and_then(TextureFile::elsewhere);
            let file = file.ok_or("`elsewhere` is not the whole path of a picture")?;
            files.insert(role, file);
        } else if place.is_empty() {
            return Err(WRONG);
        }
    }
    let texture = Worn::new(files);
    if texture.is_none() && !has_more {
        return Err(WRONG);
    }
    Ok((texture.map(Said::To), has_more))
}

fn files(texture: Worn) -> Value {
    let files = texture.files().iter().map(|(role, file)| {
        let path: Value = file.path().into();
        let place: Value = if file.is_elsewhere() {
            [(ELSEWHERE, path)]
                .into_iter()
                .collect::<InlineTable>()
                .into()
        } else {
            path
        };
        (role.key(), place)
    });
    files.collect::<InlineTable>().into()
}

/// Whether a texture was left as it was read, for what it holds that Kassets does not write.
fn holds_more(item: &Item) -> bool {
    item.is_table() || worn(item).is_ok_and(|(_, has_more)| has_more)
}

/// A texture written as a table of its own goes back to the form Kassets writes, unless there is
/// something in it to keep.
fn tidy_texture(table: &mut Table) {
    let Some(item) = table.get_mut(TEXTURE) else {
        return;
    };
    let Some(own) = item.as_table_mut() else {
        return;
    };
    let commented = keep_comments_only(own);
    if let Ok((Some(texture), false)) = worn(item)
        && !commented
    {
        table.insert(TEXTURE, Item::Value(said(texture, files)));
    }
}

/// Of a change that was checked.
fn settings(table: &Table) -> Settings {
    let hidden = table.get(HIDDEN).and_then(Item::as_bool) == Some(true);
    let mut settings = Settings {
        hidden,
        ..Settings::default()
    };
    for (key, item) in table {
        if let Some(setting) = setting(key, item) {
            settings = settings.with(setting);
        }
    }
    settings
}

fn said<T>(said: Said<T>, to: impl Fn(T) -> Value) -> Value {
    match said {
        Said::AsOpened => AS_OPENED.into(),
        Said::To(value) => to(value),
    }
}

fn tint(tint: Tint) -> Value {
    tint.to_string().into()
}

fn share(share: Share) -> Value {
    share.exact().into()
}

pub(crate) fn put(table: &mut Table, key: &str, value: Option<Value>) {
    match value {
        Some(value) => put_value(table, key, value),
        None => drop(table.remove(key)),
    }
}

/// The comments around a value stay when it is replaced.
fn put_value(table: &mut dyn TableLike, key: &str, mut value: Value) {
    if let Some(old) = table.get_mut(key).and_then(Item::as_value_mut) {
        *value.decor_mut() = old.decor().clone();
        *old = value;
    } else {
        table.insert(key, Item::Value(value));
    }
}

/// Puts these keys before the others, which stay in their order.
fn first(table: &mut Table, keys: &[&str]) {
    let rank = |key: &str| keys.iter().position(|it| *it == key).unwrap_or(keys.len());
    table.sort_values_by(|a, _, b, _| rank(a.get()).cmp(&rank(b.get())));
}

fn has_unknown(table: &Table, known: &[&str]) -> bool {
    let is_unknown = |key: &str| !known.contains(&key);
    let mut items = table.iter();
    items.any(|(key, item)| is_unknown(key) || (key == TEXTURE && holds_more(item)))
}

/// Spaces and empty lines go back to those Kassets writes, so that they do not make two texts of
/// the same changes. Says whether there is a comment.
fn keep_comments_only(table: &mut Table) -> bool {
    fn keep(decor: &mut Decor) -> bool {
        let sides = [decor.prefix(), decor.suffix()];
        let mut texts = sides.iter().flatten().filter_map(|raw| raw.as_str());
        let commented = texts.any(|text| text.contains('#'));
        if !commented {
            decor.clear();
        }
        commented
    }
    let mut commented = keep(table.decor_mut());
    for (mut key, item) in table.iter_mut() {
        if let Some(value) = item.as_value_mut() {
            commented |= keep(key.leaf_decor_mut());
            commented |= keep(value.decor_mut());
        }
    }
    commented
}
