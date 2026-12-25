//! The table `[limits]`: the lines of the project, then a table for each category. It is understood
//! whole or not at all, so that a mistake never passes for a limit that nothing goes over.

use std::collections::BTreeMap;
use std::iter;

use toml_edit::Value;

use super::{Content, ProjectError, Values, no_place, not_understood, parsed, quoted, table_of};
use crate::categories;
use crate::limits::{Allowed, Kind, Line, ProjectLimits, Style};

const NAME: &str = "limits";
const CATEGORIES: &str = "categories";

/// The limits of the project alone, or of one category alone, by the name of their line.
type Own = BTreeMap<&'static str, Allowed>;

impl Values for Own {
    const NAME: &'static str = NAME;

    fn places(&self) -> impl Iterator<Item = &str> {
        self.keys().copied()
    }

    fn written(&self, place: &str) -> Option<String> {
        self.get(place).map(Allowed::written)
    }

    fn key(place: &str) -> String {
        place.to_owned()
    }

    fn take(&mut self, place: &str, value: Option<&Value>) -> Result<(), String> {
        let kind = Kind::named(place).ok_or_else(|| format!("\"{place}\" is not a limit"))?;
        let allowed = kind.takes(value.and_then(allowed));
        let allowed = allowed.map_err(|what| format!("`{place}` is {what}"))?;
        self.insert(kind.name(), allowed);
        Ok(())
    }
}

fn allowed(value: &Value) -> Option<Allowed> {
    match value {
        Value::String(name) => Style::named(name.value()).map(Allowed::Named),
        Value::Array(both) if both.len() == 2 => {
            let end = |at| number(both.get(at)?);
            Some(Allowed::Between(end(0)?, end(1)?))
        }
        value => number(value).map(Allowed::Most),
    }
}

fn number(value: &Value) -> Option<f64> {
    let whole = || value.as_integer().map(|number| number as f64);
    value.as_float().or_else(whole)
}

/// What the text says in all the table.
struct Table {
    project: Content<Own>,
    /// By the key of their name, with the name as it is written.
    categories: BTreeMap<String, (String, Content<Own>)>,
}

impl Table {
    fn of(text: &str) -> Result<Self, ProjectError> {
        let document = parsed(text)?;
        let header = format!("[{NAME}]");
        let mut all = Self {
            project: Content::without_table(header.clone()),
            categories: BTreeMap::new(),
        };
        let Some(item) = document.get(NAME) else {
            return Ok(all);
        };
        let found = table_of(text, NAME, item)?;
        let limits = found.0;
        // It may have no header of its own, when only categories have limits.
        if !limits.is_implicit() {
            all.project = Content::of_table(text, header, found, Some(CATEGORIES))?;
        } else if let Some((place, item)) = limits.iter().find(|(place, _)| *place != CATEGORIES) {
            let what = format!("\"{place}\" is not a limit");
            return Err(not_understood(text, item.span(), &what));
        }
        let Some(item) = limits.get(CATEGORIES) else {
            return Ok(all);
        };
        let (of_categories, _) = table_of(text, &format!("{NAME}.{CATEGORIES}"), item)?;
        for (name, item) in of_categories.iter() {
            let found = table_of(text, &path(name), item)?;
            let at = found.1.clone();
            let wrong = |what: &str| not_understood(text, Some(at.clone()), what);
            let key = categories::key(name).ok_or_else(|| wrong("a category has no name"))?;
            if let Some((other, _)) = all.categories.get(&key) {
                let what = format!("\"{name}\" is the same category as \"{other}\"");
                return Err(wrong(&what));
            }
            let header = text[at.clone()].to_owned();
            let content = Content::of_table(text, header, found, None)?;
            all.categories.insert(key, (name.to_owned(), content));
        }
        Ok(all)
    }

    fn limits(&self, text: &str) -> ProjectLimits {
        // Counted once: there may be as many lines to number as there are in the file.
        let ends: Vec<usize> = text.match_indices('\n').map(|(at, _)| at).collect();
        let of_categories = self.categories.iter();
        let of_categories =
            of_categories.map(|(key, (name, content))| (Some((key.clone(), name)), content));
        let mut limits = ProjectLimits::default();
        for (category, content) in iter::once((None, &self.project)).chain(of_categories) {
            let (key, name) = category.unzip();
            for entry in content.table.iter().flat_map(|table| &table.entries) {
                let place = entry.place.as_str();
                let kind = Kind::named(place);
                let Some((kind, allowed)) = kind.zip(content.rules.get(place)) else {
                    continue;
                };
                let line = Line {
                    kind,
                    allowed: *allowed,
                    category: name.cloned(),
                    number: ends.partition_point(|end| *end < entry.line.start) + 1,
                };
                limits.add(key.clone(), line);
            }
        }
        limits
    }

    /// The lines of the project, or of the category of this key.
    fn own(&self, key: Option<&str>) -> Option<&Content<Own>> {
        match key {
            None => Some(&self.project),
            Some(key) => self.categories.get(key).map(|(_, content)| content),
        }
    }
}

/// The table of a category, as it is named in its header.
fn path(category: &str) -> String {
    format!("{NAME}.{CATEGORIES}.{}", quoted(category))
}

pub(super) fn read(text: &str) -> Result<ProjectLimits, ProjectError> {
    Ok(Table::of(text)?.limits(text))
}

/// The limits once changed, and the text that says them, None when it is the same.
pub(super) fn changed(
    text: &str,
    category: Option<&str>,
    changes: &BTreeMap<Kind, Option<Allowed>>,
) -> Result<(ProjectLimits, Option<String>), ProjectError> {
    let (name, key) = match category {
        None => (String::new(), None),
        Some(category) => {
            let named = categories::shown_and_key(category);
            let no_name = || ProjectError::NotUnderstood("a category needs a name".to_owned());
            let (name, key) = named.ok_or_else(no_name)?;
            (name, Some(key))
        }
    };
    let table = Table::of(text)?;
    let new_table = Content::without_table(format!("[{}]", path(&name)));
    let content = table.own(key.as_deref()).unwrap_or(&new_table);

    let mut own = content.rules.clone();
    for (kind, allowed) in changes {
        match allowed {
            Some(allowed) => own.insert(kind.name(), *allowed),
            None => own.remove(kind.name()),
        };
    }
    if own == content.rules {
        return Ok((table.limits(text), None));
    }
    let new = content.with(text, &own);
    let table = Table::of(&new)?;
    let written = table.own(key.as_deref()).map(|content| &content.rules);
    if *written.unwrap_or(&Own::default()) != own {
        return Err(no_place());
    }
    Ok((table.limits(&new), Some(new)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# mine\n[limits] # ours\nparts = 1_2 # why\n\n\
                        [limits.categories.\"Office s\u{e9}ats\"]\nheight = [\n  0.4, # low\n  1.4,\n]\n\n\
                        [categories]\n\"seats/\" = \"Office seats\"\n";

    /// The text once a limit is another one, or is gone.
    fn with(text: &str, category: Option<&str>, kind: Kind, to: Option<Allowed>) -> String {
        let (limits, new) = changed(text, category, &BTreeMap::from([(kind, to)])).unwrap();
        let new = new.unwrap_or_else(|| text.to_owned());
        assert_eq!(limits, read(&new).unwrap(), "{new}");
        let line = limits.get(kind, category);
        assert_eq!(line.map(|line| line.allowed), to, "{new}");
        new
    }

    #[test]
    fn a_limit_has_its_line_and_touches_no_other() {
        let most = |most| Some(Allowed::Most(most));
        let new = with(TEXT, None, Kind::Triangles, most(20_000.0));
        let expected = TEXT.replace("# why\n", "# why\ntriangles = 20000\n");
        assert_eq!(new, expected);
        assert_eq!(with(&new, None, Kind::Triangles, None), TEXT);
        // The number is the same, however it is written.
        assert_eq!(with(TEXT, None, Kind::Parts, most(12.0)), TEXT);
        let new = with(TEXT, None, Kind::Parts, most(9.0));
        assert_eq!(new, TEXT.replace("1_2", "9"));

        // In the table that is there, whatever the way the category is written.
        let seats = Some("office_SEATS");
        let lengths = Some(Allowed::Between(0.0, 2.5));
        let new = with(TEXT, seats, Kind::Height, lengths);
        let old = "[\n  0.4, # low\n  1.4,\n]";
        assert_eq!(new, TEXT.replace(old, "[0, 2.5]"));
        let new = with(TEXT, seats, Kind::Height, None);
        let table = format!("[limits.categories.\"Office s\u{e9}ats\"]\nheight = {old}\n\n");
        assert_eq!(new, TEXT.replace(&table, ""));
    }

    #[test]
    fn a_table_of_limits_that_comes_and_goes_leaves_the_same_bytes() {
        let names = Some(Allowed::Named(Style::Kebab));
        for text in [
            "",
            "# mine",
            "a = 1\r\n",
            "[limits]\nparts = 1\n",
            "[limits.categories.Lamps]\nparts = 1\n\n[views]\nz = 1\n",
        ] {
            let new = with(text, Some("Low \"seats\""), Kind::Names, names);
            assert!(new.starts_with(text), "{new}");
            let header = "[limits.categories.\"Low \\\"seats\\\"\"]";
            assert!(new.contains(header), "{new}");
            assert!(new.contains("names = \"kebab-case\""), "{new}");
            assert_eq!(with(&new, Some("low-\"seats\""), Kind::Names, None), text);
        }
        // Under no header of its own, only a category had limits.
        let text = "[limits.categories.Lamps]\nparts = 1\n";
        let new = with(text, None, Kind::Parts, Some(Allowed::Most(3.0)));
        assert_eq!(new, format!("{text}\n[limits]\nparts = 3\n"));
        assert_eq!(with(&new, None, Kind::Parts, None), text);
        assert_eq!(with(text, Some("Lamps"), Kind::Parts, None), "");
    }

    #[test]
    fn a_limit_that_makes_no_sense_is_not_understood() {
        for (text, line) in [
            ("a = 1\nlimits = 3\n", "line 2"),
            ("limits.parts = 3\n", "line 1"),
            ("limits = { parts = 3 }\n", "line 1"),
            ("[[limits]]\nparts = 3\n", "line 1"),
            ("[limits]\nparts = 3\npart = 3\n", "line 3"),
            ("[limits]\nparts = -1\n", "line 2"),
            ("[limits]\nparts = 1.5\n", "line 2"),
            ("[limits]\nparts = nan\n", "line 2"),
            ("[limits]\nparts = \"3\"\n", "line 2"),
            ("[limits]\nparts = [1, 3]\n", "line 2"),
            ("[limits]\nmemory_mb = inf\n", "line 2"),
            ("[limits]\nheight = 2\n", "line 2"),
            ("[limits]\nheight = [1]\n", "line 2"),
            ("[limits]\nheight = [1, 2, 3]\n", "line 2"),
            ("[limits]\nheight = [2, 1]\n", "line 2"),
            ("[limits]\nheight = [-1, 1]\n", "line 2"),
            ("[limits]\ndensity = 400\n", "line 2"),
            ("[limits]\ndensity = [1200, 400]\n", "line 2"),
            ("[limits]\nnames = \"Snake_Case\"\n", "line 2"),
            ("[limits.seats]\nparts = 3\n", "line 1"),
            ("[limits]\ncategories = 3\n", "line 2"),
            ("[limits]\ncategories.Seats.parts = 3\n", "line 2"),
            ("[limits.categories]\nparts = 3\n", "line 2"),
            ("[limits.categories]\nSeats = { parts = 3 }\n", "line 2"),
            ("[limits.categories.\" \"]\nparts = 3\n", "line 1"),
            ("[limits.categories.Seats]\nparts = 3\nlegs = 4\n", "line 3"),
            ("[limits.categories.Seats]\ncategories = 4\n", "line 2"),
            ("[limits.categories.Seats.parts]\nmost = 4\n", "line 1"),
            (
                "[limits.categories.Seats]\nparts = 3\n[limits.categories.seats]\nparts = 4\n",
                "line 3",
            ),
        ] {
            let error = read(text).expect_err(text).to_string();
            assert!(error.contains(line), "{text}: {error}");
        }
    }

    #[test]
    fn each_limit_knows_its_line() {
        let limits = read(TEXT).unwrap();
        let lines: Vec<_> = limits.iter().map(|line| (line.kind, line.number)).collect();
        assert_eq!(lines, [(Kind::Parts, 3), (Kind::Height, 6)]);
        // The one of the category wins, and the others are those of the project.
        let text =
            "[limits]\nparts = 3\nnames = \"camelCase\"\n[limits.categories.Seats]\nparts = 4\n";
        let limits = read(text).unwrap();
        assert!(limits.has_categories());
        for (category, line) in [("seats", 5), ("SEATS", 5), ("lamps", 2)] {
            let key = categories::key(category);
            let own = limits.get(Kind::Parts, Some(category));
            assert_eq!(own.is_some(), line == 5);
            let own = limits.of(key.as_deref());
            assert!(format!("{own:?}").contains(&format!("number: {line}")));
            assert!(format!("{own:?}").contains("number: 3"));
        }
    }
}
