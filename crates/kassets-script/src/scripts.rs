//! The scripts of a project: how one is read and run, and how it asks for another.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use kassets_core::Folder;
use kassets_core::folder::FolderError;
use kassets_core::report::Finding;
use kassets_core::scripts::{MOST_BYTES, SCRIPT, is_script, with_ending};
use kassets_core::solids::grouped;
use kassets_core::typed::{Typed, shown};
use kassets_core::unsaved::number_of;
use mlua::{Lua, MultiValue, Result, Table, Value};

use crate::check::Bench;
use crate::error::{Said, ScriptErrorKind};
use crate::files::Used;
use crate::given;
use crate::library::{self, Desk};
use crate::lines::RanScript;
use crate::shelf::Shelf;
use crate::things::{Making, Model, Noted, Placed, held};
use crate::words::{self, quoted};

/// How a script asks for another one, by its path from the folder it is in.
const ASK: &str = "require";

/// Scripts read for the one that is run: a circle aside, each is read once.
const MOST_SCRIPTS: usize = 100;

/// Where Luau keeps, out of reach of the scripts, what is given to them and what they gave.
const GIVEN: &str = "given";
const GIVEN_BACK: &str = "given back";

pub struct Scripts {
    folder: Folder,
    /// Those that are not read from the disk.
    typed: Typed,
    /// By their rank.
    ran: Rc<RefCell<Vec<RanScript>>>,
    /// The rank of those that gave their value. None while one runs.
    known: RefCell<HashMap<PathBuf, Option<usize>>>,
    /// The models that each script asked for with `require`, by the path of that script and as it wrote them.
    required: RefCell<Vec<(PathBuf, String)>>,
    bench: Rc<Bench>,
    used: Used,
    /// The models that were made.
    models: Rc<Cell<usize>>,
    shelf: Rc<Shelf>,
}

impl Scripts {
    pub fn new(
        lua: &Lua,
        (folder, typed): (Folder, Typed),
        given: Table,
        bench: Rc<Bench>,
        used: Used,
    ) -> Result<Rc<Self>> {
        lua.set_named_registry_value(GIVEN, given)?;
        lua.set_named_registry_value(GIVEN_BACK, lua.create_table()?)?;
        let ran = Rc::<RefCell<Vec<RanScript>>>::default();
        let shelf = Shelf::new(folder.clone(), used.clone(), Rc::clone(&ran));
        let scripts = Rc::new(Self {
            folder,
            typed,
            ran,
            known: RefCell::default(),
            required: RefCell::default(),
            bench,
            used,
            models: Rc::default(),
            shelf: Rc::new(shelf),
        });
        scripts.desk(scripts.folder.root()).give_methods(lua)?;
        Ok(scripts)
    }

    /// What the functions of the scripts of a folder work with.
    fn desk(self: &Rc<Self>, from: &Path) -> Rc<Desk> {
        Rc::new(Desk {
            bench: Rc::clone(&self.bench),
            folder: self.folder.clone(),
            used: self.used.clone(),
            from: from.into(),
            models: Rc::clone(&self.models),
            shelf: Rc::clone(&self.shelf),
            scripts: Rc::clone(self),
        })
    }

    /// Runs one by its path, and gives what it gives back.
    pub fn run(self: &Rc<Self>, lua: &Lua, path: &Path) -> Result<Value> {
        let path = self.folder.locate(path).map_err(|error| unread(&error))?;
        self.value_of(lua, path)
    }

    /// The bytes of a file of the project, or those of the text that stands for it.
    pub fn source(&self, path: &Path, most: u64) -> std::result::Result<Vec<u8>, FolderError> {
        let Some(text) = self.typed.get(path) else {
            return self.folder.read(path, most);
        };
        let size = text.len() as u64;
        if size > most {
            return Err(FolderError::TooLarge { size, most });
        }
        Ok(text.as_bytes().to_vec())
    }

    /// Whether a text stands for this file, which may not be on the disk.
    pub fn is_typed(&self, path: &Path) -> bool {
        self.typed.get(path).is_some()
    }

    /// Those that ran, by their rank.
    pub fn ran(&self) -> Vec<RanScript> {
        self.ran.borrow().clone()
    }

    /// A variant of a model that a script gave back.
    pub fn variant(
        &self,
        bench: &Bench,
        making: &Making,
        file: &str,
    ) -> std::result::Result<Rc<Placed>, Said> {
        self.shelf.variant(bench, making, file)
    }

    /// Where all the variants are found.
    pub fn shelf(&self) -> Rc<Shelf> {
        Rc::clone(&self.shelf)
    }

    /// What the variants that were placed say, and that is not in the model. `noted` is of its parts.
    pub fn left(&self, noted: &[Noted]) -> Vec<Finding> {
        self.shelf.left(noted)
    }

    /// An error with the names of the scripts. `first` is the one that was run, as it was asked for:
    /// it may not have been found.
    pub fn named(&self, said: Said, first: &Path) -> crate::ScriptError {
        let ran = self.ran.borrow();
        let mut paths: Vec<PathBuf> = ran.iter().map(|ran| ran.path.clone()).collect();
        if paths.is_empty() {
            paths.push(first.to_owned());
        }
        said.named(&paths, self.folder.root())
    }

    fn asked(self: &Rc<Self>, lua: &Lua, from: &Path, written: &Value) -> Result<Value> {
        let Value::String(written) = written else {
            let what = format!("{ASK} takes a text, the path of a script");
            return Err(Said::failed(what).into());
        };
        let folder = from.parent().unwrap_or(from);
        let written = written.to_string_lossy();
        let value = self.given_by(lua, folder, &written)?;
        let mut required = self.required.borrow_mut();
        let is_it = |(by, it): &(PathBuf, String)| by == from && *it == *written;
        // No more than there are scripts, however many ways each is written.
        if is_script(Path::new(&*written))
            && required.len() < MOST_SCRIPTS
            && !required.iter().any(is_it)
        {
            required.push((from.to_owned(), written.to_string()));
        }
        Ok(value)
    }

    /// The models that the script of this rank asked for so far with `require`, as it wrote them.
    pub fn required_by(&self, rank: usize) -> Vec<String> {
        let ran = self.ran.borrow();
        let required = self.required.borrow();
        let own = required.iter();
        let own = own.filter(|(by, _)| ran.get(rank).is_some_and(|ran| ran.path == *by));
        own.map(|(_, written)| written.clone()).collect()
    }

    /// What a script gives back, by the path that is written of it from this folder.
    pub fn given_by(self: &Rc<Self>, lua: &Lua, folder: &Path, written: &str) -> Result<Value> {
        let name = with_ending(written);
        let path = self.folder.find(folder, &name);
        let path = path.map_err(|refused| {
            let mut why = library::why_not(&self.folder, &self.used, folder, &name, &refused);
            // A script is asked for with its extension: the one beside is not taken for it.
            let model = format!("{written}.{SCRIPT}");
            if name != *written
                && matches!(refused, FolderError::NotFound)
                && self.folder.find(folder, &model).is_ok()
            {
                why = format!(
                    "{}, and a model is asked for with its extension: require({})",
                    refused,
                    quoted(&model)
                );
            }
            Said {
                kind: ScriptErrorKind::Unreadable,
                ..Said::failed(format!("{}: {why}", quoted(&name)))
            }
        })?;
        if let Some(whole) = self.folder.whole(folder, &name) {
            self.used.way(&self.folder, &whole);
        }
        self.value_of(lua, path)
    }

    /// What a script gives back, by its real path. It is run once.
    fn value_of(self: &Rc<Self>, lua: &Lua, path: PathBuf) -> Result<Value> {
        let known = self.known.borrow().get(&path).copied();
        match known {
            Some(Some(rank)) => {
                let given_back: Table = lua.named_registry_value(GIVEN_BACK)?;
                return given_back.raw_get(rank + 1);
            }
            Some(None) => {
                let name = path.strip_prefix(self.folder.root()).unwrap_or(&path);
                let what = format!("{} asks for itself, in a circle", name.display());
                return Err(Said::failed(what).into());
            }
            None => {}
        }
        let rank = self.ran.borrow().len();
        if rank == MOST_SCRIPTS {
            let what = format!("more than {MOST_SCRIPTS} scripts are asked for");
            return Err(Said::failed(what).into());
        }
        self.ran.borrow_mut().push(RanScript {
            path: path.clone(),
            number: String::new(),
            id: None,
        });
        self.used.script(&path);
        self.known.borrow_mut().insert(path.clone(), None);
        let value = self.value(lua, rank, &path);
        // One that failed is read again if it is asked for again: it is no circle.
        let mut known = self.known.borrow_mut();
        match &value {
            Ok(_) => known.insert(path, Some(rank)),
            Err(_) => known.remove(&path),
        };
        value
    }

    fn value(self: &Rc<Self>, lua: &Lua, rank: usize, path: &Path) -> Result<Value> {
        // The reader of Luau takes up to some hundred times the bytes of a script, not counted.
        let source = self.source(path, MOST_BYTES);
        let source = source.map_err(|error| unread(&error))?;
        // Its last line, where an error of what it gives back is said.
        let mut last = 1;
        if let Ok(text) = str::from_utf8(&source) {
            self.ran.borrow_mut()[rank].number = number_of(&shown(text));
            last = text.lines().count().max(1) as u32;
        }
        let own = given::globals_of_its_own(lua, &lua.named_registry_value(GIVEN)?)?;
        let (scripts, from) = (Rc::clone(self), path.to_owned());
        let ask = move |lua: &Lua, written: Value| scripts.asked(lua, &from, &written);
        own.raw_set(ASK, lua.create_function(ask)?)?;
        let desk = self.desk(path.parent().unwrap_or(path));
        own.raw_set(library::NAME, desk.library(lua)?)?;
        let script = given::load(lua, source, &format!("=@{rank}"), Some(own));
        let script = script.map_err(|error| Said::not_understood(rank, &error))?;
        let mut values: MultiValue = script.call(())?;
        if values.len() > 1 {
            let what = format!(
                "it gives back {} values: one table can hold them",
                grouped(values.len() as u64)
            );
            return Err(Said::failed(what).into());
        }
        let value = values.pop_front().unwrap_or(Value::Nil);
        // A script gives a model, whoever runs it: what it gives in its place is its own error.
        if is_script(path) && held::<Model>(&value).is_none() {
            let is = words::kind_of(&value);
            return Err(Said {
                at: Some((rank, last)),
                ..Said::failed(format!(
                    "the script gives back {is}, and no model: it ends with return ka.model({{ … }})"
                ))
            }
            .into());
        }
        if let Some(Model(making)) = held::<Model>(&value) {
            // One that gives back the model of another script does not make it its own.
            let given_back = &making.home.given_back;
            if given_back.get().is_none() {
                given_back.set(Some(rank));
                self.ran.borrow_mut()[rank].id = making.id.clone();
            }
        }
        let given_back: Table = lua.named_registry_value(GIVEN_BACK)?;
        given_back.raw_set(rank + 1, &value)?;
        Ok(value)
    }
}

fn unread(error: &FolderError) -> Said {
    Said {
        kind: ScriptErrorKind::Unreadable,
        ..Said::failed(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kassets_core::solids::{Budget, Detail};

    use super::*;
    use crate::api::{FUNCTIONS, On};
    use crate::things::METHODS;

    /// The machine is asked what a script finds: a function that is there and not said is seen, and
    /// one that is said and not there too.
    #[test]
    fn what_a_script_finds_is_what_the_table_says() {
        let around = tempfile::tempdir().unwrap();
        let folder = Folder::open(around.path()).unwrap();
        let (lua, given) = crate::given::machine(0).unwrap();
        let bench = Bench::new(Budget::default(), 0, Detail::Fine, Arc::default());
        let scripts = Scripts::new(
            &lua,
            (folder, Typed::default()),
            given,
            Rc::new(bench),
            Used::default(),
        )
        .unwrap();
        let names = |table: Table| {
            let names = table.pairs::<String, Value>().map(|pair| pair.unwrap().0);
            let mut names: Vec<_> = names.collect();
            names.sort();
            names
        };
        let said = |on: On| {
            let names = FUNCTIONS.iter().filter(|it| it.is_on(on));
            let mut names: Vec<_> = names.map(|it| it.name.to_owned()).collect();
            names.sort();
            names
        };
        let library = scripts.desk(around.path()).library(&lua).unwrap();
        assert_eq!(names(library), said(On::Ka));
        let methods: Table = lua.named_registry_value(METHODS).unwrap();
        for on in [On::Shape, On::Part, On::Model] {
            let own: Table = methods.raw_get(on as usize + 1).unwrap();
            assert_eq!(names(own), said(on), "{on:?}");
        }
    }
}
