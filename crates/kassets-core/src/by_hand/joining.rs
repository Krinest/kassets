//! Two texts of places that were both made from a third one: that of a window, and the one that another tool
//! wrote meanwhile. Two hands on two pieces are no conflict: each table is taken from the side that changed it,
//! to the byte, with its comments.

use std::collections::{HashMap, VecDeque};

use toml_edit::Item;

use super::{KEY, MOST_BYTES, PLACED, document_of, read_in};
use crate::typed::{shown, written};

/// One text of two.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joined {
    /// All that both changed, with the tables of the window for the pieces that both did.
    pub mine: String,
    /// The same, with those of the disk.
    pub theirs: String,
    /// The keys of the pieces that the disk alone changed.
    pub taken: Vec<String>,
    /// Those of the pieces that both changed, each in its own way.
    pub both: Vec<String>,
}

/// Joins `mine` and `theirs`, that of the disk, which were both made from `base`. None when one of them is not
/// understood, or is not there any more: which one stays is then to be asked.
pub fn joined(base: &str, mine: &str, theirs: &str) -> Option<Joined> {
    let texts = [base, mine, theirs].map(|text| {
        let mut text = shown(text).into_owned();
        if !(text.is_empty() || text.ends_with('\n')) {
            text.push('\n');
        }
        text
    });
    // A file that was taken away says nothing of each of its pieces.
    if !texts[0].is_empty() && texts[1..].iter().any(String::is_empty) {
        return None;
    }
    let [before, own, other] = &texts;
    let blocks = [Blocks::of(before)?, Blocks::of(own)?, Blocks::of(other)?];
    let sides = Sides::of(&blocks);
    let order = sides.order();
    let (mut taken, mut both) = (Vec::new(), Vec::new());
    for id in &order {
        let Id::Piece(key, _) = id else { continue };
        match sides.changed(id) {
            Side::Theirs => taken.push(key.clone()),
            Side::Both => both.push(key.clone()),
            Side::Mine => {}
        }
    }
    // The ends of the lines are those of the file. Where the window changed nothing, or has the same, all of it is.
    let text = |is_mine| match own == before || own == other {
        true => Some(theirs.to_owned()),
        false => Some(written(theirs, &sides.text(&order, is_mine)?)),
    };
    let mine = text(true)?;
    Some(Joined {
        theirs: match both.is_empty() {
            true => mine.clone(),
            false => text(false)?,
        },
        mine,
        taken,
        both,
    })
}

/// What a block of a text is, for it to be found in the two others. The number is for those that say the same.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Id<'a> {
    /// The table of a piece, by its key.
    Piece(String, usize),
    /// Lines of comments that an empty line parts from the table after them.
    Note(&'a str, usize),
}

#[derive(Debug)]
struct Block<'a> {
    id: Id<'a>,
    /// The empty lines before it.
    gap: &'a str,
    /// The lines of a table, with the comments that are right on it.
    lines: &'a str,
}

/// A text, cut in lines. All of it is there, in its order.
#[derive(Debug)]
struct Blocks<'a> {
    /// What is not in a list: the version, and what is said over it.
    head: &'a str,
    list: Vec<Block<'a>>,
    /// The empty lines at the end.
    end: &'a str,
}

/// Which side changed a piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// The window, or nobody.
    Mine,
    Theirs,
    Both,
}

impl<'a> Blocks<'a> {
    fn of(text: &'a str) -> Option<Self> {
        let document = document_of(text).ok()?;
        read_in(&document, text).ok()?;
        // Another table would be taken for lines of the piece before it.
        if !document
            .iter()
            .all(|(name, item)| name == PLACED || item.is_value())
        {
            return None;
        }
        let tables = document.get(PLACED).and_then(Item::as_array_of_tables);
        // Where the line of each table starts, and its key.
        let mut starts = Vec::new();
        for table in tables.into_iter().flatten() {
            let start = table.span()?.start;
            let start = text[..start].rfind('\n').map_or(0, |end| end + 1);
            let key = table.get(KEY).and_then(Item::as_str).unwrap_or_default();
            starts.push((start, Some(key.to_owned())));
        }
        starts.push((text.len(), None));

        let mut blocks = Self {
            head: "",
            list: Vec::new(),
            end: "",
        };
        let mut known = HashMap::new();
        // The table that is being gone through: its key, what is before it, and where it starts.
        let mut open: Option<(String, &str, usize)> = None;
        let mut from = 0;
        for (next, key) in starts {
            let end = loose(text, from, next);
            match open.take() {
                None => blocks.head = &text[..end],
                Some((key, gap, start)) => {
                    let lines = &text[start..end];
                    blocks.add(&mut known, Id::Piece(key, 0), gap, lines);
                }
            }
            // The lines up to the next table: those of its own comments are the last ones, without an empty one.
            let (mut at, mut gap, mut note) = (end, end, None);
            for line in text[end..next].split_inclusive('\n') {
                match (note, line.trim().is_empty()) {
                    (None, false) => note = Some(at),
                    (Some(start), true) => {
                        let lines = &text[start..at];
                        blocks.add(&mut known, Id::Note(lines, 0), &text[gap..start], lines);
                        (gap, note) = (at, None);
                    }
                    _ => {}
                }
                at += line.len();
            }
            match (key, note) {
                (Some(key), note) => {
                    let start = note.unwrap_or(next);
                    open = Some((key, &text[gap..start], start));
                }
                (None, Some(start)) => {
                    let lines = &text[start..];
                    blocks.add(&mut known, Id::Note(lines, 0), &text[gap..start], lines);
                }
                (None, None) => blocks.end = &text[gap..],
            }
            from = next;
        }
        Some(blocks)
    }

    /// Adds a block, with the number that tells it from those that say the same.
    fn add(
        &mut self,
        known: &mut HashMap<Id<'a>, usize>,
        id: Id<'a>,
        gap: &'a str,
        lines: &'a str,
    ) {
        let count = known.entry(id.clone()).or_default();
        let id = match id {
            Id::Piece(key, _) => Id::Piece(key, *count),
            Id::Note(lines, _) => Id::Note(lines, *count),
        };
        *count += 1;
        self.list.push(Block { id, gap, lines });
    }
}

/// Where the empty lines and the comments before `end` start, in what starts at `from`.
fn loose(text: &str, from: usize, end: usize) -> usize {
    let lines = text[from..end].split_inclusive('\n').rev();
    let is_loose = |line: &&str| {
        let line = line.trim_start();
        line.is_empty() || line.starts_with('#')
    };
    end - lines.take_while(is_loose).map(str::len).sum::<usize>()
}

/// What the window alone changed is its own, and the rest is that of the disk.
fn chosen<T: PartialEq>(base: T, mine: T, theirs: T) -> T {
    if theirs == base { mine } else { theirs }
}

/// What was there before, what the window has and what the disk has.
struct Sides<'b, 'a> {
    blocks: &'b [Blocks<'a>; 3],
    found: [HashMap<&'b Id<'a>, &'b Block<'a>>; 3],
}

impl<'b, 'a> Sides<'b, 'a> {
    fn of(blocks: &'b [Blocks<'a>; 3]) -> Self {
        let found = blocks.each_ref().map(|side| {
            let list = side.list.iter();
            list.map(|block| (&block.id, block)).collect()
        });
        Self { blocks, found }
    }

    /// The lines of a block on each side.
    fn lines(&self, id: &Id<'a>) -> [Option<&'a str>; 3] {
        let lines = |side: &HashMap<&'b Id<'a>, &'b Block<'a>>| side.get(id).map(|it| it.lines);
        self.found.each_ref().map(lines)
    }

    fn changed(&self, id: &Id<'a>) -> Side {
        let [base, mine, theirs] = self.lines(id);
        if theirs == base || theirs == mine {
            Side::Mine
        } else if mine == base {
            Side::Theirs
        } else {
            Side::Both
        }
    }

    /// All that is on the side of the window or of the disk, in the order of the one that moved its tables, with
    /// what the other one adds after what it has it after. Two that are added at one place go by their keys.
    fn order(&self) -> Vec<&'b Id<'a>> {
        let [base, mine, theirs] = self.blocks;
        let [in_base, in_mine, in_theirs] = &self.found;
        let common = |side: &'b Blocks<'a>, other: &HashMap<&'b Id<'a>, &'b Block<'a>>| {
            let ids = side.list.iter().map(|block| &block.id);
            ids.filter(|id| other.contains_key(id)).collect::<Vec<_>>()
        };
        let (lead, in_lead, other, in_other) =
            match common(theirs, in_base) == common(base, in_theirs) {
                true => (mine, in_mine, theirs, in_theirs),
                false => (theirs, in_theirs, mine, in_mine),
            };
        // What the other side alone has, by what it is after.
        let mut after: HashMap<Option<&Id<'a>>, Vec<&'b Id<'a>>> = HashMap::new();
        let mut last = None;
        for block in &other.list {
            match in_lead.contains_key(&block.id) {
                true => last = Some(&block.id),
                false => after.entry(last).or_default().push(&block.id),
            }
        }
        let mut order = Vec::new();
        let mut waiting = VecDeque::from(after.remove(&None).unwrap_or_default());
        for block in &lead.list {
            let id = &block.id;
            let is_alone = !in_other.contains_key(id);
            while let Some(next) = waiting.front() {
                if is_alone && is_before(id, next) {
                    break;
                }
                order.extend(waiting.pop_front());
            }
            order.push(id);
            waiting.extend(after.remove(&Some(id)).unwrap_or_default());
        }
        order.extend(waiting);
        order
    }

    /// The text of both, with the tables of the window for what both changed, or those of the disk. None when
    /// it would not say what each of them does.
    fn text(&self, order: &[&Id<'a>], is_mine: bool) -> Option<String> {
        let [base, mine, theirs] = self.blocks;
        let mut text = chosen(base.head, mine.head, theirs.head).to_owned();
        let mut pieces = Vec::new();
        let mut is_after_a_note = false;
        // The tables that are not chosen: a comment that their side put right on one of them stays as it was.
        let asked = order.iter().filter(|id| self.changed(id) == Side::Both);
        let left = asked.filter_map(|id| self.lines(id)[if is_mine { 2 } else { 1 }]);
        let left: Vec<&str> = left.collect();
        for &id in order {
            let [_, own, other] = self.lines(id);
            let lines = match self.changed(id) {
                Side::Mine => own,
                Side::Theirs => other,
                Side::Both if is_mine => own,
                Side::Both => other,
            };
            let lines = lines.or_else(|| match id {
                Id::Note(note, _) if left.iter().any(|it| it.starts_with(*note)) => Some(*note),
                _ => None,
            });
            let Some(lines) = lines else { continue };
            let gaps = self
                .found
                .each_ref()
                .map(|side| side.get(id).map(|it| it.gap));
            let gap = match gaps {
                [base, Some(mine), Some(theirs)] => chosen(base, Some(mine), Some(theirs)),
                [_, mine, theirs] => mine.or(theirs),
            };
            let gap = gap.unwrap_or_default();
            text.push_str(gap);
            if is_after_a_note && gap.is_empty() {
                // It would be on what comes now.
                text.push('\n');
            }
            text.push_str(lines);
            is_after_a_note = matches!(id, Id::Note(..));
            if !is_after_a_note {
                pieces.push(lines);
            }
        }
        text.push_str(chosen(base.end, mine.end, theirs.end));
        let is_right = text.len() as u64 <= MOST_BYTES
            && Blocks::of(&text).is_some_and(|made| {
                let made = made.list.iter();
                let made = made.filter(|block| matches!(block.id, Id::Piece(..)));
                made.map(|block| block.lines).eq(pieces)
            });
        is_right.then_some(text)
    }
}

/// Whether the table of one goes before that of the other, by their keys.
fn is_before(one: &Id, other: &Id) -> bool {
    matches!((one, other), (Id::Piece(one, _), Id::Piece(other, _)) if one < other)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    use std::time::Instant;

    use super::super::{MOST_PIECES, PARSED};
    use super::*;

    const BASE: &str = "\
# The yard, as it was on the day of the visit.
version = 1

# Against the fence.
[[placed]]
key = \"yard/crate_2\" # the red one
at = [1.0, 0.050, 0.3]

[[placed]]
key = \"yard/crate_5\"
gone = true

# The far side.

[[placed]]
key = \"yard/crate_7\"
turn = 1.50e1
meant = [
  \"yard/slab\",
  # The lamp is thin.
  \"yard/lamp\",
]
# The end.
";

    fn table(key: &str, says: &str) -> String {
        format!("[[placed]]\nkey = \"yard/{key}\"\n{says}\n")
    }

    #[track_caller]
    fn both(base: &str, mine: &str, theirs: &str) -> Joined {
        joined(base, mine, theirs).unwrap_or_else(|| panic!("not joined: {mine}\n---\n{theirs}"))
    }

    /// Nothing is to be asked: this is the text, whichever side is the window.
    #[track_caller]
    fn assert_joined(base: &str, [mine, theirs]: [&str; 2], text: &str, taken: &[&str]) {
        let one = both(base, mine, theirs);
        assert_eq!((&*one.mine, &*one.theirs), (text, text));
        assert!(one.both.is_empty(), "{:?}", one.both);
        assert_eq!(one.taken, taken);
        assert_eq!(both(base, theirs, mine).mine, text);
    }

    #[test]
    fn a_table_that_one_side_changed_is_taken_from_it_to_the_byte() {
        let mine = BASE.replace("[1.0, 0.050, 0.3]", "[2, 0.05, 0.3]");
        let theirs = BASE.replace("1.50e1", "3.0e1 # as the wind");
        let text = mine.replace("1.50e1", "3.0e1 # as the wind");
        assert_joined(BASE, [&mine, &theirs], &text, &["yard/crate_7"]);
        // So is a comment that is on it, or in it.
        let theirs = BASE.replace("lamp is thin", "lamp is wide");
        let text = mine.replace("lamp is thin", "lamp is wide");
        assert_joined(BASE, [&mine, &theirs], &text, &["yard/crate_7"]);
        // One that nobody else touched is as it was.
        assert_joined(BASE, [&mine, BASE], &mine, &[]);
    }

    #[test]
    fn what_is_added_on_both_sides_is_there_in_the_order_of_the_keys() {
        let crate_3 = table("crate_3", "at = [0, 0, 1]");
        let crate_9 = table("crate_9", "at = [0, 0, 2]");
        let first = "version = 1\n";
        let [mine, theirs] = [&crate_3, &crate_9].map(|it| format!("{first}\n{it}"));
        let text = format!("{first}\n{crate_3}\n{crate_9}");
        assert_joined("", [&mine, &theirs], &text, &["yard/crate_9"]);
        assert_joined("", [&theirs, &mine], &text, &["yard/crate_3"]);
        // Among others too, with the comments where they were.
        let mine = BASE.replace("\n# The far", &format!("\n{crate_3}\n# The far"));
        let theirs = BASE.replace("# The end.\n", &format!("\n{crate_9}# The end.\n"));
        let text = mine.replace("# The end.\n", &format!("\n{crate_9}# The end.\n"));
        assert_joined(BASE, [&mine, &theirs], &text, &["yard/crate_9"]);
    }

    #[test]
    fn what_one_side_takes_away_is_gone() {
        let mine = BASE.replace("[1.0, 0.050, 0.3]", "[2, 0.05, 0.3]");
        let fifth = "\n[[placed]]\nkey = \"yard/crate_5\"\ngone = true\n";
        let [theirs, text] = [BASE, &*mine].map(|it| it.replace(fifth, ""));
        assert_joined(BASE, [&mine, &theirs], &text, &["yard/crate_5"]);
    }

    #[test]
    fn a_piece_that_both_moved_is_asked_and_the_rest_is_kept() {
        let mine = BASE.replace("0.3]", "0.4]").replace("1.50e1", "20");
        let theirs = BASE
            .replace("0.3]", "0.5]")
            .replace("gone = true", "turn = 5");
        let one = both(BASE, &mine, &theirs);
        assert_eq!(one.both, ["yard/crate_2"]);
        assert_eq!(one.taken, ["yard/crate_5"]);
        assert_eq!(one.mine, mine.replace("gone = true", "turn = 5"));
        assert_eq!(one.theirs, theirs.replace("1.50e1", "20"));
        // Moved to the same place by both, it is no question.
        assert!(both(BASE, &mine, &mine).both.is_empty());
    }

    #[test]
    fn one_more_piece_with_the_same_drawn_name_is_asked() {
        let [mine, theirs] = [1, 2].map(|at| {
            let says = format!("model = \"./crate.kasset\"\nat = [{at}, 0, 0]");
            format!("version = 1\n\n{}", table("crate_k7m2", &says))
        });
        let one = both("", &mine, &theirs);
        assert_eq!(one.both, ["yard/crate_k7m2"]);
        assert_eq!((one.mine, one.theirs), (mine, theirs));
    }

    #[test]
    fn a_piece_taken_away_here_and_moved_there_is_asked() {
        let fifth = "\n[[placed]]\nkey = \"yard/crate_5\"\ngone = true\n";
        let mine = BASE.replace(fifth, "");
        let theirs = BASE.replace("gone = true", "turn = 5");
        let one = both(BASE, &mine, &theirs);
        assert_eq!(one.both, ["yard/crate_5"]);
        assert!(one.taken.is_empty());
        assert_eq!((one.mine, one.theirs), (mine, theirs));
    }

    #[test]
    fn the_order_of_the_tables_is_that_of_the_side_that_moved_them() {
        let [one, two, three] = ["1", "2", "3"].map(|key| table(key, "turn = 5"));
        let text = |tables: [&str; 3]| format!("version = 1\n\n{}", tables.join("\n"));
        let base = text([&one, &two, &three]);
        let mine = base.replacen("turn = 5", "turn = 6", 1);
        let theirs = text([&three, &one, &two]);
        let first = one.replace('5', "6");
        assert_joined(&base, [&mine, &theirs], &text([&three, &first, &two]), &[]);
    }

    #[test]
    fn the_top_of_the_text_is_that_of_the_disk_unless_the_window_alone_changed_it() {
        let [mine, theirs] = ["the first visit", "the last visit"].map(|to| {
            let day = "the day of the visit";
            BASE.replace(day, to)
        });
        assert_eq!(both(BASE, &mine, &theirs).mine, theirs);
        assert_joined(BASE, [&mine, BASE], &mine, &[]);
    }

    #[test]
    fn the_lines_end_as_those_of_the_disk() {
        let mine = BASE.replace("1.50e1", "20");
        let theirs = BASE.replace("gone = true", "turn = 5");
        let windows = |text: &str| format!("\u{feff}{}", text.replace('\n', "\r\n"));
        let one = both(BASE, &mine, &windows(&theirs));
        assert_eq!(one.mine, windows(&theirs.replace("1.50e1", "20")));
    }

    #[test]
    fn a_window_that_changed_nothing_has_the_text_of_the_disk_to_the_byte() {
        let theirs = BASE.replace("gone = true", "turn = 5");
        let theirs = theirs.trim_end();
        let one = both(BASE, BASE, theirs);
        assert_eq!((&*one.mine, &*one.theirs), (theirs, theirs));
        assert_eq!(one.taken, ["yard/crate_5"]);
        // So has one that did the same.
        let one = both(BASE, theirs, theirs);
        assert_eq!((&*one.mine, &*one.theirs), (theirs, theirs));
    }

    #[test]
    fn a_comment_put_right_on_a_table_that_both_changed_stays_with_the_other_one() {
        let mine = BASE.replace("1.50e1", "20");
        let theirs = BASE
            .replace("# The far side.\n\n", "# The far side.\n")
            .replace("1.50e1", "30");
        let one = both(BASE, &mine, &theirs);
        assert_eq!(one.both, ["yard/crate_7"]);
        assert_eq!((one.mine, one.theirs), (mine, theirs));
    }

    #[test]
    fn ten_thousand_tables_are_read_once_for_each_text() {
        let text = |turned: &[usize]| {
            let mut text = "version = 1\n".to_owned();
            for at in 0..MOST_PIECES {
                let turn = if turned.contains(&at) { 5 } else { 0 };
                let key = format!("crate_{at:04}");
                write!(text, "\n{}", table(&key, &format!("turn = {turn}"))).unwrap();
            }
            text
        };
        let (base, last) = (text(&[]), MOST_PIECES - 1);
        let count = |mine: &str, theirs: &str| {
            PARSED.set(0);
            let start = Instant::now();
            let one = both(&base, mine, theirs);
            eprintln!("{MOST_PIECES} tables were joined in {:?}", start.elapsed());
            (one, PARSED.get())
        };
        // The three, and the one that is made.
        let (one, parsed) = count(&text(&[0]), &text(&[last]));
        assert_eq!(parsed, 4);
        assert_eq!(one.mine, text(&[0, last]));
        // One more when it is asked.
        let other = base.replacen("turn = 0", "turn = 6", 1);
        let (one, parsed) = count(&text(&[0]), &other);
        assert_eq!((one.both.len(), parsed), (1, 5));
    }

    /// Numbers under a limit, the same on every machine.
    struct Seeded(u64);

    impl Seeded {
        fn below(&mut self, limit: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 33) as usize % limit
        }
    }

    /// A table of a text, with the comment before it when it has one.
    #[derive(Clone)]
    struct Drawn {
        note: Option<usize>,
        /// An empty line parts the comment from the table.
        is_free: bool,
        key: usize,
        turn: usize,
    }

    fn drawn_text(all: &[Drawn]) -> String {
        let mut text = "version = 1\n".to_owned();
        for it in all {
            text.push('\n');
            if let Some(note) = it.note {
                let gap = if it.is_free { "\n" } else { "" };
                write!(text, "{}{gap}", note_line(note)).unwrap();
            }
            let says = format!("turn = {}", it.turn);
            text.push_str(&table(&format!("crate_{:02}", it.key), &says));
        }
        text
    }

    fn note_line(note: usize) -> String {
        format!("# note {note} here\n")
    }

    /// What one side does: from one to three changes.
    fn redrawn(numbers: &mut Seeded, all: &[Drawn], side: usize) -> Vec<Drawn> {
        let mut all = all.to_vec();
        for _ in 0..1 + numbers.below(3) {
            let at = numbers.below(all.len());
            match numbers.below(6) {
                0 => {
                    let key = numbers.below(12);
                    if all.iter().all(|it| it.key != key) {
                        let new = Drawn {
                            note: None,
                            is_free: false,
                            key,
                            turn: side,
                        };
                        all.insert(at, new);
                    }
                }
                1 => {
                    all.remove(at);
                }
                2 => all[at].is_free ^= true,
                3 => {
                    let moved = all.remove(at);
                    let to = numbers.below(all.len() + 1);
                    all.insert(to, moved);
                }
                _ => all[at].turn = side * 10 + numbers.below(3),
            }
        }
        all
    }

    /// The tables of a text by their keys, to the byte.
    fn tables(text: &str) -> BTreeMap<String, &str> {
        let blocks = Blocks::of(text).expect("a text of places");
        let mut tables = BTreeMap::new();
        for block in blocks.list {
            if let Id::Piece(key, _) = block.id {
                let before = tables.insert(key, block.lines);
                assert!(before.is_none(), "one table is there twice: {text}");
            }
        }
        tables
    }

    #[test]
    fn whatever_both_did_each_table_is_that_of_the_side_that_changed_it() {
        let mut numbers = Seeded(0x9e37_79b9_7f4a_7c15);
        let mut asked = 0;
        for _ in 0..3_000 {
            let base = (0..6).map(|key| Drawn {
                note: (numbers.below(2) == 0).then_some(key),
                is_free: numbers.below(2) == 0,
                key,
                turn: 0,
            });
            let base: Vec<Drawn> = base.collect();
            let mine = drawn_text(&redrawn(&mut numbers, &base, 1));
            let theirs = drawn_text(&redrawn(&mut numbers, &base, 2));
            let base = drawn_text(&base);
            let one = both(&base, &mine, &theirs);
            asked += usize::from(!one.both.is_empty());
            let all = [&base, &mine, &theirs].map(|text| tables(text));
            for (made, is_mine) in [(&one.mine, true), (&one.theirs, false)] {
                let what =
                    format!("{base}\n--- mine\n{mine}\n--- theirs\n{theirs}\n--- made\n{made}");
                let found = tables(made);
                for key in all.iter().flat_map(BTreeMap::keys) {
                    let [before, own, other] = all.each_ref().map(|side| side.get(key));
                    let wanted = match (own == before, other == before) {
                        (true, _) => other,
                        (_, true) => own,
                        _ if is_mine => own,
                        _ => other,
                    };
                    assert_eq!(found.get(key), wanted, "{key}: {what}");
                }
                let known = |key: &String| all.iter().any(|side| side.contains_key(key));
                assert!(found.keys().all(known), "{what}");
                // A comment is there as often as on the side that has it least.
                for note in (0..6).map(note_line) {
                    let [own, other, now] =
                        [&mine, &theirs, made].map(|text| text.matches(&*note).count());
                    assert!(now >= own.min(other), "{note}: {what}");
                }
            }
        }
        // Enough of them are asked for both answers to be looked at.
        assert!(asked > 300, "{asked}");
    }

    #[test]
    fn a_text_that_is_not_understood_is_not_joined() {
        let mine = BASE.replace("1.50e1", "20");
        let later = BASE.replace("version = 1", "version = 2");
        let broken = BASE.replace("[[placed]]", "[[placed");
        let other = format!("{BASE}\n[fence]\nhigh = 2\n");
        // Nor is one that is not there any more: its pieces were not taken away one by one.
        for theirs in [&*later, &broken, &other, ""] {
            assert_eq!(joined(BASE, &mine, theirs), None, "{theirs}");
            assert_eq!(joined(BASE, theirs, &mine), None, "{theirs}");
        }
    }
}
