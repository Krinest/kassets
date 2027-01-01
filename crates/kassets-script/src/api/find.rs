//! Finds a function by what somebody writes of it.

use super::{FUNCTIONS, Function, On};
use crate::words::{LATER, nearest, quoted};

/// The function of that name: `box`, `ka.box` or `:move`. `point` is that of `ka`, and `:point` the one on
/// a part. The name of something that only one function takes finds it too. Otherwise a sentence, with
/// the names that may be the right ones.
pub fn find(written: &str) -> Result<&'static Function, String> {
    let name = written.rsplit(['.', ':']).next().unwrap_or(written);
    let is_on_thing = written.contains(':');
    let named = || FUNCTIONS.iter().filter(|it| it.name == name);
    let meant = named().find(|it| (it.on != On::Ka) == is_on_thing);
    if let Some(function) = meant.or_else(|| named().next()) {
        return Ok(function);
    }
    let takes = |function: &&Function| function.entries().any(|entry| entry.name == name);
    let all: Vec<_> = FUNCTIONS.iter().filter(takes).collect();
    match all[..] {
        [function] => return Ok(function),
        [] => {}
        [ref before @ .., last] => {
            let before: Vec<_> = before.iter().map(|it| it.called()).collect();
            let (before, last) = (before.join(", "), last.called());
            return Err(format!(
                "{} is taken by {before} and {last}: ask for one of them",
                quoted(name)
            ));
        }
    }
    let known = FUNCTIONS.iter().map(|it| it.name);
    let near = nearest(name, known).or_else(|| {
        let entries = FUNCTIONS.iter().flat_map(Function::entries);
        nearest(name, entries.map(|entry| entry.name))
    });
    let which = match near {
        Some(near) => format!(": {near:?}?"),
        None if name.is_empty() => ": `ka api` says them all".to_owned(),
        None => LATER.to_owned(),
    };
    Err(format!("there is no function {}{which}", quoted(written)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_is_found_by_what_is_written_of_it() {
        for (written, called) in [
            ("box", "ka.box"),
            ("ka.box", "ka.box"),
            ("move", ":move"),
            (":move", ":move"),
            ("shape:move", ":move"),
            ("point", "ka.point"),
            ("ka.point", "ka.point"),
            (":point", ":point"),
            ("part:point", ":point"),
            // `ka.model` takes one too.
            ("make", ":make"),
            ("material", "ka.material"),
            ("taper", "ka.ring"),
        ] {
            assert_eq!(find(written).unwrap().called(), called, "{written}");
        }
        for (written, why) in [
            ("bxo", "there is no function \"bxo\": \"box\"?"),
            ("ka.bxo", "there is no function \"ka.bxo\": \"box\"?"),
            ("tapper", "there is no function \"tapper\": \"taper\"?"),
            (
                "sides",
                "\"sides\" is taken by ka.turned and ka.ring: ask for one of them",
            ),
            (
                "cylinder",
                "there is no function \"cylinder\": it may be of a later Kassets, `ka update` installs it",
            ),
            ("", "there is no function \"\": `ka api` says them all"),
        ] {
            assert_eq!(find(written).unwrap_err(), why, "{written}");
        }
    }
}
