//! The changes of a model as text: TOML that a person can read. Its shape is written in
//! `docs/changes.md`.
//!
//! Which file holds it is not known here. Who keeps one may add keys of its own beside those of
//! the changes: like all that is not known here, they are kept as they are.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::{fmt, thread};

use toml_edit::{Array, ArrayOfTables, Decor, DocumentMut, InlineTable, Item, Table, Value};

use super::{
    Changes, Layer, LayerId, Layers, Length, Mask, Said, Setting, Settings, Share, Target,
    TextureFile, Tint, Worn,
};
use crate::Role;

/// The version written. It is raised when what is known here changes its meaning, and only then:
/// what is added is kept by who does not know it.
const VERSION: i64 = 1;

const VERSION_KEY: &str = "version";
const CHANGE: &str = "change";
const ON: &str = "on";
const TEXTURE: &str = "texture";
const PATTERN: &str = "pattern";
const TINT: &str = "tint";
const ROUGHNESS: &str = "roughness";
const METALLIC: &str = "metallic";
const HIDDEN: &str = "hidden";
const WITHOUT: &str = "without";
const LAYER: &str = "layer";
/// In the order they are written.
const KNOWN: [&str; 9] = [
    ON, TEXTURE, PATTERN, TINT, ROUGHNESS, METALLIC, HIDDEN, WITHOUT, LAYER,
];

const ID: &str = "id";
const NAME: &str = "name";
const STRENGTH: &str = "strength";
const MASK: &str = "mask";
/// What a layer says, in the order it is written.
const OF_LAYER: [&str; 10] = [
    ID, NAME, STRENGTH, MASK, TEXTURE, PATTERN, TINT, ROUGHNESS, METALLIC, HIDDEN,
];
/// What is written for a mask that is not known, when what was read is not there any more.
const NOT_KNOWN: &str = "not known";

const ON_MODEL: &str = "model";
const OBJECT: &str = "object";
const MATERIAL: &str = "material";
const AS_OPENED: &str = "as opened";
/// In place of a path from the opened folder: a whole one, that may lead anywhere on the disk.
const ELSEWHERE: &str = "elsewhere";

/// Some forty thousand changes. Once parsed, a text of this size made for harm takes about a
/// hundred times more.
pub const MOST_BYTES: usize = 8 << 20;

/// Values inside each other: far more than any file has, and few enough to go through.
const DEEPEST: usize = 200;

/// Room for the deepest text the parser lets through, some six thousand values.
const STACK: usize = 64 << 20;

/// Why a text is not read, or not written. A file whose text is not read is to be left as it is.
#[derive(Debug, PartialEq, Eq)]
pub enum TextError {
    TooLarge,
    /// From a later Kassets, in which what is known here means something else.
    Newer(i64),
    /// What is wrong in it.
    NotUnderstood(String),
    /// Nothing is said of the text: the system gives no thread to read it.
    NoThread,
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => write!(f, "the changes take more than {MOST_BYTES} bytes"),
            Self::Newer(version) => write!(
                f,
                "these changes are of version {version}, and this Kassets knows {VERSION}"
            ),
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

/// Something wrong in one change. The rest of it is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrong {
    /// The rank of the change in the text, from 1.
    pub change: usize,
    pub what: &'static str,
}

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "change {}: {}", self.change, self.what)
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
}

impl Unknown {
    /// The text under a key that whoever keeps the file put beside the changes.
    pub(crate) fn own(&self, key: &str) -> Option<&str> {
        self.document.get(key)?.as_str()
    }
}

pub fn read(text: &str) -> Result<Read, TextError> {
    if text.len() > MOST_BYTES {
        return Err(TextError::TooLarge);
    }
    let mut document = parse(text)?;
    let not_understood = |what: &str| TextError::NotUnderstood(what.to_owned());
    match document.get(VERSION_KEY).map(Item::as_integer) {
        None | Some(Some(VERSION)) => {}
        Some(Some(version)) if version > VERSION => return Err(TextError::Newer(version)),
        Some(_) => return Err(not_understood("`version` is not one")),
    }
    let list = match document.remove(CHANGE) {
        None => ArrayOfTables::new(),
        Some(item) if item.as_array().is_some_and(|list| list.is_empty()) => ArrayOfTables::new(),
        Some(item) => item
            .into_array_of_tables()
            .map_err(|_| not_understood("`change` is not a list of changes"))?,
    };
    forget_positions(document.as_table_mut());

    let mut read = Read::default();
    let mut by_target: BTreeMap<Target, Table> = BTreeMap::new();
    for (index, mut table) in list.into_iter().enumerate() {
        let mut say = |what| {
            let change = index + 1;
            read.wrong.push(Wrong { change, what });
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
            let layer = layer(id, &table);
            tidy_texture(&mut table);
            let commented = keep_comments_only(&mut table);
            if commented || layer.mask == Mask::NotKnown || has_unknown(&table, &OF_LAYER) {
                read.unknown.layers.insert((target.clone(), id), table);
            }
            layers.list.push(layer);
        }
        read.changes.put_layers(target.clone(), layers);
        tidy_texture(&mut table);
        let commented = keep_comments_only(&mut table);
        if commented || has_unknown(&table, &KNOWN) {
            read.unknown.by_target.insert(target, table);
        }
    }
    keep_comments_only(&mut document);
    let end = document.trailing().as_str().unwrap_or_default();
    if !end.contains('#') {
        document.set_trailing("");
    }
    read.unknown.document = document;
    Ok(read)
}

/// The same changes always give the same text. `unknown` is what was read with them, if they were.
pub fn write(changes: &Changes, unknown: &Unknown) -> Result<String, TextError> {
    in_limits(&compose(changes, unknown))
}

/// The same, with keys and texts of whoever keeps the file, each on one line and before all but the
/// version. None when they would be alone: there is no change, nor anything that is not known.
pub(crate) fn write_with(
    changes: &Changes,
    unknown: &Unknown,
    own: [(&str, &str); 2],
) -> Result<Option<String>, TextError> {
    let mut document = compose(changes, unknown);
    let keys = [VERSION_KEY, own[0].0, own[1].0];
    if document.iter().all(|(key, _)| keys.contains(&key)) {
        return Ok(None);
    }
    for (key, text) in own {
        put(&mut document, key, Some(on_one_line(text)));
    }
    first(&mut document, &keys);
    in_limits(&document).map(Some)
}

/// Left to itself, the library writes a text that holds a line break on several lines.
fn on_one_line(text: &str) -> Value {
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
        tables.insert(target, table.clone());
    }
    for (target, _) in changes.iter() {
        tables.entry(target).or_default();
    }
    let mut list = ArrayOfTables::new();
    for (target, mut table) in tables {
        let settings = changes.get(target);
        put(&mut table, ON, Some(on(target)));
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
    if !list.is_empty() {
        document.insert(CHANGE, Item::ArrayOfTables(list));
    }
    document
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

/// The parser takes eighty lists inside each other, and eighty names for each key in them: enough
/// for the stack of a usual thread to end before they do.
fn parse(text: &str) -> Result<DocumentMut, TextError> {
    let not_understood = |what: &str| TextError::NotUnderstood(what.to_owned());
    let work = || {
        let document: DocumentMut = text.parse().map_err(|error: toml_edit::TomlError| {
            let before = error.span().and_then(|at| text.get(..at.start));
            let line = before.map_or(0, |before| before.matches('\n').count()) + 1;
            let what = error.message().lines().next().unwrap_or("not TOML");
            TextError::NotUnderstood(format!("line {line}: {what}"))
        })?;
        if depth(document.as_item()) > DEEPEST {
            return Err(not_understood("too many values are inside each other"));
        }
        Ok(document)
    };
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(STACK);
        let thread = thread.spawn_scoped(scope, work);
        let thread = thread.map_err(|_| TextError::NoThread)?;
        let read = thread.join();
        read.unwrap_or_else(|_| Err(not_understood("the parser failed")))
    })
}

fn depth(item: &Item) -> usize {
    let of_table = |table: &Table| table.iter().map(|(_, item)| depth(item)).max();
    1 + match item {
        Item::None => None,
        Item::Value(value) => return depth_of_value(value),
        Item::Table(table) => of_table(table),
        Item::ArrayOfTables(list) => list.iter().filter_map(of_table).max(),
    }
    .unwrap_or(0)
}

fn depth_of_value(value: &Value) -> usize {
    1 + match value {
        Value::Array(list) => list.iter().map(depth_of_value).max(),
        Value::InlineTable(table) => table.iter().map(|(_, it)| depth_of_value(it)).max(),
        _ => None,
    }
    .unwrap_or(0)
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
    let (mut object, mut material) = (None, None);
    for (key, item) in on.iter() {
        let name = item.as_str().ok_or(WRONG)?.to_owned();
        match key {
            OBJECT => object = Some(name),
            MATERIAL => material = Some(name),
            _ => return Err(WRONG),
        }
    }
    match (object, material) {
        (Some(object), Some(material)) => Ok(Target::MaterialOf { object, material }),
        (Some(object), None) => Ok(Target::Object(object)),
        (None, Some(material)) => Ok(Target::Material(material)),
        (None, None) => Err(WRONG),
    }
}

fn on(target: &Target) -> Value {
    let (object, material) = match target {
        Target::Model => return ON_MODEL.into(),
        Target::Material(material) => (None, Some(material)),
        Target::Object(object) => (Some(object), None),
        Target::MaterialOf { object, material } => (Some(object), Some(material)),
    };
    let names = [(OBJECT, object), (MATERIAL, material)];
    let names = names
        .into_iter()
        .filter_map(|(key, name)| Some((key, name?.as_str())));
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

/// The comments around a value stay when it is replaced.
fn put(table: &mut Table, key: &str, value: Option<Value>) {
    let Some(mut value) = value else {
        table.remove(key);
        return;
    };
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
