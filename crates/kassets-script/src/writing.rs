//! The settings that are tried, written in the text of their script. The text says where a value may
//! be, and only a run says whether it was the right place: a text is taken when it gives, by itself,
//! the settings and the model that were tried. No file is written here.

use std::cell::Cell;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use kassets_core::changes::{Choices, Given};
use kassets_core::scripts::values::{put, values};
use kassets_core::trust::Runnable;

use crate::{Asked, Files, Limits, Made, ScriptError, ScriptErrorKind, Stop, model};

/// Once it took so long, or so many runs, what is still to be tried is left.
const LONGEST: Duration = Duration::from_secs(10);
const MOST_RUNS: usize = 40;

/// A text that says itself what was tried.
#[derive(Clone, Debug, PartialEq)]
pub struct Inscribed {
    pub text: Arc<str>,
    /// The settings that it says, in the order of the script: they need no trial any more.
    pub written: Vec<String>,
    /// Those that it does not: their value is computed, comes from another script, or cannot be
    /// changed without changing something else.
    pub left: Vec<String>,
}

/// Puts what is tried of the settings of a script in `text`, which stands for what its file holds.
/// The other texts are those of `script`. What the script does not take as it is stays tried, and is
/// in neither list.
///
/// It runs the script several times. An error is one of the script as it was before.
pub fn inscribe(
    script: &Runnable,
    text: &Arc<str>,
    tried: &Choices,
    limits: &Limits,
    stop: &Stop,
) -> Result<Inscribed, ScriptError> {
    let start = Instant::now();
    let made = |text: &Arc<str>, kept: &Choices| {
        let typed = script.typed().with(script.path(), text.clone());
        let asked = Asked {
            kept: kept.clone(),
            ..Asked::default()
        };
        let script = script.clone().with(typed);
        model(&script, &asked, limits, stop, &mut Files::default())
    };
    let wanted = made(text, tried)?;
    let settings = wanted.settings.iter();
    let names = settings.map(|chosen| chosen.setting.name.as_str());
    let names: Vec<&str> = names
        .filter(|name| tried.get(name).is_some())
        .filter(|name| !wanted.unmet.iter().any(|unmet| unmet.name == *name))
        .collect();

    let mut now = Writing {
        text: text.clone(),
        kept: tried.clone(),
        written: Vec::new(),
    };
    let runs = Cell::new(0);
    // Whether the text with these values gives what is wanted: it is then the one to go on from.
    let takes = |now: &mut Writing, edits: &[(&str, Range<usize>)]| {
        runs.set(runs.get() + 1);
        let next = now.with(edits, tried);
        let given = match made(&next.text, &next.kept) {
            Ok(given) => given,
            Err(error) if error.kind == ScriptErrorKind::Stopped => return Err(error),
            // What was replaced was something else.
            Err(_) => return Ok(false),
        };
        let is_right = is_same(&wanted, &given, &next.written);
        if is_right {
            *now = next;
        }
        Ok(is_right)
    };

    // All at once, for those that can only be at one place: most often there is nothing else to do.
    let places = values(text);
    let only = |name: &&str| {
        let mut all = places.iter().filter(|place| place.setting == *name);
        let place = all.next().filter(|_| all.next().is_none())?;
        Some((*name, place.at.clone()))
    };
    let sure: Vec<_> = names.iter().filter_map(only).collect();
    if sure.len() > 1 {
        takes(&mut now, &sure)?;
    }
    // Then one by one, each place of a name until one is right.
    for name in &names {
        let is_written = |now: &Writing| now.written.iter().any(|it| it == name);
        if is_written(&now) {
            continue;
        }
        let places = values(&now.text).into_iter();
        for place in places.filter(|place| place.setting == *name) {
            if runs.get() == MOST_RUNS || start.elapsed() > LONGEST {
                break;
            }
            if takes(&mut now, &[(*name, place.at)])? {
                break;
            }
        }
    }
    let (written, left) = names
        .into_iter()
        .map(str::to_owned)
        .partition(|name| now.written.contains(name));
    Ok(Inscribed {
        text: now.text,
        written,
        left,
    })
}

/// A text on the way, and what is still tried over it.
struct Writing {
    text: Arc<str>,
    kept: Choices,
    written: Vec<String>,
}

impl Writing {
    fn with(&self, edits: &[(&str, Range<usize>)], tried: &Choices) -> Self {
        let mut kept = self.kept.clone();
        let mut written = self.written.clone();
        let mut values: Vec<(Range<usize>, &Given)> = Vec::new();
        for (name, at) in edits {
            if let Some(value) = tried.get(name) {
                values.push((at.clone(), value));
                kept.put(name, None, &[]);
                written.push((*name).to_owned());
            }
        }
        Self {
            text: put(&self.text, &values).into(),
            kept,
            written,
        }
    }
}

/// Whether two runs give the same settings and the same model, but that the second script says
/// itself the values of those that are written.
fn is_same(wanted: &Made, given: &Made, written: &[String]) -> bool {
    let settings = wanted.settings.iter().map(|chosen| {
        let mut chosen = chosen.clone();
        if written.contains(&chosen.setting.name) {
            chosen.setting.written = chosen.value.clone();
        }
        chosen
    });
    settings.eq(given.settings.iter().cloned()) && wanted.reading.model == given.reading.model
}
