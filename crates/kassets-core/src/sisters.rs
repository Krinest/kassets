//! The textures of the opened folder: listed by folder, searched, and told which go together.
//!
//! The files of one texture are told by their names, in one folder: no picture is opened. What is
//! not sure is left alone, as a wrong sister is worse than none. `docs/textures.md` says the rules
//! to whoever names such files.

use std::collections::btree_map;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::folder::listing_of;
use crate::roles::{Holds, Role, holds, is_separator, is_texture};
use crate::search::{self, Index, Query};

/// The entries looked at beside a texture from elsewhere.
const MOST_BESIDE: usize = 100_000;

/// Words that name a thing as well as what a picture is for: `chair_arm`, `rock_rough_01`. They
/// are believed only beside the colour of the same texture.
const DOUBTFUL: [&str; 6] = ["arm", "mask", "metal", "n", "rough", "smooth"];

/// The colours a name may end with, after the word for the colour.
const COLOURS: [&str; 16] = [
    "beige", "black", "blue", "brown", "dark", "gray", "green", "grey", "light", "orange", "pink",
    "purple", "red", "tan", "white", "yellow",
];

/// The textures of a folder, by their paths from it. Nothing here asks the disk: they are listed
/// by [`Folder::textures_as_read`](crate::Folder::textures_as_read).
#[derive(Default)]
pub struct Textures {
    index: Index,
    /// By folder, then by name.
    folders: BTreeMap<PathBuf, BTreeMap<OsString, Named>>,
}

/// A texture whose name is prepared. This is the long part of a list, and needs none.
pub struct Entry {
    search: search::Entry,
    named: Named,
}

/// Textures that are in the same folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group<'a> {
    pub folder: &'a Path,
    pub files: Vec<&'a Path>,
}

/// What is chosen at once: a colour, with the files that go with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Set {
    /// The one of its colour.
    pub file: PathBuf,
    /// The name of that file, without the word that says it is a colour.
    pub name: String,
    /// Each with what it is for, the colour included.
    pub files: BTreeMap<Role, PathBuf>,
}

impl Set {
    fn of(file: &Path, files: BTreeMap<Role, PathBuf>) -> Option<Self> {
        let is_its_colour = files
            .get(&Role::Colour)
            .is_some_and(|colour| colour == file);
        is_its_colour.then(|| Self {
            file: file.to_owned(),
            name: name_of(file),
            files,
        })
    }
}

/// The name of a texture, from the file of its colour.
pub fn name_of(file: &Path) -> String {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let name = file.file_name().and_then(|name| name.to_str());
    let told = name.and_then(Told::of);
    let Some(told) = told.filter(|told| told.role == Some(Role::Colour)) else {
        return stem.into_owned();
    };
    // Where each word is, as it is written.
    let mut words: Vec<Range<usize>> = Vec::new();
    let mut is_in_word = false;
    for (at, c) in stem.char_indices() {
        let end = at + c.len_utf8();
        match (is_separator(c), is_in_word) {
            (false, true) => words.last_mut().expect("it has begun").end = end,
            (false, false) => words.push(at..end),
            _ => {}
        }
        is_in_word = !is_separator(c);
    }
    let Some(said) = words.get(told.at) else {
        return stem.into_owned();
    };
    let (Some(first), Some(last)) = (said.first(), said.last()) else {
        return stem.into_owned();
    };
    let before = stem[..first.start].trim_end_matches(is_separator);
    format!("{before}{}", &stem[last.end..])
}

struct Named {
    path: PathBuf,
    told: Option<Told>,
}

/// What a name says.
#[derive(Debug)]
struct Told {
    /// The name of the texture, that all its files share.
    thing: String,
    /// None for what is known and not read.
    role: Option<Role>,
    /// Which words of the name say the role.
    at: Range<usize>,
    /// The word for the role, when it could be a part of the name.
    doubtful: Option<&'static str>,
    /// `red`, `02`, `var1`: the word after the role.
    variant: Option<String>,
    /// The sizes that are written, in pixels.
    sizes: Vec<u32>,
}

impl Entry {
    /// `path` is from the folder that is listed.
    pub fn new(path: PathBuf) -> Self {
        Self {
            search: search::Entry::new(path.clone()),
            named: Named::new(path),
        }
    }
}

impl Textures {
    /// More textures, while their folder is read. One that is there already is left as it is.
    pub fn add(&mut self, entries: impl IntoIterator<Item = Entry>) {
        let mut new = Vec::new();
        for Entry { search, named } in entries {
            let (Some(folder), Some(name)) = (named.path.parent(), named.path.file_name()) else {
                continue;
            };
            let (folder, name) = (folder.to_owned(), name.to_owned());
            let files = self.folders.entry(folder).or_default();
            if let btree_map::Entry::Vacant(place) = files.entry(name) {
                place.insert(named);
                new.push(search);
            }
        }
        self.index.add(new);
    }

    /// All of them, the folders and their files in the order of their names.
    pub fn groups(&self) -> Vec<Group<'_>> {
        let groups = self.folders.iter().map(|(folder, files)| Group {
            folder,
            files: files.values().map(|file| file.path.as_path()).collect(),
        });
        groups.collect()
    }

    /// Those that hold every word, in their name or their folders: the best first in each folder,
    /// and the folder of the best one first.
    pub fn search(&self, query: &Query) -> Vec<Group<'_>> {
        let mut groups: Vec<Group> = Vec::new();
        let mut ranks: HashMap<&Path, usize> = HashMap::new();
        for file in self.index.search(query) {
            let folder = file.parent().unwrap_or(file);
            let rank = *ranks.entry(folder).or_insert(groups.len());
            if rank == groups.len() {
                let files = Vec::new();
                groups.push(Group { folder, files });
            }
            groups[rank].files.push(file);
        }
        groups
    }

    /// The files that go with this one, itself included, each with what it is for. They are the
    /// same whichever of them is chosen.
    ///
    /// A file whose name says nothing sure is alone, as a colour. Empty when all there is cannot
    /// be read, as a map of gloss alone.
    pub fn together(&self, file: &Path) -> BTreeMap<Role, PathBuf> {
        let folder = file.parent().and_then(|folder| self.folders.get(folder));
        let beside: Vec<&Named> = folder.into_iter().flat_map(BTreeMap::values).collect();
        together(file, &beside)
    }

    /// All that can be chosen, by folder, then by name. What is no colour is only there with the
    /// colour it goes with: a normal map alone is not one.
    pub fn sets(&self) -> Vec<Set> {
        let mut sets = Vec::new();
        for files in self.folders.values() {
            let mut by_thing: BTreeMap<&str, Vec<&Named>> = BTreeMap::new();
            for named in files.values() {
                if let Some(told) = &named.told {
                    by_thing.entry(&told.thing).or_default().push(named);
                }
            }
            for named in files.values() {
                // Of a folder of thousands, only these have something to say of it.
                let beside: Vec<&Named> = match &named.told {
                    Some(told) => {
                        let thing = told.thing.as_str();
                        // The letter after `_`: all that begins with the name and `_` is before.
                        let (first, end) = (format!("{thing}_"), format!("{thing}`"));
                        let longer = by_thing.range(first.as_str()..end.as_str());
                        let own = by_thing.get(thing).into_iter();
                        own.chain(longer.map(|(_, all)| all))
                            .flatten()
                            .copied()
                            .collect()
                    }
                    None => Vec::new(),
                };
                sets.extend(Set::of(&named.path, together(&named.path, &beside)));
            }
        }
        sets
    }
}

/// The same for a file from anywhere on the disk, given in full. The disk is asked for what is
/// beside it, and nothing else of it is read.
pub fn beside(file: &Path) -> BTreeMap<Role, PathBuf> {
    if !is_texture(file) {
        return BTreeMap::new();
    }
    let listing = file.parent().map(|folder| listing_of(folder, MOST_BESIDE));
    let files = listing.unwrap_or_default().files.into_iter();
    let named: Vec<Named> = files.filter(|it| is_texture(it)).map(Named::new).collect();
    let mut found = together(file, &named.iter().collect::<Vec<_>>());
    // A name may be the one of a link to a folder, or of a device.
    found.retain(|_, file| file.is_file());
    found
}

/// `beside` holds the textures of the folder, this one among them or not.
fn together(file: &Path, beside: &[&Named]) -> BTreeMap<Role, PathBuf> {
    let alone = || BTreeMap::from([(Role::Colour, file.to_owned())]);
    let chosen = Named::new(file.to_owned());
    let Some(told) = &chosen.told else {
        return alone();
    };

    let mut family: Vec<(&Named, &Told)> = Vec::new();
    // The doubtful words that are the end of the name of another texture: beside `rock_rough_color`,
    // `rock_rough` is not the roughness of `rock`.
    let mut others: BTreeSet<&str> = BTreeSet::new();
    for named in beside {
        let Some(its) = &named.told else {
            continue;
        };
        if its.thing == told.thing {
            if named.path != file && its.goes_with(told) {
                family.push((named, its));
            }
        } else if let Some(end) = its.thing.strip_prefix(&told.thing)
            && let Some(end) = end.strip_prefix('_')
        {
            others.insert(end);
        }
    }
    let is_colour = |told: &Told| told.role == Some(Role::Colour);
    let has_colour = is_colour(told) || family.iter().any(|(_, its)| is_colour(its));
    let is_sure = |told: &Told| {
        let doubt = told.doubtful;
        doubt.is_none_or(|word| has_colour && !others.contains(word))
    };
    if !is_sure(told) {
        return alone();
    }

    let mut found = BTreeMap::new();
    for role in Role::ALL {
        if told.role == Some(role) {
            found.insert(role, file.to_owned());
            continue;
        }
        let fits = |(_, its): &&(&Named, &Told)| its.role == Some(role) && is_sure(its);
        let mut files: Vec<_> = family.iter().filter(fits).copied().collect();
        keep_those(&mut files, |(_, its)| its.variant == told.variant);
        keep_those(&mut files, |(_, its)| its.sizes == told.sizes);
        keep_those(&mut files, |(named, _)| {
            named.path.extension() == file.extension()
        });
        if let [(named, _)] = files.as_slice() {
            found.insert(role, named.path.clone());
        }
    }
    // It says again what the others say.
    let mut apart = Role::ALL.iter().filter(|role| role.is_in_packed());
    if apart.all(|role| found.contains_key(role)) {
        found.remove(&Role::Packed);
    }
    found
}

/// Only those, unless there is none.
fn keep_those<T>(all: &mut Vec<T>, wanted: impl Fn(&T) -> bool) {
    if all.iter().any(&wanted) {
        all.retain(wanted);
    }
}

impl Named {
    fn new(path: PathBuf) -> Self {
        // What is not UTF-8 is not compared: two names could look the same.
        let name = path.file_name().and_then(|name| name.to_str());
        let told = name.and_then(Told::of);
        Self { path, told }
    }
}

impl Told {
    /// None when the name says nothing.
    fn of(name: &str) -> Option<Self> {
        let name = name.to_lowercase();
        let (stem, _) = name.rsplit_once('.')?;
        let words = stem.split(is_separator).filter(|word| !word.is_empty());
        let words: Vec<&str> = words.collect();
        // `oak_COL_2K_METALNESS`: after the size, the way of the whole texture and not its role.
        if let [before @ .., size, "metalness" | "specular"] = words.as_slice()
            && size_of(size).is_some()
            && let Some(told) = Self::of_words(&words[..before.len() + 1])
        {
            return Some(told);
        }
        Self::of_words(&words)
    }

    /// The name of the texture, its role, and a variant, with sizes between any of them.
    fn of_words(words: &[&str]) -> Option<Self> {
        let mut sizes = Vec::new();
        let mut words = without_marks(words, &mut sizes);
        let mut variant = None;
        let mut end = role_at_end(words);
        if end.is_none()
            && let [before @ .., last] = words
        {
            variant = Some(*last);
            words = without_marks(before, &mut sizes);
            end = role_at_end(words);
        }
        let (length, held) = end?;
        let role = match held {
            Holds::For(role) => Some(role),
            Holds::Not(_) => None,
        };
        if variant.is_some_and(|word| !is_variant(word, role)) {
            return None;
        }
        // Only the end was taken away: they are counted from the start of the name.
        let at = words.len() - length..words.len();
        let (thing, end) = words.split_at(at.start);
        let thing = without_marks(thing, &mut sizes).join("_");
        let doubtful = DOUBTFUL.into_iter().find(|word| end == [*word]);
        sizes.sort_unstable();
        (!thing.is_empty()).then_some(Self {
            thing,
            role,
            at,
            doubtful,
            variant: variant.map(str::to_owned),
            sizes,
        })
    }

    /// Several colours may share the rest. Anything else of another variant is of another texture.
    fn goes_with(&self, other: &Self) -> bool {
        let is_colour_of = |colour: &Self, other: &Self| {
            colour.role == Some(Role::Colour) && other.variant.is_none()
        };
        self.variant == other.variant || is_colour_of(self, other) || is_colour_of(other, self)
    }
}

/// How many words say the role at the end of a name, the most first: `base_color` before `color`.
/// A name is left before them.
fn role_at_end(words: &[&str]) -> Option<(usize, Holds)> {
    (1..=3).rev().find_map(|length| {
        let start = words.len().checked_sub(length).filter(|start| *start > 0)?;
        let end = words[start..].concat();
        // A model takes nothing by this word, which names a thing more often.
        let metal = (end == "metal").then_some(Holds::For(Role::Metallic));
        Some((length, holds(&end).or(metal)?))
    })
}

fn is_variant(word: &str, role: Option<Role>) -> bool {
    let is_number = |text: &str| text.len() <= 4 && text.bytes().all(|b| b.is_ascii_digit());
    let numbered = ["variation", "variant", "var", "v"];
    let number = numbered.iter().find_map(|start| word.strip_prefix(start));
    is_number(number.unwrap_or(word))
        || (word.len() == 1 && word.bytes().all(|b| b.is_ascii_lowercase()))
        || (role == Some(Role::Colour) && COLOURS.contains(&word))
}

/// Without the sizes and the kinds of file at the end, `2k` or `1k-jpg`.
fn without_marks<'a, 'b>(mut words: &'a [&'b str], sizes: &mut Vec<u32>) -> &'a [&'b str] {
    while let [before @ .., last] = words {
        if let Some(size) = size_of(last) {
            sizes.push(size);
        } else if !matches!(*last, "png" | "jpg" | "jpeg" | "tga" | "tif" | "exr") {
            break;
        }
        words = before;
    }
    words
}

/// The size of a picture in pixels: `2k`, `2048`, `2048x2048`.
fn size_of(word: &str) -> Option<u32> {
    let pixels = |word: &str| {
        let size = word.parse::<u32>().ok();
        size.filter(|size| (128..=65_536).contains(size))
    };
    if let Some(thousands) = word.strip_suffix('k') {
        let thousands: u32 = thousands.parse().ok()?;
        return (1..=64).contains(&thousands).then_some(thousands * 1024);
    }
    if let Some((width, height)) = word.split_once('x') {
        return Some(pixels(width)?.max(pixels(height)?));
    }
    pixels(word).filter(|size| *size >= 256 && size.is_power_of_two())
}
