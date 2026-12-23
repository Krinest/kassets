//! The settings of the user: one TOML file of Kassets, written only when a choice is made. What
//! the file holds that is not known here is kept as it is.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, value};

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
    /// Where the file is, from `XDG_CONFIG_HOME` and `HOME`. As the XDG specification says, a
    /// folder that is not absolute does not count.
    pub fn path(config_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
        let absolute = |folder: Option<&OsStr>| {
            folder
                .map(PathBuf::from)
                .filter(|folder| folder.is_absolute())
        };
        let config = absolute(config_home).or_else(|| Some(absolute(home)?.join(".config")))?;
        Some(config.join("kassets/settings.toml"))
    }

    /// A file that is not there holds no choice.
    pub fn read(path: &Path) -> io::Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        match text.parse() {
            Ok(document) => Ok(Self { document }),
            Err(error) => Err(invalid(format!("not TOML: {error}"))),
        }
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

    /// In one step: the file is the old one or the new one, never a part of it. A link is
    /// followed, so that it stays a link.
    pub fn write(&self, path: &Path) -> io::Result<()> {
        let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let folder = path
            .parent()
            .ok_or_else(|| invalid("a file without a folder".into()))?;
        fs::create_dir_all(folder)?;
        let beside = folder.join(format!(".settings.toml.{}", std::process::id()));
        let written = (|| {
            let mut file = File::create(&beside)?;
            if let Ok(old) = fs::metadata(&path) {
                file.set_permissions(old.permissions())?;
            }
            file.write_all(self.document.to_string().as_bytes())?;
            file.sync_all()?;
            fs::rename(&beside, &path)
        })();
        if written.is_err() {
            // Nothing to say of it: the error of the write is the one that counts.
            let _ = fs::remove_file(&beside);
        }
        written
    }
}

fn invalid(what: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

#[cfg(test)]
mod tests {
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
