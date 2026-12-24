//! The models of the list, sorted by name, and the one that is chosen: plain values, which know
//! nothing of a window.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::time::Instant;

use gpui_kit::SharedString;

use crate::output::shown;

/// Where a model is in the list. It stays the same while others come before it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// In lowercase.
    name: String,
    pub path: PathBuf,
}

pub struct Row {
    pub place: Place,
    /// The file without its extension.
    pub name: SharedString,
    pub format: &'static str,
    /// From the opened folder. None when the model is directly in it.
    pub folder: Option<SharedString>,
    /// When it came in the list.
    pub arrived: Option<Instant>,
}

impl Row {
    pub fn of(root: &Path, path: PathBuf) -> Self {
        let text = |path: &Path| shown(&path.to_string_lossy());
        let name = text(path.file_stem().unwrap_or_default().as_ref());
        let extension = path.extension().unwrap_or_default();
        let is = |known: &str| extension.eq_ignore_ascii_case(known);
        let folder = path.parent().and_then(|at| at.strip_prefix(root).ok());
        let folder = folder.filter(|folder| !folder.as_os_str().is_empty());
        Self {
            name: name.clone().into(),
            format: if is("fbx") {
                "FBX"
            } else if is("glb") {
                "GLB"
            } else {
                "glTF"
            },
            folder: folder.map(|folder| text(folder).into()),
            arrived: None,
            place: Place {
                name: name.to_lowercase(),
                path,
            },
        }
    }
}

#[derive(Default)]
pub struct Rows {
    list: Vec<Row>,
    chosen: Option<Place>,
}

impl Rows {
    /// The list is already sorted: the sort finds it as one run, and only merges the new ones.
    pub fn add(&mut self, rows: Vec<Row>) {
        self.list.extend(rows);
        self.list.sort_by(|one, other| one.place.cmp(&other.place));
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&Row> {
        self.list.get(index)
    }

    pub fn index_of(&self, place: &Place) -> Option<usize> {
        let order = |row: &Row| -> Ordering { row.place.cmp(place) };
        self.list.binary_search_by(order).ok()
    }

    pub fn chosen(&self) -> Option<&Place> {
        self.chosen.as_ref()
    }

    pub fn chosen_index(&self) -> Option<usize> {
        self.index_of(self.chosen.as_ref()?)
    }

    /// Whether the choice changed.
    pub fn choose(&mut self, index: usize) -> bool {
        let Some(row) = self.list.get(index) else {
            return false;
        };
        if self.chosen.as_ref() == Some(&row.place) {
            return false;
        }
        self.chosen = Some(row.place.clone());
        true
    }
}
