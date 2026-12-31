//! The table `[engine]`: where the build for an engine is written, which no command writes, and in
//! `[engine.models]` the models that it always gets, or never.

use std::collections::BTreeMap;
use std::path::{Component, Path};

use toml_edit::Value;

use super::{Content, ProjectError, Values, no_place, not_understood, parsed, table_of};
use crate::engine::plan::Wanted;
use crate::kept;

const NAME: &str = "engine";
const TO: &str = "to";
const MODELS: &str = "models";

/// By the path of each model from the root of the project. One that is made on demand has no line.
type Own = BTreeMap<String, Wanted>;

impl Values for Own {
    const NAME: &'static str = "engine.models";

    fn places(&self) -> impl Iterator<Item = &str> {
        self.keys().map(String::as_str)
    }

    fn written(&self, place: &str) -> Option<String> {
        let word = self.get(place)?.written()?;
        Some(format!("\"{word}\""))
    }

    fn take(&mut self, place: &str, value: Option<&Value>) -> Result<(), String> {
        // A line that names no model would do nothing, and no command would find it.
        if kept::inside(place).as_deref() != Some(place) {
            return Err(match from_root(place) {
                Some(right) => format!("the path \"{place}\" is to be written \"{right}\""),
                None => format!(
                    "\"{place}\" is no path of the project: a model is written from its root, as \"parts/lamp.kasset\""
                ),
            });
        }
        let wanted = value.and_then(Value::as_str).and_then(Wanted::of_written);
        let wanted = wanted.ok_or_else(|| {
            format!("what an engine gets of \"{place}\" is neither \"always\" nor \"never\"")
        })?;
        self.insert(place.to_owned(), wanted);
        Ok(())
    }
}

/// A path as Kassets writes it, without the steps that lead nowhere. None when it leaves the project.
fn from_root(written: &str) -> Option<String> {
    let mut steps = Vec::new();
    for step in Path::new(written).components() {
        match step {
            Component::CurDir => {}
            Component::ParentDir => {
                steps.pop()?;
            }
            Component::Normal(name) => steps.push(name.to_str()?),
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!steps.is_empty()).then(|| steps.join("/"))
}

fn content(text: &str) -> Result<Content<Own>, ProjectError> {
    let document = parsed(text)?;
    let header = format!("[{}]", Own::NAME);
    let Some(item) = document.get(NAME) else {
        return Ok(Content::without_table(header));
    };
    let (table, _) = table_of(text, NAME, item)?;
    match table.get(MODELS) {
        Some(item) => Content::of_table(text, header, table_of(text, Own::NAME, item)?, None),
        None => Ok(Content::without_table(header)),
    }
}

pub(super) fn models(text: &str) -> Result<Own, ProjectError> {
    Ok(content(text)?.rules)
}

/// The text without what it says that an engine gets of each model.
pub(super) fn without_models(text: &str) -> Result<String, ProjectError> {
    Ok(content(text)?.with(text, &Own::new()))
}

/// The text once it says what an engine gets of a model, None when it is the same.
pub(super) fn changed(
    text: &str,
    model: &str,
    wanted: Wanted,
) -> Result<((), Option<String>), ProjectError> {
    let content = content(text)?;
    let mut own = content.rules.clone();
    match wanted {
        Wanted::OnDemand => own.remove(model),
        wanted => own.insert(model.to_owned(), wanted),
    };
    if own == content.rules {
        return Ok(((), None));
    }
    let new = content.with(text, &own);
    if models(&new)? != own {
        return Err(no_place());
    }
    Ok(((), Some(new)))
}

/// The folder of the build, as it is written. None without the line.
pub(super) fn folder(text: &str) -> Result<Option<String>, ProjectError> {
    let document = parsed(text)?;
    let Some(item) = document.get(NAME) else {
        return Ok(None);
    };
    let (table, _) = table_of(text, NAME, item)?;
    let mut folder = None;
    for (line, item) in table.iter() {
        let at = table.key(line).and_then(|key| key.span());
        if line == MODELS {
            continue;
        }
        if line != TO {
            let what = format!("\"{line}\" is not a line of `{NAME}`");
            return Err(not_understood(text, at, &what));
        }
        let word = item.as_value().and_then(Value::as_str);
        let word = word.filter(|it| !it.trim().is_empty());
        let what = format!("`{TO}` is not a folder");
        let word = word.ok_or_else(|| not_understood(text, at, &what))?;
        folder = Some(word.to_owned());
    }
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_has_its_line_and_touches_no_other() {
        for text in [
            "",
            "# mine",
            "[engine] # mine\nto = \"../Engine/kassets\"\n",
            "[engine.models]\n# the lamps\n\"a lamp.kasset\" = 'never' # why\n\n[views]\nz = 1\n",
        ] {
            let before = models(text).unwrap();
            let (_, new) = changed(text, "yards/\"yard\".kasset", Wanted::Always).unwrap();
            let new = new.unwrap();
            let mut wanted = before.clone();
            wanted.insert("yards/\"yard\".kasset".to_owned(), Wanted::Always);
            assert_eq!(models(&new).unwrap(), wanted, "{new}");
            assert_eq!(folder(&new).unwrap(), folder(text).unwrap());
            let (_, back) = changed(&new, "yards/\"yard\".kasset", Wanted::OnDemand).unwrap();
            assert_eq!(back.as_deref(), Some(text));
            let (_, same) = changed(text, "yards/\"yard\".kasset", Wanted::OnDemand).unwrap();
            assert_eq!(same, None);
        }
        for (text, line) in [
            ("[engine.models]\n\"a.kasset\" = \"sometimes\"\n", "line 2"),
            ("[engine.models]\n\"a.kasset\" = true\n", "line 2"),
            ("[engine]\nmodels = 3\n", "line 2"),
        ] {
            let error = models(text).expect_err(text).to_string();
            assert!(error.contains(line), "{text}: {error}");
        }
    }

    #[test]
    fn a_path_that_is_not_as_kassets_writes_it_is_refused_with_the_right_one() {
        for (written, right) in [
            ("./lamp.kasset", "written \"lamp.kasset\""),
            ("parts//lamp.kasset", "written \"parts/lamp.kasset\""),
            ("parts/../lamp.kasset", "written \"lamp.kasset\""),
            ("../x.kasset", "no path of the project"),
            ("/yard/lamp.kasset", "no path of the project"),
            ("", "no path of the project"),
        ] {
            let text = format!(
                "[engine.models]\n\"yard.kasset\" = \"always\"\n\"{written}\" = \"never\"\n"
            );
            let error = models(&text).expect_err(&text).to_string();
            assert!(error.contains("line 3") && error.contains(right), "{error}");
            // No word is written beside it.
            changed(&text, "lamp.kasset", Wanted::Always).expect_err(&text);
        }
    }

    #[test]
    fn the_folder_of_a_build_is_understood_or_not_at_all() {
        for (text, wanted) in [
            ("", None),
            ("[engine]\n", None),
            (
                "[engine] # mine\nto = \"../Engine/kassets\"\n",
                Some("../Engine/kassets"),
            ),
        ] {
            assert_eq!(folder(text).unwrap().as_deref(), wanted, "{text}");
        }
        for (text, line) in [
            ("a = 1\nengine = 3\n", "line 2"),
            ("[engine]\nto = 3\n", "line 2"),
            ("[engine]\nto = \" \"\n", "line 2"),
            ("[engine]\nto = \"a\"\nfolder = \"a\"\n", "line 3"),
        ] {
            let error = folder(text).expect_err(text).to_string();
            assert!(error.contains(line), "{text}: {error}");
        }
    }
}
