//! What was tried on some occurrences of an assembly, and the line that its script needs for it to stay:
//! nothing keeps it. And what the text of its places keeps of one.

use std::collections::BTreeMap;
use std::path::Path;

use kassets_core::changes::{Layers, PieceTried, Said, Settings, TriedVariant};
use kassets_core::facts::{self, SourceFacts};
use kassets_core::made_of::Source;
use kassets_script::{Again, Given};
use serde::Serialize;
use serde_json::Value;

use crate::asked::Opened;
use crate::script::{RESERVED, json, typed};

/// Described in `docs/cli.md`.
#[derive(Serialize)]
pub struct TriedFacts {
    /// The path of the part.
    part: String,
    /// `lamp:make({ high = 4 })`: what the occurrence was given, with what is tried.
    write: String,
    /// Where `:make` is called for it, from the opened folder. None when it is not known.
    script: Option<String>,
    line: Option<u32>,
    /// None when it has the one that the assembly gave.
    variant: Option<TriedVariantFacts>,
    settings: Vec<TriedSetting>,
}

/// The variant of an occurrence that has not the one that the assembly gave, by the names of their files.
/// None is the model without any.
#[derive(Serialize)]
struct TriedVariantFacts {
    value: Option<String>,
    given: Option<String>,
}

/// A setting that has not the value that the assembly made the occurrence with.
#[derive(Serialize)]
struct TriedSetting {
    name: String,
    value: Value,
    /// The one of the assembly.
    given: Value,
    /// The same, as a person reads it.
    #[serde(skip)]
    before: String,
}

/// What the text of the places makes a piece with. Described in `docs/cli.md`.
#[derive(Default, Serialize)]
pub struct KeptFacts {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    settings: BTreeMap<String, Value>,
    /// Its file, or false for none, as the text says it.
    #[serde(skip_serializing_if = "Option::is_none")]
    variant: Option<Value>,
}

impl KeptFacts {
    pub fn of(with: &PieceTried) -> Self {
        let settings = with.settings.iter();
        Self {
            settings: settings
                .map(|(name, value)| (name.to_owned(), facts::json(value)))
                .collect(),
            variant: match &with.variant {
                TriedVariant::AsPlaced => None,
                TriedVariant::Without => Some(false.into()),
                TriedVariant::Named(file) => Some(file.as_str().into()),
            },
        }
    }
}

/// The same, as a person reads it. Empty when it says nothing.
pub fn kept_in_words(with: &PieceTried) -> String {
    let settings = with.settings.iter();
    let settings = settings.map(|(name, value)| format!("{name} = {}", typed(value)));
    let variant = match &with.variant {
        TriedVariant::AsPlaced => None,
        TriedVariant::Without => Some("no variant".to_owned()),
        TriedVariant::Named(file) => Some(format!("variant {file}")),
    };
    settings.chain(variant).collect::<Vec<_>>().join(", ")
}

/// What is set on a part or on a material, as a person reads it. Of a zone, it may be nothing.
pub fn set_in_words(set: &Settings, layers: &Layers) -> String {
    fn one<T>(name: &str, said: Option<&Said<T>>, words: impl Fn(&T) -> String) -> Option<String> {
        said.map(|said| match said {
            Said::AsOpened => format!("{name} as opened"),
            Said::To(value) => format!("{name} {}", words(value)),
        })
    }
    let count = |count: usize, what: &str| match count {
        0 => None,
        1 => Some(format!("1 layer{what}")),
        many => Some(format!("{many} layers{what}")),
    };
    let all = [
        one("texture", set.texture.as_ref(), |worn| {
            let files = worn.files().values().map(|file| file.path());
            files.collect::<Vec<_>>().join(" + ")
        }),
        one("pattern", set.pattern.as_ref(), |it| {
            format!("{} m", it.get())
        }),
        one("tint", set.tint.as_ref(), ToString::to_string),
        one("roughness", set.roughness.as_ref(), |it| {
            it.get().to_string()
        }),
        one("metallic", set.metallic.as_ref(), |it| it.get().to_string()),
        set.hidden.then(|| "hidden".to_owned()),
        count(layers.list.len(), ""),
        count(layers.without.len(), " taken away"),
    ];
    all.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

impl TriedFacts {
    /// By their keys.
    pub fn of(opened: &Opened) -> Vec<Self> {
        let tried = opened.tried.iter();
        let tried = tried.filter_map(|(key, again)| Self::of_one(opened, key, again));
        tried.collect()
    }

    fn of_one(opened: &Opened, key: &str, again: &Again) -> Option<Self> {
        let ranks = opened.made_of.parts.get(again.part)?.as_ref()?;
        let source = opened.made_of.sources.get(*ranks.first()?)?;
        let script = again.at.and_then(|at| {
            let ran = opened.lines.as_ref()?.scripts().get(at.script as usize)?;
            Some((facts::relative(&opened.folder, &ran.path), at.line))
        });
        let both = again.tried.values.iter().zip(&again.given.values);
        let settings = again.tried.settings.iter().zip(both);
        let settings = settings.filter(|(_, (now, before))| now.value != before.value);
        let settings = settings.map(|(setting, (now, before))| TriedSetting {
            name: setting.name.clone(),
            value: json(&setting.kind, &now.value),
            given: json(&setting.kind, &before.value),
            before: typed(&before.value),
        });
        let variant = (again.variant != again.given_variant).then(|| TriedVariantFacts {
            value: again.variant.clone(),
            given: again.given_variant.clone(),
        });
        Some(Self {
            part: key.to_owned(),
            write: call(source),
            line: script.as_ref().map(|(_, line)| *line),
            script: script.map(|(script, _)| script),
            variant,
            settings: settings.collect(),
        })
    }

    fn place(&self) -> String {
        match (&self.script, self.line) {
            (Some(script), Some(line)) => format!("{script}:{line}"),
            _ => String::new(),
        }
    }

    /// What to write, and where.
    pub fn line(&self) -> String {
        match self.place().as_str() {
            "" => self.write.clone(),
            place => format!("{} in {place}", self.write),
        }
    }

    /// The cells of its row in the text of `inspect`.
    pub fn row(&self) -> [String; 4] {
        let variant = self.variant.iter().map(|it| match &it.given {
            Some(given) => format!("variant {given}"),
            None => "no variant".to_owned(),
        });
        let settings = self.settings.iter();
        let settings = settings.map(|it| format!("{} = {}", it.name, it.before));
        let before = variant.chain(settings).collect::<Vec<_>>().join(", ");
        [self.part.clone(), self.write.clone(), self.place(), before]
    }
}

/// The call to `:make` that gives a source. What the script calls the model is not known: it goes by
/// the name of its file, or by that of its part when it stays in the script.
fn call(source: &Source) -> String {
    let name = called(
        source.file.as_deref(),
        source.part.as_deref(),
        &source.script,
    );
    make(&name, &source.settings, source.variant.as_deref())
}

/// The same for the window, which has the facts of the model, with what the script calls it: without a name,
/// the line starts at `:make`.
pub fn call_of(name: Option<&str>, source: &SourceFacts) -> String {
    let name = name.unwrap_or_default();
    make(name, &source.settings, source.variant.as_deref())
}

/// What a line of a script calls the model that it makes: the word before its `:make`, the same one when it has
/// several. None when there is no such word, or others: a name is never guessed.
pub fn name_on(line: &str) -> Option<&str> {
    let is_of_name = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    let calls = line.match_indices(":make").filter(|&(at, call)| {
        let after = line[at + call.len()..].chars().next();
        !after.is_some_and(is_of_name)
    });
    let mut names = calls.map(|(at, _)| {
        let before = &line[..at];
        let start = before.trim_end_matches(is_of_name);
        let name = &before[start.len()..];
        // `lamps.big:make` does not call it `big`.
        let is_whole = !start.ends_with(['.', ':']);
        let is_word = name.starts_with(|letter: char| !letter.is_ascii_digit());
        (is_whole && is_word).then_some(name)
    });
    let name = names.next()?;
    name.filter(|_| names.all(|it| it == name))
}

fn called(file: Option<&Path>, part: Option<&str>, script: &Path) -> String {
    let of_file = |path: &Path| {
        let stem = path.file_stem().unwrap_or_default();
        stem.to_string_lossy().into_owned()
    };
    let name = match (file, part) {
        (Some(file), _) => of_file(file),
        (None, Some(part)) => part.to_owned(),
        (None, None) => of_file(script),
    };
    let is_of_no_name = |letter: char| !letter.is_ascii_alphanumeric() && letter != '_';
    name.replace(is_of_no_name, "_")
}

fn make(name: &str, settings: &[(String, Given)], variant: Option<&str>) -> String {
    let settings = settings.iter().map(|(name, value)| {
        let name = match RESERVED.contains(&name.as_str()) {
            true => format!("[\"{name}\"]"),
            false => name.clone(),
        };
        match value {
            Given::Word(word) => format!("{name} = {word:?}"),
            other => format!("{name} = {}", typed(other)),
        }
    });
    let settings = settings.collect::<Vec<_>>().join(", ");
    match (settings.as_str(), variant) {
        ("", None) => format!("{name}:make()"),
        ("", Some(variant)) => format!("{name}:make({{}}, {{ variant = {variant:?} }})"),
        (settings, None) => format!("{name}:make({{ {settings} }})"),
        (settings, Some(variant)) => {
            format!("{name}:make({{ {settings} }}, {{ variant = {variant:?} }})")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_said_as_the_text_has_it() {
        let mut with = PieceTried::from(TriedVariant::Without);
        assert_eq!(kept_in_words(&with), "no variant");
        with.settings.put("high", Some(Given::Number(4.0)), &[]);
        with.variant = TriedVariant::Named("worn-2k4p".to_owned());
        assert_eq!(kept_in_words(&with), "high = 4, variant worn-2k4p");
        assert_eq!(kept_in_words(&PieceTried::default()), "");
    }

    #[test]
    fn a_setting_named_as_a_word_of_luau_is_in_brackets() {
        let settings = [("repeat", 3.0), ("high", 4.0), ("repeats", 5.0)];
        let settings = settings.map(|(name, value)| (name.to_owned(), Given::Number(value)));
        let line = "tile:make({ [\"repeat\"] = 3, high = 4, repeats = 5 })";
        assert_eq!(make("tile", &settings, None), line);
    }

    #[test]
    fn a_name_is_read_before_each_make_of_a_line() {
        assert_eq!(
            name_on("local one = light:make({ high = s.high })"),
            Some("light")
        );
        assert_eq!(
            name_on("\tlight:make { high = 2 }:named('lamp_2'),"),
            Some("light")
        );
        assert_eq!(name_on("require('./lamp.kasset'):make()"), None);
        assert_eq!(name_on("lamps.big:make()"), None);
        assert_eq!(name_on("light:make(), light:make()"), Some("light"));
        assert_eq!(name_on("light:make(), lamp:make()"), None);
        assert_eq!(name_on("light:make(), lamps.big:make()"), None);
        assert_eq!(name_on("light:maker()"), None);
        assert_eq!(name_on("return ka.part('yard', things)"), None);
    }
}
