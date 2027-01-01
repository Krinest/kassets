//! Checks what a function is given, by the table of `api.rs`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use kassets_core::distances::DISTANCES;
use kassets_core::layout::{DENSITIES, MOST_SHARING};
use kassets_core::matters::Way;
use kassets_core::report::FindingKind;
use kassets_core::solids::{Budget, Detail, Refusal, grouped};
use mlua::{Lua, Table, Value};

use crate::api::{FUNCTIONS, Function, Kind, On, Unit};
use crate::error::{Said, ScriptErrorKind};
use crate::instead::{Makings, Trying};
use crate::lines::{self, Calls};
use crate::remembered::Remembered;
use crate::things::{Look, Part, Substance, held};
use crate::words::{key, kind_of, or_later, or_which, plain, quoted};

/// The letters of a name, and those of a sentence.
const LONGEST_NAME: usize = 100;
const LONGEST_TEXT: usize = 300;

/// How many values are read between two looks at the stop.
const AT_ONCE: usize = 1024;

/// What the functions of a run share.
pub struct Bench {
    /// What is left for the shapes, and for what the parts and the materials hold.
    budget: RefCell<Budget>,
    /// The triangles that a run may make, and those that a model may show.
    pub most_made: u64,
    pub most_shown: u64,
    /// Those that are made follow it.
    pub detail: Cell<Detail>,
    /// Whether `make` is given each value as the key of its model says it.
    pub on_grid: Cell<bool>,
    /// How many models are being made, one for the other.
    pub making: Cell<usize>,
    /// By their names.
    pub looks: RefCell<BTreeMap<String, Rc<Look>>>,
    /// The same, by what an engine holds them by.
    pub identities: RefCell<HashMap<String, Rc<Look>>>,
    /// The first matter of each identity, in the same two ways.
    pub matters: RefCell<HashMap<String, Rc<Substance>>>,
    pub matter_identities: RefCell<HashMap<String, Rc<Substance>>>,
    /// All of them, by their names and how they are broken: two calls that say the same give one.
    pub ways: RefCell<HashMap<Way, Rc<Substance>>>,
    /// The lines that led to what was made, each list once.
    calls: RefCell<HashSet<Calls>>,
    pub is_over: Arc<AtomicBool>,
    /// The time taken by the shapes.
    pub shaping: Cell<Duration>,
    /// When the run has to end. None when nobody said.
    pub until: Cell<Option<Instant>>,
    /// What is to be known of what was made, where it was made, each once: the model is made all the
    /// same.
    warnings: RefCell<Vec<(FindingKind, Said)>>,
    /// The signs laid so far.
    pub signs: Cell<usize>,
    /// What was made, for a piece to be made again: a trial asks for it, and so do the places given by hand.
    pub makings: Makings,
    /// None when nothing is tried on an occurrence: nothing is then noted for it.
    pub trying: Option<Trying>,
    /// The shapes of the runs before. None when all of them are to be made.
    pub remembered: Option<Remembered>,
}

impl Bench {
    pub fn new(budget: Budget, most_shown: u64, detail: Detail, is_over: Arc<AtomicBool>) -> Self {
        Self {
            most_made: budget.triangles,
            most_shown,
            budget: RefCell::new(budget),
            detail: Cell::new(detail),
            on_grid: Cell::default(),
            making: Cell::default(),
            looks: RefCell::default(),
            identities: RefCell::default(),
            matters: RefCell::default(),
            matter_identities: RefCell::default(),
            ways: RefCell::default(),
            calls: RefCell::default(),
            is_over,
            shaping: Cell::default(),
            until: Cell::default(),
            warnings: RefCell::default(),
            signs: Cell::default(),
            makings: Makings::default(),
            trying: None,
            remembered: None,
        }
    }

    /// Says something once for each place: a loop makes as many shapes as it likes on one line.
    pub fn warn(&self, kind: FindingKind, said: Said) {
        let mut warnings = self.warnings.borrow_mut();
        let is_known = warnings
            .iter()
            .any(|(_, it)| it.at == said.at && it.what == said.what);
        if !is_known {
            warnings.push((kind, said));
        }
    }

    pub fn warnings(&self) -> Vec<(FindingKind, Said)> {
        self.warnings.borrow().clone()
    }

    /// What is left for the shapes.
    pub fn left(&self) -> Result<Budget, Said> {
        let budget = self.budget.try_borrow().map_err(|_| in_a_warp())?;
        Ok(budget.clone())
    }

    /// The time that is left to the run.
    pub fn time_left(&self) -> Duration {
        let until = self.until.get();
        until.map_or(Duration::MAX, |until| {
            until.saturating_duration_since(Instant::now())
        })
    }

    /// Takes what was made elsewhere, as a shape takes it: both or nothing.
    pub fn take(&self, triangles: u64, bytes: u64) -> Result<(), Said> {
        let mut budget = self.budget.try_borrow_mut().map_err(|_| in_a_warp())?;
        let over = |what: String| Said {
            kind: ScriptErrorKind::TooMuchMemory,
            ..Said::failed(what)
        };
        if triangles > budget.triangles {
            let (asked, left) = (grouped(triangles), grouped(budget.triangles));
            let what = format!("it would make {asked} triangles, and {left} may still be made");
            return Err(over(what));
        }
        let Some(bytes) = budget.bytes.checked_sub(bytes) else {
            return Err(over("it needs more memory than allowed".to_owned()));
        };
        budget.triangles -= triangles;
        budget.bytes = bytes;
        Ok(())
    }

    /// Nothing of Luau is called in the loops of this crate: the stop is looked for there.
    pub fn go_on(&self) -> Result<(), Said> {
        if self.is_over.load(Ordering::Relaxed) {
            return Err(Said::failed("it is stopped"));
        }
        Ok(())
    }

    /// Makes a shape. What `:warp` calls comes back here with the budget already taken: a warp in a
    /// warp would have no end.
    pub fn shape<T>(
        &self,
        make: impl FnOnce(&mut Budget, Detail) -> Result<T, Said>,
    ) -> Result<T, Said> {
        self.go_on()?;
        let mut budget = self.budget.try_borrow_mut().map_err(|_| in_a_warp())?;
        let start = Instant::now();
        let made = make(&mut budget, self.detail.get());
        self.shaping.set(self.shaping.get() + start.elapsed());
        made
    }

    /// Counts the memory of what is kept out of Luau, before it is taken. As for a shape, it is not
    /// given back.
    pub fn keep(&self, bytes: usize) -> Result<(), Said> {
        let mut budget = self.budget.try_borrow_mut().map_err(|_| in_a_warp())?;
        let left = budget.bytes.checked_sub(bytes as u64);
        budget.bytes = left.ok_or_else(|| Said {
            kind: ScriptErrorKind::TooMuchMemory,
            ..Said::failed("it needs more memory than allowed")
        })?;
        Ok(())
    }

    /// The lines that lead to what is being made.
    pub fn calls(&self, lua: &Lua) -> Result<Calls, Said> {
        let running = lines::running(lua);
        if let Some(known) = self.calls.borrow().get(running.as_slice()) {
            return Ok(Arc::clone(known));
        }
        self.keep(64 + size_of_val(running.as_slice()))?;
        let calls: Calls = running.into();
        self.calls.borrow_mut().insert(Arc::clone(&calls));
        Ok(calls)
    }

    /// Before points are read: a shape has a triangle at least for each of them.
    fn read_points(&self, count: usize, what: &str) -> Result<(), Said> {
        let left = self.budget.try_borrow().map_err(|_| in_a_warp())?.triangles;
        if count as u64 > left {
            let what = format!(
                "{what} holds {} things, and {} triangles may still be made",
                grouped(count as u64),
                grouped(left)
            );
            return Err(Said {
                kind: ScriptErrorKind::TooMuchMemory,
                ..Said::failed(what)
            });
        }
        self.keep(count.saturating_mul(32))
    }
}

fn in_a_warp() -> Said {
    Said::failed("nothing is made inside the function of :warp, which only gives back numbers")
}

impl From<Refusal> for Said {
    fn from(refusal: Refusal) -> Self {
        Self {
            kind: if refusal.over_budget {
                ScriptErrorKind::TooMuchMemory
            } else {
                ScriptErrorKind::Failed
            },
            ..Self::failed(refusal.what)
        }
    }
}

/// A value that is what it had to be.
pub enum Taken {
    Number(f64),
    Numbers(Vec<f64>),
    Text(String),
    Points(Vec<[f64; 4]>),
    Rings(Vec<Vec<[f64; 3]>>),
    /// Looked at by the function itself.
    Value(Value),
}

/// What a function was called with, checked.
pub struct Call {
    pub of: &'static Function,
    /// What it was called on. Nil for those of `ka`.
    pub this: Value,
    taken: Vec<(&'static str, Taken)>,
}

impl Call {
    /// `given` is one longer than what any function takes.
    pub fn new(
        of: &'static Function,
        this: Value,
        given: &[Value],
        bench: &Bench,
    ) -> Result<Self, Said> {
        let called = of.called();
        let mut taken = Vec::new();
        let mut given = given.iter();
        let mut early = None;
        for entry in of.takes {
            let value = given.next().unwrap_or(&Value::Nil);
            if value.is_nil() && !entry.needed {
                continue;
            }
            // The options may come where a number that may be left out would be, and the others are
            // left out: ka.volume(name, shape, { convex = true }).
            let is_number = matches!(entry.kind, Kind::Number { .. } | Kind::Whole { .. });
            if value.is_table() && is_number && !entry.needed && !of.options.is_empty() {
                early = Some(value);
                break;
            }
            let what = format!("the {} of {called}", entry.name);
            taken.push((entry.name, take(&entry.kind, value, &what, bench)?));
        }
        if !of.options.is_empty() {
            let options = early.or_else(|| given.next()).unwrap_or(&Value::Nil);
            take_options(of, options, &called, bench, &mut taken)?;
        }
        if given.any(|value| !value.is_nil()) {
            let names = of.takes.iter().map(|entry| entry.name);
            let names = names.chain((!of.options.is_empty()).then_some("{ … }"));
            let names = names.collect::<Vec<_>>().join(", ");
            return Err(Said::failed(format!("{called} takes only ({names})")));
        }
        Ok(Self { of, this, taken })
    }

    fn get(&self, name: &str) -> Option<&Taken> {
        // What it asks for is said to whoever writes a script.
        let is_said = self.of.entries().any(|entry| entry.name == name);
        debug_assert!(is_said, "{} has no {name}", self.of.called());
        let found = self.taken.iter().find(|(known, _)| *known == name);
        found.map(|(_, taken)| taken)
    }

    /// All that it was given, by its names: what was left out is not there.
    pub fn taken(&self) -> &[(&'static str, Taken)] {
        &self.taken
    }

    /// None when it was left out, as for the others.
    pub fn maybe(&self, name: &str) -> Option<f64> {
        match self.get(name) {
            Some(Taken::Number(number)) => Some(*number),
            _ => None,
        }
    }

    /// One that is needed, or 0.
    pub fn number(&self, name: &str) -> f64 {
        self.maybe(name).unwrap_or(0.0)
    }

    pub fn numbers(&self, name: &str) -> &[f64] {
        match self.get(name) {
            Some(Taken::Numbers(numbers)) => numbers,
            _ => &[],
        }
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        match self.get(name) {
            Some(Taken::Text(text)) => Some(text),
            _ => None,
        }
    }

    pub fn points(&self, name: &str) -> &[[f64; 4]] {
        match self.get(name) {
            Some(Taken::Points(points)) => points,
            _ => &[],
        }
    }

    pub fn rings(&self, name: &str) -> &[Vec<[f64; 3]>] {
        match self.get(name) {
            Some(Taken::Rings(rings)) => rings,
            _ => &[],
        }
    }

    pub fn value(&self, name: &str) -> Value {
        match self.get(name) {
            Some(Taken::Value(value)) => value.clone(),
            _ => Value::Nil,
        }
    }

    /// An error of what it does, with its name.
    pub fn failed(&self, said: Said) -> Said {
        Said {
            what: format!("{}: {}", self.of.called(), said.what),
            ..said
        }
    }
}

fn take_options(
    of: &'static Function,
    options: &Value,
    called: &str,
    bench: &Bench,
    taken: &mut Vec<(&'static str, Taken)>,
) -> Result<(), Said> {
    let what = format!("the options of {called}");
    let options = match options {
        Value::Nil => None,
        Value::Table(options) => Some(options),
        other => {
            let first = of.options[0].name;
            let kind = kind_of(other);
            return Err(Said::failed(format!(
                "{what} are {kind}: they go between {{ }}, as {{ {first} = … }}"
            )));
        }
    };
    if let Some(options) = options {
        is_plain(options, &what)?;
        for pair in options.pairs::<Value, Value>() {
            let (name, _) = pair.map_err(|error| Said::of(&error))?;
            let written = match &name {
                Value::String(name) => name.to_string_lossy(),
                _ => String::new(),
            };
            if !of.options.iter().any(|entry| entry.name == written) {
                let which = match written.as_str() {
                    // It is written so beside a part, and would be lost here.
                    "matter" if of.on == On::Model => {
                        ": a model that is placed has the matter that its own script says"
                            .to_owned()
                    }
                    _ => {
                        let mut entries = FUNCTIONS.iter().flat_map(Function::entries);
                        let is_known = entries.any(|entry| entry.name == written);
                        or_later(
                            &written,
                            of.options.iter().map(|entry| entry.name),
                            is_known,
                        )
                    }
                };
                let name = key(&name);
                return Err(Said::failed(format!(
                    "{called} has no option {name}{which}"
                )));
            }
        }
    }
    for entry in of.options {
        let value = match options {
            Some(options) => options.raw_get(entry.name),
            None => Ok(Value::Nil),
        };
        let value: Value = value.map_err(|error| Said::of(&error))?;
        if value.is_nil() {
            if entry.needed {
                let (name, kind) = (entry.name, entry.kind.says());
                return Err(Said::failed(format!(
                    "{called} needs {name:?} between {{ }}: {kind}"
                )));
            }
            continue;
        }
        let what = format!("{:?} of {called}", entry.name);
        taken.push((entry.name, take(&entry.kind, &value, &what, bench)?));
    }
    Ok(())
}

fn take(kind: &Kind, value: &Value, what: &str, bench: &Bench) -> Result<Taken, Said> {
    let wrong = || {
        let (is, wanted) = (kind_of(value), kind.says());
        Said::failed(format!("{what} is {is}: {wanted} is asked for"))
    };
    Ok(match kind {
        Kind::Number { unit, min, max } => {
            let number = number_of(value).ok_or_else(wrong)?;
            Taken::Number(within(number, *unit, *min, *max, what)?)
        }
        Kind::Numbers { unit, min, max } => {
            if let Some(number) = number_of(value) {
                Taken::Numbers(vec![within(number, *unit, *min, *max, what)?])
            } else {
                let list = value.as_table().ok_or_else(wrong)?;
                let count = length_of(list, what, bench, |count| bench.read_points(count, what))?;
                if count == 0 {
                    return Err(Said::failed(format!("{what} is an empty list")));
                }
                let mut numbers = Vec::with_capacity(count);
                for at in 1..=count {
                    if at % AT_ONCE == 0 {
                        bench.go_on()?;
                    }
                    let what = format!("number {at} of {what}");
                    let number = number_of(&item(list, at)?);
                    let number =
                        number.ok_or_else(|| Said::failed(format!("{what} is not a number")))?;
                    numbers.push(within(number, *unit, *min, *max, &what)?);
                }
                Taken::Numbers(numbers)
            }
        }
        Kind::Whole { min, max } => {
            let number = number_of(value).ok_or_else(wrong)?;
            let number = within(number, Unit::None, *min, *max, what)?;
            if number.fract() != 0.0 {
                let number = plain(number);
                let what = format!("{what} is {number}: a whole number is asked for");
                return Err(Said::failed(what));
            }
            Taken::Number(number)
        }
        Kind::Word(all) => {
            let word = text_of(value, what)?.ok_or_else(wrong)?;
            if !all.contains(&word.as_str()) {
                let which = match word.as_str() {
                    // What is made without the option is no word of it, and somebody who chooses writes it.
                    "lumps" if all.contains(&"splinters") => {
                        ": leave it out, and the pieces are lumps".to_owned()
                    }
                    _ => or_which(&word, all.iter().copied()),
                };
                let word = quoted(&word);
                return Err(Said::failed(format!("{what} is {word}{which}")));
            }
            Taken::Text(word)
        }
        Kind::Name => Taken::Text(name_of(value, what)?.ok_or_else(wrong)?),
        Kind::Key => {
            let name = name_of(value, what)?.ok_or_else(wrong)?;
            let known = |c: char| c.is_ascii_alphanumeric() || c == '_';
            if name.starts_with(|c: char| c.is_ascii_digit()) || !name.chars().all(known) {
                let name = quoted(&name);
                return Err(Said::failed(format!(
                    "{what} is {name}: only letters, digits and \"_\", as back_height"
                )));
            }
            Taken::Text(name)
        }
        Kind::Text => {
            let text = text_of(value, what)?.ok_or_else(wrong)?;
            if text.chars().count() > LONGEST_TEXT || text.contains(char::is_control) {
                return Err(Said::failed(format!(
                    "{what} is one line of {LONGEST_TEXT} letters at most"
                )));
            }
            Taken::Text(text)
        }
        Kind::Colour => Taken::Text(text_of(value, what)?.ok_or_else(wrong)?),
        Kind::Way => {
            let point = value.as_table().ok_or_else(wrong)?;
            let point = point_of(point, 3, 3, "{ x, y, z }", what)?;
            Taken::Numbers(point[..3].to_vec())
        }
        Kind::Points { numbers, least, .. } => {
            let list = value.as_table().ok_or_else(wrong)?;
            let (most, each) = (numbers.len(), kind.point().unwrap_or_default());
            Taken::Points(points_of(list, *least, most, &each, what, bench)?)
        }
        Kind::Rings => {
            let list = value.as_table().ok_or_else(wrong)?;
            let count = length_of(list, what, bench, |count| bench.read_points(count, what))?;
            let mut rings: Vec<Vec<_>> = Vec::with_capacity(count);
            let mut points = 0;
            for at in 1..=count {
                let what = format!("ring {at} of {what}");
                let ring = item(list, at)?;
                let Value::Table(ring) = &ring else {
                    let is = kind_of(&ring);
                    return Err(Said::failed(format!(
                        "{what} is {is}: a list of points is asked for"
                    )));
                };
                let ring = points_of(ring, 3, 3, "{ x, y, z }", &what, bench)?;
                points += ring.len();
                // One ring may be there a million times.
                bench.read_points(points, "the list of rings")?;
                rings.push(ring.into_iter().map(|[x, y, z, _]| [x, y, z]).collect());
            }
            Taken::Rings(rings)
        }
        Kind::Switch => {
            value.as_boolean().ok_or_else(wrong)?;
            Taken::Value(value.clone())
        }
        Kind::Function => {
            value.as_function().ok_or_else(wrong)?;
            Taken::Value(value.clone())
        }
        Kind::Picture => {
            let picture = value.as_table().ok_or_else(wrong)?;
            is_plain(picture, what)?;
            for pair in picture.pairs::<Value, Value>() {
                let (name, _) = pair.map_err(|error| Said::of(&error))?;
                let is_known = matches!(&name, Value::String(name)
                    if ["density", "settings", "distances"].contains(&&*name.to_string_lossy()));
                if !is_known {
                    let name = key(&name);
                    let what = format!(
                        "{what} has no {name}: it takes \"density\", \"settings\" and \"distances\""
                    );
                    return Err(Said::failed(what));
                }
            }
            let settings: Value = picture
                .raw_get("settings")
                .map_err(|error| Said::of(&error))?;
            if !settings.is_nil() {
                let what = format!("\"settings\" of {what}");
                let Value::Table(list) = &settings else {
                    let is = kind_of(&settings);
                    return Err(Said::failed(format!(
                        "{what} is {is}: a list of settings is asked for, as {{ {{ width = 0.5 }} }}"
                    )));
                };
                is_plain(list, &what)?;
                each_of(list, &what, MOST_SHARING, bench, |at, values| {
                    let Value::Table(values) = &values else {
                        let is = kind_of(&values);
                        return Err(Said::failed(format!(
                            "thing {at} of {what} is {is}: settings are asked for, as {{ width = 0.5 }}"
                        )));
                    };
                    is_plain(values, &what)
                })?;
            }
            let density: Value = picture
                .raw_get("density")
                .map_err(|error| Said::of(&error))?;
            let [min, max] = DENSITIES.map(f64::from);
            if density.is_nil() {
                let (min, max) = (plain(min), plain(max));
                return Err(Said::failed(format!(
                    "{what} needs \"density\": how many texels a metre has, from {min} to {max}"
                )));
            }
            let what_density = format!("\"density\" of {what}");
            take(&Kind::Whole { min, max }, &density, &what_density, bench)?;
            // The texels by metre of the picture of the distances, when they are said.
            let distances: Value = picture
                .raw_get("distances")
                .map_err(|error| Said::of(&error))?;
            if !distances.is_nil() {
                let [min, max] = DISTANCES.map(f64::from);
                let what = format!("\"distances\" of {what}");
                take(&Kind::Whole { min, max }, &distances, &what, bench)?;
            }
            Taken::Value(value.clone())
        }
        Kind::Material | Kind::Matter => {
            if kind_of(value) != kind.says() {
                return Err(wrong());
            }
            Taken::Value(value.clone())
        }
        Kind::ImageOrMaterial => match kind_of(value) {
            "a text" => take(&Kind::Text, value, what, bench)?,
            "a material" => Taken::Value(value.clone()),
            _ => return Err(wrong()),
        },
        Kind::Point => match held::<Part>(value) {
            Some(part) if part.holds_nothing() => Taken::Value(value.clone()),
            _ => return Err(wrong()),
        },
        Kind::ShapeOrSize { min, max } => match number_of(value) {
            Some(number) => Taken::Number(within(number, Unit::Metres, *min, *max, what)?),
            None if kind_of(value) == "a shape" => Taken::Value(value.clone()),
            None => return Err(wrong()),
        },
        Kind::Things
        | Kind::Settings
        | Kind::Motions
        | Kind::Words
        | Kind::Colours
        | Kind::Textures
        | Kind::Values => {
            is_plain(value.as_table().ok_or_else(wrong)?, what)?;
            Taken::Value(value.clone())
        }
    })
}

/// What `each` makes of the things of a list, which holds nothing else.
pub fn each_of<T>(
    list: &Table,
    what: &str,
    most: usize,
    bench: &Bench,
    mut each: impl FnMut(usize, Value) -> Result<T, Said>,
) -> Result<Vec<T>, Said> {
    let count = length_of(list, what, bench, |count| {
        if count > most {
            let what = format!(
                "{what} has {} things: {} at most",
                grouped(count as u64),
                grouped(most as u64)
            );
            return Err(Said::failed(what));
        }
        bench.keep(count.saturating_mul(size_of::<T>()))
    })?;
    let mut all = Vec::with_capacity(count);
    for at in 1..=count {
        if at % AT_ONCE == 0 {
            bench.go_on()?;
        }
        all.push(each(at, item(list, at)?)?);
    }
    Ok(all)
}

fn points_of(
    list: &Table,
    least: usize,
    most: usize,
    each: &str,
    what: &str,
    bench: &Bench,
) -> Result<Vec<[f64; 4]>, Said> {
    let count = length_of(list, what, bench, |count| bench.read_points(count, what))?;
    let mut points = Vec::with_capacity(count);
    for at in 1..=count {
        if at % AT_ONCE == 0 {
            bench.go_on()?;
        }
        let what = || format!("point {at} of {what}");
        let point = item(list, at)?;
        let Value::Table(point) = &point else {
            let (what, is) = (what(), kind_of(&point));
            return Err(Said::failed(format!("{what} is {is}: {each} is asked for")));
        };
        points.push(point_of(point, least, most, each, &what())?);
    }
    Ok(points)
}

/// The numbers it does not have are 0.
fn point_of(
    point: &Table,
    least: usize,
    most: usize,
    each: &str,
    what: &str,
) -> Result<[f64; 4], Said> {
    is_plain(point, what)?;
    let count = point.raw_len();
    if !(least..=most).contains(&count) {
        return Err(Said::failed(format!(
            "{what} has {} numbers: {each} is asked for",
            grouped(count as u64)
        )));
    }
    let mut numbers = [0.0; 4];
    for (at, number) in numbers.iter_mut().enumerate().take(count) {
        let value = item(point, at + 1)?;
        *number = number_of(&value).ok_or_else(|| {
            let is = kind_of(&value);
            Said::failed(format!("{what} holds {is}: {each} is asked for"))
        })?;
    }
    Ok(numbers)
}

fn item(list: &Table, at: usize) -> Result<Value, Said> {
    list.raw_get(at).map_err(|error| Said::of(&error))
}

/// How many things a list holds. One that also holds something by a name is no list: what is under
/// that name would be lost in silence. `is_allowed` refuses a length before the things are looked at:
/// ten million of them take seconds.
fn length_of(
    list: &Table,
    what: &str,
    bench: &Bench,
    is_allowed: impl FnOnce(usize) -> Result<(), Said>,
) -> Result<usize, Said> {
    is_plain(list, what)?;
    let count = list.raw_len();
    is_allowed(count)?;
    for (seen, pair) in list.pairs::<Value, Value>().enumerate() {
        if seen % AT_ONCE == 0 {
            bench.go_on()?;
        }
        let (at, _) = pair.map_err(|error| Said::of(&error))?;
        let is_in = matches!(at, Value::Integer(at) if at >= 1 && at as u64 <= count as u64);
        if !is_in {
            let at = key(&at);
            return Err(Said::failed(format!(
                "{what} is a list, without names nor holes, and it holds something at {at}"
            )));
        }
    }
    Ok(count)
}

/// A metatable could say that something is there, and nobody would look at it.
fn is_plain(table: &Table, what: &str) -> Result<(), Said> {
    if table.metatable().is_some() {
        let what = format!("{what} has a metatable: a plain list is asked for");
        return Err(Said::failed(what));
    }
    Ok(())
}

pub fn number_of(value: &Value) -> Option<f64> {
    match value {
        Value::Integer(number) => Some(*number as f64),
        Value::Number(number) => Some(*number),
        _ => None,
    }
}

/// None when it is not a text.
pub fn text_of(value: &Value, what: &str) -> Result<Option<String>, Said> {
    /// A longer one is no word, no name and no path.
    const LONGEST: usize = 4096;
    let Value::String(text) = value else {
        return Ok(None);
    };
    let bytes = text.as_bytes();
    if bytes.len() > LONGEST {
        return Err(Said::failed(format!("{what} is too long")));
    }
    let text = str::from_utf8(&bytes);
    let text = text.map_err(|_| Said::failed(format!("{what} is not UTF-8")))?;
    Ok(Some(text.to_owned()))
}

fn name_of(value: &Value, what: &str) -> Result<Option<String>, Said> {
    let Some(name) = text_of(value, what)? else {
        return Ok(None);
    };
    let why = if name.trim().is_empty() {
        "it is empty".to_owned()
    } else if name.chars().count() > LONGEST_NAME {
        format!("it is longer than {LONGEST_NAME} letters")
    } else if name.contains(char::is_control) {
        "it is one line of letters".to_owned()
    } else if name.contains(['/', '#', '~']) {
        // They are what the path of a part is written with.
        "a name has no \"/\", \"#\" nor \"~\"".to_owned()
    } else {
        return Ok(Some(name));
    };
    Err(Said::failed(format!("{what} is {}: {why}", quoted(&name))))
}

fn within(number: f64, unit: Unit, min: f64, max: f64, what: &str) -> Result<f64, Said> {
    // What is not a number is in no limits.
    if (min..=max).contains(&number) {
        return Ok(number);
    }
    let (number, min, max) = (plain(number), plain(min), plain(max));
    let unit = match unit {
        Unit::Metres => " metres",
        Unit::Degrees => " degrees",
        Unit::None => "",
    };
    Err(Said::failed(format!(
        "{what} is {number}: from {min} to {max}{unit}"
    )))
}
