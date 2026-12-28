//! The table `[export]`: where the models of the project are exported, in which format, and how their
//! volumes are written. No command writes it.

use toml_edit::Value;

use super::{ProjectError, not_understood, parsed, table_of};
use crate::model::Volumes;

const NAME: &str = "export";
const MODELS: &str = "models";
const FORMAT: &str = "format";
const VOLUMES: &str = "volumes";

/// What the project says of the exports that nobody names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Exported {
    /// The folder of the models, as it is written: from the root of the project. None without the line,
    /// for an export beside its script.
    pub models: Option<String>,
    /// Else a GLB.
    pub is_fbx: bool,
    /// Points without the line, which keeps the exports of before.
    pub volumes: Volumes,
}

pub(super) fn exported(text: &str) -> Result<Exported, ProjectError> {
    let document = parsed(text)?;
    let Some(item) = document.get(NAME) else {
        return Ok(Exported::default());
    };
    let (table, _) = table_of(text, NAME, item)?;
    let mut exported = Exported::default();
    for (line, item) in table.iter() {
        let at = table.key(line).and_then(|key| key.span());
        let word = item.as_value().and_then(Value::as_str);
        match line {
            MODELS => {
                let folder = word.filter(|it| !it.trim().is_empty());
                let what = format!("`{MODELS}` is not a folder");
                let folder = folder.ok_or_else(|| not_understood(text, at, &what))?;
                exported.models = Some(folder.to_owned());
            }
            FORMAT => {
                exported.is_fbx = match word {
                    Some("glb") => false,
                    Some("fbx") => true,
                    _ => {
                        let what = format!(r#"`{FORMAT}` is neither "glb" nor "fbx""#);
                        return Err(not_understood(text, at, &what));
                    }
                }
            }
            VOLUMES => {
                if word != Some("meshes") {
                    let what = format!(r#"`{VOLUMES}` is not "meshes""#);
                    return Err(not_understood(text, at, &what));
                }
                exported.volumes = Volumes::Meshes;
            }
            _ => {
                let what = format!("\"{line}\" is not a line of `{NAME}`");
                return Err(not_understood(text, at, &what));
            }
        }
    }
    Ok(exported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_of_exports_is_understood_whole_or_not_at_all() {
        for (text, models, is_fbx) in [
            ("", None, false),
            ("[export]\n", None, false),
            ("[export]\nformat = \"fbx\"\n", None, true),
            (
                "[export] # mine\nmodels = \"../Assets/Models\"\nformat = 'glb'\n",
                Some("../Assets/Models"),
                false,
            ),
        ] {
            let exported = exported(text).unwrap();
            assert_eq!(exported.models.as_deref(), models, "{text}");
            assert_eq!(exported.is_fbx, is_fbx, "{text}");
            assert_eq!(exported.volumes, Volumes::Points, "{text}");
        }
        let meshes = exported("[export]\nvolumes = \"meshes\"\n").unwrap();
        assert_eq!(meshes.volumes, Volumes::Meshes);
        for (text, line) in [
            ("a = 1\nexport = 3\n", "line 2"),
            ("[export]\nmodels = 3\n", "line 2"),
            ("[export]\nmodels = \" \"\n", "line 2"),
            ("[export]\nformat = \"obj\"\n", "line 2"),
            ("[export]\nformat = \"glb\"\nfolder = \"a\"\n", "line 3"),
            ("[export]\nvolumes = \"mesh\"\n", "line 2"),
            ("[export]\nvolumes = true\n", "line 2"),
        ] {
            let error = exported(text).expect_err(text).to_string();
            assert!(error.contains(line), "{text}: {error}");
        }
    }
}
