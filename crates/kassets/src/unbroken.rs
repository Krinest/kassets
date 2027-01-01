//! The parts of a script that are not broken into pieces, by why: a reason that hundreds of them share is said
//! once.

use std::collections::HashMap;

use kassets_core::solids::grouped;

use crate::wanted::listed;

/// The most that are named of those that share a reason: three and how many more, or four.
const MOST_NAMED: usize = 4;

/// Why some parts are not broken.
pub struct Reason<'a> {
    /// By their paths.
    pub parts: Vec<&'a str>,
    /// What its sentence has before its first number, between each two, and after the last one.
    words: Vec<&'a str>,
    /// Its numbers, the least and the most of all the parts.
    numbers: Vec<[&'a str; 2]>,
}

impl Reason<'_> {
    /// Its sentence, with how far each number goes from one part to another.
    pub fn why(&self) -> String {
        let mut said = String::new();
        for (words, [least, most]) in self.words.iter().zip(&self.numbers) {
            said.push_str(words);
            said.push_str(least);
            if least != most {
                said.push_str(" to ");
                said.push_str(most);
            }
        }
        said.push_str(self.words[self.numbers.len()]);
        said
    }

    /// What is said of all of them, `what` being what they do or cannot do.
    pub fn said(&self, what: &str) -> String {
        if let [part] = self.parts[..] {
            return format!("{part:?} {what}: {}", self.why());
        }
        let named: Vec<String> = self.parts.iter().map(|it| format!("{it:?}")).collect();
        let named: Vec<&str> = named.iter().map(String::as_str).collect();
        format!(
            "{} parts {what}: {}. For each: {}",
            grouped(named.len() as u64),
            listed(&named, MOST_NAMED),
            self.why()
        )
    }
}

/// The parts of these paths, for a sentence that is true of each of them: they are not named when they are `all` that
/// there are.
pub fn which(paths: &[String], all: usize) -> String {
    if paths.len() > 1 && paths.len() == all {
        return format!("all {} parts", grouped(all as u64));
    }
    let named: Vec<String> = paths.iter().map(|it| format!("{it:?}")).collect();
    let named: Vec<&str> = named.iter().map(String::as_str).collect();
    listed(&named, MOST_NAMED)
}

/// The reasons of these parts, in the order of the first of each, from the path of each one and its sentence. Two
/// sentences that only differ by their numbers are one reason: that a part holds 2 shapes, and another 3.
pub fn reasons<'a>(parts: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<Reason<'a>> {
    let mut reasons: Vec<Reason<'a>> = Vec::new();
    let mut known = HashMap::new();
    for (part, why) in parts {
        let (words, numbers) = numbers_apart(why);
        let next = reasons.len();
        let at = *known.entry(words.clone()).or_insert(next);
        if at == next {
            reasons.push(Reason {
                parts: vec![part],
                words,
                numbers: numbers.into_iter().map(|number| [number; 2]).collect(),
            });
            continue;
        }
        let reason = &mut reasons[at];
        reason.parts.push(part);
        for ([least, most], number) in reason.numbers.iter_mut().zip(numbers) {
            if value(number) < value(least) {
                *least = number;
            }
            if value(number) > value(most) {
                *most = number;
            }
        }
    }
    reasons
}

/// The words of a sentence, and the numbers that are between them. A name is quoted, and its digits are no
/// number.
fn numbers_apart(what: &str) -> (Vec<&str>, Vec<&str>) {
    let bytes = what.as_bytes();
    let is_digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    let (mut words, mut numbers) = (Vec::new(), Vec::new());
    let (mut is_quoted, mut is_escaped) = (false, false);
    let (mut from, mut at) = (0, 0);
    while at < bytes.len() {
        match bytes[at] {
            _ if is_escaped => is_escaped = false,
            b'\\' if is_quoted => is_escaped = true,
            b'"' => is_quoted = !is_quoted,
            b'0'..=b'9' if !is_quoted => {
                let start = at;
                // `2,000,000` and `0.25`, and not the point that ends a sentence.
                let is_mark = |at: usize| matches!(bytes.get(at), Some(b',' | b'.'));
                while is_digit(at) || (is_mark(at) && is_digit(at + 1)) {
                    at += 1;
                }
                words.push(&what[from..start]);
                numbers.push(&what[start..at]);
                from = at;
                continue;
            }
            _ => {}
        }
        at += 1;
    }
    words.push(&what[from..]);
    (words, numbers)
}

fn value(number: &str) -> f64 {
    number.replace(',', "").parse().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences_that_differ_by_their_numbers_are_one_reason() {
        let said = |all: &[(&str, &str)]| -> Vec<String> {
            let reasons = reasons(all.iter().copied());
            reasons.iter().map(|it| it.said("stay")).collect()
        };
        let all = [
            ("a", "it holds 10 shapes. Give each its own"),
            ("b", "its shape is open"),
            ("c", "it holds 2 shapes. Give each its own"),
            ("d", "it holds 9 shapes. Give each its own"),
        ];
        let shapes = "3 parts stay: \"a\", \"c\" and \"d\". For each: it holds 2 to 10 shapes. Give each its own";
        let open = "\"b\" stay: its shape is open";
        assert_eq!(said(&all), [shapes, open]);

        // Large and small ones, and one that ends the sentence.
        let all = [
            ("a", "0.25 m of 1,000.5, or 3."),
            ("b", "3 m of 999, or 3."),
        ];
        let wanted =
            "2 parts stay: \"a\" and \"b\". For each: 0.25 to 3 m of 999 to 1,000.5, or 3.";
        assert_eq!(said(&all), [wanted]);
        assert_eq!(said(&[("a", "3"), ("b", "4")]).len(), 1);

        // The digits of a name are not numbers.
        let all = [
            ("a", "it wears \"oak \\\" 1\""),
            ("b", "it wears \"oak \\\" 2\""),
        ];
        assert_eq!(said(&all).len(), 2);
    }
}
