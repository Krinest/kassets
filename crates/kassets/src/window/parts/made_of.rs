//! What a model is made of, as the window says it: each source once, with how often it is there and what
//! its occurrences show.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::SharedString;
use kassets_core::facts::{Facts, SourceFacts};
use kassets_core::made_of::MadeWith;

use crate::output::shown;
use crate::script;

/// A model of a script with the settings that it was given.
pub struct Source {
    /// `seats/chair.kasset`, or `street.kasset:5` for a model that stays in its script.
    pub name: SharedString,
    /// The same without its folders.
    pub short: SharedString,
    /// Those that it was given, as the command line writes them. None when it was given none.
    pub settings: Option<SharedString>,
    /// From the opened folder. That of a file is the file.
    pub script: PathBuf,
    /// That of a model that stays in its script.
    pub line: Option<u32>,
    /// It is a file that a script places.
    pub is_file: bool,
    /// The variant it was given, by the name of its file.
    pub variant: Option<SharedString>,
    /// Every setting of its script, with the value it was made with. Shared by its occurrences.
    pub made_with: Arc<MadeWith>,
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

impl Source {
    fn new(facts: &SourceFacts, all: &[SourceFacts]) -> Self {
        let name = shown(&facts.name());
        let settings = shown(&script::given(facts));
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
            made_with: facts.made_with.clone(),
            given_by: by.map(|by| shown(&all[by].name()).into()),
            times: 0,
            once: 0,
            in_all: 0,
            rows: Vec::new(),
        }
    }
}

/// The sources of a model, but for the rows of their occurrences. None of them for a file, or for a script
/// that is made of itself alone. `places` has the place of each part, by its path.
pub fn of(facts: &Facts, places: &HashMap<&str, usize>) -> Vec<Source> {
    let sources = facts.sources.as_deref().unwrap_or_default();
    if sources.len() < 2 {
        return Vec::new();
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
    let all = sources.iter().map(|source| Source::new(source, sources));
    let mut all: Vec<Source> = all.collect();
    for (part, own) in facts.parts.iter().zip(own) {
        if let Some(source) = part.source {
            let source = &mut all[source];
            if source.times == 0 {
                source.once = own;
            }
            source.times += 1;
            source.in_all += own;
        }
    }
    all
}
