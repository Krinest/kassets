//! The settings of the user: one TOML file of Kassets, written only when a choice is made. What
//! the file holds that is not known here is kept as it is.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, value};

use crate::own_file::{self, invalid};

const LOOKS_AT_START: &str = "look_at_start";

/// Which versions of Kassets an update installs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Beta,
    Next,
}

impl Channel {
    pub fn parse(name: &str) -> Option<Self> {
        [Self::Stable, Self::Beta, Self::Next]
            .into_iter()
            .find(|channel| channel.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
            Self::Next => "next",
        }
    }
}

#[derive(Debug, Default)]
pub struct Settings {
    document: DocumentMut,
}

impl Settings {
    /// Where the file is, from `XDG_CONFIG_HOME` and `HOME`.
    pub fn path(config_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
        Some(own_file::folder(config_home, home, ".config")?.join("settings.toml"))
    }

    /// A file that is not there holds no choice.
    pub fn read(path: &Path) -> io::Result<Self> {
        let document = own_file::read(path)?;
        Ok(Self { document })
    }

    pub fn channel(&self) -> io::Result<Option<Channel>> {
        let Some(item) = self.document.get("channel") else {
            return Ok(None);
        };
        match item.as_str().and_then(Channel::parse) {
            Some(channel) => Ok(Some(channel)),
            None => Err(invalid(
                "channel is not \"stable\", \"beta\" or \"next\"".into(),
            )),
        }
    }

    pub fn set_channel(&mut self, channel: Channel) {
        self.document["channel"] = value(channel.name());
    }

    /// Whether the window looks for a new version as it starts: yes, unless it was turned off. A
    /// value that is neither is as if it was not there.
    pub fn looks_at_start(&self) -> bool {
        let item = self.document.get(LOOKS_AT_START);
        item.and_then(|item| item.as_bool()).unwrap_or(true)
    }

    pub fn set_looks_at_start(&mut self, looks: bool) {
        self.document[LOOKS_AT_START] = value(looks);
    }

    /// In one step: the file is the old one or the new one, never a part of it.
    pub fn write(&self, path: &Path) -> io::Result<()> {
        own_file::write(&self.document, path)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_channel_is_read_back_and_unknown_keys_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("kassets/settings.toml");
        assert_eq!(Settings::read(&path).unwrap().channel().unwrap(), None);

        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "# mine\nlater = 3\n\n[window]\nwide = true\n").unwrap();
        let mut settings = Settings::read(&path).unwrap();
        settings.set_channel(Channel::Next);
        settings.write(&path).unwrap();

        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("# mine\nlater = 3\n"), "{text}");
        assert!(text.contains("[window]\nwide = true\n"), "{text}");
        let channel = Settings::read(&path).unwrap().channel().unwrap();
        assert_eq!(channel, Some(Channel::Next));
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn looking_at_start_is_on_until_it_is_turned_off() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.toml");
        assert!(Settings::read(&path).unwrap().looks_at_start());
        let mut settings = Settings::read(&path).unwrap();
        settings.set_looks_at_start(false);
        settings.write(&path).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "look_at_start = false\n"
        );
        assert!(!Settings::read(&path).unwrap().looks_at_start());
        fs::write(&path, "look_at_start = \"no\"\n").unwrap();
        assert!(Settings::read(&path).unwrap().looks_at_start());
    }

    #[test]
    fn a_file_that_cannot_be_understood_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.toml");
        fs::write(&path, "channel = ").unwrap();
        assert!(Settings::read(&path).is_err());
        fs::write(&path, "channel = \"nightly\"\n").unwrap();
        assert!(Settings::read(&path).unwrap().channel().is_err());
    }

    #[test]
    fn the_file_is_in_the_configuration_folder_of_the_user() {
        let os = OsStr::new;
        let file = |folder: &str| Some(Path::new(folder).join("kassets/settings.toml"));
        assert_eq!(Settings::path(Some(os("/c")), Some(os("/h"))), file("/c"));
        assert_eq!(Settings::path(None, Some(os("/h"))), file("/h/.config"));
        assert_eq!(
            Settings::path(Some(os("rel")), Some(os("/h"))),
            file("/h/.config")
        );
        assert_eq!(Settings::path(None, None), None);
    }
}
