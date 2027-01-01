//! What was tried on some occurrences of an assembly, and the line that its script needs for it to stay:
//! nothing keeps it. And what the text of its places keeps of one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use kassets_core::changes::text::mask_word;
use kassets_core::changes::{
    Changes, Layer, LayerId, Layers, PieceTried, Said, Settings, Target, TriedVariant,
};
use kassets_core::facts::{self, SourceFacts};
use kassets_core::made_of::Source;
use kassets_script::{Again, Given};
use serde::Serialize;
use serde_json::Value;

use crate::asked::Opened;
use crate::script::{RESERVED, json, typed};
use crate::variants::Part;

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

/// What is set on a part, on a material or on a layer, as a person reads it. It may be nothing.
pub fn set_in_words(set: &Settings) -> String {
    fn one<T>(name: &str, said: Option<&Said<T>>, words: impl Fn(&T) -> String) -> Option<String> {
        said.map(|said| match said {
            Said::AsOpened => format!("{name} as opened"),
            Said::To(value) => format!("{name} {}", words(value)),
        })
    }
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
    ];
    all.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

/// What a line of [`changed_in_words`] is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum About {
    /// A setting of the script, by its name.
    Setting(String),
    /// A piece of an assembly by its key, and one of its settings, or its variant for None.
    Piece(String, Option<String>),
    Place(Target),
}

/// What `seen` says and `start` does not, a line for each thing, in words that let a person do it again.
/// What `start` says and `seen` took away is said `without …`. From no changes, it is all that `seen` says.
pub fn changed_in_words(start: &Changes, seen: &Changes) -> Vec<(About, String)> {
    let mut all = Vec::new();
    let (was, now) = (start.choices(), seen.choices());
    for (name, value) in now.iter() {
        if was.get(name) != Some(value) {
            let line = format!("{name} = {}", typed(value));
            all.push((About::Setting(name.to_owned()), line));
        }
    }
    for (name, value) in was.iter() {
        if now.get(name).is_none() {
            let line = format!("without {name} = {}", typed(value));
            all.push((About::Setting(name.to_owned()), line));
        }
    }
    let keys: BTreeSet<&String> = start.placed().keys().chain(seen.placed().keys()).collect();
    for key in keys {
        let was = start.placed().get(key).cloned().unwrap_or_default();
        let now = seen.placed().get(key).cloned().unwrap_or_default();
        all.extend(piece_in_words(key, &was, &now));
    }
    let targets: BTreeSet<&Target> = start.iter().chain(seen.iter()).map(|(it, _)| it).collect();
    for target in targets {
        let lines = place_in_words(start, seen, target);
        all.extend(
            lines
                .into_iter()
                .map(|line| (About::Place(target.clone()), line)),
        );
    }
    all
}

fn piece_in_words(key: &str, was: &PieceTried, now: &PieceTried) -> Vec<(About, String)> {
    let mut all = Vec::new();
    let mut add = |setting: Option<&str>, line: String| {
        all.push((
            About::Piece(key.to_owned(), setting.map(str::to_owned)),
            line,
        ));
    };
    for (name, value) in now.settings.iter() {
        if was.settings.get(name) != Some(value) {
            add(Some(name), format!("{key}: {name} = {}", typed(value)));
        }
    }
    for (name, value) in was.settings.iter() {
        if now.settings.get(name).is_none() {
            add(
                Some(name),
                format!("without {key}: {name} = {}", typed(value)),
            );
        }
    }
    if was.variant != now.variant {
        let words = |variant: &TriedVariant| kept_in_words(&PieceTried::from(variant.clone()));
        match &now.variant {
            TriedVariant::AsPlaced => add(None, format!("without {key}: {}", words(&was.variant))),
            variant => add(None, format!("{key}: {}", words(variant))),
        }
    }
    all
}

/// The lines of one place: its settings, then each of its layers by its name.
fn place_in_words(start: &Changes, seen: &Changes, target: &Target) -> Vec<String> {
    let place = Part::from(target).words();
    let line = |is_taken: bool, what: &str| {
        let without = if is_taken { "without " } else { "" };
        match what {
            "" => format!("{without}{place}"),
            what => format!("{without}{place}: {what}"),
        }
    };
    let mut lines = Vec::new();
    let (changed, taken) = apart(&start.get(target), &seen.get(target));
    for (is_taken, set) in [(false, changed), (true, taken)] {
        if !set.is_empty() {
            lines.push(line(is_taken, &set_in_words(&set)));
        }
    }

    let (was, now) = (start.layers(target), seen.layers(target));
    let find = |layers: &Layers, id: LayerId| layers.list.iter().find(|it| it.id == id).cloned();
    for layer in &now.list {
        let named = format!("layer `{}`", layer.name);
        let Some(before) = find(&was, layer.id) else {
            lines.push(line(false, &format!("{named}: {}", layer_in_words(layer))));
            continue;
        };
        let (changed, taken) = apart(&before.settings, &layer.settings);
        let fields = [
            (before.name != layer.name).then(|| format!("renamed from `{}`", before.name)),
            (before.strength != layer.strength).then(|| strength(layer)),
            (before.mask != layer.mask).then(|| mask(layer)),
            (!changed.is_empty()).then(|| set_in_words(&changed)),
        ];
        let fields: Vec<String> = fields.into_iter().flatten().collect();
        if !fields.is_empty() {
            lines.push(line(false, &format!("{named}: {}", fields.join(", "))));
        }
        if !taken.is_empty() {
            lines.push(line(true, &format!("{named}: {}", set_in_words(&taken))));
        }
    }
    for layer in &was.list {
        if find(&now, layer.id).is_none() {
            lines.push(line(true, &format!("layer `{}`", layer.name)));
        }
    }
    // The order of those that both have.
    let in_both = |layers: &Layers| -> Vec<LayerId> {
        let ids = layers.list.iter().map(|it| it.id);
        let ids = ids.filter(|id| find(&was, *id).is_some() && find(&now, *id).is_some());
        ids.collect()
    };
    if in_both(&was) != in_both(&now) {
        let names = now.list.iter().map(|it| format!("`{}`", it.name));
        let names = names.collect::<Vec<_>>().join(", ");
        lines.push(line(false, &format!("layers from the lowest: {names}")));
    }
    // Those of wider places that this one leaves out.
    let name_of = |id: &LayerId| {
        let all = [seen, start].into_iter().flat_map(|it| it.layered());
        let mut all = all.flat_map(|(_, layers)| layers.list.iter());
        let found = all.find(|it| it.id == *id);
        found.map_or_else(
            || format!("layer {}", id.get()),
            |it| format!("layer `{}`", it.name),
        )
    };
    for id in now.without.difference(&was.without) {
        lines.push(line(false, &format!("{} taken away", name_of(id))));
    }
    for id in was.without.difference(&now.without) {
        lines.push(line(true, &format!("{} taken away", name_of(id))));
    }

    if let (Some(was), Some(now)) = (start.zone(target), seen.zone(target))
        && was != now
    {
        lines.push(line(false, "made otherwise"));
    }
    let is_in = |changes: &Changes| changes.iter().any(|(it, _)| it == target);
    if lines.is_empty() && is_in(start) != is_in(seen) {
        lines.push(line(!is_in(seen), ""));
    }
    lines
}

/// What `now` says otherwise than `was`, and what `was` says and `now` does not.
fn apart(was: &Settings, now: &Settings) -> (Settings, Settings) {
    fn one<T: Clone + PartialEq>(was: &Option<T>, now: &Option<T>) -> (Option<T>, Option<T>) {
        match (was, now) {
            (_, Some(now)) if was.as_ref() != Some(now) => (Some(now.clone()), None),
            (Some(was), None) => (None, Some(was.clone())),
            _ => (None, None),
        }
    }
    let (texture, no_texture) = one(&was.texture, &now.texture);
    let (pattern, no_pattern) = one(&was.pattern, &now.pattern);
    let (tint, no_tint) = one(&was.tint, &now.tint);
    let (roughness, no_roughness) = one(&was.roughness, &now.roughness);
    let (metallic, no_metallic) = one(&was.metallic, &now.metallic);
    let changed = Settings {
        texture,
        pattern,
        tint,
        roughness,
        metallic,
        hidden: now.hidden && !was.hidden,
    };
    let taken = Settings {
        texture: no_texture,
        pattern: no_pattern,
        tint: no_tint,
        roughness: no_roughness,
        metallic: no_metallic,
        hidden: was.hidden && !now.hidden,
    };
    (changed, taken)
}

/// All of a layer, as it is put again.
fn layer_in_words(layer: &Layer) -> String {
    let set = set_in_words(&layer.settings);
    let all = [
        Some(strength(layer)),
        Some(mask(layer)),
        (!set.is_empty()).then_some(set),
    ];
    all.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

fn strength(layer: &Layer) -> String {
    format!("strength {}", layer.strength.get())
}

fn mask(layer: &Layer) -> String {
    format!("mask {}", mask_word(layer.mask))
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
    use kassets_core::changes::{Mask, Share, Tint};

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

    fn layer(id: u64, name: &str, tint: [u8; 3]) -> Layer {
        Layer {
            id: LayerId::new(id).unwrap(),
            name: name.into(),
            strength: Share::new(0.5).unwrap(),
            mask: Mask::Edges,
            settings: Settings {
                tint: Some(Said::To(Tint(tint))),
                ..Settings::default()
            },
        }
    }

    fn on_red(list: Vec<Layer>, without: &[u64]) -> Changes {
        let without = without.iter().filter_map(|id| LayerId::new(*id)).collect();
        let mut changes = Changes::default();
        let red = Target::Material("red".to_owned());
        changes.put_layers(red, Layers { list, without });
        changes
    }

    fn words(start: &Changes, seen: &Changes) -> Vec<String> {
        let all = changed_in_words(start, seen).into_iter();
        all.map(|(_, what)| what).collect()
    }

    #[test]
    fn a_layer_is_said_by_its_name_with_what_was_changed_of_it() {
        let dirt = layer(1, "dirt", [1, 2, 3]);
        let start = on_red(vec![dirt.clone()], &[]);
        assert_eq!(
            words(&Changes::default(), &start),
            ["material `red`: layer `dirt`: strength 0.5, mask edges, tint #010203"]
        );

        let mut stronger = dirt.clone();
        stronger.strength = Share::new(0.8).unwrap();
        stronger.settings.tint = None;
        let seen = on_red(vec![stronger, layer(2, "moss", [4, 5, 6])], &[3]);
        assert_eq!(
            words(&start, &seen),
            [
                "material `red`: layer `dirt`: strength 0.8",
                "without material `red`: layer `dirt`: tint #010203",
                "material `red`: layer `moss`: strength 0.5, mask edges, tint #040506",
                "material `red`: layer 3 taken away",
            ]
        );
        assert_eq!(
            words(&start, &Changes::default()),
            ["without material `red`: layer `dirt`"]
        );

        let moss = layer(2, "moss", [4, 5, 6]);
        let both = on_red(vec![dirt.clone(), moss.clone()], &[]);
        let turned = on_red(vec![moss, dirt], &[]);
        assert_eq!(
            words(&both, &turned),
            ["material `red`: layers from the lowest: `moss`, `dirt`"]
        );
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
