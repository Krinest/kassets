//! Models found by their name and by the folders they are in, whatever the accents and the case.
//! It works on names already listed and reads nothing: a window can ask at each key.

use std::path::{Path, PathBuf};

use deunicode::deunicode_char;
use unicode_normalization::UnicodeNormalization;

/// The names of the models of a folder, prepared once.
pub struct Index {
    /// By path: what is as good as another stays in this order.
    entries: Vec<Entry>,
}

struct Entry {
    path: PathBuf,
    name: Folded,
    /// The bytes of the folded name before its extension.
    stem: usize,
    folders: Folded,
}

/// A text as it is compared: without accents, case or what separates its words.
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
}

impl Index {
    /// `paths` are from the folder that was listed: its own name is not searched.
    pub fn new(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut entries: Vec<Entry> = paths.into_iter().map(Entry::new).collect();
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Self { entries }
    }

    /// The paths that hold every word, the best first.
    pub fn search(&self, query: &Query) -> Vec<&Path> {
        let mut found: Vec<_> = self
            .entries
            .iter()
            .filter_map(|entry| Some((entry.rank(query)?, entry.path.as_path())))
            .collect();
        // A stable sort: ties stay by path.
        found.sort_by_key(|(rank, _)| *rank);
        found.into_iter().map(|(_, path)| path).collect()
    }
}

impl Entry {
    fn new(path: PathBuf) -> Self {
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

/// Accents go, however they are stored, and so do the case and what separates words. A letter that
/// is no accented one (`ß`, `œ`, `ø`…) is written as ASCII does: `ss`, `oe`, `o`.
fn fold(text: &str) -> Folded {
    #[cfg(test)]
    work::FOLDED.set(work::FOLDED.get() + 1);
    let mut folded = Folded {
        text: String::with_capacity(text.len()),
        words: Vec::new(),
    };
    let accent = |c: &char| matches!(c, '\u{300}'..='\u{36f}');
    let mut chars = text.nfkd().filter(|c| !accent(c)).peekable();
    // The character before, in the same word.
    let mut before: Option<char> = None;
    while let Some(c) = chars.next() {
        if c.is_whitespace() || c.is_ascii_punctuation() || c.is_control() {
            before = None;
            continue;
        }
        let starts = before.is_none_or(|before| {
            // `officeChair`, `FBXChair`, `chair02`.
            let capital = c.is_uppercase()
                && (!before.is_uppercase() || chars.peek().is_some_and(|next| next.is_lowercase()));
            capital || c.is_numeric() != before.is_numeric()
        });
        if starts {
            folded.words.push(folded.text.len());
        }
        before = Some(c);
        for lower in c.to_lowercase().filter(|c| !accent(c)) {
            let latin = matches!(lower, '\u{80}'..='\u{24f}' | '\u{1e00}'..='\u{1eff}');
            match deunicode_char(lower).filter(|_| latin && lower.is_alphabetic()) {
                Some(plain) => folded.text.push_str(plain),
                None => folded.text.push(lower),
            }
        }
    }
    folded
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
}
