//! The table `[modules]`: the parts of Kassets that the project uses, or does not. No command writes it.

use toml_edit::Value;

use super::{ProjectError, not_understood, parsed, table_of};

const NAME: &str = "modules";
const DESTRUCTION: &str = "destruction";

/// What the project says of each module. None without its line: it is off then, and a script that asks for
/// it is told so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modules {
    /// The parts of a script are broken into the pieces that their matters ask for.
    pub destruction: Option<bool>,
}

pub(super) fn modules(text: &str) -> Result<Modules, ProjectError> {
    let document = parsed(text)?;
    let Some(item) = document.get(NAME) else {
        return Ok(Modules::default());
    };
    let (table, _) = table_of(text, NAME, item)?;
    let mut modules = Modules::default();
    for (line, item) in table.iter() {
        let at = table.key(line).and_then(|key| key.span());
        if line != DESTRUCTION {
            let what = format!("\"{line}\" is not a module: there is \"{DESTRUCTION}\"");
            return Err(not_understood(text, at, &what));
        }
        let is_on = item.as_value().and_then(Value::as_bool);
        let what = format!("`{DESTRUCTION}` is neither true nor false");
        modules.destruction = Some(is_on.ok_or_else(|| not_understood(text, at, &what))?);
    }
    Ok(modules)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_turns_a_module_on() {
        for (text, wanted) in [
            ("", None),
            ("[modules]\n", None),
            ("[modules] # mine\ndestruction = true # why\n", Some(true)),
            (
                "[scale]\n\"a/\" = 2\n\n[modules]\ndestruction = false\n",
                Some(false),
            ),
        ] {
            assert_eq!(modules(text).unwrap().destruction, wanted, "{text}");
        }
    }

    #[test]
    fn an_unknown_module_is_an_error() {
        for (text, line) in [
            ("a = 1\nmodules = 3\n", "line 2"),
            ("[modules]\ndestruction = \"on\"\n", "line 2"),
            ("[modules]\ndestruction = 1\n", "line 2"),
            (
                "[modules]\ndestruction = true\nweather = true\n",
                "line 3: \"weather\" is not a module: there is \"destruction\"",
            ),
        ] {
            let error = modules(text).expect_err(text).to_string();
            assert!(error.contains(line), "{text}: {error}");
        }
    }
}
