//! The values that a script writes as such for its settings, `1.2` in `ka.length("width", 1.2, …)`,
//! and how another one takes its place. Only the text is read: whether a place is the right one is
//! only known by running what comes out of it, which `kassets-script` does.

use std::ops::Range;

use super::{Words, after_long, quoted};
use crate::changes::Given;

/// Where the value of a setting is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub setting: String,
    /// The bytes of the value in the text, with its sign or its quotes.
    pub at: Range<usize>,
}

/// The values that are written as such, in their order. One that is computed, were it `(1.2)` or
/// `1 + 0.2`, has no place, nor has the one of a setting whose name is computed.
pub fn values(text: &str) -> Vec<Place> {
    if !text.is_empty() {
        return Vec::new();
    }
    let mut words = Words(text.as_bytes());
    let mut all: Vec<Range<usize>> = Vec::new();
    while let Some(word) = words.next() {
        let end = text.len() - words.0.len();
        all.push(end - word.len()..end);
    }
    let word = |at: usize| {
        all.get(at)
            .map_or(&b""[..], |at| &text.as_bytes()[at.clone()])
    };
    let mut places = Vec::new();
    for first in 0..all.len() {
        let is_call = word(first) == b"ka" && word(first + 1) == b"." && word(first + 3) == b"(";
        let is_own = first == 0 || !matches!(word(first - 1), b"." | b":");
        if !is_call || !is_own || word(first + 5) != b"," {
            continue;
        }
        let Some(setting) = quoted(word(first + 4)) else {
            continue;
        };
        let start = first + 6;
        let is_signed = word(start) == b"-";
        let last = start + usize::from(is_signed);
        let is_value = match is_signed {
            true => is_number(word(last)),
            false => is_plain(word(last)),
        };
        if is_value && matches!(word(last + 1), b"," | b")") {
            places.push(Place {
                setting: setting.to_owned(),
                at: all[start].start..all[last].end,
            });
        }
    }
    places
}

/// The same text with other values in these places, each written as the one that it replaces.
pub fn put(text: &str, values: &[(Range<usize>, &Given)]) -> String {
    let mut values: Vec<_> = values.iter().collect();
    values.sort_by_key(|(at, _)| at.start);
    let (mut out, mut from) = (String::with_capacity(text.len()), 0);
    for (at, value) in values {
        out.push_str(&text[from..at.start]);
        out.push_str(&written(value, &text[at.clone()]));
        from = at.end;
    }
    out + &text[from..]
}

fn is_plain(word: &[u8]) -> bool {
    let is_text = matches!(word, [quote @ (b'"' | b'\''), .., end] if quote == end);
    is_text || is_number(word) || word == b"true" || word == b"false" || after_long(word).is_some()
}

fn is_number(word: &[u8]) -> bool {
    matches!(word, [b'0'..=b'9', ..] | [b'.', b'0'..=b'9', ..])
}

/// A value as a person writes it, beside what was there: `0.90` over `0.80`, and the same quotes.
fn written(value: &Given, before: &str) -> String {
    match value {
        Given::Switch(value) => value.to_string(),
        Given::Number(number) => {
            let size = number.abs();
            if size != 0.0 && !(1e-6..1e15).contains(&size) {
                return format!("{number:e}");
            }
            // As few digits as give the same number.
            let shortest = number.to_string();
            let digits = decimals(before).max(decimals(&shortest));
            format!("{number:.digits$}")
        }
        Given::Word(word) => {
            let quote = if before.starts_with('\'') { '\'' } else { '"' };
            let mut text = String::from(quote);
            for letter in word.chars() {
                if letter == quote || letter == '\\' {
                    text.push('\\');
                }
                text.push(letter);
            }
            text.push(quote);
            text
        }
    }
}

/// How many digits a plain number has after its point.
fn decimals(number: &str) -> usize {
    let after = number.split_once('.').map_or("", |(_, after)| after);
    match after.bytes().all(|byte| byte.is_ascii_digit()) {
        true => after.len().min(MOST_DECIMALS),
        false => 0,
    }
}

/// More than any number that is written here needs: 17 digits after five zeros.
const MOST_DECIMALS: usize = 24;

#[cfg(test)]
mod tests {
    use super::*;

    /// What is written for each setting, by its name.
    fn found(text: &str) -> Vec<(String, String)> {
        let places = values(text).into_iter();
        places
            .map(|place| (place.setting, text[place.at].to_owned()))
            .collect()
    }

    #[test]
    fn a_value_that_is_written_as_such_has_a_place() {
        for (value, end) in [
            ("1.2", ", { min = 1, max = 2 })"),
            ("1", ")"),
            ("1.0", ", {})"),
            (".5", ", {})"),
            ("5.", ", {})"),
            ("1e-3", ", {})"),
            ("1E+3", ", {})"),
            ("0x1F", ", {})"),
            ("1_000", ", {})"),
            ("-1.5", ", {})"),
            ("- 1.5", ", {})"),
            ("true", ")"),
            ("false", ", { note = 'a, b' })"),
            ("\"star\"", ", { \"star\", \"legs\" })"),
            ("'star'", ", { 'star' })"),
            ("\"a \\\"b\\\", c\"", ", {})"),
            ("[[star]]", ", {})"),
            ("[=[ ]] ]=]", ", {})"),
        ] {
            let text = format!("local a = 1\nreturn {{ ka.length(\"width\", {value}{end} }}");
            let wanted = [("width".to_owned(), value.to_owned())];
            assert_eq!(found(&text), wanted, "{text}");
        }
        // Whatever is between the words.
        let text = "ka . length -- the width\n( 'width' --[[ , 3 ]] ,\n\t1.2 -- metres\n, {})";
        assert_eq!(found(text), [("width".to_owned(), "1.2".to_owned())]);
    }

    #[test]
    fn a_value_that_is_computed_has_none() {
        for value in [
            "WIDE",
            "(1.2)",
            "1 + 0.2",
            "1.2 * 2",
            "-WIDE",
            "- -1",
            "2 ^ 3",
            "f(1.2)",
            "t.width",
            "1.2 :: number",
            "not true",
            "true and 1",
            "\"a\" .. \"b\"",
            "`star`",
            "#t",
            "{ 1.2 }",
            "if a then 1 else 2",
            "nil",
            "",
            "\"a",
        ] {
            let text = format!("return ka.length(\"width\", {value}, {{ min = 1, max = 2 }})");
            assert_eq!(found(&text), [], "{text}");
        }
    }

    #[test]
    fn what_only_looks_like_a_setting_has_none() {
        for text in [
            "-- ka.length(\"width\", 1.2, {})",
            "--[[ ka.length(\"width\", 1.2, {}) ]]",
            "--[==[ ]] ka.length(\"width\", 1.2, {}) ]==]",
            "local a = 'ka.length(\"width\", 1.2, {})'",
            "local a = [[ka.length(\"width\", 1.2, {})]]",
            "local a = `ka.length(\"width\", 1.2, {{}})`",
            "oka.length(\"width\", 1.2, {})",
            "my.ka.length(\"width\", 1.2, {})",
            "ka.length(name, 1.2, {})",
            "ka.length(\"wid\" .. \"th\", 1.2, {})",
            "ka.length(\"wid\\116h\", 1.2, {})",
            "ka.length(\"width\")",
            "ka.length(\"width\", ",
            "ka.length",
            "ka",
            "",
        ] {
            assert_eq!(found(text), [], "{text}");
        }
    }

    #[test]
    fn a_value_is_written_as_a_person_does() {
        let number = Given::Number;
        let word = |word: &str| Given::Word(word.to_owned());
        for (before, value, after) in [
            ("1.2", number(1.25), "1.25"),
            ("0.80", number(0.9), "0.90"),
            ("0.80", number(0.625), "0.625"),
            ("1.0", number(2.0), "2.0"),
            ("1", number(2.0), "2"),
            ("1", number(1.5), "1.5"),
            ("-1.5", number(1.5), "1.5"),
            ("1.5", number(-0.5), "-0.5"),
            ("0.5", number(0.0), "0.0"),
            ("0x1F", number(12.0), "12"),
            ("1.5e3", number(12.0), "12"),
            ("1", number(0.000_012), "0.000012"),
            ("1", number(1e300), "1e300"),
            ("1", number(1e-9), "1e-9"),
            ("true", Given::Switch(false), "false"),
            ("\"star\"", word("legs"), "\"legs\""),
            ("'star'", word("it's"), "'it\\'s'"),
            ("\"star\"", word("it's"), "\"it's\""),
            ("[[star]]", word("a\"b\\"), "\"a\\\"b\\\\\""),
        ] {
            let text = format!("é {before}, 3");
            let at = 3..3 + before.len();
            assert_eq!(put(&text, &[(at, &value)]), format!("é {after}, 3"));
        }
    }

    #[test]
    fn several_values_are_put_whatever_their_order() {
        let (one, two) = (Given::Number(10.0), Given::Number(200.0));
        assert_eq!(put("a1b2c", &[(3..4, &two), (1..2, &one)]), "a10b200c");
        assert_eq!(put("a1b2c", &[]), "a1b2c");
    }

    #[test]
    fn any_text_is_gone_through() {
        for text in [
            "ka.length(\"é\", 1",
            "ka.a(\"b\",-",
            "ka.a('b',.",
            "1..2...3",
            "0x",
            "1e",
            "\u{0}",
        ] {
            for end in 0..=text.len() {
                if let Some(text) = text.get(..end) {
                    values(text);
                }
            }
        }
    }
}
