//! What a script holds. They are values: what is done to one gives another one.

use std::cell::{Cell, OnceCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use kassets_core::by_hand::standing::Before;
use kassets_core::changes::{Changes, Tint};
use kassets_core::layout;
use kassets_core::made_of::ModelKind;
use kassets_core::matters::{Breakable, Matter, NotBroken};
use kassets_core::model::Volume;
use kassets_core::motions::Motion;
use kassets_core::solids::{Detail, Place, Rope, Solid};
use kassets_core::{Model as FileShapes, Role};
use mlua::{
    AnyUserData, Function, Lua, MetaMethod, Result, Table, UserData, UserDataFields,
    UserDataMethods, Value,
};

use crate::api::{DETAILS, FUNCTIONS, On};
use crate::by_hand::ByHand;
use crate::error::Said;
use crate::lines::Calls;
use crate::points::Points;
use crate::settings::{Given, Setting};
use crate::words::{key, or_later, or_which, quoted};

/// Where Luau keeps the functions of these, out of reach of the scripts.
pub const METHODS: &str = "methods";

/// The name a script reads the detail by, beside its settings.
pub const DETAIL: &str = "detail";

#[derive(Clone)]
pub struct Shape {
    pub solid: Solid,
    pub paint: Option<Rc<Look>>,
    /// The materials given to its cuts: the faces of a cut of mark 1 are of the first one. Those of
    /// the cuts that were given none are of `paint`.
    pub insides: Rc<[Rc<Look>]>,
    /// What is laid on it with `:sign`, by the numbers of the signs.
    pub signs: Rc<[Sign]>,
    /// Where it was made. What is done with it since is the same shape.
    pub calls: Calls,
}

/// What a sign shows.
#[derive(Clone)]
pub enum Sign {
    Image(Rc<Image>),
    /// A material of its own, whose picture an engine gives.
    Material(Rc<Look>),
}

/// An image laid on a shape.
pub struct Image {
    /// Its real path.
    pub file: PathBuf,
    /// Its pixels across and down.
    pub pixels: [u32; 2],
}

#[derive(Clone)]
pub struct Part {
    pub name: Rc<str>,
    pub place: Place,
    /// Where it was before a hand put it there. None when none did.
    pub before: Option<Rc<Before>>,
    pub content: Rc<Content>,
    /// Where it was given another name, which makes a copy of it.
    pub named: Option<Calls>,
    /// What is read beside the name it was given with.
    pub label: Option<Arc<str>>,
    /// What an engine holds it by, when it is not its name: written with the name it was given with,
    /// as the label is.
    pub id: Option<Arc<str>>,
    /// How far a piece that it draws, or that what it holds draws, may be from the nearest one, in
    /// metres. A copy says the same.
    pub apart: Option<f64>,
    /// What it is made of, and what it holds that says no other. A copy says the same.
    pub matter: Option<Rc<Substance>>,
    pub given_by: GivenBy,
    /// What a point says that it holds. A copy says the same.
    pub holds: Option<Rc<Holding>>,
}

/// What a point holds, as its script wrote it: the names are looked for once it is put in a part.
pub struct Holding {
    /// None for the part that the point is in.
    pub one: Option<Rc<str>>,
    pub other: Other,
    /// The script and the line that said it.
    pub at: Option<(usize, u32)>,
}

/// What is at the other end.
pub enum Other {
    Named(Rc<str>),
    /// The part that the point is in.
    Around,
    /// Nothing of the model: it is an anchor.
    Outside,
}

impl Part {
    /// Whether it is a point to a script that asks for one: a volume is, and so is a part that shows
    /// nothing, which is all that a file says of a point.
    pub fn holds_nothing(&self) -> bool {
        self.content.things.is_empty()
    }
}

/// What is said of a part, and that the model does not hold.
pub struct Noted {
    pub label: Option<Arc<str>>,
    pub id: Option<Arc<str>>,
    /// `ka.point` made it.
    pub is_point: bool,
    /// What its script says that a point or a volume is for.
    pub role: Option<Arc<str>>,
    pub apart: Option<f64>,
    /// The place of its matter among those of the model, its own or that of what holds it.
    pub matter: Option<usize>,
    pub not_broken: Option<NotBroken>,
    /// Only when it is asked, and once all the parts are there.
    pub breakable: Option<Arc<Breakable>>,
    pub given_by: GivenBy,
    /// Its shapes are those of a mirror.
    pub mirrored: bool,
    /// The line of the rope that it draws, in its space, as its mesh.
    pub rope: Option<Arc<Rope>>,
    /// Those that a hand took away from it and that wrote an identity, by their names and their ranks.
    pub gone: Vec<(Rc<str>, usize)>,
}

/// The calls to `:make` that gave a part, shared by its copies: the last one first, then those whose
/// part it gave back as it was. None for a part that is no occurrence.
pub type GivenBy = Option<Rc<[Rc<Occurrence>]>>;

/// One call to `:make`. It holds nothing of Luau: the parts that keep it are held there themselves.
pub struct Occurrence {
    pub home: Rc<Home>,
    /// Those that were given, in the order of the model.
    pub settings: Vec<(Rc<Setting>, Given)>,
    /// When it was given too.
    pub detail: Option<Detail>,
    /// The one it was made with: that one, or else the one around.
    pub made_at: Detail,
    pub variant: Option<Rc<Placed>>,
    /// The identity that its model wrote, when it wrote one.
    pub id: Option<Arc<str>>,
    /// The name of the part when `make` gave it back: the changes of the variant go from it.
    pub name: Rc<str>,
    /// Those of its model, which all its calls share.
    pub declared: Rc<[Rc<Setting>]>,
    /// The value of each of them, read or not once the run is over.
    pub values: Rc<Vec<Valued>>,
    /// How many movements its model declares.
    pub motions: usize,
    /// Where `make` left its part: what was done with it since is the rest of its place.
    pub place: Place,
    /// None unless something is tried on an occurrence: see [`crate::instead`].
    pub calling: Option<Box<Calling>>,
}

/// What a trial on an occurrence says of it.
pub struct Calling {
    /// The script and the line that called `:make`.
    pub at: Option<(usize, u32)>,
}

/// A variant that a call was given.
pub struct Placed {
    /// The name of its file, without `.toml`.
    pub file: String,
    /// Those of the settings that the model takes, by their rank.
    pub settings: Vec<(usize, Given)>,
    /// None when it only says settings.
    pub changes: Option<Arc<Changes>>,
    /// How many places it changes.
    pub places: u64,
    /// How many layers it may put on one part.
    pub layers: u64,
}

/// Where a model is from.
pub struct Home {
    /// The script and the line that made it.
    pub at: Option<(usize, u32)>,
    /// The first script that gave it back.
    pub given_back: Cell<Option<usize>>,
    /// The file it is, for one that `ka.file` gives.
    pub file: Option<Rc<Filed>>,
}

/// What a part holds. The copies of a part share it, wherever they are.
pub struct Content {
    /// The name of the part when it was made.
    pub name: Rc<str>,
    pub things: Vec<Held>,
    /// Where the part was made.
    pub calls: Calls,
    /// With all that is under it.
    pub parts: u64,
    pub triangles: u64,
    /// The parts inside each other.
    pub deep: usize,
    /// The rank that a file gives the part among those of its name beside it, those that are hidden
    /// counted. None for the part of a file that is placed, and for those of a script: their rank is
    /// that of where they are.
    pub rank: Option<usize>,
    /// What it carries, in its own space: see [`kassets_core::model::Part::volume`].
    pub volume: Option<Carried>,
    /// `ka.point` made it: a part that holds nothing is not always one.
    pub is_point: bool,
    /// What its script says that a point or a volume is for. It stays when the part is named again: it
    /// is not said of its name.
    pub role: Option<Arc<str>>,
    /// Those that are under it, once a script asked for one.
    pub points: OnceCell<Points>,
}

impl Content {
    /// The same part once it holds these things, with what [`weighed`](crate::library::weighed) says of them. Neither a
    /// point nor a volume holds any.
    pub fn with(&self, things: Vec<Held>, (parts, triangles, deep): (u64, u64, usize)) -> Self {
        Self {
            name: Rc::clone(&self.name),
            things,
            calls: Arc::clone(&self.calls),
            parts,
            triangles,
            deep,
            rank: self.rank,
            volume: None,
            is_point: false,
            role: self.role.clone(),
            points: OnceCell::new(),
        }
    }
}

/// What a point carries.
pub enum Carried {
    /// A box, or what a file that is placed gives.
    Given(Volume),
    /// A shape of the script, made with the meshes, or the convex form around it.
    // Boxed: a shape is far larger than a box.
    Shape { shape: Box<Shape>, is_convex: bool },
}

#[derive(Clone)]
pub enum Held {
    Shape(Shape),
    Part(Part),
    /// Nothing: this part was here, and a hand took it away. It keeps its rank and its identity, for no
    /// other one to take them.
    Gone(Part),
    /// One of a file that is placed: nothing else is in the part.
    Mesh(Grafted),
}

/// A mesh of a file that a script placed, as the reader gave it.
#[derive(Clone)]
pub struct Grafted {
    pub file: Rc<FileModel>,
    pub mesh: usize,
}

/// What was read of a file that a script placed, in the size of the project.
pub struct FileModel {
    pub model: FileShapes,
    /// Its real path.
    pub path: Arc<Path>,
    /// The real paths of all that it was read from, itself first.
    pub files: Arc<[PathBuf]>,
    /// The name of the file without its extension, which its materials are named after.
    pub stem: String,
}

/// A file that a script placed: the part of all its occurrences, which share its meshes.
pub struct Filed {
    /// Its real path.
    pub path: PathBuf,
    pub part: Part,
    pub model: Rc<FileModel>,
    /// Whether the part holds the roots of the file, which has several.
    pub holder: bool,
}

/// A material, as it is said.
pub struct Look {
    pub name: String,
    pub said: LookSaid,
    /// The script and the line that said it first.
    pub at: Option<(usize, u32)>,
}

#[derive(Default, PartialEq)]
pub struct LookSaid {
    /// What an engine holds it by, when it is not its name.
    pub id: Option<String>,
    /// Their real paths.
    pub textures: BTreeMap<Role, PathBuf>,
    pub pattern: Option<f64>,
    pub tint: Option<Tint>,
    pub roughness: Option<f64>,
    pub metallic: Option<f64>,
    /// None when it is opaque, as 1 is.
    pub opacity: Option<f64>,
    pub cutout: Option<f64>,
    /// The colour of the light it gives off.
    pub glow: Option<Tint>,
    /// None when it is 1, as it is without saying it. Only with a glow.
    pub strength: Option<f64>,
    /// What it is for the shader of an engine, from 0 to 1, in one picture.
    pub engine: Option<f64>,
}

impl LookSaid {
    /// The first thing that they do not say alike.
    pub fn differs(&self, other: &Self) -> Option<&'static str> {
        [
            ("id", self.id == other.id),
            ("texture", self.textures == other.textures),
            ("pattern", self.pattern == other.pattern),
            ("tint", self.tint == other.tint),
            ("roughness", self.roughness == other.roughness),
            ("metallic", self.metallic == other.metallic),
            ("opacity", self.opacity == other.opacity),
            ("cutout", self.cutout == other.cutout),
            ("glow", self.glow == other.glow),
            ("strength", self.strength == other.strength),
            ("engine", self.engine == other.engine),
        ]
        .into_iter()
        .find_map(|(name, is_same)| (!is_same).then_some(name))
    }
}

#[derive(Clone)]
pub struct Paint(pub Rc<Look>);

/// A matter, as it is said.
pub struct Substance {
    pub matter: Matter,
    /// The material that it calls `inside`.
    pub inside: Option<Rc<Look>>,
    /// The script and the line that said it first.
    pub at: Option<(usize, u32)>,
}

#[derive(Clone)]
pub struct Stuff(pub Rc<Substance>);

#[derive(Clone)]
pub struct Set(pub Rc<Setting>);

#[derive(Clone)]
pub struct Model(pub Rc<Making>);

/// A movement, before the model it is given to checks it against its settings.
#[derive(Clone)]
pub struct Moving(pub Rc<Motion>);

/// How a model is made.
pub struct Making {
    /// Its path from the root of the project, without its extension, when its script says another.
    pub id: Option<Arc<str>>,
    pub settings: Rc<[Rc<Setting>]>,
    /// What its script says it is. None for a file, and for a script that says nothing.
    pub kind: Option<ModelKind>,
    /// Whether its script says that it is of use alone, though others place it.
    pub standalone: bool,
    /// None for a file, whose part Kassets makes.
    pub make: Option<Function>,
    pub home: Rc<Home>,
    /// What it asks of its one picture. None for a file, and for a script that asks none.
    pub picture: Option<layout::Asked>,
    /// The settings that share that picture.
    pub sharing: Vec<BTreeMap<String, Given>>,
    /// Its movements, in the order of the script. They are its own: one that places it has none of
    /// them.
    pub motions: Vec<Motion>,
    /// Whether an export writes them as clips in the file of the model.
    pub clips: bool,
    /// The places that a hand gave to its pieces, when its script asks for them.
    pub by_hand: Option<ByHand>,
}

/// What `make` reads.
pub struct Settings {
    pub of: Rc<Making>,
    /// In the order of the settings.
    pub values: Rc<Vec<Valued>>,
    pub detail: Detail,
}

impl Settings {
    /// Whether it makes the model as its script writes it: with others, a part may not be there, or be
    /// elsewhere.
    pub fn are_as_written(&self) -> bool {
        let mut all = self.of.settings.iter().zip(self.values.iter());
        let written = all.all(|(setting, valued)| setting.is_as_written(&valued.value));
        written && self.detail == Detail::Fine
    }
}

/// The value of a setting for one call of `make`.
pub struct Valued {
    pub value: Given,
    pub is_read: Cell<bool>,
}

pub fn word_of(detail: Detail) -> &'static str {
    let [fine, light] = DETAILS;
    match detail {
        Detail::Fine => fine,
        Detail::Light => light,
    }
}

impl UserData for Shape {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |lua, _, name| {
            method(lua, On::Shape, "a shape", &name)
        });
        never_written(methods, "a shape");
    }
}

impl UserData for Part {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |lua, _, name| {
            method(lua, On::Part, "a part", &name)
        });
        never_written(methods, "a part");
    }
}

impl UserData for Model {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |lua, _, name| {
            method(lua, On::Model, "a model", &name)
        });
        never_written(methods, "a model");
    }
}

impl UserData for Paint {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "Material");
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        holds_nothing(methods, "a material");
        never_written(methods, "a material");
    }
}

impl UserData for Stuff {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "Matter");
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        holds_nothing(methods, "a matter");
        never_written(methods, "a matter");
    }
}

impl UserData for Set {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "Setting");
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        holds_nothing(methods, "a setting");
        never_written(methods, "a setting");
    }
}

impl UserData for Moving {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "Motion");
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        holds_nothing(methods, "a movement");
        never_written(methods, "a movement");
    }
}

impl UserData for Settings {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |lua, this, name: Value| {
            if let Value::String(name) = &name {
                let name = name.as_bytes();
                if *name == *DETAIL.as_bytes() {
                    return Ok(Value::String(lua.create_string(word_of(this.detail))?));
                }
                let mut all = this.of.settings.iter().zip(this.values.iter());
                if let Some((_, used)) = all.find(|(it, _)| it.name.as_bytes() == &*name) {
                    used.is_read.set(true);
                    return Ok(match &used.value {
                        Given::Number(number) => Value::Number(*number),
                        Given::Switch(value) => Value::Boolean(*value),
                        Given::Word(word) => Value::String(lua.create_string(word)?),
                    });
                }
            }
            let name = match &name {
                Value::String(name) => name.to_string_lossy(),
                other => key(other),
            };
            Err(no_setting(&this.of.settings, &name).into())
        });
        methods.add_meta_method(
            MetaMethod::NewIndex,
            |_, _, _: (Value, Value)| -> Result<()> {
                Err(Said::failed("the settings are read, and never written").into())
            },
        );
    }
}

/// The error for a name that a model does not have.
pub fn no_setting(settings: &[Rc<Setting>], name: &str) -> Said {
    let names = settings.iter().map(|it| it.name.as_str());
    let which = or_which(name, names.chain([DETAIL]));
    Said::failed(format!("there is no setting {}{which}", quoted(name)))
}

fn method(lua: &Lua, on: On, kind: &str, name: &Value) -> Result<Value> {
    if let Value::String(text) = name {
        let methods: Table = lua.named_registry_value(METHODS)?;
        let methods: Table = methods.raw_get(on as usize + 1)?;
        let found: Value = methods.raw_get(text)?;
        if !found.is_nil() {
            return Ok(found);
        }
    }
    let written = match name {
        Value::String(name) => name.to_string_lossy(),
        _ => String::new(),
    };
    let names = FUNCTIONS.iter().filter(|it| it.is_on(on));
    let is_known = FUNCTIONS.iter().any(|it| it.name == written);
    let which = or_later(&written, names.map(|it| it.name), is_known);
    Err(Said::failed(format!("{kind} has no {}{which}", key(name))).into())
}

fn holds_nothing<T, M: UserDataMethods<T>>(methods: &mut M, kind: &'static str) {
    methods.add_meta_method(MetaMethod::Index, move |_, _, name: Value| -> Result<()> {
        Err(Said::failed(format!("{kind} has no {}", key(&name))).into())
    });
}

fn never_written<T, M: UserDataMethods<T>>(methods: &mut M, kind: &'static str) {
    methods.add_meta_method(
        MetaMethod::NewIndex,
        move |_, _, _: (Value, Value)| -> Result<()> {
            let what = format!("{kind} is never changed: what is done to it gives another one");
            Err(Said::failed(what).into())
        },
    );
}

/// A copy of what a value of Luau holds, when it is of that kind.
pub fn held<T: Clone + 'static>(value: &Value) -> Option<T> {
    let held: &AnyUserData = value.as_userdata()?;
    held.borrow::<T>().ok().map(|it| T::clone(&it))
}
