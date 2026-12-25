//! Models found by their name and by the folders they are in, whatever the accents and the case.
//! It works on names already listed and reads nothing: a window can ask at each key.

use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

use deunicode::deunicode_char;
use unicode_normalization::char::decompose_compatible;

/// The names of the models of a folder, prepared once.
#[derive(Default)]
pub struct Index {
    /// By path: what is as good as another stays in this order.
    entries: Vec<Numbered>,
}

struct Numbered {
    number: usize,
    entry: Entry,
    /// It is not found. It keeps its place, so that no number is ever given to another model.
    is_away: bool,
}

/// The name of a model, prepared. This is the long part of making an index, and needs none.
#[derive(Clone)]
pub struct Entry {
    path: PathBuf,
    name: Folded,
    /// The bytes of the folded name before its extension.
    stem: usize,
    folders: Folded,
}

/// A text as it is compared: without accents, case or what separates its words.
#[derive(Clone)]
struct Folded {
    text: String,
    /// Where its words start, in bytes.
    words: Vec<usize>,
}

/// What is looked for.
pub struct Query {
    words: Vec<String>,
    whole: String,
}

/// How well a word is found, the best first.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Rank {
    WholeName,
    NameStart,
    WordStart,
    InName,
    InFolders,
}

impl Query {
    /// The words of `text`, each one to be found. None when it holds nothing to look for.
    pub fn new(text: &str) -> Option<Self> {
        let words: Vec<String> = text
            .split(|c: char| c.is_whitespace() || c == '/')
            .map(|word| fold(word).text)
            .filter(|word| !word.is_empty())
            .collect();
        let whole = words.concat();
        (!words.is_empty()).then_some(Self { words, whole })
    }

    /// Where its words are in a name as it is written, in bytes and in order, each one where it is
    /// the best found. A word that is elsewhere, in a folder or an extension, has no place.
    pub fn marks(&self, name: &str) -> Vec<Range<usize>> {
        let (folded, origins) = trace(name);
        let mut marks: Vec<Range<usize>> = Vec::new();
        for word in &self.words {
            let Some(at) = folded.place(word) else {
                continue;
            };
            let last = origins[at + word.len() - 1];
            let mut end = last;
            // The whole of the last letter, and the accents stored after it.
            for (rank, c) in name[last..].chars().enumerate() {
                if rank > 0 && !is_accent(c) {
                    break;
                }
                end += c.len_utf8();
            }
            marks.push(origins[at]..end);
        }
        marks.sort_by_key(|mark| mark.start);
        marks.dedup_by(|next, mark| {
            let is_joined = next.start <= mark.end;
            if is_joined {
                mark.end = mark.end.max(next.end);
            }
            is_joined
        });
        marks
    }
}

impl Index {
    /// `paths` are from the folder that was listed: its own name is not searched.
    pub fn new(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut index = Self::default();
        index.add(paths.into_iter().map(Entry::new));
        index
    }

    /// More models, while their folder is read or once it is. Each is numbered in the order it is
    /// given, from 0.
    pub fn add(&mut self, entries: impl IntoIterator<Item = Entry>) {
        let next = self.entries.len();
        let numbered = entries.into_iter().enumerate();
        self.entries.extend(numbered.map(|(rank, entry)| Numbered {
            number: next + rank,
            entry,
            is_away: false,
        }));
        // Those that were there are one run, which is only merged with the new ones.
        self.entries.sort_by(|a, b| a.entry.path.cmp(&b.entry.path));
    }

    /// These are not found any more. The others keep their numbers.
    pub fn leave(&mut self, numbers: &HashSet<usize>) {
        self.set_away(numbers, true);
    }

    /// These are found again, by the numbers they had.
    pub fn come_back(&mut self, numbers: &HashSet<usize>) {
        self.set_away(numbers, false);
    }

    fn set_away(&mut self, numbers: &HashSet<usize>, is_away: bool) {
        for one in &mut self.entries {
            if numbers.contains(&one.number) {
                one.is_away = is_away;
            }
        }
    }

    /// The paths that hold every word, the best first.
    pub fn search(&self, query: &Query) -> Vec<&Path> {
        let found = self.ranked(query).into_iter();
        found.map(|one| one.entry.path.as_path()).collect()
    }

    /// The same, by their numbers.
    pub fn numbers(&self, query: &Query) -> Vec<usize> {
        let found = self.ranked(query).into_iter();
        found.map(|one| one.number).collect()
    }

    /// How many paths hold every word.
    pub fn count(&self, query: &Query) -> usize {
        let entries = self.there();
        entries
            .filter(|one| one.entry.rank(query).is_some())
            .count()
    }

    fn there(&self) -> impl Iterator<Item = &Numbered> {
        self.entries.iter().filter(|one| !one.is_away)
    }

    fn ranked(&self, query: &Query) -> Vec<&Numbered> {
        let mut found: Vec<_> = self
            .there()
            .filter_map(|one| Some((one.entry.rank(query)?, one)))
            .collect();
        // A stable sort: ties stay by path.
        found.sort_by_key(|(rank, _)| *rank);
        found.into_iter().map(|(_, one)| one).collect()
    }
}

impl Folded {
    /// Where a word is: at the start of one rather than inside.
    fn place(&self, word: &str) -> Option<usize> {
        let mut starts = self.words.iter().copied();
        starts
            .find(|&at| self.text[at..].starts_with(word))
            .or_else(|| self.text.find(word))
    }
}

impl Entry {
    /// `path` is from the folder that is listed: its own name is not searched.
    pub fn new(path: PathBuf) -> Self {
        // What is not UTF-8 in a name is not typed: the rest of it is still found.
        let lossy = |text: Option<&std::ffi::OsStr>| {
            text.map(|text| text.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let name = fold(&lossy(path.file_name()));
        let extension = fold(&lossy(path.extension()));
        let stem = name.text.len().saturating_sub(extension.text.len());
        let folders = fold(&lossy(path.parent().map(Path::as_os_str)));
        Self {
            path,
            name,
            stem,
            folders,
        }
    }

    /// The rank of the whole query, then of its words: the worst one, and all of them together.
    fn rank(&self, query: &Query) -> Option<(Rank, usize)> {
        let mut worst = Rank::WholeName;
        let mut sum = 0;
        for word in &query.words {
            let rank = self.rank_of(word)?;
            worst = worst.max(rank);
            sum += rank as usize;
        }
        // `office chair` is the whole name of `OfficeChair`.
        if self.is_name(&query.whole) {
            return Some((Rank::WholeName, 0));
        }
        Some((worst, sum))
    }

    /// With its extension or without.
    fn is_name(&self, word: &str) -> bool {
        word == self.name.text || word == &self.name.text[..self.stem]
    }

    fn rank_of(&self, word: &str) -> Option<Rank> {
        #[cfg(test)]
        work::LOOKED.set(work::LOOKED.get() + 1);
        let name = &self.name.text;
        let starts_a_word = |&at: &usize| name[at..].starts_with(word);
        Some(if self.is_name(word) {
            Rank::WholeName
        } else if name.starts_with(word) {
            Rank::NameStart
        } else if self.name.words.iter().any(starts_a_word) {
            Rank::WordStart
        } else if name.contains(word) {
            Rank::InName
        } else if self.folders.text.contains(word) {
            Rank::InFolders
        } else {
            return None;
        })
    }
}

fn is_accent(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}

/// Accents go, however they are stored, and so do the case and what separates words. A letter that
/// is no accented one (`ß`, `œ`, `ø`…) is written as ASCII does: `ss`, `oe`, `o`.
fn fold(text: &str) -> Folded {
    trace(text).0
}

/// The same, and for each byte of it, where the letter it comes from is in `text`.
fn trace(text: &str) -> (Folded, Vec<usize>) {
    #[cfg(test)]
    work::FOLDED.set(work::FOLDED.get() + 1);
    let mut folded = Folded {
        text: String::with_capacity(text.len()),
        words: Vec::new(),
    };
    let mut plain = Vec::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        decompose_compatible(c, |c| {
            if !is_accent(c) {
                plain.push((at, c));
            }
        });
    }
    let mut origins = Vec::with_capacity(text.len());
    let mut chars = plain.into_iter().peekable();
    // The character before, in the same word.
    let mut before: Option<char> = None;
    while let Some((at, c)) = chars.next() {
        if c.is_whitespace() || c.is_ascii_punctuation() || c.is_control() {
            before = None;
            continue;
        }
        let starts = before.is_none_or(|before| {
            // `officeChair`, `FBXChair`, `chair02`.
            let capital = c.is_uppercase()
                && (!before.is_uppercase()
                    || chars.peek().is_some_and(|(_, next)| next.is_lowercase()));
            capital || c.is_numeric() != before.is_numeric()
        });
        if starts {
            folded.words.push(folded.text.len());
        }
        before = Some(c);
        for lower in c.to_lowercase().filter(|c| !is_accent(*c)) {
            let latin = matches!(lower, '\u{80}'..='\u{24f}' | '\u{1e00}'..='\u{1eff}');
            match deunicode_char(lower).filter(|_| latin && lower.is_alphabetic()) {
                Some(plain) => folded.text.push_str(plain),
                None => folded.text.push(lower),
            }
        }
        origins.resize(folded.text.len(), at);
    }
    (folded, origins)
}

/// What a search costs, counted rather than timed, so that its test never fails by chance.
#[cfg(test)]
mod work {
    use std::cell::Cell;

    thread_local! {
        pub static FOLDED: Cell<usize> = const { Cell::new(0) };
        pub static LOOKED: Cell<usize> = const { Cell::new(0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_in_ten_thousand_names_is_fast() {
        let names = (0..10_000).map(|i| PathBuf::from(format!("Props/Office_{i}/Chair_{i}.glb")));
        let index = Index::new(names);
        work::FOLDED.set(0);
        work::LOOKED.set(0);

        let query = Query::new("office chair").unwrap();
        assert_eq!(index.search(&query).len(), 10_000);

        // Only the words asked for are folded: the names were, once, when they were listed.
        assert_eq!(work::FOLDED.get(), 2);
        // Each name is looked at once for each word, and no more.
        assert_eq!(work::LOOKED.get(), 20_000);
    }

    #[test]
    fn one_model_more_or_less_prepares_no_other() {
        let names = (0..10_000).map(|i| PathBuf::from(format!("Props/Office_{i}/Chair_{i}.glb")));
        let mut index = Index::new(names);
        work::FOLDED.set(0);
        index.add([Entry::new(PathBuf::from("Props/Lamp.glb"))]);
        // Its name, its extension and its folders.
        assert_eq!(work::FOLDED.get(), 3);
        let gone = HashSet::from([4_321]);
        index.leave(&gone);
        index.come_back(&gone);
        assert_eq!(work::FOLDED.get(), 3);
    }
}
