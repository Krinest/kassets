//! What the functions of `api.rs` do.

use std::cell::{Cell, OnceCell};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::BufReader;
use std::iter;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use kassets_core::changes::Tint;
use kassets_core::folder::FolderError;
use kassets_core::glam::Vec3;
use kassets_core::layout;
use kassets_core::made_of::ModelKind;
use kassets_core::matters::Matter;
use kassets_core::model::Volume;
use kassets_core::motions::Motion;
use kassets_core::report::FindingKind;
use kassets_core::solids::{self, Axis, Bar, Detail, Form, Open, Outline, Place, grouped};
use kassets_core::{Folder, Role, is_texture, pictures, unsaved};
use mlua::{Lua, Result, Table, Value};

use crate::api::{DETAILS, FUNCTIONS, Function, On, TEXTURES, VERSION};
use crate::by_hand::ByHand;
use crate::check::{Bench, Call, each_of, number_of, text_of};
use crate::error::{Said, ScriptErrorKind, place_in};
use crate::files::Used;
use crate::points;
use crate::remembered::Key;
use crate::scripts::Scripts;
use crate::settings::{Given, Setting, SettingKind};
use crate::shelf::Shelf;
use crate::things::{
    Calling, Carried, Content, DETAIL, Held, Holding, Home, Image, Look, LookSaid, METHODS, Making,
    Model, Moving, Occurrence, Other, Paint, Part, Placed, Set, Settings, Shape, Sign, Stuff,
    Substance, Valued, held, no_setting,
};
use crate::words::{LATER, key, kind_of, nearest, or_later, or_which, plain, quoted};

/// What one function does with what it was given, once that was checked.
pub type Does = fn(&Lua, &Desk, Call) -> std::result::Result<Value, Said>;

/// The name of all this in a script.
pub const NAME: &str = "ka";

/// More than any function takes, by one.
type Seven = (Value, Value, Value, Value, Value, Value, Value);

const MOST_THINGS: usize = 100_000;
pub(crate) const MOST_PARTS: u64 = 100_000;
/// Parts inside each other.
pub(crate) const DEEPEST: usize = 100;
/// Models made inside each other. Luau stops at some more, without a word that helps.
const DEEPEST_MODELS: usize = 50;
const MOST_SETTINGS: usize = 1_000;
const MOST_CHOICES: usize = 1_000;
const MOST_MOTIONS: usize = 100;
/// Luau keeps their functions in a place that is not large.
const MOST_MODELS: usize = 1_000;
/// Signs laid in a run: each is a material of its own, and will be a place of its own in one picture.
pub(crate) const MOST_SIGNS: usize = 1_000;

/// What a value kept out of Luau weighs, its names included, by excess.
pub(crate) const ONE: usize = 1_024;

/// What the functions of a script work with.
pub struct Desk {
    pub bench: Rc<Bench>,
    pub folder: Folder,
    pub used: Used,
    /// The folder of the script, from which it writes its paths.
    pub from: Rc<Path>,
    /// The models of all the scripts.
    pub models: Rc<Cell<usize>>,
    /// The variants that all of them place.
    pub shelf: Rc<Shelf>,
    /// All of them, for a model that a hand puts down.
    pub scripts: Rc<Scripts>,
}

impl Desk {
    fn function(self: &Rc<Self>, lua: &Lua, of: &'static Function) -> Result<mlua::Function> {
        let desk = Rc::clone(self);
        lua.create_function(move |lua, given: Seven| {
            let given = [
                given.0, given.1, given.2, given.3, given.4, given.5, given.6,
            ];
            let (this, given) = match of.on {
                On::Ka => (Value::Nil, &given[..]),
                _ => (this_of(of, &given[0])?, &given[1..]),
            };
            let call = Call::new(of, this, given, &desk.bench)?;
            Ok((of.does)(lua, &desk, call)?)
        })
    }

    /// The functions on what a script holds, which are the same for all the scripts.
    pub fn give_methods(self: &Rc<Self>, lua: &Lua) -> Result<()> {
        let methods = lua.create_table()?;
        for on in [On::Shape, On::Part, On::Model] {
            let own = lua.create_table()?;
            for of in FUNCTIONS.iter().filter(|it| it.is_on(on)) {
                own.raw_set(of.name, self.function(lua, of)?)?;
            }
            methods.raw_set(on as usize + 1, own)?;
        }
        lua.set_named_registry_value(METHODS, methods)
    }

    /// `ka`, for the script of this folder.
    pub fn library(self: &Rc<Self>, lua: &Lua) -> Result<Table> {
        let library = lua.create_table()?;
        for of in FUNCTIONS.iter().filter(|it| it.on == On::Ka) {
            library.raw_set(of.name, self.function(lua, of)?)?;
        }
        let behind = lua.create_table()?;
        let unknown = |_: &Lua, (_, name): (Value, Value)| -> Result<()> {
            let written = match &name {
                Value::String(name) => name.to_string_lossy(),
                _ => String::new(),
            };
            let names = FUNCTIONS.iter().filter(|it| it.on == On::Ka);
            let is_known = FUNCTIONS.iter().any(|it| it.name == written);
            let which = or_later(&written, names.map(|it| it.name), is_known);
            let name = key(&name);
            Err(Said::failed(format!("{NAME} has no {name}{which}")).into())
        };
        behind.raw_set("__index", lua.create_function(unknown)?)?;
        behind.raw_set("__metatable", false)?;
        behind.set_readonly(true);
        library.set_metatable(Some(behind))?;
        library.set_readonly(true);
        Ok(library)
    }
}

/// What a method is called on.
fn this_of(of: &Function, this: &Value) -> std::result::Result<Value, Said> {
    let kinds: &[&str] = match of.on {
        On::Ka => &[],
        On::Shape => &["a shape"],
        On::Part => &["a part"],
        On::Both => &["a shape", "a part"],
        On::Model => &["a model"],
    };
    if kinds.contains(&kind_of(this)) {
        return Ok(this.clone());
    }
    let (name, kinds) = (of.name, kinds.join(" or "));
    Err(Said::failed(format!(
        "{name} is called on {kinds}, with \":\", as thing:{name}(…)"
    )))
}

type Answer = std::result::Result<Value, Said>;

fn give<T: mlua::UserData + 'static>(lua: &Lua, value: T) -> Answer {
    let value = lua.create_userdata(value);
    value.map(Value::UserData).map_err(|error| Said::of(&error))
}

// The shapes.

/// `make` reads what `call` was given, the detail, and nothing else: a shape that another run made from the
/// same is taken as it is.
fn shape(
    lua: &Lua,
    desk: &Desk,
    call: &Call,
    make: impl FnOnce(
        &mut solids::Budget,
        Detail,
    ) -> std::result::Result<solids::Solid, solids::Refusal>,
) -> Answer {
    let solid = desk.bench.shape(|budget, detail| {
        let remembered = desk.bench.remembered.as_ref();
        let known = remembered.and_then(|it| Some((it, Key::of(call, detail)?)));
        let solid = match known {
            Some((remembered, key)) => remembered.shape(key, budget, |budget| make(budget, detail)),
            None => make(budget, detail),
        };
        Ok(solid?)
    });
    let solid = solid.map_err(|said| call.failed(said))?;
    let calls = desk.bench.calls(lua)?;
    let paint = None;
    give(
        lua,
        Shape {
            solid,
            paint,
            insides: Rc::new([]),
            signs: Rc::new([]),
            calls,
        },
    )
}

pub fn cuboid(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let size = ["width", "height", "depth"].map(|name| call.number(name));
    let round = call.number("round");
    shape(lua, desk, &call, |budget, detail| {
        solids::cuboid(size, round, detail, budget)
    })
}

pub fn turned(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let line = call.points("points").iter();
    let line: Vec<_> = line
        .map(|&[radius, y, round, _]| [radius, y, round])
        .collect();
    shape(lua, desk, &call, |budget, detail| {
        solids::turned(&line, call.maybe("sides"), detail, budget)
    })
}

pub fn swept(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let side = call.numbers("side");
    let bar = Bar {
        line: call.points("points"),
        side: [side[0], side[1], side[2]],
        widths: call.numbers("width"),
        heights: call.numbers("height"),
        round: call.number("round"),
        ends: call.number("ends"),
    };
    shape(lua, desk, &call, |budget, detail| {
        solids::swept(&bar, detail, budget)
    })
}

pub fn rope(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let points = call.points("points").iter();
    let points: Vec<_> = points.map(|&[x, y, z, _]| [x, y, z]).collect();
    let asked = solids::RopeAsked {
        points: &points,
        width: call.number("width"),
        lengths: call.numbers("length"),
    };
    shape(lua, desk, &call, |budget, detail| {
        solids::rope(&asked, detail, budget)
    })
}

/// A rope is its line: what changes its skin, and not that line, is refused on it.
fn not_on_a_rope(call: &Call, shape: &Shape) -> std::result::Result<(), Said> {
    if !shape.solid.is_rope() {
        return Ok(());
    }
    let called = call.of.called();
    Err(Said::failed(format!(
        "{called} is not for a rope, whose shape is that of its line: give its points and its length to ka.rope"
    )))
}

pub fn extruded(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let ring = call.points("ring").iter();
    let ring: Vec<_> = ring.map(|&[x, y, z, _]| [x, y, z]).collect();
    let (height, round) = (call.number("height"), call.number("round"));
    shape(lua, desk, &call, |budget, detail| {
        solids::extruded(&ring, call.rings("holes"), height, round, detail, budget)
    })
}

pub fn skin(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let open = match call.text("open") {
        Some("start") => Open::Start,
        Some("end") => Open::End,
        Some("both") => Open::Both,
        _ => Open::None,
    };
    let flip = call.value("flip").as_boolean();
    let made = shape(lua, desk, &call, |budget, _| {
        let rings = call.rings("rings");
        match flip {
            None => solids::skin(rings, open, budget),
            Some(flip) => solids::flipped_skin(rings, open, flip, budget),
        }
    })?;
    // Asked of the shape, and not as it is made: one that is remembered says it too.
    if held::<Shape>(&made).is_some_and(|it| !it.solid.is_side_sure()) {
        let kind = FindingKind::SideNotSure;
        desk.bench.warn(kind, Said {
            at: place_in(lua),
            ..Said::failed(
                "the skin goes through the flat piece that closes it, so its outside may be on the wrong side: look at it, then write flip = true or flip = false in its options",
            )
        });
    }
    Ok(made)
}

pub fn ring(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let [width, depth, y] = ["width", "depth", "y"].map(|name| call.number(name));
    let round = Outline::default();
    let outline = Outline {
        soft: call.maybe("soft").unwrap_or(round.soft),
        taper: call.maybe("taper").unwrap_or(round.taper),
        sides: call.maybe("sides"),
    };
    let points = solids::ring(width, depth, y, outline, desk.bench.detail.get());
    let points = points.map_err(|refusal| call.failed(refusal.into()))?;
    let points = points
        .into_iter()
        .map(|point| lua.create_sequence_from(point));
    let points = points.collect::<Result<Vec<_>>>();
    let points = points.and_then(|points| lua.create_sequence_from(points));
    points.map(Value::Table).map_err(|error| Said::of(&error))
}

pub fn paint(lua: &Lua, _: &Desk, call: Call) -> Answer {
    let (Some(shape), Some(paint)) = (
        held::<Shape>(&call.this),
        held::<Paint>(&call.value("material")),
    ) else {
        return Err(lost());
    };
    let paint = Some(paint.0);
    give(lua, Shape { paint, ..shape })
}

pub fn warp(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let Some(shape) = held::<Shape>(&call.this) else {
        return Err(lost());
    };
    not_on_a_rope(&call, &shape)?;
    let Value::Function(function) = call.value("function") else {
        return Err(lost());
    };
    let solid = desk.bench.shape(|budget, _| {
        shape.solid.warped(budget, |[x, y, z]| {
            desk.bench.go_on()?;
            let given: (Value, Value, Value) =
                function.call((x, y, z)).map_err(|error| Said::of(&error))?;
            let given = [given.0, given.1, given.2];
            let numbers = given.each_ref().map(number_of);
            let [Some(x), Some(y), Some(z)] = numbers else {
                let kinds = given.each_ref().map(kind_of).join(", ");
                return Err(call.failed(Said::failed(format!(
                    "the function gives back {kinds}: three numbers are asked for, x, y and z"
                ))));
            };
            Ok([x, y, z])
        })
    })?;
    give(lua, Shape { solid, ..shape })
}

pub fn cut(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let Some(shape) = held::<Shape>(&call.this) else {
        return Err(lost());
    };
    not_on_a_rope(&call, &shape)?;
    let [point, way] = ["point", "way"].map(|name| {
        let numbers = call.numbers(name);
        [numbers[0], numbers[1], numbers[2]]
    });
    let mut insides = shape.insides.to_vec();
    let mark = match held::<Paint>(&call.value("inside")) {
        None => 0,
        Some(Paint(look)) => match insides.iter().position(|known| Rc::ptr_eq(known, &look)) {
            Some(at) => at + 1,
            None => {
                insides.push(look);
                insides.len()
            }
        },
    };
    let solid = desk.bench.shape(|budget, _| {
        let made = shape.solid.cut(point, way, mark as u32, budget);
        made.map_err(|refusal| call.failed(refusal.into()))
    })?;
    match solid {
        Some(solid) => {
            let insides = insides.into();
            give(
                lua,
                Shape {
                    solid,
                    insides,
                    ..shape
                },
            )
        }
        // What is cut by chance may leave nothing, and it is no mistake.
        None => Ok(Value::Nil),
    }
}

pub fn sign(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let Some(shape) = held::<Shape>(&call.this) else {
        return Err(lost());
    };
    let laid = desk.bench.signs.get() + 1;
    if laid > MOST_SIGNS {
        let what = format!("a run lays {} signs at most", grouped(MOST_SIGNS as u64));
        return Err(call.failed(Said::failed(what)));
    }
    let shown = match held::<Paint>(&call.value("image")) {
        Some(Paint(look)) => Sign::Material(look),
        None => {
            let written = call.text("image").unwrap_or_default();
            // A shape has the same functions for all the scripts: the path is from the folder of the
            // one that calls, as the others are.
            let script = place_in(lua).and_then(|(script, _)| desk.shelf.folder_of(script));
            let from = script.unwrap_or_else(|| desk.from.to_path_buf());
            let image = image(desk, &from, written).map_err(|said| call.failed(said))?;
            Sign::Image(Rc::new(image))
        }
    };
    let [point, way] = ["point", "way"].map(|name| {
        let numbers = call.numbers(name);
        [numbers[0], numbers[1], numbers[2]]
    });
    let width = call.number("width");
    let height = match (&shown, call.maybe("height")) {
        (Sign::Image(image), None) => {
            let [across, down] = image.pixels.map(f64::from);
            width * down / across
        }
        (Sign::Material(_), Some(height)) => height,
        (Sign::Image(_), Some(_)) => {
            let what =
                "the height is that of the image for its width: only a material is given one";
            return Err(call.failed(Said::failed(what)));
        }
        (Sign::Material(_), None) => {
            let what =
                "a material has no image to read the height from: give it, as { height = 0.1 }";
            return Err(call.failed(Said::failed(what)));
        }
    };
    let sign = solids::Sign {
        point,
        way,
        size: [width, height],
        turn: call.number("turn"),
    };
    let solid = desk.bench.shape(|budget, _| {
        let made = shape.solid.sign(sign, budget);
        made.map_err(|refusal| call.failed(refusal.into()))
    })?;
    desk.bench.signs.set(laid);
    let signs: Vec<Sign> = shape.signs.iter().cloned().chain([shown]).collect();
    give(
        lua,
        Shape {
            solid,
            signs: signs.into(),
            ..shape
        },
    )
}

/// The image of a sign: a PNG or a JPEG of the project, as long on a side as one picture at most.
fn image(desk: &Desk, from: &Path, written: &str) -> std::result::Result<Image, Said> {
    let named = quoted(written);
    let kind = Path::new(written).extension().and_then(|it| it.to_str());
    let kind = kind.map(str::to_ascii_lowercase);
    if !matches!(kind.as_deref(), Some("png" | "jpg" | "jpeg")) {
        return Err(Said::failed(format!(
            "the image {named} is not a PNG or a JPEG: a .png, .jpg or .jpeg file is asked for"
        )));
    }
    let unreadable = |why: String| Said {
        kind: ScriptErrorKind::Unreadable,
        ..Said::failed(format!("the image {named}: {why}"))
    };
    let file = desk.folder.find(from, written).map_err(|refused| {
        unreadable(why_not(&desk.folder, &desk.used, from, written, &refused))
    })?;
    if let Some(whole) = desk.folder.whole(from, written) {
        desk.used.way(&desk.folder, &whole);
    }
    desk.used.texture(&file);
    let opened = File::open(&file).map_err(|error| unreadable(error.to_string()))?;
    let header = pictures::header_in(BufReader::new(opened), false).map_err(unreadable)?;
    let (width, height) = (header.width, header.height);
    if width.max(height) > layout::LONGEST {
        let longest = layout::LONGEST;
        return Err(Said::failed(format!(
            "the image {named} has {} x {} pixels: {} on a side at most, as one picture",
            grouped(width.into()),
            grouped(height.into()),
            grouped(longest.into())
        )));
    }
    Ok(Image {
        file,
        pixels: [width, height],
    })
}

pub fn divided(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let Some(shape) = held::<Shape>(&call.this) else {
        return Err(lost());
    };
    not_on_a_rope(&call, &shape)?;
    let length = call.number("length");
    let solid = desk.bench.shape(|budget, _| {
        let made = shape.solid.divided(length, budget);
        made.map_err(|refusal| call.failed(refusal.into()))
    })?;
    give(lua, Shape { solid, ..shape })
}

pub fn lay(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let Some(shape) = held::<Shape>(&call.this) else {
        return Err(lost());
    };
    let at = <[f64; 3]>::try_from(call.numbers("at")).ok();
    let turn = call.maybe("turn");
    if at.is_none() && turn.is_none() {
        let what = "nothing is asked: give where the pattern starts, as { at = { 0, 0, 0 } }, how it is turned, as { turn = 90 }, or both";
        return Err(call.failed(Said::failed(what)));
    }
    let solid = desk.bench.shape(|budget, _| {
        let made = shape.solid.laid(at, turn.unwrap_or(0.0), budget);
        made.map_err(|refusal| call.failed(refusal.into()))
    })?;
    give(lua, Shape { solid, ..shape })
}

// Where a shape or a part is.

fn placed(
    lua: &Lua,
    call: &Call,
    of_shape: impl FnOnce(&solids::Solid) -> std::result::Result<solids::Solid, solids::Refusal>,
    of_part: impl FnOnce(&Place) -> std::result::Result<Place, solids::Refusal>,
) -> Answer {
    let failed = |refusal: solids::Refusal| call.failed(refusal.into());
    if let Some(shape) = held::<Shape>(&call.this) {
        let solid = of_shape(&shape.solid).map_err(failed)?;
        return give(lua, Shape { solid, ..shape });
    }
    let part = held::<Part>(&call.this).ok_or_else(lost)?;
    let place = of_part(&part.place).map_err(failed)?;
    give(lua, Part { place, ..part })
}

pub fn moved(lua: &Lua, _: &Desk, call: Call) -> Answer {
    let by = ["x", "y", "z"].map(|name| call.number(name));
    placed(lua, &call, |solid| solid.moved(by), |place| place.moved(by))
}

fn axis_of(call: &Call) -> Axis {
    match call.text("axis") {
        Some("x") => Axis::X,
        Some("y") => Axis::Y,
        _ => Axis::Z,
    }
}

pub fn turn(lua: &Lua, _: &Desk, call: Call) -> Answer {
    let (axis, degrees) = (axis_of(&call), call.number("degrees"));
    placed(
        lua,
        &call,
        |solid| solid.turned(axis, degrees),
        |place| place.turned(axis, degrees),
    )
}

pub fn mirror(lua: &Lua, _: &Desk, call: Call) -> Answer {
    let axis = axis_of(&call);
    placed(
        lua,
        &call,
        |solid| Ok(solid.mirrored(axis)),
        |place| Ok(place.mirrored(axis)),
    )
}

// The parts.

/// A part that holds a rope draws nothing else: its node is the rope, for an engine.
fn rope_alone(name: &str, things: &[Held]) -> std::result::Result<(), Said> {
    let shapes = things.iter().filter_map(|thing| match thing {
        Held::Shape(shape) => Some(shape),
        Held::Part(_) | Held::Mesh(_) | Held::Gone(_) => None,
    });
    let shapes: Vec<&Shape> = shapes.collect();
    if shapes.len() < 2 || !shapes.iter().any(|shape| shape.solid.is_rope()) {
        return Ok(());
    }
    Err(Said::failed(format!(
        "the part {} holds a rope and another shape: give each its own part",
        quoted(name)
    )))
}

pub fn part(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let name = call.text("name").unwrap_or_default();
    let Value::Table(things) = call.value("things") else {
        return Err(lost());
    };
    let what = format!("the part {}", quoted(name));
    let things = each_of(&things, &what, MOST_THINGS, &desk.bench, |at, thing| {
        if let Some(shape) = held::<Shape>(&thing) {
            return Ok(Held::Shape(shape));
        }
        held::<Part>(&thing).map(Held::Part).ok_or_else(|| {
            let is = kind_of(&thing);
            Said::failed(format!(
                "thing {at} of {what} is {is}: a shape or a part is asked for"
            ))
        })
    })?;
    one_identity_each(name, &things)?;
    one_name_each(name, &things)?;
    rope_alone(name, &things)?;
    let made = part_of(
        lua,
        desk,
        (name, false, None),
        things,
        None,
        call.maybe("apart"),
    )?;
    let part = held::<Part>(&made).ok_or_else(lost)?;
    for thing in &part.content.things {
        if let Held::Part(point) = thing
            && let Some(holding) = &point.holds
        {
            desk.bench.go_on()?;
            points::ends(&part.content, holding, &point.name, &desk.bench)?;
        }
    }
    let made = match held::<Stuff>(&call.value("matter")) {
        Some(Stuff(matter)) => {
            let part = held::<Part>(&made).ok_or_else(lost)?;
            let matter = Some(matter);
            give(lua, Part { matter, ..part })?
        }
        None => made,
    };
    identified(lua, made, call.text("id"))
}

pub fn point(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let name = call.text("name").unwrap_or_default();
    let named = (name, true, call.text("role"));
    let made = part_of(lua, desk, named, Vec::new(), None, None)?;
    identified(lua, made, call.text("id"))
}

/// A box when it is given three lengths, else the shape it is given, which is made with the meshes.
pub fn volume(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let name = call.text("name").unwrap_or_default();
    let (height, depth) = (call.maybe("height"), call.maybe("depth"));
    let carried = match call.maybe("shape") {
        Some(width) => {
            let (Some(height), Some(depth)) = (height, depth) else {
                let what = "a box is given its width, its height and its depth";
                return Err(call.failed(Said::failed(what)));
            };
            if call.value("convex").as_boolean().is_some() {
                let what = "\"convex\" is only for a shape: a box is convex already";
                return Err(call.failed(Said::failed(what)));
            }
            let size = Vec3::new(width as f32, height as f32, depth as f32);
            Carried::Given(Volume::Box(size))
        }
        None => {
            if height.is_some() || depth.is_some() {
                let what = "a shape is given alone: its height and its depth are its own";
                return Err(call.failed(Said::failed(what)));
            }
            let shape = held::<Shape>(&call.value("shape")).ok_or_else(lost)?;
            let is_convex = call.value("convex").as_boolean() == Some(true);
            Carried::Shape {
                shape: Box::new(shape),
                is_convex,
            }
        }
    };
    let named = (name, false, call.text("role"));
    let made = part_of(lua, desk, named, Vec::new(), Some(carried), None)?;
    identified(lua, made, call.text("id"))
}

/// The same part, held by this identity when it is given one.
fn identified(lua: &Lua, made: Value, id: Option<&str>) -> Answer {
    let Some(id) = id else {
        return Ok(made);
    };
    let part = held::<Part>(&made).ok_or_else(lost)?;
    let id = Some(Arc::from(id));
    give(lua, Part { id, ..part })
}

/// Two parts beside each other may not have one identity when one of them wrote it: an engine would
/// hold one for the other. Two that only have the same name are told apart by their ranks, as their
/// paths are, and it is said elsewhere. One that a hand took away keeps its own.
pub(crate) fn one_identity_each(name: &str, things: &[Held]) -> std::result::Result<(), Said> {
    let parts = things.iter().filter_map(|thing| match thing {
        Held::Part(part) | Held::Gone(part) => Some(part),
        _ => None,
    });
    if parts.clone().all(|part| part.id.is_none()) {
        return Ok(());
    }
    let mut seen: HashMap<&str, &Part> = HashMap::new();
    for part in parts {
        let identity = part.id.as_deref().unwrap_or(&part.name);
        let Some(other) = seen.get(identity).copied() else {
            seen.insert(identity, part);
            continue;
        };
        if other.id.is_none() && part.id.is_none() {
            continue;
        }
        let (name, identity) = (quoted(name), quoted(identity));
        let (one, two) = (identified_at(other), identified_at(part));
        return Err(Said::failed(format!(
            "in the part {name}, two parts have the identity {identity}, given at {one} and at {two}: each says its own with id"
        )));
    }
    Ok(())
}

/// Refuses two parts of one name when one of them is a fixing: what a game notes of it goes by its
/// identity, and that of the second would be another one once one is added before. Those that wrote an
/// identity are told apart by it.
fn one_name_each(name: &str, things: &[Held]) -> std::result::Result<(), Said> {
    let parts = things.iter().filter_map(|thing| match thing {
        Held::Part(part) if part.id.is_none() => Some(part),
        _ => None,
    });
    if parts.clone().all(|part| part.holds.is_none()) {
        return Ok(());
    }
    let mut seen: HashMap<&str, bool> = HashMap::new();
    for part in parts {
        let is_fixing = part.holds.is_some();
        match seen.get_mut(&*part.name) {
            None => {
                seen.insert(&part.name, is_fixing);
            }
            Some(known) if *known || is_fixing => {
                let (name, same) = (quoted(name), quoted(&part.name));
                return Err(Said::failed(format!(
                    "in the part {name}, two parts are named {same}, and one is a fixing: give each its own name with :named"
                )));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

/// Where a part was given its identity: where it was named last, or else made. As Luau writes it, so
/// that the name of the script is put in its place.
pub(crate) fn identified_at(part: &Part) -> String {
    let calls = part.named.as_ref().unwrap_or(&part.content.calls);
    match calls.first() {
        Some(line) => format!("@{}:{}", line.script, line.line),
        None => "a line that is not known".to_owned(),
    }
}

/// Counted as they are made: a few parts that hold each other twice would be more than any memory
/// holds. What a volume is counts in no triangle that is shown. A point is said to be one: an empty
/// group holds nothing either.
fn part_of(
    lua: &Lua,
    desk: &Desk,
    (name, is_point, role): (&str, bool, Option<&str>),
    things: Vec<Held>,
    volume: Option<Carried>,
    apart: Option<f64>,
) -> Answer {
    desk.bench.keep(ONE)?;
    let (parts, triangles, deep) = weighed(name, &things, &desk.bench)?;
    let name: Rc<str> = name.into();
    let content = Content {
        name: Rc::clone(&name),
        things,
        calls: desk.bench.calls(lua)?,
        parts,
        triangles,
        deep,
        rank: None,
        volume,
        is_point,
        role: role.map(Arc::from),
        points: OnceCell::new(),
    };
    give(
        lua,
        Part {
            name,
            place: Place::HERE,
            before: None,
            content: Rc::new(content),
            named: None,
            label: None,
            id: None,
            apart,
            matter: None,
            given_by: None,
            holds: None,
        },
    )
}

/// The parts and the triangles of a part that holds these things, itself among them, and how many are
/// inside each other. It is refused when it is too many.
pub(crate) fn weighed(
    name: &str,
    things: &[Held],
    bench: &Bench,
) -> std::result::Result<(u64, u64, usize), Said> {
    let (mut parts, mut triangles, mut deep) = (1_u64, 0_u64, 0);
    for thing in things {
        match thing {
            Held::Shape(shape) => {
                triangles = triangles.saturating_add(shape.solid.triangle_count() as u64);
            }
            Held::Part(part) => {
                parts = parts.saturating_add(part.content.parts);
                triangles = triangles.saturating_add(part.content.triangles);
                deep = deep.max(part.content.deep);
            }
            // Only a file holds one.
            Held::Mesh(_) | Held::Gone(_) => {}
        }
    }
    let deep = deep + 1;
    let name_said = quoted(name);
    if deep > DEEPEST {
        let what = format!("in the part {name_said}, more than {DEEPEST} are inside each other");
        return Err(Said::failed(what));
    }
    let most = bench.most_shown;
    let over = if parts > MOST_PARTS {
        format!(
            "the part {name_said} holds {} parts: {} at most",
            grouped(parts),
            grouped(MOST_PARTS)
        )
    } else if triangles > most {
        format!(
            "the part {name_said} shows {} triangles: {} at most",
            grouped(triangles),
            grouped(most)
        )
    } else {
        return Ok((parts, triangles, deep));
    };
    Err(Said {
        kind: ScriptErrorKind::TooMuchMemory,
        ..Said::failed(over)
    })
}

pub fn named(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let part = held::<Part>(&call.this).ok_or_else(lost)?;
    let label = call.text("label");
    if let Some(label) = label.filter(|label| label.trim().is_empty()) {
        let label = quoted(label);
        let what = format!("\"label\" of :named is {label}: it is empty");
        return Err(Said::failed(what));
    }
    let id = call.text("id");
    desk.bench
        .keep(ONE + label.map_or(0, str::len) + id.map_or(0, str::len))?;
    let name = call.text("name").unwrap_or_default().into();
    // Without them, those of the part are not kept: they were said of the other name.
    let label: Option<Arc<str>> = label.map(Arc::from);
    let id: Option<Arc<str>> = id.map(Arc::from);
    let named = Some(desk.bench.calls(lua)?);
    give(
        lua,
        Part {
            name,
            named,
            label,
            id,
            ..part
        },
    )
}

// The points of a part.

/// A point of a part, with its place where the part is now.
fn point_in<'a>(
    desk: &Desk,
    part: &'a Part,
    written: &str,
) -> std::result::Result<(&'a Part, Place), Said> {
    let (point, place) = points::find(part, written, &desk.bench)?;
    Ok((point, faced(&place, &point.name)?))
}

/// The place of a point, without the mirror and the size of what holds it.
fn faced(place: &Place, name: &str) -> std::result::Result<Place, Said> {
    place.as_point().ok_or_else(|| {
        let name = quoted(name);
        Said::failed(format!(
            "the point {name} is flattened by what holds it: it faces no way"
        ))
    })
}

/// Another point, that nothing holds yet. It keeps what was said of the one it is read from, as a copy
/// does.
pub fn point_of(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let part = held::<Part>(&call.this).ok_or_else(lost)?;
    let (point, place) = point_in(desk, &part, call.text("path").unwrap_or_default())?;
    // A name of a file has no end.
    desk.bench.keep(point.name.len())?;
    let named = (&*point.name, true, point.content.role.as_deref());
    let made = part_of(lua, desk, named, Vec::new(), None, None)?;
    let made = held::<Part>(&made).ok_or_else(lost)?;
    give(
        lua,
        Part {
            place,
            label: point.label.clone(),
            id: point.id.clone(),
            ..made
        },
    )
}

pub fn onto(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let (Some(part), Some(point)) = (held::<Part>(&call.this), held::<Part>(&call.value("point")))
    else {
        return Err(lost());
    };
    let (_, own) = point_in(desk, &part, call.text("name").unwrap_or_default())?;
    let failed = |refusal: solids::Refusal| call.failed(refusal.into());
    let mut degrees = call.number("turn");
    if call.value("facing").as_boolean() == Some(true) {
        degrees += 180.0;
    }
    let turn = Place::HERE.turned(Axis::Y, degrees).map_err(failed)?;
    let on = turn.inside(&faced(&point.place, &point.name)?);
    let place = part.place.onto(&own, &on).map_err(failed)?;
    give(lua, Part { place, ..part })
}

pub fn xyz(lua: &Lua, _: &Desk, call: Call) -> Answer {
    let part = held::<Part>(&call.this).ok_or_else(lost)?;
    let at = lua.create_sequence_from(part.place.at());
    at.map(Value::Table).map_err(|error| Said::of(&error))
}

// What a point holds.

/// The same point, that holds what it is told: what it held before is not kept.
fn holding(lua: &Lua, desk: &Desk, call: &Call, one: Option<&str>, other: Other) -> Answer {
    let part = held::<Part>(&call.this).ok_or_else(lost)?;
    // A model that is placed is no point, whatever it gives: an engine has an output for it.
    if !part.content.is_point || part.given_by.is_some() {
        let kind = match part.content.volume {
            Some(_) => "a volume",
            None => "a part",
        };
        let (called, name) = (call.of.called(), quoted(&part.name));
        return Err(Said::failed(format!(
            "{called} is for a point, and {name} is {kind}: put a point in it, or beside it"
        )));
    }
    let named = match &other {
        Other::Named(name) => name.len(),
        Other::Around | Other::Outside => 0,
    };
    desk.bench.keep(ONE + one.map_or(0, str::len) + named)?;
    let holds = Some(Rc::new(Holding {
        one: one.map(Rc::from),
        other,
        at: place_in(lua),
    }));
    give(lua, Part { holds, ..part })
}

pub fn holds(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let other = match call.text("other") {
        Some(name) => Other::Named(name.into()),
        None => Other::Around,
    };
    holding(lua, desk, &call, call.text("one"), other)
}

pub fn anchors(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    holding(lua, desk, &call, call.text("part"), Other::Outside)
}

// The matters.

/// What parts are made of, whatever they are painted with. Those of one name are one for a game, by one
/// identity: how it is broken is of each call.
pub fn matter(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let name = call.text("name").unwrap_or_default();
    desk.bench.keep(ONE)?;
    let pieces = call.maybe("pieces");
    let into = match call.text("into") {
        None => None,
        Some("splinters") => Some(Form::Splinters),
        // A word of the option that is not here would give lumps, and nobody would be told.
        Some(_) => return Err(lost()),
    };
    let inside = held::<Paint>(&call.value("inside"));
    let seed = call.maybe("seed");
    let alone = [
        ("into", into.is_some()),
        ("inside", inside.is_some()),
        ("seed", seed.is_some()),
    ];
    let alone = alone.into_iter().find(|(_, is_said)| *is_said);
    if let (None, Some((option, _))) = (pieces, alone) {
        return Err(Said::failed(format!(
            "the matter {} has {option:?} and no \"pieces\": it is broken only once their size is said",
            quoted(name)
        )));
    }
    let matter = Matter {
        name: name.to_owned(),
        id: call.text("id").unwrap_or(name).to_owned(),
        pieces,
        into,
        inside: inside.as_ref().map(|Paint(look)| {
            let id = look.said.id.as_ref();
            id.unwrap_or(&look.name).clone()
        }),
        // One that says 0 is the one that says nothing.
        seed: pieces.map(|_| seed.unwrap_or(0.0) as u64),
    };

    let mut matters = desk.bench.matters.borrow_mut();
    let known = matters.get(name);
    if let Some(known) = known.filter(|known| known.matter.id != matter.id) {
        let place = known
            .at
            .map(|(script, line)| format!(" at @{script}:{line}: "));
        let place = place.unwrap_or_else(|| ": ".to_owned());
        let name = quoted(name);
        return Err(Said::failed(format!(
            "there is another matter {name}{place}\"id\" is not the same. One of them needs another name"
        )));
    }
    let mut identities = desk.bench.matter_identities.borrow_mut();
    let other = identities.get(&matter.id);
    if let Some(other) = other.filter(|other| other.matter.name != name) {
        let place = other
            .at
            .map(|(script, line)| format!(" at @{script}:{line}"));
        let (name, identity) = (quoted(name), quoted(&matter.id));
        let other = format!(
            "{}{}",
            quoted(&other.matter.name),
            place.unwrap_or_default()
        );
        return Err(Said::failed(format!(
            "the matter {name} has the identity {identity}, as the matter {other} has: one of them says another with id"
        )));
    }
    let mut ways = desk.bench.ways.borrow_mut();
    let way = matter.way();
    if let Some(known) = ways.get(&way) {
        return give(lua, Stuff(Rc::clone(known)));
    }
    let at = place_in(lua);
    let substance = Rc::new(Substance {
        matter,
        inside: inside.map(|Paint(look)| look),
        at,
    });
    ways.insert(way, Rc::clone(&substance));
    // An error names the first of them.
    let first = || Rc::clone(&substance);
    matters.entry(name.to_owned()).or_insert_with(first);
    identities
        .entry(substance.matter.id.clone())
        .or_insert_with(first);
    give(lua, Stuff(substance))
}

// The materials.

pub fn material(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let name = call.text("name").unwrap_or_default();
    desk.bench.keep(ONE)?;
    let strength = call.maybe("strength");
    let mut said = LookSaid {
        id: call.text("id").map(str::to_owned),
        pattern: call.maybe("pattern"),
        roughness: call.maybe("roughness"),
        metallic: call.maybe("metallic"),
        // The same material as one that says nothing, under the same key and in the same bytes.
        opacity: call.maybe("opacity").filter(|opacity| *opacity != 1.0),
        cutout: call.maybe("cutout"),
        // One that says 1 is the one that says nothing, as for the opacity.
        strength: strength.filter(|strength| *strength != 1.0),
        engine: call.maybe("engine"),
        ..LookSaid::default()
    };
    if let Some(tint) = call.text("tint") {
        said.tint = Some(Tint::parse(tint).ok_or_else(|| {
            let tint = quoted(tint);
            Said::failed(format!(
                "\"tint\" of ka.material is {tint}: a colour is written \"#8a5a3c\""
            ))
        })?);
    }
    if let Some(glow) = call.text("glow") {
        said.glow = Some(Tint::parse(glow).ok_or_else(|| {
            let glow = quoted(glow);
            Said::failed(format!(
                "\"glow\" of ka.material is {glow}: a colour is written \"#ff9a20\""
            ))
        })?);
    }
    // Said even when it is 1: the light that it is the strength of is not there.
    if strength.is_some() && said.glow.is_none() {
        return Err(Said::failed(format!(
            "the material {} has \"strength\" and no \"glow\": the colour of the light is \"glow\"",
            quoted(name)
        )));
    }
    if let Value::Table(textures) = call.value("texture") {
        for pair in textures.pairs::<Value, Value>() {
            let (role, file) = pair.map_err(|error| Said::of(&error))?;
            let written = match &role {
                Value::String(role) => role.to_string_lossy(),
                _ => String::new(),
            };
            let known = TEXTURES.contains(&written.as_str());
            let known = known.then(|| Role::ALL.into_iter().find(|it| it.key() == written));
            let Some(role) = known.flatten() else {
                let which = or_which(&written, TEXTURES.iter().copied());
                let role = key(&role);
                let what = format!("\"texture\" of ka.material has no {role}{which}");
                return Err(Said::failed(what));
            };
            let what = format!("the texture {written:?} of the material {}", quoted(name));
            let file = text_of(&file, &what)?.ok_or_else(|| {
                let is = kind_of(&file);
                Said::failed(format!("{what} is {is}: the path of a file is asked for"))
            })?;
            said.textures.insert(role, texture(desk, &file, &what)?);
        }
    }
    said_twice(name, &said)?;
    seen_through(name, &said)?;

    let at = place_in(lua);
    let mut looks = desk.bench.looks.borrow_mut();
    if let Some(known) = looks.get(name) {
        let Some(other) = known.said.differs(&said) else {
            let known = Paint(Rc::clone(known));
            return give(lua, known);
        };
        let place = known
            .at
            .map(|(script, line)| format!(" at @{script}:{line}: "));
        let place = place.unwrap_or_else(|| ": ".to_owned());
        let name = quoted(name);
        return Err(Said::failed(format!(
            "there is another material {name}{place}{other:?} is not the same. One of them needs another name"
        )));
    }
    let identity = said.id.clone().unwrap_or_else(|| name.to_owned());
    let mut identities = desk.bench.identities.borrow_mut();
    if let Some(other) = identities.get(&identity) {
        let place = other
            .at
            .map(|(script, line)| format!(" at @{script}:{line}"));
        let (name, identity) = (quoted(name), quoted(&identity));
        let other = format!("{}{}", quoted(&other.name), place.unwrap_or_default());
        return Err(Said::failed(format!(
            "the material {name} has the identity {identity}, as the material {other} has: one of them says another with id"
        )));
    }
    let look = Rc::new(Look {
        name: name.to_owned(),
        said,
        at,
    });
    looks.insert(name.to_owned(), Rc::clone(&look));
    identities.insert(identity, Rc::clone(&look));
    give(lua, Paint(look))
}

/// A number and a picture of the same thing: one of them would be lost.
fn said_twice(name: &str, said: &LookSaid) -> std::result::Result<(), Said> {
    let has = |role| said.textures.contains_key(&role);
    let twice = [
        ("tint", said.tint.is_some() && has(Role::Colour)),
        (
            "roughness",
            said.roughness.is_some() && (has(Role::Roughness) || has(Role::Packed)),
        ),
        (
            "metallic",
            said.metallic.is_some() && (has(Role::Metallic) || has(Role::Packed)),
        ),
    ];
    match twice.into_iter().find(|(_, is_twice)| *is_twice) {
        Some((what, _)) => Err(Said::failed(format!(
            "the material {} has a picture that says its {what:?} already: keep one of them",
            quoted(name)
        ))),
        None => Ok(()),
    }
}

/// A material is seen through or cut out, and what is cut out is its picture of the colour.
fn seen_through(name: &str, said: &LookSaid) -> std::result::Result<(), Said> {
    let Some(cutout) = said.cutout else {
        return Ok(());
    };
    let name = quoted(name);
    let what = if cutout == 0.0 {
        "\"cutout\" of ka.material is 0: it would cut nothing, it is over 0".to_owned()
    } else if said.opacity.is_some() {
        format!(
            "the material {name} has \"opacity\" and \"cutout\": it is seen through or cut out, keep one of them"
        )
    } else if !said.textures.contains_key(&Role::Colour) {
        format!(
            "the material {name} has \"cutout\" and no picture \"color\": the alpha of that picture is what is cut out"
        )
    } else {
        return Ok(());
    };
    Err(Said::failed(what))
}

/// The real path of a picture, by the one a script writes.
fn texture(desk: &Desk, written: &str, what: &str) -> std::result::Result<PathBuf, Said> {
    let error = |why: String| Said {
        kind: ScriptErrorKind::Unreadable,
        ..Said::failed(format!("{what}, {}: {why}", quoted(written)))
    };
    if !is_texture(Path::new(written)) {
        let why = "a picture is a .png, .jpg, .jpeg or .tga file";
        return Err(error(why.to_owned()));
    }
    match desk.folder.find(&desk.from, written) {
        Ok(file) => {
            if let Some(whole) = desk.folder.whole(&desk.from, written) {
                desk.used.way(&desk.folder, &whole);
            }
            desk.used.texture(&file);
            Ok(file)
        }
        Err(refused) => Err(error(why_not(
            &desk.folder,
            &desk.used,
            &desk.from,
            written,
            &refused,
        ))),
    }
}

/// Why a file is not read, with the one that may be meant. One that is not there is noted: the script
/// is right once it comes.
pub fn why_not(
    folder: &Folder,
    used: &Used,
    from: &Path,
    written: &str,
    refused: &FolderError,
) -> String {
    let why = refused.to_string();
    // By its name alone: the disk is not asked what is there, and a link that leads out is another matter.
    let is_from_here = !written.starts_with(['/', '\\']);
    if matches!(refused, FolderError::Outside)
        && is_from_here
        && folder.whole(from, written).is_none()
    {
        return format!("{why}: open a folder that holds both, with --folder on the command line");
    }
    let Some(whole) = folder.whole(from, written) else {
        return why;
    };
    match refused {
        FolderError::NotFound => used.missing(&whole),
        // A link that leads out, or a folder, may become a file that is read: as one that is not
        // found, which a movement that is kept has to prove.
        FolderError::Outside | FolderError::NotAFile => {
            used.missing(&whole);
            return why;
        }
        _ => return why,
    }
    let names = folder.names_beside(&whole);
    let name = whole.file_name().and_then(|name| name.to_str());
    let near = name.and_then(|name| nearest(name, names.iter().map(String::as_str)));
    match near {
        Some(near) => format!("{why}: {near:?}?"),
        None => why,
    }
}

// The settings.

fn setting(lua: &Lua, desk: &Desk, call: &Call, kind: SettingKind, written: Given) -> Answer {
    coloured(lua, desk, call, kind, written, BTreeMap::new())
}

fn coloured(
    lua: &Lua,
    desk: &Desk,
    call: &Call,
    kind: SettingKind,
    written: Given,
    colours: BTreeMap<String, Tint>,
) -> Answer {
    let name = call.text("name").unwrap_or_default();
    if name == DETAIL {
        let what = format!("no setting is called {DETAIL:?}: s.{DETAIL} is always there");
        return Err(Said::failed(what));
    }
    let limits = match &kind {
        SettingKind::Length { min, max }
        | SettingKind::Angle { min, max }
        | SettingKind::Number { min, max } => Some((*min, *max)),
        SettingKind::Whole { min, max } => min.zip(*max),
        SettingKind::Switch | SettingKind::Choice(_) => None,
    };
    if let Some((min, max)) = limits.filter(|(min, max)| min > max) {
        let (name, min, max) = (quoted(name), plain(min), plain(max));
        let what = format!("the setting {name} goes from {min} to {max}: \"min\" is the smallest");
        return Err(Said::failed(what));
    }
    let text = |name| call.text(name).map(str::to_owned);
    let setting = Setting {
        name: name.to_owned(),
        kind,
        written,
        group: text("group"),
        note: text("note"),
        colours,
    };
    if let Some(why) = setting.refuses(&setting.written) {
        return Err(Said::failed(format!("{why}, by its own limits")));
    }
    desk.bench.keep(2 * ONE)?;
    give(lua, Set(Rc::new(setting)))
}

fn limits(call: &Call) -> (f64, f64) {
    (call.number("min"), call.number("max"))
}

pub fn length(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let (min, max) = limits(&call);
    let value = Given::Number(call.number("value"));
    setting(lua, desk, &call, SettingKind::Length { min, max }, value)
}

pub fn angle(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let (min, max) = limits(&call);
    let value = Given::Number(call.number("value"));
    setting(lua, desk, &call, SettingKind::Angle { min, max }, value)
}

pub fn number(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let (min, max) = limits(&call);
    let value = Given::Number(call.number("value"));
    setting(lua, desk, &call, SettingKind::Number { min, max }, value)
}

pub fn whole(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let (min, max) = (call.maybe("min"), call.maybe("max"));
    let value = Given::Number(call.number("value"));
    setting(lua, desk, &call, SettingKind::Whole { min, max }, value)
}

pub fn switch(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let value = Given::Switch(call.value("value").as_boolean().unwrap_or_default());
    setting(lua, desk, &call, SettingKind::Switch, value)
}

pub fn choice(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let Value::Table(choices) = call.value("choices") else {
        return Err(lost());
    };
    let name = quoted(call.text("name").unwrap_or_default());
    let what = format!("the list of the choices of {name}");
    let mut all: Vec<String> = Vec::new();
    each_of(&choices, &what, MOST_CHOICES, &desk.bench, |at, word| {
        let what = format!("choice {at} of {name}");
        let word = text_of(&word, &what)?
            .filter(|word| !word.is_empty() && word.len() <= 100)
            .filter(|word| !word.contains(char::is_control));
        let word = word.ok_or_else(|| Said::failed(format!("{what} is not a word")))?;
        if all.contains(&word) {
            let word = quoted(&word);
            return Err(Said::failed(format!("{what} is there twice: {word}")));
        }
        desk.bench.keep(200)?;
        all.push(word);
        Ok(())
    })?;
    let colours = colours_of(desk, &call, &all)?;
    let value = call.text("value").unwrap_or_default().to_owned();
    let kind = SettingKind::Choice(all);
    coloured(lua, desk, &call, kind, Given::Word(value), colours)
}

/// The colours that a choice gives to some of its words.
fn colours_of(
    desk: &Desk,
    call: &Call,
    words: &[String],
) -> std::result::Result<BTreeMap<String, Tint>, Said> {
    let mut colours = BTreeMap::new();
    let Value::Table(table) = call.value("colours") else {
        return Ok(colours);
    };
    // Each name of a table is there once: after as many as there are words, one is not among them.
    for pair in table.pairs::<Value, Value>() {
        let (word, colour) = pair.map_err(|error| Said::of(&error))?;
        let written = match &word {
            Value::String(word) => Some(word.to_string_lossy()),
            _ => None,
        };
        let Some(word) = written.as_ref().filter(|word| words.contains(word)) else {
            let which = written.as_deref().map_or_else(String::new, |written| {
                or_which(written, words.iter().map(String::as_str))
            });
            let name = quoted(call.text("name").unwrap_or_default());
            let word = key(&word);
            return Err(Said::failed(format!(
                "\"colours\" of ka.choice has {word}, which is no choice of {name}{which}"
            )));
        };
        let what = format!("the colour of {} in ka.choice", quoted(word));
        let text = text_of(&colour, &what)?;
        let Some(tint) = text.as_deref().and_then(Tint::parse) else {
            let is = text.map_or_else(|| kind_of(&colour).to_owned(), |text| quoted(&text));
            return Err(Said::failed(format!(
                "{what} is {is}: a colour is written \"#8a5a3c\""
            )));
        };
        desk.bench.keep(200)?;
        colours.insert(word.clone(), tint);
    }
    Ok(colours)
}

// The numbers.

/// How it is found is in `docs/scripts.md`, and is a part of the version of the functions: another way
/// would change the models that exist.
pub fn random(_: &Lua, _: &Desk, call: Call) -> Answer {
    let (min, max) = limits(&call);
    if min > max {
        let (min, max) = (plain(min), plain(max));
        let what = format!("ka.random goes from {min} to {max}: \"min\" is the smallest");
        return Err(Said::failed(what));
    }
    if min == max {
        return Ok(Value::Number(min));
    }
    let seed = call.number("seed") as u64;
    let name = call.text("name").unwrap_or_default();
    let digits = unsaved::number_of(&format!("{seed}\n{name}"));
    // Fourteen digits are 56 bits, and a number holds 53 of them.
    let bits = u64::from_str_radix(&digits[..14], 16).map_err(|_| lost())? >> 3;
    let share = bits as f64 / (1_u64 << 53) as f64;
    let width = max - min;
    let number = if width.is_finite() {
        min + share * width
    } else {
        // The same, by halves: they are exact.
        (min / 2.0 + share * (max / 2.0 - min / 2.0)) * 2.0
    };
    // It may be rounded up to `max`.
    Ok(Value::Number(number.min(max.next_down())))
}

// The models.

pub fn model(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let version = call.number("version");
    if version != VERSION {
        let later = if version > VERSION { LATER } else { "" };
        let (version, known) = (plain(version), plain(VERSION));
        return Err(Said::failed(format!(
            "the script is written for the version {version} of the functions, and this Kassets has the version {known}{later}"
        )));
    }
    let id = call.text("id");
    if let Some(id) = id.filter(|id| !is_model_path(id)) {
        return Err(Said::failed(format!(
            "\"id\" of ka.model is {}: the path of a script from the root of the project, without its extension, as \"parts/lamp\"",
            quoted(id)
        )));
    }
    let made = desk.models.get() + 1;
    desk.models.set(made);
    if made > MOST_MODELS {
        let what = format!("more than {} models are made", grouped(MOST_MODELS as u64));
        return Err(Said::failed(what));
    }
    let mut settings: Vec<Rc<Setting>> = Vec::new();
    if let Value::Table(list) = call.value("settings") {
        let what = "\"settings\" of ka.model";
        each_of(&list, what, MOST_SETTINGS, &desk.bench, |at, value| {
            let Some(Set(setting)) = held::<Set>(&value) else {
                let is = kind_of(&value);
                return Err(Said::failed(format!(
                    "thing {at} of {what} is {is}: a setting is asked for, as ka.length gives"
                )));
            };
            if settings.iter().any(|it| it.name == setting.name) {
                let name = quoted(&setting.name);
                return Err(Said::failed(format!("two settings are called {name}")));
            }
            settings.push(setting);
            Ok(())
        })?;
    }
    let mut motions: Vec<Motion> = Vec::new();
    if let Value::Table(list) = call.value("motions") {
        let what = "\"motions\" of ka.model";
        each_of(&list, what, MOST_MOTIONS, &desk.bench, |at, value| {
            let Some(Moving(motion)) = held::<Moving>(&value) else {
                let is = kind_of(&value);
                return Err(Said::failed(format!(
                    "thing {at} of {what} is {is}: a movement is asked for, as ka.motion gives"
                )));
            };
            if motions.iter().any(|it| it.name == motion.name) {
                let name = quoted(&motion.name);
                return Err(Said::failed(format!("two movements are called {name}")));
            }
            along(&motion, &settings)?;
            motions.push(Motion::clone(&motion));
            Ok(())
        })?;
    }
    // The word was checked: "file" is the only one.
    let clips = call.text("clips").is_some();
    if clips && motions.is_empty() {
        let what = "\"clips\" of ka.model writes its movements, and \"motions\" names none";
        return Err(Said::failed(what));
    }
    let Value::Function(make) = call.value("make") else {
        return Err(lost());
    };
    let home = Home {
        at: place_in(lua),
        given_back: Cell::default(),
        file: None,
    };
    // The word was checked.
    let kind = call.text("kind").and_then(ModelKind::of_word);
    let standalone = call.value("standalone").as_boolean() == Some(true);
    let (picture, sharing) = match call.value("picture") {
        Value::Table(picture) => {
            let (asked, sharing) = picture_of(&picture, &settings)?;
            (Some(asked), sharing)
        }
        _ => (None, Vec::new()),
    };
    let by_hand = match call.text("placed") {
        Some(written) => Some(ByHand::read(lua, desk, written)?),
        None => None,
    };
    let making = Making {
        id: id.map(Arc::from),
        settings: settings.into(),
        kind,
        standalone,
        make: Some(make),
        home: Rc::new(home),
        picture,
        sharing,
        motions,
        clips,
        by_hand,
    };
    give(lua, Model(Rc::new(making)))
}

/// Whether a path from the root of the project names a script, as the identity of a model: its names
/// with `/` between them, as those of parts are written, and without the end of a script.
fn is_model_path(path: &str) -> bool {
    let is_name = |step: &str| !step.is_empty() && step != "." && step != "..";
    let steps_are_names = path
        .split('/')
        .all(|step| is_name(step) && !step.contains(['#', '~', '\\']));
    let is_script = [".kasset", ".luau"].iter().any(|end| path.ends_with(end));
    steps_are_names && !is_script
}

/// A movement, whose ends were checked against each other only.
pub fn motion(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let name = call.text("name").unwrap_or_default().to_owned();
    let (from, to) = (call.number("from"), call.number("to"));
    if from == to {
        let (name, from, to) = (quoted(&name), plain(from), plain(to));
        return Err(Said::failed(format!(
            "the movement {name} goes from {from} to {to}: it goes from a value to another"
        )));
    }
    desk.bench.keep(ONE)?;
    let motion = Motion {
        name,
        setting: call.text("setting").unwrap_or_default().to_owned(),
        from,
        to,
        seconds: call.number("seconds"),
    };
    give(lua, Moving(Rc::new(motion)))
}

/// A movement goes along a setting of its model that is a number, and stays within its limits.
fn along(motion: &Motion, settings: &[Rc<Setting>]) -> std::result::Result<(), Said> {
    let (name, setting) = (quoted(&motion.name), quoted(&motion.setting));
    let Some(found) = settings.iter().find(|it| it.name == motion.setting) else {
        let which = or_which(&motion.setting, settings.iter().map(|it| it.name.as_str()));
        return Err(Said::failed(format!(
            "the movement {name} goes along {setting}, which is no setting of the model{which}"
        )));
    };
    let (min, max) = match &found.kind {
        SettingKind::Length { min, max }
        | SettingKind::Angle { min, max }
        | SettingKind::Number { min, max } => (*min, *max),
        other => {
            let is = match other {
                SettingKind::Whole { .. } => "a whole number",
                SettingKind::Switch => "a switch",
                _ => "a choice",
            };
            return Err(Said::failed(format!(
                "the movement {name} goes along {setting}, {is}: a movement goes along a length, an angle or a number"
            )));
        }
    };
    for end in [motion.from, motion.to] {
        if !(min..=max).contains(&end) {
            let (end, min, max) = (plain(end), plain(min), plain(max));
            return Err(Said::failed(format!(
                "the movement {name} reaches {end}, and {setting} goes from {min} to {max}"
            )));
        }
    }
    Ok(())
}

/// What a model asks of its one picture, whose kinds were checked: its texels by metre, and the
/// settings that share it.
fn picture_of(
    picture: &Table,
    settings: &[Rc<Setting>],
) -> std::result::Result<(layout::Asked, Vec<BTreeMap<String, Given>>), Said> {
    let failed = |error: mlua::Error| Said::of(&error);
    // A whole number within its limits.
    let density: f64 = picture.raw_get("density").map_err(failed)?;
    // Checked with the density, so a whole number within its limits when it is there.
    let distances: Option<f64> = picture.raw_get("distances").map_err(failed)?;
    let asked = layout::Asked {
        density: density as u32,
        distances: distances.map(|it| it as u32),
    };
    let Value::Table(list) = picture.raw_get::<Value>("settings").map_err(failed)? else {
        return Ok((asked, Vec::new()));
    };
    // A plain list of plain tables, 16 at most.
    let mut sharing = Vec::new();
    for at in 1..=list.raw_len() {
        let values: Table = list.raw_get(at).map_err(failed)?;
        let mut given = BTreeMap::new();
        for pair in values.pairs::<Value, Value>() {
            let (name, value) = pair.map_err(failed)?;
            let Some(written) = text_of(&name, "the name of a setting")? else {
                return Err(no_setting(settings, &key(&name)));
            };
            if written == DETAIL {
                let what = "\"settings\" of \"picture\" of ka.model say the detail: each is made at the detail of the model";
                return Err(Said::failed(what.to_owned()));
            }
            if !settings.iter().any(|it| it.name == written) {
                return Err(no_setting(settings, &written));
            }
            let value = given_of(&written, &value)?;
            given.insert(written, value);
        }
        sharing.push(given);
    }
    Ok((asked, sharing))
}

/// The value of a setting, as a script gives it.
fn given_of(name: &str, value: &Value) -> std::result::Result<Given, Said> {
    Ok(match value {
        Value::Boolean(value) => Given::Switch(*value),
        Value::String(_) => {
            let name = format!("the setting {}", quoted(name));
            Given::Word(text_of(value, &name)?.unwrap_or_default())
        }
        other => Given::Number(number_of(other).ok_or_else(|| {
            let (name, is) = (quoted(name), kind_of(other));
            Said::failed(format!("the setting {name} is {is}"))
        })?),
    })
}

/// A model, of no settings, that is a file of the project.
pub fn file(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let making = filed(lua, desk, call.text("path").unwrap_or_default())?;
    give(lua, Model(making))
}

/// The same, by the path that is written of the file from the folder of the script.
pub(crate) fn filed(
    lua: &Lua,
    desk: &Desk,
    written: &str,
) -> std::result::Result<Rc<Making>, Said> {
    let calls = desk.bench.calls(lua)?;
    let filed = desk.shelf.file(&desk.bench, &desk.from, written, &calls)?;
    let made = desk.models.get() + 1;
    desk.models.set(made);
    if made > MOST_MODELS {
        let what = format!("more than {} models are made", grouped(MOST_MODELS as u64));
        return Err(Said::failed(what));
    }
    let home = Home {
        at: place_in(lua),
        given_back: Cell::default(),
        file: Some(filed),
    };
    let making = Making {
        id: None,
        settings: Vec::new().into(),
        kind: None,
        standalone: false,
        make: None,
        home: Rc::new(home),
        picture: None,
        sharing: Vec::new(),
        motions: Vec::new(),
        clips: false,
        by_hand: None,
    };
    Ok(Rc::new(making))
}

pub fn make(lua: &Lua, desk: &Desk, call: Call) -> Answer {
    let Model(making) = held::<Model>(&call.this).ok_or_else(lost)?;
    let mut given = Vec::new();
    let mut detail = None;
    if let Value::Table(values) = call.value("settings") {
        if let Some(file) = &making.home.file
            && values.pairs::<Value, Value>().next().is_some()
        {
            let name = desk.shelf.name_of(&file.path);
            let what = format!("{name} is a file: it has no settings");
            return Err(Said::failed(what));
        }
        for pair in values.pairs::<Value, Value>() {
            let (name, value) = pair.map_err(|error| Said::of(&error))?;
            let Some(written) = text_of(&name, "the name of a setting")? else {
                return Err(no_setting(&making.settings, &key(&name)));
            };
            if written == DETAIL {
                let word = text_of(&value, "the detail")?;
                detail = match word.as_deref() {
                    Some("fine") => Some(Detail::Fine),
                    Some("light") => Some(Detail::Light),
                    _ => {
                        let [fine, light] = DETAILS;
                        let what = format!("{DETAIL:?} is {fine:?} or {light:?}");
                        return Err(Said::failed(what));
                    }
                };
                continue;
            }
            let Some(at) = making.settings.iter().position(|it| it.name == written) else {
                return Err(no_setting(&making.settings, &written));
            };
            given.push((at, given_of(&written, &value)?));
        }
    }
    let variant = match call.text("variant") {
        Some(file) => Some(desk.shelf.variant(&desk.bench, &making, file)?),
        None => None,
    };
    // Looked for only when something is tried on an occurrence.
    let at = desk.bench.trying.as_ref().and_then(|_| place_in(lua));
    let (part, _) = part_of_model(&desk.bench, &making, given, detail, variant, at)?;
    give(lua, part)
}

/// Runs `make`, and says the values it was given. `given` are those that are not as written, by the
/// place of their settings: the last one counts, and they come over those of the variant. Without a
/// detail, it is the one around. `at` is the line that called it, for what is tried on an occurrence.
pub fn part_of_model(
    bench: &Bench,
    making: &Rc<Making>,
    given: Vec<(usize, Given)>,
    given_detail: Option<Detail>,
    variant: Option<Rc<Placed>>,
    at: Option<(usize, u32)>,
) -> std::result::Result<(Part, Rc<Vec<Valued>>), Said> {
    let detail = given_detail.unwrap_or(bench.detail.get());
    bench.keep(2 * ONE + making.settings.len() * 256)?;
    // In the order of the model, whatever the one they were written in.
    let given: BTreeMap<usize, Given> = given.into_iter().collect();
    let settings = making.settings.iter();
    let mut values: Vec<Given> = settings.map(|it| it.written.clone()).collect();
    for (at, value) in variant.iter().flat_map(|it| &it.settings) {
        values[*at] = value.clone();
    }
    for (&at, value) in &given {
        if let Some(why) = making.settings[at].refuses(value) {
            return Err(Said::failed(why));
        }
        values[at] = value.clone();
    }
    if bench.on_grid.get() {
        for (value, setting) in values.iter_mut().zip(making.settings.iter()) {
            *value = setting.on_step(value);
        }
    }
    let values = values.into_iter().map(|value| Valued {
        value,
        is_read: Cell::new(false),
    });
    let values = Rc::new(values.collect::<Vec<_>>());
    let settings = Settings {
        of: Rc::clone(making),
        values: Rc::clone(&values),
        detail,
    };
    let part = match (&making.make, &making.home.file) {
        (Some(make), _) => made_by(bench, making, make, settings)?,
        (None, Some(file)) => file.part.clone(),
        (None, None) => return Err(lost()),
    };
    if let Some(holding) = &part.holds {
        let (what, name) = (points::what(holding), quoted(&part.name));
        return Err(Said {
            at: holding.at,
            ..Said::failed(format!(
                "the {what} {name} is a whole model, and in no part: hold it in a part"
            ))
        });
    }
    let given = given.into_iter();
    let occurrence = Rc::new(Occurrence {
        home: Rc::clone(&making.home),
        settings: given
            .map(|(at, value)| (Rc::clone(&making.settings[at]), value))
            .collect(),
        detail: given_detail,
        made_at: detail,
        variant,
        id: making.id.clone(),
        name: Rc::clone(&part.name),
        declared: Rc::clone(&making.settings),
        values: Rc::clone(&values),
        motions: making.motions.len(),
        place: part.place,
        calling: bench.trying.as_ref().map(|_| Box::new(Calling { at })),
    });
    bench.makings.keep(making);
    // One that others gave back too, without an end, does not hold them all.
    let before = part.given_by.iter().flat_map(|all| all.iter().cloned());
    let given_by = iter::once(occurrence).chain(before).take(DEEPEST_MODELS);
    let given_by = Some(given_by.collect());
    // In its own model, it is the root, whose identity is the empty text. Where it is placed, it goes
    // by its name, or by the one that :named gives it there.
    let id = None;
    Ok((
        Part {
            given_by,
            id,
            ..part
        },
        values,
    ))
}

/// What the function of a model gives, with these settings.
fn made_by(
    bench: &Bench,
    making: &Making,
    make: &mlua::Function,
    settings: Settings,
) -> std::result::Result<Part, Said> {
    let making_now = bench.making.get();
    if making_now == DEEPEST_MODELS {
        let what = format!("more than {DEEPEST_MODELS} models make each other: one makes itself?");
        return Err(Said::failed(what));
    }
    bench.making.set(making_now + 1);
    let around = bench.detail.replace(settings.detail);
    let by_hand = making.by_hand.as_ref();
    let by_hand = by_hand.map(|it| (it, settings.are_as_written()));
    let made = make.call::<Value>(settings);
    let made = made.map_err(|error| Said::of(&error)).and_then(|made| {
        let part = held::<Part>(&made).ok_or_else(|| {
            let is = kind_of(&made);
            Said {
                at: making.home.at,
                ..Said::failed(format!(
                    "\"make\" gives back {is}: one part is asked for, as ka.part(\"chair\", {{ … }})"
                ))
            }
        })?;
        // What a hand puts down is made for this model, as what its script places is.
        let Some((by_hand, is_as_written)) = by_hand else {
            return Ok(part);
        };
        let put = by_hand.put_on(part, is_as_written, bench);
        put.map_err(|said| Said {
            at: said.at.or(making.home.at),
            ..said
        })
    });
    bench.detail.set(around);
    bench.making.set(making_now);
    made
}

/// What cannot be: the call was checked.
fn lost() -> Said {
    Said::failed("Kassets does not find what it was given")
}
