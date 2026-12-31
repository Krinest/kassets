//! The table `[engine]`: where the build for an engine is written. No command writes it.

use toml_edit::Value;

use super::{ProjectError, not_understood, parsed, table_of};

const NAME: &str = "engine";
const TO: &str = "to";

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
