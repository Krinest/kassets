//! The tabs of the window: the library, then the models that were opened, each with its camera and
//! its light. Plain values, which know nothing of a window.
//!
//! A tab does not hold its model: the loader is asked for it again when the tab is shown, so that
//! many tabs take no more memory than one.

use std::path::{Component, Path, PathBuf};

use gpui_kit::SharedString;

use super::pose::Pose;
use super::rows::Row;
use crate::output::shown;

/// A tab, as long as it is there. The number of one that is closed is never given to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id(pub u64);

/// The first tab, which is never closed.
pub const LIBRARY: Id = Id(0);

struct Tab {
    id: Id,
    row: Row,
    pose: Pose,
}

/// A tab that was closed, and where it was.
pub struct Gone {
    tab: Tab,
    at: usize,
    /// Its place among those that were shown.
    used: usize,
}

pub struct OpenTabs {
    /// In the order they were opened.
    models: Vec<Tab>,
    library: Pose,
    /// All of them, the library too, by the last time they were shown: the last one is shown now.
    used: Vec<Id>,
    given: u64,
}

impl Default for OpenTabs {
    fn default() -> Self {
        Self {
            models: Vec::new(),
            library: Pose::default(),
            used: vec![LIBRARY],
            given: 0,
        }
    }
}

impl OpenTabs {
    pub fn shown(&self) -> Id {
        *self.used.last().expect("the library is never closed")
    }

    pub fn is_library(&self) -> bool {
        self.shown() == LIBRARY
    }

    /// From left to right.
    pub fn ids(&self) -> Vec<Id> {
        let models = self.models.iter().map(|tab| tab.id);
        [LIBRARY].into_iter().chain(models).collect()
    }

    /// The model of the tab that is shown. None for the library, whose model is the chosen one.
    pub fn model(&self) -> Option<&Row> {
        let id = self.shown();
        let tab = self.models.iter().find(|tab| tab.id == id);
        tab.map(|tab| &tab.row)
    }

    /// The tabs of the models, from left to right.
    pub fn models(&self) -> impl Iterator<Item = (Id, &Row)> {
        self.models.iter().map(|tab| (tab.id, &tab.row))
    }

    /// The model of each tab, by the last time it was shown. None for the library.
    pub fn used(&self) -> impl Iterator<Item = Option<&Row>> {
        self.used.iter().map(|id| {
            let tab = self.models.iter().find(|tab| tab.id == *id);
            tab.map(|tab| &tab.row)
        })
    }

    /// The tab of a model.
    pub fn of(&self, path: &Path) -> Option<Id> {
        let tab = self.models.iter().find(|tab| tab.row.place.path == path);
        tab.map(|tab| tab.id)
    }

    /// Opens a model that has no tab yet, and shows it.
    pub fn open(&mut self, row: Row) -> Id {
        self.given += 1;
        let id = Id(self.given);
        self.models.push(Tab {
            id,
            row,
            pose: self.library.clone(),
        });
        self.used.push(id);
        id
    }

    /// Gives a tab to a model that has none, and leaves the one that is shown.
    pub fn open_behind(&mut self, row: Row, pose: &Pose) {
        let shown = self.shown();
        let id = self.open(row);
        self.keep(id, pose);
        self.show(shown);
    }

    /// The model of a tab. None for the library.
    pub fn row(&self, id: Id) -> Option<&Row> {
        let tab = self.models.iter().find(|tab| tab.id == id);
        tab.map(|tab| &tab.row)
    }

    pub fn show(&mut self, id: Id) {
        if self.used.contains(&id) {
            self.used.retain(|used| *used != id);
            self.used.push(id);
        }
    }

    /// The one that was shown before it is shown again. None for the library, which stays.
    pub fn close(&mut self, id: Id) -> Option<Gone> {
        let at = self.models.iter().position(|tab| tab.id == id)?;
        let used = self.used.iter().position(|used| *used == id)?;
        self.used.remove(used);
        Some(Gone {
            tab: self.models.remove(at),
            at,
            used,
        })
    }

    /// The same tab again, at its place. It is not shown yet.
    pub fn bring_back(&mut self, gone: Gone) -> Id {
        let id = gone.tab.id;
        let used = gone.used.min(self.used.len() - 1);
        self.used.insert(used, id);
        let at = gone.at.min(self.models.len());
        self.models.insert(at, gone.tab);
        id
    }

    pub fn close_all(&mut self) {
        self.models.clear();
        self.used = vec![LIBRARY];
    }

    /// The one that is `by` tabs to the right of the one that is shown, round the ends.
    pub fn beside(&self, by: isize) -> Id {
        let ids = self.ids();
        let shown = self.shown();
        let at = ids.iter().position(|id| *id == shown).unwrap_or(0);
        ids[(at as isize + by).rem_euclid(ids.len() as isize) as usize]
    }

    /// Where the model of a tab was last looked at from.
    pub fn pose(&self, id: Id) -> &Pose {
        let tab = self.models.iter().find(|tab| tab.id == id);
        tab.map_or(&self.library, |tab| &tab.pose)
    }

    /// Nothing is kept for a tab that was closed meanwhile.
    pub fn keep(&mut self, id: Id, pose: &Pose) {
        if id == LIBRARY {
            self.library = pose.clone();
        } else if let Some(tab) = self.models.iter_mut().find(|tab| tab.id == id) {
            tab.pose = pose.clone();
        }
    }

    /// The names of the models, from left to right. One that another tab has too is followed by as
    /// much of its folder as it takes to tell them apart.
    pub fn names(&self) -> Vec<SharedString> {
        self.models.iter().map(|tab| self.name(tab)).collect()
    }

    fn name(&self, tab: &Tab) -> SharedString {
        let path = &*tab.row.place.path;
        let others = self.models.iter().filter(|other| other.id != tab.id);
        let others = others.filter(|other| other.row.name == tab.row.name);
        let others = others.map(|other| &*other.row.place.path);
        let (beside, elsewhere): (Vec<&Path>, Vec<&Path>) =
            others.partition(|other| other.parent() == path.parent());
        // Two formats of the same model.
        let name = match path.file_name().filter(|_| !beside.is_empty()) {
            Some(file) => shown(&file.to_string_lossy()).into(),
            None => tab.row.name.clone(),
        };
        if elsewhere.is_empty() {
            return name;
        }
        let deepest = path.components().count();
        let is_enough = |length: &usize| {
            let folder = end(path, *length);
            elsewhere.iter().all(|other| end(other, *length) != folder)
        };
        let length = (1..deepest).find(is_enough).unwrap_or(deepest);
        let folder = shown(&end(path, length).to_string_lossy());
        format!("{name} · {folder}").into()
    }
}

/// The last folders on the way to a file.
pub(super) fn end(file: &Path, length: usize) -> PathBuf {
    let folders: Vec<Component> = file
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .collect();
    folders[folders.len().saturating_sub(length)..]
        .iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs(files: &[&str]) -> OpenTabs {
        let mut tabs = OpenTabs::default();
        for file in files {
            let root = Path::new("/models");
            tabs.open(Row::of(root, root.join(file)));
        }
        tabs
    }

    #[test]
    fn two_tabs_of_the_same_name_are_told_apart() {
        assert_eq!(
            tabs(&["old/chair.glb", "old/lamp.glb"]).names(),
            ["chair", "lamp"]
        );
        assert_eq!(
            tabs(&["old/chair.glb", "new/chair.glb", "lamp.glb"]).names(),
            ["chair · old", "chair · new", "lamp"]
        );
        // One of them directly in the opened folder.
        assert_eq!(
            tabs(&["chair.glb", "new/chair.glb"]).names(),
            ["chair · models", "chair · new"]
        );
        assert_eq!(
            tabs(&["a/seats/chair.glb", "b/seats/chair.glb"]).names(),
            ["chair · a/seats", "chair · b/seats"]
        );
        // Two formats, in the same folder.
        assert_eq!(
            tabs(&["old/chair.glb", "old/chair.fbx"]).names(),
            ["chair.glb", "chair.fbx"]
        );
        // Once alone, a name is enough.
        let mut tabs = tabs(&["old/chair.glb", "new/chair.glb"]);
        tabs.close(tabs.ids()[1]);
        assert_eq!(tabs.names(), ["chair"]);
    }

    #[test]
    fn a_tab_comes_back_at_its_place() {
        let mut tabs = tabs(&["a.glb", "b.glb", "c.glb"]);
        let before = tabs.ids();
        let [_, a, b, c] = before[..] else {
            panic!("the library and three models");
        };
        let gone = tabs.close(b).unwrap();
        assert_eq!(tabs.bring_back(gone), b);
        assert_eq!((tabs.ids(), tabs.shown()), (before, c));
        // The one that was shown, once fewer are there.
        let gone = tabs.close(c).unwrap();
        tabs.close(a);
        tabs.bring_back(gone);
        assert_eq!((tabs.ids(), tabs.shown()), (vec![LIBRARY, b, c], b));
        tabs.close(b);
        assert_eq!(tabs.shown(), c);
        assert!(tabs.close(LIBRARY).is_none());
    }

    #[test]
    fn the_tab_before_is_the_last_that_was_shown() {
        let mut tabs = tabs(&["a.glb", "b.glb", "c.glb"]);
        let [_, a, b, c] = tabs.ids()[..] else {
            panic!("the library and three models");
        };
        tabs.show(a);
        tabs.close(a);
        assert_eq!(tabs.shown(), c);
        // One that is not shown.
        tabs.close(b);
        assert_eq!(tabs.shown(), c);
        tabs.close(c);
        assert!(tabs.is_library());
        tabs.close(LIBRARY);
        assert_eq!(tabs.ids(), [LIBRARY]);
        // One that is not there any more.
        tabs.show(a);
        assert!(tabs.is_library());
    }
}
