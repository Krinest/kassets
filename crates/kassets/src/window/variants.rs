//! The variants of the models that were looked at, and which one each model wears. Plain values,
//! which know nothing of a window nor of the disk.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use gpui_kit::SharedString;
use kassets_core::changes::Changes;
use kassets_core::scripts::is_script;
use kassets_core::variants::{Variant, folded};

/// What a model is called when nothing is worn on it and something is tried.
pub const NOT_KEPT: &str = "Not kept";

/// What a model is called when nothing is worn nor tried on it, by its file: the one of a script is
/// as the script says, whatever was shown first.
pub fn as_was(file: &str) -> &'static str {
    match is_script(Path::new(file)) {
        true => "As written",
        false => "As opened",
    }
}

/// The same after other words.
pub fn as_was_within(file: &str) -> &'static str {
    match is_script(Path::new(file)) {
        true => "as written",
        false => "as opened",
    }
}

/// A variant, by the name of its file, before anything else of it is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub file: SharedString,
    pub name: SharedString,
}

/// What is worn, and what a trial is made on: a model as it was opened, or one of its variants.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Of {
    /// The file of the model, from the opened folder.
    pub file: SharedString,
    /// The name of the file of the variant.
    pub variant: Option<SharedString>,
}

impl Of {
    pub fn opened(file: &SharedString) -> Self {
        Self {
            file: file.clone(),
            variant: None,
        }
    }

    pub fn on(file: &SharedString, variant: &Variant) -> Self {
        Self {
            file: file.clone(),
            variant: Some(variant.file.clone().into()),
        }
    }
}

#[derive(Default)]
pub struct Variants {
    /// Those of each model, as they are listed.
    by_file: HashMap<SharedString, Vec<Arc<Variant>>>,
    /// None for a model as it was opened.
    worn: HashMap<SharedString, SharedString>,
}

impl Variants {
    /// By their names, those of a number in its order.
    pub fn list(&self, file: &SharedString) -> &[Arc<Variant>] {
        self.by_file
            .get(file)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub fn get(&self, of: &Of) -> Option<&Arc<Variant>> {
        let file = of.variant.as_ref()?;
        let mut all = self.list(&of.file).iter();
        all.find(|it| it.file == file.as_ref())
    }

    /// What it looks like without a trial. None for a model as it was opened.
    pub fn kept(&self, of: &Of) -> Option<&Changes> {
        self.get(of).map(|variant| &variant.changes)
    }

    /// What a model wears.
    pub fn worn(&self, file: &SharedString) -> Of {
        Of {
            file: file.clone(),
            variant: self.worn.get(file).cloned(),
        }
    }

    /// Each model that wears one, with its file.
    pub fn every_worn(&self) -> impl Iterator<Item = (&SharedString, &SharedString)> {
        self.worn.iter()
    }

    pub fn wear(&mut self, of: &Of) {
        match of.variant.clone().filter(|_| self.get(of).is_some()) {
            Some(variant) => self.worn.insert(of.file.clone(), variant),
            None => self.worn.remove(&of.file),
        };
    }

    /// One that was kept, in place of what it was.
    pub fn put(&mut self, file: &SharedString, variant: Arc<Variant>) {
        let mut all = self.list(file).to_vec();
        all.retain(|it| it.file != variant.file);
        all.push(variant);
        self.set(file, all);
    }

    pub fn remove(&mut self, of: &Of) {
        let mut all = self.list(&of.file).to_vec();
        all.retain(|it| Some(it.file.as_str()) != of.variant.as_deref());
        self.set(&of.file, all);
    }

    /// These are all those of a model. One that is worn and is not there any more leaves the model
    /// as it was opened.
    pub fn set(&mut self, file: &SharedString, mut all: Vec<Arc<Variant>>) {
        all.sort_by_cached_key(|it| (in_order(&it.name), it.file.clone()));
        self.by_file.insert(file.clone(), all);
        let worn = self.worn(file);
        self.wear(&worn);
    }

    /// The one that a name is of. Neither the case nor the accents tell two of them apart: nobody
    /// would choose the right one in the list.
    pub fn named(&self, file: &SharedString, name: &str) -> Option<&Arc<Variant>> {
        let name = folded(name.trim());
        self.list(file).iter().find(|it| folded(&it.name) == name)
    }
}

/// `Blue 2` is before `Blue 10`.
pub fn in_order(name: &str) -> Vec<(String, u64)> {
    let mut order = vec![(String::new(), 0_u64)];
    for letter in folded(name).chars() {
        let Some((words, number)) = order.last_mut() else {
            break;
        };
        match letter.to_digit(10) {
            Some(digit) => *number = number.saturating_mul(10).saturating_add(digit.into()),
            None if *number > 0 => order.push((letter.into(), 0)),
            None => words.push(letter),
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_in_its_order() {
        let mut names = ["Blue 10", "blue 2", "Écru", "Dark", "Blue", "Blue 2 b"];
        names.sort_by_cached_key(|name| in_order(name));
        assert_eq!(
            names,
            ["Blue", "blue 2", "Blue 2 b", "Blue 10", "Dark", "Écru"]
        );
    }
}
