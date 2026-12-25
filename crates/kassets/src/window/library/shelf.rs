//! The categories as the window shows them: what `kassets.toml` says, and over it what is asked for
//! and is not written yet. Plain values, which know nothing of a window nor of the disk.

use std::collections::{HashMap, HashSet};

use gpui_design_system::SelectOption;
use kassets_core::categories::{Categories, key};

use super::filing::What;
use crate::output::shown;

/// One category.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    /// It stays the same when the category has another name.
    pub id: usize,
    pub name: String,
    key: String,
}

impl Kind {
    /// What the core tells it by: see [`key`].
    pub fn key(&self) -> &str {
        &self.key
    }
}

#[derive(Default)]
pub struct Shelf {
    /// By name. None is empty.
    list: Vec<Kind>,
    /// Where the category of each model is in `list`, by the number of the model. None for one that
    /// left the folder.
    of: Vec<Option<usize>>,
    /// Those that are offered for a model, in the same order.
    options: Vec<SelectOption>,
    /// The next id.
    next: usize,
}

impl Shelf {
    /// `ranks` are those of the models in the categories, by their numbers. `coming` is done over
    /// them, the oldest first. A category that was `before` keeps its id.
    pub fn new<'a>(
        categories: &Categories,
        ranks: &[Option<usize>],
        coming: impl IntoIterator<Item = &'a What>,
        before: &Self,
    ) -> Self {
        let list = categories.list().iter();
        let mut names: Vec<_> = list
            .map(|category| (category.key().to_owned(), category.name.clone()))
            .collect();
        let mut by_rank = vec![0; ranks.len()];
        for (at, category) in categories.list().iter().enumerate() {
            for rank in &category.models {
                by_rank[*rank] = at;
            }
        }
        let of = ranks.iter().map(|rank| rank.map(|rank| by_rank[rank]));
        let mut of: Vec<Option<usize>> = of.collect();
        for what in coming {
            follow(what, &mut names, &mut of);
        }

        // The first model of each: those with none are gone.
        let mut first = vec![None; names.len()];
        for (number, at) in of.iter().enumerate() {
            if let Some(at) = at {
                first[*at].get_or_insert(number);
            }
        }
        let mut there: Vec<(usize, usize)> = first
            .iter()
            .enumerate()
            .filter_map(|(at, first)| Some((at, (*first)?)))
            .collect();
        there.sort_by(|one, other| names[one.0].0.cmp(&names[other.0].0));

        let keys: HashSet<&str> = there.iter().map(|(at, _)| names[*at].0.as_str()).collect();
        let mut next = before.next;
        let mut taken = HashSet::new();
        let mut places = HashMap::new();
        let mut list = Vec::with_capacity(there.len());
        for (at, first) in there {
            let (key, name) = &names[at];
            // Another name for one that is gone, whose models are here.
            let renamed = || {
                let was = before.list.get((*before.of.get(first)?)?)?;
                (!keys.contains(was.key.as_str())).then_some(was.id)
            };
            let same = before.list.iter().find(|was| was.key == *key);
            let id = same.map(|was| was.id).or_else(renamed);
            let id = id.filter(|id| taken.insert(*id)).unwrap_or_else(|| {
                next += 1;
                next - 1
            });
            places.insert(at, list.len());
            list.push(Kind {
                id,
                name: name.clone(),
                key: key.clone(),
            });
        }
        let options = list.iter().map(|kind| {
            let name = shown(&kind.name);
            // No name is taken for another part of the list.
            SelectOption::new(format!("is-{name}"), name)
        });
        Self {
            options: options.collect(),
            of: of.iter().map(|at| at.map(|at| places[&at])).collect(),
            list,
            next,
        }
    }

    pub fn list(&self) -> &[Kind] {
        &self.list
    }

    /// Where the category of each model is in the list, by the number of the model.
    pub fn of(&self) -> &[Option<usize>] {
        &self.of
    }

    pub fn options(&self) -> &[SelectOption] {
        &self.options
    }

    pub fn get(&self, id: usize) -> Option<&Kind> {
        self.list.iter().find(|kind| kind.id == id)
    }

    pub fn index_of(&self, id: usize) -> Option<usize> {
        self.list.iter().position(|kind| kind.id == id)
    }

    /// The one a name goes to, whatever its accents and its case.
    pub fn named(&self, name: &str) -> Option<&Kind> {
        let key = key(name)?;
        self.list.iter().find(|kind| kind.key == key)
    }

    /// `name`, or the first that is not taken of `name 2`, `name 3`…
    pub fn free(&self, name: &str) -> String {
        let others = (2..).map(|rank| format!("{name} {rank}"));
        let mut names = std::iter::once(name.to_owned()).chain(others);
        let free = names.find(|name| self.named(name).is_none());
        free.unwrap_or_default()
    }
}

/// Does what is asked for. Taking a category back to its folders is only shown once it is written.
fn follow(what: &What, names: &mut Vec<(String, String)>, of: &mut [Option<usize>]) {
    let find = |names: &[(String, String)], key: &str| names.iter().position(|one| one.0 == key);
    match what {
        What::Move { models, to, .. } => {
            let Some(key) = key(to) else { return };
            let at = find(names, &key).unwrap_or_else(|| {
                names.push((key, to.clone()));
                names.len() - 1
            });
            for model in models {
                if let Some(Some(of)) = of.get_mut(*model) {
                    *of = at;
                }
            }
        }
        What::Rename { from, to } => {
            let from = key(from).and_then(|key| find(names, &key));
            let (Some(from), Some(key)) = (from, key(to)) else {
                return;
            };
            match find(names, &key).filter(|there| *there != from) {
                Some(there) => {
                    for of in of.iter_mut().flatten().filter(|of| **of == from) {
                        *of = there;
                    }
                }
                None => names[from] = (key, to.clone()),
            }
        }
        What::Reset(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use kassets_core::categories::Rules;

    use super::*;

    fn categories() -> Categories {
        let models = ["beds/a.glb", "chairs/b.glb", "chairs/c.glb", "lamps/d.glb"];
        let models = models.iter().map(PathBuf::from).collect();
        Categories::new(Path::new("/opened"), models, Rules::default())
    }

    /// The models are numbered from the last one of the folder to the first.
    fn shelf(coming: &[What], before: &Shelf) -> Shelf {
        Shelf::new(&categories(), &[3, 2, 1, 0].map(Some), coming, before)
    }

    fn places(shelf: &Shelf) -> Vec<usize> {
        shelf.of().iter().copied().flatten().collect()
    }

    fn said(shelf: &Shelf) -> Vec<(usize, &str)> {
        let list = shelf.list().iter();
        list.map(|kind| (kind.id, kind.name.as_str())).collect()
    }

    fn rename(from: &str, to: &str) -> What {
        What::Rename {
            from: from.into(),
            to: to.into(),
        }
    }

    fn file(models: &[usize], to: &str) -> What {
        What::Move {
            models: models.to_vec(),
            to: to.into(),
            name: None,
        }
    }

    #[test]
    fn a_category_stays_the_same_under_another_name() {
        let first = shelf(&[], &Shelf::default());
        assert_eq!(said(&first), [(0, "Beds"), (1, "Chairs"), (2, "Lamps")]);
        assert_eq!(places(&first), [2, 1, 1, 0]);
        let seats = shelf(&[rename("chairs", "Seats")], &first);
        assert_eq!(said(&seats), [(0, "Beds"), (2, "Lamps"), (1, "Seats")]);
        assert_eq!(places(&seats), [1, 2, 2, 0]);
        // It could not be written.
        assert_eq!(said(&shelf(&[], &seats)), said(&first));
        assert_eq!(seats.free("Seats"), "Seats 2");
        assert_eq!(seats.free("New"), "New");
    }

    #[test]
    fn a_name_that_is_taken_merges() {
        let first = shelf(&[], &Shelf::default());
        let merged = shelf(&[rename("Lamps", "CHAIRS")], &first);
        assert_eq!(said(&merged), [(0, "Beds"), (1, "Chairs")]);
        assert_eq!(places(&merged), [1, 1, 1, 0]);
        // Back again, it is another one: nothing that is there changes for it.
        assert_eq!(
            said(&shelf(&[], &merged)),
            [(0, "Beds"), (1, "Chairs"), (3, "Lamps")]
        );
    }

    #[test]
    fn what_is_asked_for_is_done_in_its_order() {
        let first = shelf(&[], &Shelf::default());
        let coming = [
            file(&[0, 3], "To mend"),
            rename("To mend", "Mended"),
            file(&[1], "mended"),
        ];
        let last = shelf(&coming, &first);
        assert_eq!(last.list().len(), 2);
        assert_eq!(last.named("MENDED").map(|kind| &*kind.name), Some("Mended"));
        assert_eq!(places(&last), [1, 1, 0, 1]);
        assert_eq!(first.next, 3);
    }

    #[test]
    fn a_model_that_left_is_in_no_category() {
        let first = shelf(&[], &Shelf::default());
        let models = ["beds/a.glb", "chairs/b.glb", "tables/e.glb"];
        let models = models.iter().map(PathBuf::from).collect();
        let now = Categories::new(Path::new("/opened"), models, Rules::default());
        // The last model of the lamps left, one of the chairs too, and another one came.
        let ranks = [None, None, Some(1), Some(0), Some(2)];
        let coming = [file(&[0, 4], "Beds")];
        let moved = Shelf::new(&now, &ranks, &coming, &first);
        assert_eq!(said(&moved), [(0, "Beds"), (1, "Chairs")]);
        assert_eq!(moved.of(), [None, None, Some(1), Some(0), Some(0)]);
        let there = Shelf::new(&now, &ranks, &[], &first);
        assert_eq!(said(&there), [(0, "Beds"), (1, "Chairs"), (3, "Tables")]);
    }
}
