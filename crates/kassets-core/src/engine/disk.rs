//! The folder of a build. It is made again from the project, so nothing in it is kept: but it is only
//! taken when it is one, and only what a build wrote there is taken away.

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use serde_json::{Map, Value};

use super::{Build, EngineError, MOST_TEXT, pieces, pieces_file, text};
use crate::folder::{Folder, is_hidden, read_at_most};
use crate::{exports, kept, project, rewrite};

/// Where a build goes when the project says nothing, from its root.
pub const BUILD: &str = "kassets/build";

/// The folders of a build. It writes nowhere else, but for the two files beside them.
pub(super) const OUTPUTS: &str = "outputs";
pub(super) const MODELS: &str = "models";
pub(super) const PICTURES: &str = "pictures";
/// Of what is broken before the game runs. No index names them: each has the name of its output.
pub(super) const PIECES: &str = "pieces";

/// What is read first, and written first and last.
const INDEX: &str = "index.json";
/// What the index of a build that is being written has more: no reader takes it.
const UNFINISHED: &str = "unfinished";
pub(super) const IGNORED: &str = ".gitignore";

/// The first line of the `.gitignore` of a build, which says that the folder is one.
const SIGN: &str = "# A build of Kassets: this folder is made again from the project.";

/// The letters and digits that [`project::beside`] draws for a file.
const DRAWN: usize = 6;

/// The bytes of a `.gitignore` that may be that of a build.
const MOST_SIGN: u64 = 4 << 10;

/// Where the build of a project goes.
#[derive(Clone, Debug)]
pub struct Place {
    root: PathBuf,
    /// From the root of the project, with `/`.
    said: String,
    whole: PathBuf,
}

/// What a build changed on the disk, by the paths from its folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Written {
    /// In the order they were written.
    pub written: Vec<String>,
    /// What the build of before had, and this one has not.
    pub removed: Vec<String>,
}

/// What the index of the last build says. Nothing, when there is none that is understood.
#[derive(Default)]
pub(super) struct Before {
    /// Whether that build was not stopped: the files are then those that it says.
    pub is_whole: bool,
    /// The identities of its outputs, in its order.
    pub ids: Vec<String>,
    /// By their identities.
    pub outputs: HashMap<String, WasMade>,
    /// Its materials and its pictures: see [`looks_of`].
    pub looks: LooksOf,
}

/// The materials and the pictures of an index, by their list and their identity.
pub(super) type LooksOf = HashMap<(&'static str, String), Value>;

/// An output of the last build.
pub(super) struct WasMade {
    pub content: String,
    /// Its description, from the folder of the build.
    pub file: String,
}

/// What an index says of the files beside it.
#[derive(Deserialize)]
struct Index {
    version: u32,
    outputs: Vec<Named>,
    pictures: Vec<Named>,
}

#[derive(Deserialize)]
struct Named {
    file: String,
}

impl Place {
    /// That of the project the opened folder is in, as its `kassets.toml` says it. The folder may not be
    /// there.
    pub fn of(opened: &Folder) -> Result<Self, EngineError> {
        let root = project::root_of(opened).to_owned();
        let written = project::engine_folder(opened);
        let written = written
            .map_err(|error| EngineError::Folder(format!("{}: {error}", project::FILE)))?
            // Written as it is by default, it is still in the folder of Kassets, where no other one goes.
            .filter(|it| !is_default(it));
        let (said, whole) = match written {
            None => (BUILD.to_owned(), root.join(BUILD)),
            Some(written) => exports::build_at(&root, &written).map_err(EngineError::Folder)?,
        };
        Ok(Self { root, said, whole })
    }

    /// The root of the project.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder of the build, from the root of the project.
    pub fn said(&self) -> &str {
        &self.said
    }

    /// What the last build said. Nothing is written, and no error is given: without it, all is new.
    pub(super) fn before(&self) -> Before {
        let Some((_, said)) = self.index() else {
            return Before::default();
        };
        let mut before = Before {
            is_whole: said.get(UNFINISHED) != Some(&Value::Bool(true)),
            looks: looks_of(&said),
            ..Before::default()
        };
        let outputs = said.get("outputs").and_then(Value::as_array);
        for output in outputs.into_iter().flatten() {
            let text = |key: &str| output[key].as_str().map(str::to_owned);
            // One that a stopped build added has a file alone.
            let (Some(id), Some(content), Some(file)) = (text("id"), text("content"), text("file"))
            else {
                continue;
            };
            if let Entry::Vacant(vacant) = before.outputs.entry(id) {
                before.ids.push(vacant.key().clone());
                vacant.insert(WasMade { content, file });
            }
        }
        before
    }

    /// The description of an output of the last build, by the file that its index names.
    pub(super) fn description(&self, file: &str) -> Option<Value> {
        serde_json::from_slice(&self.description_bytes(file)?).ok()
    }

    /// The same, as it is written.
    pub(super) fn description_bytes(&self, file: &str) -> Option<Vec<u8>> {
        self.is_own(OUTPUTS).ok()?;
        own_bytes(&self.whole.join(own_name(file)?), MOST_TEXT as u64)
    }

    /// The parts of the pieces of an output in the last build, each with what it was made from. None without a
    /// file of them that is understood.
    pub(super) fn made_from(&self, id: &str) -> Option<HashMap<String, [u8; 32]>> {
        self.is_own(PIECES).ok()?;
        let path = self.whole.join(pieces_file(id));
        // Before it is opened: a pipe would wait for ever.
        if !fs::symlink_metadata(&path).ok()?.is_file() {
            return None;
        }
        pieces::made_from(&mut File::open(path).ok()?)
    }

    /// Puts a build there, in the place of the one of before. What is the same already is not written,
    /// and nothing is when all is.
    pub fn write(&self, build: &Build) -> Result<Written, EngineError> {
        self.write_with(build, |_| Ok(()))
    }

    /// `meanwhile` is what happens just before a file is written: nothing, but for a test.
    fn write_with(
        &self,
        build: &Build,
        meanwhile: impl FnMut(&str) -> io::Result<()>,
    ) -> Result<Written, EngineError> {
        let made = kept::missing(std::slice::from_ref(&self.whole));
        let done = self.take().and_then(|()| {
            // One Kassets writes at a time. A disk that has no lock is written without.
            let _lock = File::open(&self.whole).ok().filter(|it| it.lock().is_ok());
            self.put_all(build, meanwhile)
        });
        if done.is_err() {
            kept::remove_empty(&made);
        }
        done
    }

    /// Refuses a folder that this build may not take: one that is not a build and holds something, or one
    /// that a link leads to, or that has a link where the build writes. It only reads: a plan is refused
    /// where its build is.
    pub(super) fn check(&self, build: &Build) -> Result<(), EngineError> {
        if !self.may_take()? {
            return Ok(());
        }
        let files = build.files.keys().map(String::as_str);
        let mut own = [OUTPUTS, MODELS, PICTURES, PIECES, INDEX]
            .into_iter()
            .chain(files);
        own.try_for_each(|name| self.is_own(name))
    }

    /// Refuses a folder that no build may take: one that cannot be made, that a link leads to, or that is
    /// not a build and holds something. Whether it is there. It only reads, and needs no build: it is
    /// asked before the scripts run too.
    pub fn may_take(&self) -> Result<bool, EngineError> {
        self.may_be_there()?;
        if fs::symlink_metadata(&self.whole).is_err() {
            return Ok(false);
        }
        // In that order: a plan has no lock, and the first file of a build that begins meanwhile says so.
        if self.index().is_none() && !self.is_empty()? && !is_build(&self.whole) {
            return Err(EngineError::Foreign(self.said.clone()));
        }
        Ok(true)
    }

    /// Whether the index that is there is the one of this build, to the byte.
    pub(super) fn has_index_of(&self, build: &Build) -> Result<bool, EngineError> {
        self.holds(INDEX, &build.index)
    }

    /// Whether a `.gitignore` is there. One that somebody wrote or changed is theirs: the index says then
    /// that the folder is a build.
    pub(super) fn has_ignored(&self) -> bool {
        fs::symlink_metadata(self.whole.join(IGNORED)).is_ok()
    }

    /// Whether a file of this build is there, with its size. It is not read: a build has thousands of files,
    /// and a plan is made each time a script is saved.
    pub(super) fn has_size_of(&self, build: &Build, name: &str) -> bool {
        let there = fs::symlink_metadata(self.whole.join(name));
        let size = there.ok().filter(|it| it.is_file()).map(|it| it.len());
        size.is_some() && size == build.files.get(name).map(|bytes| bytes.len() as u64)
    }

    /// Whether a file is in the folder, by its path from there.
    pub(super) fn has(&self, name: &str) -> bool {
        let there = fs::symlink_metadata(self.whole.join(name));
        there.is_ok_and(|it| it.is_file())
    }

    /// Refuses a folder that cannot be made, or that a link leads to.
    fn may_be_there(&self) -> Result<(), EngineError> {
        let refused = |error| EngineError::Io(self.whole.clone(), error);
        let mut above = self.whole.ancestors();
        if let Some(there) = above.find(|it| fs::symlink_metadata(it).is_ok()) {
            is_no_link(there)?;
            if !there.is_dir() {
                return Err(refused(io::ErrorKind::NotADirectory.into()));
            }
        }
        // A disk that is away leaves its place: what would be made there is taken for the project.
        fs::metadata(&self.root).map_err(refused)?;
        Ok(())
    }

    /// Makes the folder when it is not there.
    fn take(&self) -> Result<(), EngineError> {
        self.may_be_there()?;
        let made = fs::create_dir_all(&self.whole);
        made.map_err(|error| EngineError::Io(self.whole.clone(), error))
    }

    fn put_all(
        &self,
        build: &Build,
        mut meanwhile: impl FnMut(&str) -> io::Result<()>,
    ) -> Result<Written, EngineError> {
        self.check(build)?;
        let before = self.index();
        self.sweep()?;
        let mut changed: Vec<(&str, &[u8])> = Vec::new();
        for (name, bytes) in &build.files {
            if !self.holds(name, bytes)? {
                changed.push((name, bytes));
            }
        }
        let removed = self.gone(before.as_ref().map(|(index, _)| index), build);
        let is_same = changed.is_empty() && removed.is_empty() && self.has_index_of(build)?;

        let mut written = Vec::new();
        let mut put = |name: &str, bytes: &[u8]| -> Result<(), EngineError> {
            meanwhile(name)
                .and_then(|()| self.put(name, bytes))
                .map_err(|error| EngineError::Io(self.whole.join(name), error))?;
            written.push(name.to_owned());
            Ok(())
        };
        if !self.has_ignored() {
            let ignored = format!("{SIGN}\n# Git keeps nothing of it.\n*\n");
            put(IGNORED, ignored.as_bytes())?;
        }
        if !is_same {
            // When the build is stopped, the index still says that the folder is one, and names all that
            // may be there: the next one takes it away.
            let index = unfinished(before.map(|(_, said)| said), build);
            self.put(INDEX, &index)
                .map_err(|error| EngineError::Io(self.whole.join(INDEX), error))?;
            for (name, bytes) in changed {
                put(name, bytes)?;
            }
            for name in &removed {
                self.remove(name)?;
            }
            if removed.iter().any(|name| name.starts_with(PIECES)) {
                // The disk refuses it for a folder that still holds something, and one that stays harms nothing.
                let _ = fs::remove_dir(self.whole.join(PIECES));
            }
            put(INDEX, &build.index)?;
        }
        Ok(Written { written, removed })
    }

    /// The index that is there, with its text: that of a build that was stopped too. None when it is not
    /// one that is understood.
    fn index(&self) -> Option<(Index, Map<String, Value>)> {
        let bytes = own_bytes(&self.whole.join(INDEX), MOST_TEXT as u64)?;
        let index: Index = serde_json::from_slice(&bytes).ok()?;
        let said = serde_json::from_slice(&bytes).ok()?;
        (index.version == text::VERSION).then_some((index, said))
    }

    /// Whether nothing is there, but for what a build that was killed left of its first file: see
    /// [`project::beside`].
    fn is_empty(&self) -> Result<bool, EngineError> {
        let refused = |error| EngineError::Io(self.whole.clone(), error);
        let left = format!(".{IGNORED}.");
        for entry in fs::read_dir(&self.whole).map_err(refused)? {
            let name = entry.map_err(refused)?.file_name();
            if !name.as_encoded_bytes().starts_with(left.as_bytes()) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Takes away what a write that was killed left beside a file of the build, and nothing else: see
    /// [`is_left_beside`].
    fn sweep(&self) -> Result<(), EngineError> {
        for folder in ["", OUTPUTS, MODELS, PICTURES, PIECES] {
            let path = self.whole.join(folder);
            let refused = |error| EngineError::Io(path.clone(), error);
            let entries = match fs::read_dir(&path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                entries => entries.map_err(refused)?,
            };
            for entry in entries {
                let entry = entry.map_err(refused)?;
                let name = entry.file_name();
                let is_left = name.to_str().is_some_and(|it| is_left_beside(folder, it));
                if !is_left || !entry.file_type().is_ok_and(|it| it.is_file()) {
                    continue;
                }
                if let Err(error) = fs::remove_file(entry.path())
                    && error.kind() != io::ErrorKind::NotFound
                {
                    return Err(EngineError::Io(entry.path(), error));
                }
            }
        }
        Ok(())
    }

    /// Refuses a link in the place of what a build writes: it leads to what is not of the build.
    fn is_own(&self, name: &str) -> Result<(), EngineError> {
        let path = self.whole.join(name);
        match path.is_symlink() {
            true => Err(EngineError::Folder(format!(
                "{} is a link, and none is followed",
                path.display()
            ))),
            false => Ok(()),
        }
    }

    /// Whether a file of the build is there with these bytes.
    fn holds(&self, name: &str, bytes: &[u8]) -> Result<bool, EngineError> {
        self.is_own(name)?;
        let path = self.whole.join(name);
        rewrite::holds(&path, Some(bytes)).map_err(|error| EngineError::Io(path, error))
    }

    /// In one step: a file is the one of before or the new one, never a part of it.
    fn put(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let path = self.whole.join(name);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let beside = project::write_beside(&path, bytes)?;
        beside.persist(&path).map_err(|error| error.error)?;
        Ok(())
    }

    fn remove(&self, name: &str) -> Result<(), EngineError> {
        let path = self.whole.join(name);
        match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Err(EngineError::Io(path, error))
            }
            _ => Ok(()),
        }
    }

    /// The files that the index of before names, that are there, and that this build has not.
    fn gone(&self, before: Option<&Index>, build: &Build) -> Vec<String> {
        let mut gone = BTreeSet::new();
        for named in before
            .iter()
            .flat_map(|it| it.outputs.iter().chain(&it.pictures))
        {
            let Some(name) = own_name(&named.file) else {
                continue;
            };
            // The model and the pieces of an output have the name of its description.
            let step = name.strip_prefix(OUTPUTS);
            if let Some(step) = step.and_then(|it| it.strip_suffix(".json")) {
                gone.insert(format!("{MODELS}{step}.fbx"));
                gone.insert(format!("{PIECES}{step}.pieces"));
            }
            gone.insert(name);
        }
        let is_gone = |name: &String| {
            // A disk that passes over letter case has one file for the two.
            !build.files.contains_key(&name.to_lowercase()) && self.has(name)
        };
        gone.into_iter().filter(is_gone).collect()
    }
}

/// The index of a build while it is written: that of before, or an empty one, which says so, with the files
/// of this one that it does not name.
fn unfinished(before: Option<Map<String, Value>>, build: &Build) -> Vec<u8> {
    let mut index = before.unwrap_or_default();
    index.insert("version".to_owned(), text::VERSION.into());
    index.insert(UNFINISHED.to_owned(), true.into());
    for (list, folder) in [("outputs", OUTPUTS), ("pictures", PICTURES)] {
        let named = index
            .entry(list)
            .or_insert_with(|| Value::Array(Vec::new()));
        let Value::Array(named) = named else {
            continue;
        };
        let known: BTreeSet<String> = (named.iter())
            .filter_map(|it| it["file"].as_str())
            .map(str::to_owned)
            .collect();
        let is_there = |name: &&String| {
            let file = name
                .strip_prefix(folder)
                .and_then(|it| it.strip_prefix('/'));
            file.is_some() && !known.contains(*name)
        };
        for name in build.files.keys().filter(is_there) {
            named.push(serde_json::json!({ "file": name }));
        }
    }
    Value::Object(index).to_string().into_bytes()
}

/// Those that an index says.
pub(super) fn looks_of(index: &Map<String, Value>) -> LooksOf {
    let mut looks = HashMap::new();
    for list in ["materials", "pictures"] {
        let all = index.get(list).and_then(Value::as_array);
        for look in all.into_iter().flatten() {
            if let Some(id) = look["id"].as_str() {
                looks.insert((list, id.to_owned()), look.clone());
            }
        }
    }
    looks
}

/// Whether a folder says that it is a build of Kassets: what is in it is no model of the project.
pub(crate) fn is_build(folder: &Path) -> bool {
    let text = own_bytes(&folder.join(IGNORED), MOST_SIGN);
    text.is_some_and(|text| text.starts_with(SIGN.as_bytes()))
}

/// Whether a folder that `to` writes is [`BUILD`], once what changes nothing in it is left out.
fn is_default(written: &str) -> bool {
    let steps = Path::new(written).components();
    let steps = steps.filter(|it| *it != Component::CurDir);
    steps.eq(Path::new(BUILD).components())
}

/// What a file holds, when it is one, is no link and is not larger than that.
fn own_bytes(path: &Path, most: u64) -> Option<Vec<u8>> {
    // Before it is opened: a pipe would wait for ever.
    let kind = fs::symlink_metadata(path).ok()?;
    kind.is_file().then(|| read_at_most(path, most).ok())?
}

/// The path of a file that an index names, when it is one that a build writes. The index is a file as
/// any other: it may name what is out of its folder.
fn own_name(written: &str) -> Option<String> {
    let name = kept::inside(written)?;
    let (folder, file) = name.split_once('/')?;
    let is_own = [OUTPUTS, MODELS, PICTURES].contains(&folder)
        && !file.contains(['/', '\\'])
        && !is_hidden(file.as_ref());
    is_own.then_some(name)
}

/// Whether a name in a folder of the build, or in the build itself for `""`, is that of a file that
/// [`project::beside`] wrote for one of the build: a point, its name, a point and the letters it drew.
fn is_left_beside(folder: &str, name: &str) -> bool {
    let Some((own, drawn)) = name.strip_prefix('.').and_then(|it| it.rsplit_once('.')) else {
        return false;
    };
    let is_drawn = drawn.len() == DRAWN && drawn.bytes().all(|it| it.is_ascii_alphanumeric());
    let extensions: &[&str] = match folder {
        OUTPUTS => &["json"],
        MODELS => &["fbx"],
        PICTURES => &["png", "jpg"],
        PIECES => &["pieces"],
        _ => return is_drawn && [INDEX, IGNORED].contains(&own),
    };
    // Those of the names of the build: see `text::file_name`.
    let is_kept =
        |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.');
    let is_own = own.rsplit_once('.').is_some_and(|(base, extension)| {
        extensions.contains(&extension)
            && !base.is_empty()
            && !base.starts_with('.')
            && base.chars().all(is_kept)
    });
    is_drawn && is_own
}

fn is_no_link(folder: &Path) -> Result<(), EngineError> {
    exports::is_no_link(folder).map_err(|error| EngineError::Folder(error.to_string()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// A build of these outputs, each with one text.
    fn build(outputs: &[(&str, &str)]) -> Build {
        let file = |name: &str| format!("{OUTPUTS}/{name}.json");
        let files: BTreeMap<String, Vec<u8>> = (outputs.iter())
            .map(|(name, text)| (file(name), text.as_bytes().to_vec()))
            .collect();
        let lines = outputs.iter().map(|(name, text)| {
            let line = serde_json::json!({ "file": file(name), "content": text });
            line.to_string()
        });
        let lines: Vec<String> = lines.collect();
        let index = format!(
            "{{\"version\":1,\"outputs\":[{}],\"pictures\":[]}}",
            lines.join(",")
        );
        Build {
            outputs: Vec::new(),
            lost: Vec::new(),
            files,
            index: index.into_bytes(),
        }
    }

    fn a_project() -> (tempfile::TempDir, Place) {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join(project::FILE), "").unwrap();
        let place = Place::of(&Folder::open(home.path()).unwrap()).unwrap();
        (home, place)
    }

    /// Whether the index says that its build is not done, and the files that it names.
    fn said(place: &Place) -> (bool, BTreeSet<String>) {
        let bytes = fs::read(place.whole.join(INDEX)).unwrap();
        let index: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let lists = ["outputs", "pictures"].map(|list| index[list].as_array().unwrap());
        let named = lists.into_iter().flatten();
        let files = named.map(|it| it["file"].as_str().unwrap().to_owned());
        (index["unfinished"] == true, files.collect())
    }

    #[test]
    fn a_build_that_was_stopped_is_told() {
        let (_home, place) = a_project();
        let there = |name: &str| place.whole.join(name).exists();
        place.write(&build(&[("a", "1"), ("b", "1")])).unwrap();
        assert!(!said(&place).0);

        // It stops at its second file: the index says so, and names what may be there, of before and of now.
        let next = build(&[("a", "2"), ("c", "2")]);
        let stopped = place.write_with(&next, |name| {
            assert!(said(&place).0, "{name}");
            match name {
                "outputs/c.json" => Err(io::Error::other("stopped")),
                _ => Ok(()),
            }
        });
        assert!(matches!(stopped, Err(EngineError::Io(..))), "{stopped:?}");
        let all = ["outputs/a.json", "outputs/b.json", "outputs/c.json"];
        assert_eq!(said(&place), (true, all.map(str::to_owned).into()));
        assert!(there("outputs/a.json") && there("outputs/b.json"));

        // The next one takes the folder again, and takes away what the one before it had.
        let done = place.write(&build(&[("d", "3")])).unwrap();
        assert_eq!(done.written, ["outputs/d.json", INDEX]);
        assert_eq!(done.removed, ["outputs/a.json", "outputs/b.json"]);
        assert_eq!(said(&place), (false, ["outputs/d.json".to_owned()].into()));
        assert_eq!(
            place.write(&build(&[("d", "3")])).unwrap(),
            Written::default()
        );
    }

    #[test]
    fn a_stopped_build_is_one_whatever_its_gitignore_says() {
        let (_home, place) = a_project();
        let ignored = place.whole.join(IGNORED);
        place.write(&build(&[("a", "1")])).unwrap();
        fs::write(&ignored, "mine").unwrap();
        let next = build(&[("a", "2"), ("b", "2")]);
        let stopped = place.write_with(&next, |name| match name {
            "outputs/b.json" => Err(io::Error::other("stopped")),
            _ => Ok(()),
        });
        stopped.unwrap_err();
        assert!(!is_build(&place.whole));

        let done = place.write(&next).unwrap();
        assert_eq!(done.written, ["outputs/b.json", INDEX]);
        assert_eq!(fs::read_to_string(&ignored).unwrap(), "mine");
    }

    #[test]
    fn a_first_build_that_was_stopped_left_a_folder_of_its_own() {
        let (_home, place) = a_project();
        let first = build(&[("a", "1")]);
        let stopped = place.write_with(&first, |name| match name {
            "outputs/a.json" => Err(io::Error::other("stopped")),
            _ => Ok(()),
        });
        stopped.unwrap_err();
        assert!(is_build(&place.whole));
        let done = place.write(&first).unwrap();
        assert_eq!(done.written, ["outputs/a.json", INDEX]);
    }

    #[test]
    fn the_pieces_of_a_build_that_was_stopped_go_when_the_next_one_has_none() {
        let (_home, place) = a_project();
        let mut broken = build(&[("a", "1")]);
        let name = format!("{PIECES}/a.pieces");
        broken.files.insert(name.clone(), b"1".to_vec());
        // The file of the pieces is there, and the index is not written yet.
        let stopped = place.write_with(&broken, |name| match name {
            INDEX => Err(io::Error::other("stopped")),
            _ => Ok(()),
        });
        stopped.unwrap_err();
        assert!(place.has(&name));
        let done = place.write(&build(&[("a", "1")])).unwrap();
        assert_eq!(done.written, [INDEX]);
        assert_eq!(done.removed, [name]);
    }

    #[test]
    fn a_first_build_that_was_killed_as_it_began_is_made_again() {
        let (_home, place) = a_project();
        fs::create_dir_all(&place.whole).unwrap();
        // The file that is written beside, before it takes its place.
        let path = place.whole.join(IGNORED);
        let beside = project::write_beside(&path, b"half").unwrap();
        let (_file, left) = beside.keep().unwrap();
        assert!(left.exists() && !path.exists());
        let done = place.write(&build(&[("a", "1")])).unwrap();
        assert_eq!(done.written, [IGNORED, "outputs/a.json", INDEX]);

        // Any other hidden file is of somebody.
        let (_home, place) = a_project();
        fs::create_dir_all(&place.whole).unwrap();
        fs::write(place.whole.join(".mine"), "").unwrap();
        let refused = place.write(&build(&[("a", "1")]));
        assert!(matches!(refused, Err(EngineError::Foreign(_))));
    }

    #[test]
    fn what_a_killed_write_left_beside_is_taken_away() {
        let (_home, place) = a_project();
        place.write(&build(&[("a", "1")])).unwrap();
        // As a write that was killed leaves it, in each folder of the build and beside the index.
        let mut left = Vec::new();
        for name in [
            INDEX,
            IGNORED,
            "outputs/a.json",
            "models/a.fbx",
            "pictures/a.png",
            "pictures/b.jpg",
            "pieces/a.pieces",
        ] {
            let path = place.whole.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let (_file, beside) = project::write_beside(&path, b"half")
                .unwrap()
                .keep()
                .unwrap();
            left.push(beside);
        }
        // What has not that very form is of somebody.
        let mine = [
            "outputs/.a.json.mine",
            "outputs/.a.json.Ab12Cd.old",
            "outputs/.a.fbx.Ab12Cd",
            "outputs/..json.Ab12Cd",
            "outputs/.mine",
            "models/.A.fbx.Ab12Cd",
            "pictures/.a.webp.Ab12Cd",
            ".a.json.Ab12Cd",
        ];
        for name in mine {
            fs::write(place.whole.join(name), "mine").unwrap();
        }

        let done = place.write(&build(&[("a", "1")])).unwrap();
        assert_eq!(done, Written::default());
        for path in &left {
            assert!(!path.exists(), "{}", path.display());
        }
        for name in mine {
            assert!(place.whole.join(name).exists(), "{name}");
        }
    }

    #[test]
    fn a_gitignore_that_somebody_wrote_is_left() {
        let (_home, place) = a_project();
        let ignored = place.whole.join(IGNORED);
        let read = || fs::read_to_string(&ignored).unwrap();
        place.write(&build(&[("a", "1")])).unwrap();

        // The folder is kept in Git: its first line still says what it is.
        let kept = format!("{SIGN}\n!*\n");
        fs::write(&ignored, &kept).unwrap();
        let done = place.write(&build(&[("a", "2")])).unwrap();
        assert_eq!(done.written, ["outputs/a.json", INDEX]);
        assert_eq!(read(), kept);

        // Without that line, the index says it alone.
        fs::write(&ignored, "mine").unwrap();
        let done = place.write(&build(&[("a", "3")])).unwrap();
        assert_eq!(done.written, ["outputs/a.json", INDEX]);
        assert_eq!(read(), "mine");
        assert!(!is_build(&place.whole));

        fs::remove_file(&ignored).unwrap();
        let done = place.write(&build(&[("a", "3")])).unwrap();
        assert_eq!(done.written, [IGNORED]);
        assert!(is_build(&place.whole));
    }

    #[test]
    fn the_folder_of_kassets_is_taken_however_it_is_written() {
        let (home, _) = a_project();
        for to in [
            "kassets/build",
            "kassets/build/",
            "./kassets/build",
            "kassets//build",
        ] {
            fs::write(
                home.path().join(project::FILE),
                format!("[engine]\nto = \"{to}\"\n"),
            )
            .unwrap();
            let place = Place::of(&Folder::open(home.path()).unwrap());
            let place = place.unwrap_or_else(|error| panic!("{to}: {error}"));
            assert_eq!(place.said(), BUILD, "{to}");
        }
    }

    #[test]
    fn a_name_of_an_index_is_one_that_a_build_writes() {
        for name in ["outputs/a.json", "models/a.fbx", "pictures/a.png"] {
            assert_eq!(own_name(name).as_deref(), Some(name));
        }
        for name in [
            "",
            "a.json",
            "outputs",
            "outputs/../a.json",
            "../outputs/a.json",
            "/outputs/a.json",
            "outputs/a/b.json",
            "outputs/a\\b.json",
            "outputs/.a",
            "other/a.json",
        ] {
            assert_eq!(own_name(name), None, "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_build_follows_no_link() {
        use std::os::unix::fs::symlink;
        let (home, place) = a_project();
        let mine = home.path().join("mine");
        fs::create_dir(&mine).unwrap();
        fs::create_dir(home.path().join("kassets")).unwrap();
        symlink(&mine, &place.whole).unwrap();
        let one = build(&[("a", "1")]);
        assert!(matches!(place.write(&one), Err(EngineError::Folder(_))));
        fs::remove_file(&place.whole).unwrap();

        place.write(&one).unwrap();
        fs::remove_dir_all(place.whole.join(OUTPUTS)).unwrap();
        symlink(&mine, place.whole.join(OUTPUTS)).unwrap();
        assert!(matches!(place.write(&one), Err(EngineError::Folder(_))));
        assert_eq!(fs::read_dir(&mine).unwrap().count(), 0);
    }
}
