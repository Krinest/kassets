//! What a model is made of, as the window says it: each source once, however it was asked for, with how
//! often it is there and what its occurrences show.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::SharedString;
use kassets_core::facts::{Facts, SourceFacts};
use kassets_core::made_of::MadeWith;

use crate::output::shown;
use crate::script;

/// A model of a script with the settings that make it another one than its script says.
pub struct Source {
    /// `seats/chair.kasset`, or `street.kasset:5` for a model that stays in its script.
    pub name: SharedString,
    /// The same without its folders.
    pub short: SharedString,
    /// Those that differ, with its variant and its detail. None when it is as its script says.
    pub settings: Option<SharedString>,
    /// From the opened folder. That of a file is the file.
    pub script: PathBuf,
    /// That of a model that stays in its script.
    pub line: Option<u32>,
    /// It is a file that a script places.
    pub is_file: bool,
    /// The variant it was given, by the name of its file.
    pub variant: Option<SharedString>,
    /// What gave it back as it is, when it has no occurrence of its own.
    pub given_by: Option<SharedString>,
    /// How many occurrences it has. The whole model is that of the script itself.
    pub times: usize,
    /// The triangles that its first occurrence shows, without those of the occurrences that it holds.
    pub once: usize,
    /// Those of all its occurrences. A triangle is counted for one source only.
    pub in_all: usize,
    /// The rows of its occurrences in the list of the parts.
    pub rows: Vec<usize>,
}

/// A way that a source was asked for: another one may give a setting that this one leaves to the script.
pub struct Asked {
    /// The place of the source.
    pub source: usize,
    /// Every setting of its script, with the value it was made with. Shared by its occurrences.
    pub made_with: Arc<MadeWith>,
}

impl Source {
    fn new(facts: &SourceFacts, all: &[SourceFacts]) -> Self {
        let name = shown(&facts.name());
        let settings = shown(&script::differing(facts));
        let by = facts.by.filter(|_| facts.occurrences == 0);
        Self {
            short: name.rsplit('/').next().unwrap_or(&name).to_owned().into(),
            name: name.into(),
            settings: (!settings.is_empty()).then(|| settings.into()),
            // A file is opened in its tab, as the model of a script.
            script: PathBuf::from(facts.file.as_ref().unwrap_or(&facts.script)),
            line: facts.line.filter(|_| facts.file.is_none()),
            is_file: facts.file.is_some(),
            variant: facts.variant.as_ref().map(|it| it.clone().into()),
            given_by: by.map(|by| shown(&all[by].name()).into()),
            times: 0,
            once: 0,
            in_all: 0,
            rows: Vec::new(),
        }
    }
}

/// The sources of a model, but for the rows of their occurrences, and each way that they were asked for, in
/// the order of the facts. None of them for a file, or for a script that is made of itself alone. `places`
/// has the place of each part, by its path.
pub fn of(facts: &Facts, places: &HashMap<&str, usize>) -> (Vec<Source>, Vec<Asked>) {
    let sources = facts.sources.as_deref().unwrap_or_default();
    if sources.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    // The nearest occurrence around what each part shows, and what each of them shows.
    let mut around: Vec<Option<usize>> = Vec::with_capacity(facts.parts.len());
    let mut own = vec![0; facts.parts.len()];
    for (at, part) in facts.parts.iter().enumerate() {
        // A part comes after the one that holds it.
        let holder = part.parent.as_deref().and_then(|path| places.get(path));
        let nearest = match part.source {
            Some(_) => Some(at),
            None => holder.and_then(|holder| around[*holder]),
        };
        if let Some(nearest) = nearest {
            own[nearest] += part.triangles;
        }
        around.push(nearest);
    }
    let mut all: Vec<Source> = Vec::new();
    let mut asked: Vec<Asked> = Vec::with_capacity(sources.len());
    // Those of one model and one key are one.
    let mut known: HashMap<_, usize> = HashMap::new();
    for one in sources {
        let next = all.len();
        let source = *known
            .entry((&one.script, one.line, &one.file, &one.key))
            .or_insert(next);
        if source == next {
            all.push(Source::new(one, sources));
        } else if one.occurrences > 0 {
            all[source].given_by = None;
        }
        asked.push(Asked {
            source,
            made_with: one.made_with.clone(),
        });
    }
    for (part, own) in facts.parts.iter().zip(own) {
        if let Some(at) = part.source {
            let source = &mut all[asked[at].source];
            if source.times == 0 {
                source.once = own;
            }
            source.times += 1;
            source.in_all += own;
        }
    }
    (all, asked)
}
