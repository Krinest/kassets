//! The colours of a text of Luau, a line at a time: what the kit asks of whoever knows a language.
//! It reads what is written and nothing else, once, whatever is written.

use std::ops::Range;

use gpui_design_system::{Coloured, Ink, LineState};

const KEYWORDS: [&str; 18] = [
    "and", "break", "do", "else", "elseif", "end", "for", "function", "if", "in", "local", "not",
    "or", "repeat", "return", "then", "until", "while",
];

/// Those of Luau itself. The others are known by where they are written.
const TYPES: [&str; 7] = [
    "any", "boolean", "never", "number", "string", "thread", "unknown",
];

/// What is open where a line begins or ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Open {
    #[default]
    Code,
    /// `--[[`
    Comment,
    /// `[[`
    Long,
    Single,
    Double,
    /// The text between backquotes, which holds code between braces.
    Back,
}

const OPENS: [Open; 6] = [
    Open::Code,
    Open::Comment,
    Open::Long,
    Open::Single,
    Open::Double,
    Open::Back,
];

/// What a line leaves to the next one, in the 32 bits that the kit keeps: 3 for what is open, 14 for
/// the `=` of its brackets (a line that is coloured has no more than 10,000 bytes), and 15 for the
/// holes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct State {
    open: Open,
    level: u32,
    holes: Holes,
}

const LEVEL_AT: u32 = 3;
const HOLES_AT: u32 = 17;

impl State {
    fn of(kept: LineState) -> Self {
        Self {
            open: (OPENS.get((kept & 0b111) as usize).copied()).unwrap_or_default(),
            level: kept >> LEVEL_AT & 0x3fff,
            holes: Holes(kept >> HOLES_AT),
        }
    }

    fn kept(self) -> LineState {
        let open = OPENS.iter().position(|open| *open == self.open);
        open.unwrap_or(0) as u32 | self.level.min(0x3fff) << LEVEL_AT | self.holes.0 << HOLES_AT
    }
}

/// The code inside the texts between backquotes, one in the other: how many braces are open in each,
/// on 5 bits, the innermost first. Three are followed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Holes(u32);

impl Holes {
    const FULL: u32 = 0b11111;

    fn has_room(self) -> bool {
        self.0 >> 10 == 0
    }

    fn begin(&mut self) {
        self.0 = self.0 << 5 | 1;
    }

    /// A brace opens in the code.
    fn open(&mut self) {
        if self.0 != 0 && self.0 & Self::FULL < Self::FULL {
            self.0 += 1;
        }
    }

    /// A brace closes in the code. Whether that ends the hole.
    fn close(&mut self) -> bool {
        if self.0 == 0 {
            return false;
        }
        self.0 -= 1;
        let is_over = self.0 & Self::FULL == 0;
        if is_over {
            self.0 >>= 5;
        }
        is_over
    }
}

/// What was read just before a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Before {
    Dot,
    /// `:`, before a method or a type.
    Colon,
    /// `::`, `->` or `type`.
    Type,
    Other,
}

/// How a text between quotes ends in a line.
enum End {
    Closed,
    /// `{`, in a text between backquotes.
    Hole,
    /// It goes on in the next line.
    Open,
    /// The line ends, and the text with it.
    Cut,
}

/// The colours of a line, from what the one above left.
pub fn colour(line: &str, begins: LineState) -> Coloured {
    let bytes = line.as_bytes();
    let mut state = State::of(begins);
    let mut inks: Vec<(Range<usize>, Ink)> = Vec::new();
    let mut before = Before::Other;
    // Where what is open began in this line, and what is still to read of it.
    let (mut from, mut at) = (0, 0);
    let mut paint = |range: Range<usize>, ink| {
        if !range.is_empty() {
            inks.push((range, ink));
        }
    };
    loop {
        match state.open {
            Open::Code => {}
            Open::Comment | Open::Long => {
                let end = after_long(bytes, at, state.level);
                let ink = match state.open {
                    Open::Comment => Ink::Comment,
                    _ => Ink::String,
                };
                paint(from..end.unwrap_or(bytes.len()), ink);
                let Some(end) = end else { break };
                (state.open, state.level) = (Open::Code, 0);
                at = end;
            }
            Open::Single | Open::Double | Open::Back => {
                let (end, how) = after_quoted(bytes, at, state);
                paint(from..end, Ink::String);
                at = end;
                match how {
                    End::Closed => state.open = Open::Code,
                    End::Hole => {
                        state.holes.begin();
                        state.open = Open::Code;
                        at += 1;
                    }
                    End::Open => break,
                    End::Cut => {
                        state.open = Open::Code;
                        break;
                    }
                }
                before = Before::Other;
            }
        }
        let Some(&byte) = bytes.get(at) else { break };
        from = at;
        let next = bytes.get(at + 1).copied();
        let was = std::mem::replace(&mut before, Before::Other);
        match byte {
            b'-' if next == Some(b'-') => match level_of(bytes, at + 2) {
                Some(level) => {
                    (state.open, state.level) = (Open::Comment, level);
                    at += level as usize + 4;
                }
                None => {
                    paint(at..bytes.len(), Ink::Comment);
                    break;
                }
            },
            b'[' => match level_of(bytes, at) {
                Some(level) => {
                    (state.open, state.level) = (Open::Long, level);
                    at += level as usize + 2;
                }
                None => at += 1,
            },
            b'\'' | b'"' | b'`' => {
                state.open = match byte {
                    b'\'' => Open::Single,
                    b'"' => Open::Double,
                    _ => Open::Back,
                };
                at += 1;
            }
            b'{' => {
                state.holes.open();
                at += 1;
            }
            b'}' => {
                if state.holes.close() {
                    // The text goes on after the brace.
                    state.open = Open::Back;
                    from = at + 1;
                }
                at += 1;
            }
            b'-' if next == Some(b'>') => {
                before = Before::Type;
                at += 2;
            }
            b':' if next == Some(b':') => {
                before = Before::Type;
                at += 2;
            }
            b':' => {
                before = Before::Colon;
                at += 1;
            }
            b'0'..=b'9' => {
                at = after_number(bytes, at);
                paint(from..at, Ink::Number);
            }
            b'.' if next.is_some_and(|next| next.is_ascii_digit()) => {
                at = after_number(bytes, at);
                paint(from..at, Ink::Number);
            }
            b'.' => {
                let dots = bytes[at..].iter().take_while(|byte| **byte == b'.');
                let dots = dots.count();
                if dots == 1 {
                    before = Before::Dot;
                }
                at += dots;
            }
            byte if is_of_name(byte) => {
                let rest = bytes[at..].iter();
                at += rest.take_while(|byte| is_of_name(**byte)).count();
                let name = &line[from..at];
                let ink = ink_of(name, was, &bytes[at..]);
                if let Some(ink) = ink {
                    paint(from..at, ink);
                }
                if ink == Some(Ink::Keyword) && name == "type" {
                    before = Before::Type;
                }
            }
            _ => {
                at += 1;
                // What is between a sign and its name changes nothing.
                if byte.is_ascii_whitespace() {
                    before = was;
                }
            }
        }
    }
    Coloured {
        inks,
        then: state.kept(),
    }
}

fn is_of_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 128
}

fn ink_of(name: &str, before: Before, after: &[u8]) -> Option<Ink> {
    let blank = after.iter().take_while(|byte| byte.is_ascii_whitespace());
    let after = &after[blank.count()..];
    let next = after.first().copied();
    let is_called =
        matches!(next, Some(b'(' | b'"' | b'\'' | b'`' | b'{')) || level_of(after, 0).is_some();
    let is_constant = name.len() > 1
        && name.starts_with(|first: char| first.is_ascii_uppercase())
        && (name.bytes()).all(|it| it.is_ascii_uppercase() || it.is_ascii_digit() || it == b'_');
    let of_value = match (is_called, is_constant) {
        (true, _) => Some(Ink::Function),
        (false, true) => Some(Ink::Constant),
        (false, false) => None,
    };
    if before == Before::Dot {
        return of_value;
    }
    // Those that are names like others anywhere else.
    let is_before_name = next.is_some_and(|next| is_of_name(next) && !next.is_ascii_digit());
    match name {
        "true" | "false" | "nil" => return Some(Ink::Constant),
        "type" if is_before_name => return Some(Ink::Keyword),
        "export" if after.starts_with(b"type") => return Some(Ink::Keyword),
        "continue" if is_before_name || matches!(next, None | Some(b';' | b'-')) => {
            return Some(Ink::Keyword);
        }
        _ if KEYWORDS.contains(&name) => return Some(Ink::Keyword),
        _ => {}
    }
    match before {
        Before::Type => Some(Ink::Type),
        Before::Colon if !is_called => Some(Ink::Type),
        _ if TYPES.contains(&name) && !is_called && !matches!(next, Some(b'.' | b':')) => {
            Some(Ink::Type)
        }
        _ => of_value,
    }
}

/// How many `=` are in the two brackets that begin a long text. None when none begins there.
fn level_of(bytes: &[u8], at: usize) -> Option<u32> {
    let inside = bytes.get(at..)?.strip_prefix(b"[")?;
    let level = inside.iter().take_while(|byte| **byte == b'=').count();
    (inside.get(level) == Some(&b'[')).then_some(level as u32)
}

/// Where a long text ends, its brackets included.
fn after_long(bytes: &[u8], from: usize, level: u32) -> Option<usize> {
    let mut at = from;
    loop {
        at += bytes.get(at..)?.iter().position(|byte| *byte == b']')? + 1;
        let signs = bytes[at..].iter().take_while(|byte| **byte == b'=');
        let signs = signs.count();
        at += signs;
        if signs == level as usize && bytes.get(at) == Some(&b']') {
            return Some(at + 1);
        }
    }
}

/// Where a text between quotes ends in this line, its quote included, and how.
fn after_quoted(bytes: &[u8], from: usize, state: State) -> (usize, End) {
    let quote = match state.open {
        Open::Single => b'\'',
        Open::Double => b'"',
        _ => b'`',
    };
    let is_back = quote == b'`';
    let mut at = from;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => {
                let after = &bytes[at + 1..];
                let blank = after.strip_prefix(b"z").unwrap_or(after);
                // `\` keeps the end of the line, and `\z` leaves out all the blanks.
                let is_kept = match after.len() == blank.len() {
                    true => matches!(after, b"" | b"\r"),
                    false => blank.iter().all(u8::is_ascii_whitespace),
                };
                if is_kept {
                    return (bytes.len(), End::Open);
                }
                at += 1;
                // Not in the middle of a character.
                if after.first().is_some_and(u8::is_ascii) {
                    at += 1;
                }
            }
            b'{' if is_back && state.holes.has_room() => return (at, End::Hole),
            _ if byte == quote => return (at + 1, End::Closed),
            _ => at += 1,
        }
    }
    let how = if is_back { End::Open } else { End::Cut };
    (bytes.len(), how)
}

/// Where a number ends: `1_000`, `0xff`, `0b101`, `1.5e-3`. The two dots of `1..2` join two texts.
fn after_number(bytes: &[u8], from: usize) -> usize {
    let is_plain = !matches!(bytes.get(from + 1), Some(b'x' | b'X' | b'b' | b'B'));
    let mut has_dot = false;
    let mut at = from;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'e' | b'E' if is_plain => {
                at += 1;
                if matches!(bytes.get(at), Some(b'+' | b'-')) {
                    at += 1;
                }
            }
            b'.' if !has_dot && bytes.get(at + 1) != Some(&b'.') => {
                has_dot = true;
                at += 1;
            }
            byte if byte.is_ascii_alphanumeric() || byte == b'_' => at += 1,
            _ => break,
        }
    }
    at
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    /// What has an ink in a text, line after line.
    fn inks(text: &str) -> Vec<(&str, Ink)> {
        let mut then = 0;
        let mut all = Vec::new();
        for line in text.split('\n') {
            let coloured = colour(line, then);
            then = coloured.then;
            let inks = coloured.inks.into_iter();
            all.extend(inks.map(|(range, ink)| (&line[range], ink)));
        }
        all
    }

    /// Those of one ink.
    fn of(ink: Ink, text: &str) -> Vec<&str> {
        let all = inks(text).into_iter().filter(|(_, it)| *it == ink);
        all.map(|(what, _)| what).collect()
    }

    #[test]
    fn the_words_of_luau_have_their_colours() {
        let text = "--!strict\nlocal function high(a: number, b): Size?\n\
                    \x20   if not a then return nil end\n\
                    \x20   return ka.box(MOST_WIDE, a.size) :: Mesh\nend";
        assert_eq!(
            inks(text),
            [
                ("--!strict", Ink::Comment),
                ("local", Ink::Keyword),
                ("function", Ink::Keyword),
                ("high", Ink::Function),
                ("number", Ink::Type),
                ("Size", Ink::Type),
                ("if", Ink::Keyword),
                ("not", Ink::Keyword),
                ("then", Ink::Keyword),
                ("return", Ink::Keyword),
                ("nil", Ink::Constant),
                ("end", Ink::Keyword),
                ("return", Ink::Keyword),
                ("box", Ink::Function),
                ("MOST_WIDE", Ink::Constant),
                ("Mesh", Ink::Type),
                ("end", Ink::Keyword),
            ]
        );
        assert_eq!(of(Ink::Function, "a:push(1) f'x' g{} h [[x]]").len(), 4);
        let types = "export type Leg = { high: number }\nlocal f: (string) -> Leg";
        assert_eq!(of(Ink::Keyword, types), ["export", "type", "local"]);
        let names = ["Leg", "number", "string", "Leg"];
        assert_eq!(of(Ink::Type, types), names);
        // Names like others, out of their place.
        let plain = "type = 1 continue = 2 a.type = a.continue string.format";
        assert!(of(Ink::Keyword, plain).is_empty() && of(Ink::Type, plain).is_empty());
        assert_eq!(of(Ink::Keyword, "continue"), ["continue"]);
    }

    #[test]
    fn numbers_are_read_to_their_end() {
        let text = "1 1_000.5 0xFF_e 0b1010 1.5e-3 .5 1e+2 a1 1..2 0xe+1";
        let expected = [
            "1", "1_000.5", "0xFF_e", "0b1010", "1.5e-3", ".5", "1e+2", "1", "2", "0xe", "1",
        ];
        assert_eq!(of(Ink::Number, text), expected);
    }

    #[test]
    fn texts_and_comments_go_on_from_a_line_to_the_next() {
        let strings = |text| of(Ink::String, text);
        assert_eq!(strings(r#"a = 'it\'s' .. "b" c"#), [r"'it\'s'", "\"b\""]);
        // One that is not closed ends with its line.
        assert_eq!(strings("'a\nlocal b"), ["'a"]);
        assert_eq!(strings("'a\\\nb' c"), ["'a\\", "b'"]);
        assert_eq!(strings("'a\\z  \n  b' c"), ["'a\\z  ", "  b'"]);
        assert_eq!(strings("[[a\n]=] b\n]] c"), ["[[a", "]=] b", "]]"]);
        assert_eq!(strings("[=[a]]\n]==]\n]=] c"), ["[=[a]]", "]==]", "]=]"]);
        let comments = |text| of(Ink::Comment, text);
        assert_eq!(comments("--[[ a\nb ]] c"), ["--[[ a", "b ]]"]);
        assert_eq!(
            comments("--[==[ a ]] ]==] c -- d"),
            ["--[==[ a ]] ]==]", "-- d"]
        );
        assert_eq!(comments("a --[ b\nc"), ["--[ b"]);
        assert_eq!(comments("a[b[1]] - -c"), [""; 0]);
    }

    #[test]
    fn the_code_inside_a_text_has_its_own_colours() {
        let text = "`a {f({1})} b {`c {2}\n d`} e` g";
        assert_eq!(
            inks(text),
            [
                ("`a ", Ink::String),
                ("f", Ink::Function),
                ("1", Ink::Number),
                (" b ", Ink::String),
                ("`c ", Ink::String),
                ("2", Ink::Number),
                (" d`", Ink::String),
                (" e`", Ink::String),
            ]
        );
        assert_eq!(of(Ink::String, r"`a \{ b`"), [r"`a \{ b`"]);
    }

    #[test]
    fn a_hostile_text_is_coloured_all_the_same() {
        let pieces = [
            "'",
            "\"",
            "`",
            "{",
            "}",
            "[[",
            "]]",
            "[=[",
            "]=]",
            "--",
            "--[[",
            "\\",
            "\\z",
            "é",
            "\u{1f600}",
            "0x",
            "1e",
            ".",
            "..",
            ":",
            "::",
            "type ",
            "a",
            " ",
            "\r",
            "\0",
            "->",
        ];
        let mut seed = 7_u32;
        let mut states = vec![0, u32::MAX, 0b110, 0b111];
        for round in 0..4000 {
            let mut line = String::new();
            for _ in 0..round % 23 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                line.push_str(pieces[(seed >> 16) as usize % pieces.len()]);
            }
            let begins = states[round % states.len()];
            let Coloured { inks, then } = colour(&line, begins);
            let mut last = 0;
            for (range, _) in inks {
                assert!(range.start >= last && range.start < range.end, "{line:?}");
                assert!(line.get(range.clone()).is_some(), "{line:?}: {range:?}");
                last = range.end;
            }
            if states.len() < 200 {
                states.push(then);
            }
        }
        // The longest line that the kit asks for, of what is read ahead.
        let start = Instant::now();
        for piece in [
            "[=", "]=", "--[", "`{", "\\z ", "a ", "[[", "1.", "type ", "{",
        ] {
            let line = piece.repeat(10_000 / piece.len());
            for begins in [0, 1, 2, 3, 5] {
                colour(&line, begins);
            }
        }
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
