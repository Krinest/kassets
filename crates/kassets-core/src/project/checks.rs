//! The table `[checks]`: what the project leaves out of the checks of its models. No command writes it.

use std::collections::BTreeSet;

use toml_edit::Value;

use super::{ProjectError, not_understood, parsed, table_of};
use crate::model::Material;

const NAME: &str = "checks";
const LEAVE_OUT: &str = "leave_out";

/// The materials that a project leaves out of what is said of the surface of its models, by their
/// names as they are written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeftOut(BTreeSet<String>);

impl LeftOut {
    pub fn has(&self, material: &Material) -> bool {
        self.0.contains(&material.name)
    }
}

pub(super) fn left_out(text: &str) -> Result<LeftOut, ProjectError> {
    let document = parsed(text)?;
    let Some(item) = document.get(NAME) else {
        return Ok(LeftOut::default());
    };
    let (table, _) = table_of(text, NAME, item)?;
    let mut left_out = LeftOut::default();
    for (line, item) in table.iter() {
        let at = table.key(line).and_then(|key| key.span());
        if line != LEAVE_OUT {
            let what = format!("\"{line}\" is not a line of `{NAME}`");
            return Err(not_understood(text, at, &what));
        }
        let list = item.as_value().and_then(Value::as_array);
        let names = list.and_then(|list| {
            let names = list.iter().map(|name| name.as_str().map(str::to_owned));
            names.collect::<Option<BTreeSet<_>>>()
        });
        let what = format!("`{LEAVE_OUT}` is not a list of names of materials");
        left_out = LeftOut(names.ok_or_else(|| not_understood(text, at, &what))?);
    }
    Ok(left_out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_of_checks_is_understood_whole_or_not_at_all() {
        let names = |text: &str| left_out(text).unwrap().0.into_iter().collect::<Vec<_>>();
        for text in [
            "",
            "[checks]\n",
            "[checks]\nleave_out = []\n",
            "[limits]\nlegs = 4\n",
        ] {
            assert_eq!(names(text), [] as [&str; 0], "{text}");
        }
        let text = "[checks] # mine\nleave_out = [\n  \"Labels\", # these\n  'Decals',\n]\n";
        assert_eq!(names(text), ["Decals", "Labels"]);
        for (text, line) in [
            ("a = 1\nchecks = 3\n", "line 2"),
            ("[[checks]]\nleave_out = []\n", "line 1"),
            ("[checks]\nleave_out = \"Decals\"\n", "line 2"),
            ("[checks]\nleave_out = [\"Decals\", 3]\n", "line 2"),
            ("[checks]\nleave_out = []\nleave = []\n", "line 3"),
            ("[checks]\nleave_out =\n", "line 2"),
        ] {
            let error = left_out(text).expect_err(text).to_string();
            assert!(error.contains(line), "{text}: {error}");
        }
    }
}
