//! What a project says its models may be, and what goes over it. `docs/kassets-toml.md` says it for
//! whoever uses it. The lines are read and written by `project`.
//!
//! Not to be taken for [`crate::Limits`], what a file may ask for before it is refused.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::apart::{self, Apart, Floating};
use crate::categories;
use crate::checking::Checking;
use crate::checks::percent;
use crate::facts::{Facts, Memory};
use crate::known_parts::Kept;
use crate::layout::{Picture, Signs, Texels};
use crate::model::{Model, Texture, TextureSource};
use crate::pictures::Header;
use crate::project::FILE;
use crate::report::quoted;
use crate::solids::grouped;
use crate::stretch::{self, Laid, Listed, SHARE, STRETCHED};
use crate::{Finding, FindingKind, Folder, has_extension, pictures};

/// Every whole number is exact up to there.
const LARGEST: f64 = (1_u64 << 53) as f64;

/// The pieces that touch nothing that are said, each with its sentence.
const MOST_APART: usize = 1000;

/// What is limited.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Those that are drawn.
    Triangles,
    /// Each mesh once, however many parts show it.
    UniqueTriangles,
    Parts,
    Materials,
    Textures,
    /// The longest side of a picture, in pixels.
    TextureSize,
    /// The pixels by metre of the pictures on the surface.
    Density,
    /// The smaller side of each sign, in texels: the least, where the others say the most.
    SignTexels,
    /// How many times longer one way than the other a picture may be.
    Stretch,
    /// The percent of a surface over which it is judged.
    StretchShare,
    /// On a graphics card.
    MemoryMb,
    Width,
    Depth,
    Height,
    /// How far a piece may be from all the others, in metres.
    Apart,
    /// How the file of the model and its parts are written.
    Names,
}

impl Kind {
    pub const ALL: [Self; 16] = [
        Self::Triangles,
        Self::UniqueTriangles,
        Self::Parts,
        Self::Materials,
        Self::Textures,
        Self::TextureSize,
        Self::Density,
        Self::SignTexels,
        Self::Stretch,
        Self::StretchShare,
        Self::MemoryMb,
        Self::Width,
        Self::Depth,
        Self::Height,
        Self::Apart,
        Self::Names,
    ];

    /// The name of its line.
    pub fn name(self) -> &'static str {
        match self {
            Self::Triangles => "triangles",
            Self::UniqueTriangles => "unique_triangles",
            Self::Parts => "parts",
            Self::Materials => "materials",
            Self::Textures => "textures",
            Self::TextureSize => "texture_size",
            Self::Density => "density",
            Self::SignTexels => "sign_texels",
            Self::Stretch => "stretch",
            Self::StretchShare => "stretch_share",
            Self::MemoryMb => "memory_mb",
            Self::Width => "width",
            Self::Depth => "depth",
            Self::Height => "height",
            Self::Apart => "apart",
            Self::Names => "names",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Of its numbers. Empty for what is counted, and for a name.
    pub fn unit(self) -> &'static str {
        match self {
            Self::TextureSize => "px",
            Self::Density => "px/m",
            Self::Stretch => "×",
            Self::StretchShare => "%",
            Self::MemoryMb => "MB",
            Self::Width | Self::Depth | Self::Height | Self::Apart => "m",
            _ => "",
        }
    }

    /// Whether its number is the least a model may have, not the most.
    pub fn is_least(self) -> bool {
        self == Self::SignTexels
    }

    /// Whether it is one of the two that say how far a picture may be stretched.
    pub fn is_of_stretch(self) -> bool {
        matches!(self, Self::Stretch | Self::StretchShare)
    }

    /// Whether each part is judged by it for each of its materials.
    pub fn is_of_pictures(self) -> bool {
        self == Self::Density || self.is_of_stretch()
    }

    /// What goes over it on several parts, or pieces, in one sentence. None for what is said of the
    /// whole model.
    pub fn of_several(self, count: usize) -> Option<String> {
        let what = match self {
            Self::Density => "pictures have not the pixels by metre that the project asks",
            Self::Stretch | Self::StretchShare => {
                "pictures are stretched more than the project allows"
            }
            Self::Apart => "pieces are farther from the others than the project allows",
            _ => return None,
        };
        Some(format!("{} {what}", grouped(count as u64)))
    }

    /// How it is said, which is what it [takes](Self::takes).
    pub fn form(self) -> Form {
        let takes = |said: Allowed| self.takes(Some(said)).is_ok();
        if takes(Allowed::Between(0.0, 0.0)) {
            Form::Between
        } else if takes(Allowed::Most(1.0)) {
            Form::Most
        } else {
            Form::Named
        }
    }

    /// Whether only a whole number makes sense for it.
    pub fn is_whole(self) -> bool {
        self.form() == Form::Most && self.takes(Some(Allowed::Most(1.5))).is_err()
    }

    /// What is said, when it makes sense for this limit. Else, what it is not.
    pub fn takes(self, said: Option<Allowed>) -> Result<Allowed, &'static str> {
        let is_number = |number: f64| (0.0..=LARGEST).contains(&number);
        let is_between = matches!(
            said,
            Some(Allowed::Between(from, to)) if is_number(from) && is_number(to) && from <= to
        );
        let (is_right, what) = match self {
            Self::Triangles
            | Self::UniqueTriangles
            | Self::Parts
            | Self::Materials
            | Self::Textures
            | Self::TextureSize
            | Self::SignTexels => (
                matches!(said, Some(Allowed::Most(most)) if is_number(most) && most.fract() == 0.0),
                "not a whole number from 0 up",
            ),
            Self::MemoryMb => (
                matches!(said, Some(Allowed::Most(most)) if is_number(most)),
                "not a number from 0 up",
            ),
            Self::Apart => (
                matches!(said, Some(Allowed::Most(most)) if is_number(most)),
                "not a length from 0 up",
            ),
            Self::Stretch => (
                matches!(said, Some(Allowed::Most(most)) if is_number(most) && most >= 1.0),
                "not a number from 1 up",
            ),
            Self::StretchShare => (
                matches!(said, Some(Allowed::Most(most)) if (0.0..=100.0).contains(&most)),
                "not a number from 0 to 100",
            ),
            Self::Density => (is_between, "not two numbers from 0 up, the smallest first"),
            Self::Width | Self::Depth | Self::Height => {
                (is_between, "not two lengths from 0 up, the smallest first")
            }
            Self::Names => (
                matches!(said, Some(Allowed::Named(_))),
                "not snake_case, kebab-case, PascalCase or camelCase",
            ),
        };
        said.filter(|_| is_right).ok_or(what)
    }
}

/// How a limit is said: see [`Allowed`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Most,
    Between,
    Named,
}

/// What a limit lets through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Allowed {
    /// The least, for a limit that [is one](Kind::is_least).
    Most(f64),
    /// In metres, or in pixels by metre for the density. The two are included.
    Between(f64, f64),
    Named(Style),
}

impl Allowed {
    /// As it is written in the file.
    pub(crate) fn written(&self) -> String {
        match self {
            Self::Most(most) => most.to_string(),
            Self::Between(from, to) => format!("[{from}, {to}]"),
            Self::Named(style) => format!("\"{}\"", style.name()),
        }
    }
}

/// How a name is written. A digit is a letter that is neither small nor a capital.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Snake,
    Kebab,
    Pascal,
    Camel,
}

impl Style {
    pub const ALL: [Self; 4] = [Self::Snake, Self::Kebab, Self::Pascal, Self::Camel];

    pub fn name(self) -> &'static str {
        match self {
            Self::Snake => "snake_case",
            Self::Kebab => "kebab-case",
            Self::Pascal => "PascalCase",
            Self::Camel => "camelCase",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.name() == name)
    }

    pub fn fits(self, name: &str) -> bool {
        // An accent may be stored apart from its letter.
        let name: String = name.nfc().collect();
        let is_small = |c: char| c.is_alphanumeric() && !c.is_uppercase();
        let words = |mark: char| {
            let mut words = name.split(mark);
            words.all(|word| !word.is_empty() && word.chars().all(is_small))
        };
        let is_one_word = name.chars().all(char::is_alphanumeric);
        let first = name.chars().next();
        match self {
            Self::Snake => words('_'),
            Self::Kebab => words('-'),
            Self::Pascal => is_one_word && first.is_some_and(|c| !c.is_lowercase()),
            Self::Camel => is_one_word && first.is_some_and(|c| !c.is_uppercase()),
        }
    }
}

/// A line of the table.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub kind: Kind,
    pub allowed: Allowed,
    /// The category it is for, as it is written. None for the whole project.
    pub category: Option<String>,
    /// Its number in the file, from 1.
    pub number: usize,
}

/// What a project says its models may be.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectLimits {
    /// By the key of their category: those of the project come first.
    lines: BTreeMap<(Option<String>, Kind), Line>,
}

impl ProjectLimits {
    pub(crate) fn add(&mut self, category: Option<String>, line: Line) {
        self.lines.insert((category, line.kind), line);
    }

    /// Those of the project, then those of each category.
    pub fn iter(&self) -> impl Iterator<Item = &Line> {
        self.lines.values()
    }

    /// The line of the project, or the own one of a category, however its name is written.
    pub fn get(&self, kind: Kind, category: Option<&str>) -> Option<&Line> {
        let key = match category {
            Some(name) => Some(categories::key(name)?),
            None => None,
        };
        self.lines.get(&(key, kind))
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// What they would be once some of the project, or of one of its categories, are others. Nothing is
    /// written: a line that is not in the file has the number 0.
    pub fn with(&self, category: Option<&str>, changes: &BTreeMap<Kind, Option<Allowed>>) -> Self {
        let mut limits = self.clone();
        let key = category.and_then(categories::key);
        if key.is_none() && category.is_some() {
            return limits;
        }
        for (kind, allowed) in changes {
            let place = (key.clone(), *kind);
            let before = limits.lines.remove(&place);
            if let Some(allowed) = allowed {
                let line = Line {
                    kind: *kind,
                    allowed: *allowed,
                    category: category.map(str::to_owned),
                    number: before.map_or(0, |line| line.number),
                };
                limits.lines.insert(place, line);
            }
        }
        limits
    }

    /// Whether the category of a model has to be known.
    pub fn has_categories(&self) -> bool {
        self.lines.keys().any(|(category, _)| category.is_some())
    }

    /// Those of a model, by the [key](categories::Category::key) of its category: its line wins over
    /// the one of the project.
    pub fn of(&self, category: Option<&str>) -> ModelLimits {
        let line = |kind: Kind| {
            let own = category.and_then(|key| self.lines.get(&(Some(key.to_owned()), kind)));
            own.or_else(|| self.lines.get(&(None, kind))).cloned()
        };
        ModelLimits(Kind::ALL.into_iter().filter_map(line).collect())
    }
}

/// What one model may be: a line at most for each limit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelLimits(Vec<Line>);

/// The limit a model goes over, in the words of the file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Over {
    /// Of its line, as `triangles`.
    pub name: &'static str,
    /// The category it is for, as it is written. None for the whole project.
    pub category: Option<String>,
    /// The number of the line in `kassets.toml`.
    pub line: usize,
    /// What the line says. For a piece apart that a part judges, what the part says.
    pub value: Value,
    /// What the model has, in the same unit.
    pub has: Value,
    /// For a piece apart, the part of the piece it is the nearest to: with its own, it tells it from
    /// another.
    #[serde(skip)]
    pub nearest: Option<String>,
}

/// What the limits ask of a model beside its [`Facts`]. With them, it is judged again without being
/// read again: they are numbers, and hold nothing of its shape nor of its pictures.
#[derive(Clone, Debug, Default)]
pub struct Measures {
    /// The longest side of each texture, in pixels. None for one that is not read.
    sides: Vec<Option<u32>>,
    laid: Vec<Laid>,
    memory: Memory,
    /// What holds the pieces of the model together. None when it was not measured: it is only when
    /// the project asks.
    apart: Option<Apart>,
    signs: Vec<SignSide>,
    /// The keys of the materials that lay an image: `density` leaves them out, as they have the pixels
    /// of their images.
    signed: BTreeSet<String>,
}

/// A sign on a part, by the key of its material, and the texels of its smaller side.
#[derive(Clone, Debug)]
struct SignSide {
    part: usize,
    material: String,
    texels: u32,
}

impl Measures {
    /// It opens the beginning of each picture. `memory` is what the model takes on a card.
    pub fn of(model: &Model, folder: &Folder, memory: Memory) -> Self {
        Self {
            sides: longest_sides(folder, model),
            laid: stretch::laid(model, folder),
            memory,
            apart: None,
            signs: Vec::new(),
            signed: BTreeSet::new(),
        }
    }

    /// The same, with what is known of the parts of the model before. None once it is given up.
    pub fn after(
        model: &Model,
        folder: &Folder,
        memory: Memory,
        checking: &Checking,
    ) -> Option<Self> {
        Some(Self {
            sides: longest_sides(folder, model),
            laid: stretch::laid_after(model, folder, checking)?,
            memory,
            ..Self::default()
        })
    }

    /// Of a model whose materials `signs` lay an image: `density` leaves them out, and `sign_texels`
    /// judges the pixels of their images.
    pub fn with_signs(mut self, model: &Model, signs: &Signs) -> Self {
        self.signs = sign_sides(model, signs);
        self.signed = signed(model, signs);
        self
    }

    /// Measures how far the pieces of the model are from each other too, which [`Measures::of`] does
    /// not: it takes some time on a large model, and few projects ask for it. `facts` say which object
    /// each part is of.
    pub fn measure_apart(&mut self, model: &Model, facts: &Facts) {
        Checking::from_nothing(|checking| self.measure_apart_after(model, facts, checking));
    }

    /// The same, with what is known of the parts of the model before. They are not measured once it is given up.
    pub fn measure_apart_after(&mut self, model: &Model, facts: &Facts, checking: &Checking) {
        let look = |known: &mut Kept| apart::measure(model, facts, checking, &mut known.gaps);
        self.apart = checking.parts.with(look);
    }

    /// The same for the next model of the same parts, until it is measured: `facts` are what is counted of
    /// it, and `memory` what it takes on a card.
    pub fn meanwhile(&self, facts: &Facts, memory: Memory) -> Self {
        let mut measures = Self {
            memory,
            ..self.clone()
        };
        // They are said by the ranks of the textures: with more or fewer, whose they are is not known.
        if measures.sides.len() != facts.textures.len() {
            measures.sides = Vec::new();
        }
        measures
    }

    /// Whether [`Measures::measure_apart`] was called: until then, no piece is said apart.
    pub fn is_measured_apart(&self) -> bool {
        self.apart.is_some()
    }
}

/// What a model has for each limit that is a number, in the unit of the limit, whether it is limited or
/// not. It is what the judge says of a limit that lets nothing through: never another number than his.
/// For the density, which each part has for each of its materials, it is the least and the most. For how
/// far a picture is stretched, it is the least that lets all of them through, by the other line of `own`.
/// For how far a piece is from the others, it is the least that holds the model in one, once measured.
pub fn has(own: &ModelLimits, facts: &Facts, measures: &Measures) -> BTreeMap<Kind, Value> {
    let nothing = |kind: Kind| {
        if kind.is_of_stretch() || kind == Kind::Apart {
            return None;
        }
        let allowed = match kind.form() {
            Form::Most if kind.is_least() => Allowed::Most(LARGEST),
            Form::Most => Allowed::Most(-1.0),
            Form::Between => Allowed::Between(-1.0, -1.0),
            Form::Named => return None,
        };
        Some(Line {
            kind,
            allowed,
            category: None,
            number: 0,
        })
    };
    let limits = ModelLimits(Kind::ALL.into_iter().filter_map(nothing).collect());
    let findings = limits.judge_measured(Path::new(""), facts, measures);
    let over = findings.into_iter().filter_map(|finding| finding.limit);
    let mut has = BTreeMap::new();
    let mut densities: Option<[f64; 2]> = None;
    for over in over {
        match (Kind::named(over.name), over.has.as_f64()) {
            (Some(Kind::Density), Some(density)) => {
                let [least, most] = densities.unwrap_or([density; 2]);
                densities = Some([least.min(density), most.max(density)]);
            }
            (Some(Kind::SignTexels), Some(texels)) => {
                let fewest = has.get(&Kind::SignTexels).and_then(Value::as_f64);
                if fewest.is_none_or(|fewest| texels < fewest) {
                    has.insert(Kind::SignTexels, over.has);
                }
            }
            (Some(kind), _) => {
                has.insert(kind, over.has);
            }
            (None, _) => {}
        }
    }
    has.extend(densities.map(|both| (Kind::Density, both.into())));
    let [most, share] = own.stretch();
    let laid = || measures.laid.iter();
    let times = laid().filter_map(|laid| laid.times(share / 100.0));
    let shares = laid().filter_map(|laid| laid.share(most));
    let times = times.reduce(f64::max).map(|times| (Kind::Stretch, times));
    let share = shares.reduce(f64::max);
    let share = share.map(|share| (Kind::StretchShare, share * 100.0));
    has.extend(
        times
            .into_iter()
            .chain(share)
            .map(|(kind, it)| (kind, it.into())),
    );
    let apart = measures.apart.as_ref().and_then(Apart::farthest);
    has.extend(apart.map(|farthest| (Kind::Apart, farthest.into())));
    has
}

impl ModelLimits {
    /// Whether the project says how far a picture may be stretched.
    fn judges_stretch(&self) -> bool {
        self.0.iter().any(|line| line.kind.is_of_stretch())
    }

    /// How many times a picture may be stretched, and on more than which percent of a surface it is
    /// judged: what the project does not say is as in the checks.
    fn stretch(&self) -> [f64; 2] {
        let said = |of: Kind, or: f64| {
            let line = self.0.iter().find(|line| line.kind == of);
            match line.map(|line| line.allowed) {
                Some(Allowed::Most(most)) => most,
                _ => or,
            }
        };
        [
            said(Kind::Stretch, STRETCHED),
            said(Kind::StretchShare, SHARE * 100.0),
        ]
    }

    /// Whether these limits judge what a finding of the checks is about: a fault is said once, by the
    /// project when it has its own idea of it.
    pub fn replaces(&self, finding: &Finding) -> bool {
        finding.kind == FindingKind::Stretched && self.judges_stretch()
    }

    /// What a model goes over: a finding for each limit, two for the names, that of the file and those
    /// of the parts, and one for each material of each part for its pictures. `file` gives its name,
    /// `memory` what it takes on a card, which is asked only when it is limited, and `signs` the
    /// materials that lay an image: the pixels by metre of those are not judged.
    pub fn judge(
        &self,
        file: &Path,
        facts: &Facts,
        model: &Model,
        folder: &Folder,
        signs: &Signs,
        memory: impl Fn() -> Memory,
    ) -> Vec<Finding> {
        let is_limited = |kind: Kind| self.0.iter().any(|line| line.kind == kind);
        let mut measures = Measures::default();
        if is_limited(Kind::TextureSize) {
            measures.sides = longest_sides(folder, model);
        }
        if is_limited(Kind::Density) || self.judges_stretch() {
            measures.laid = stretch::laid(model, folder);
            measures.signed = signed(model, signs);
        }
        if is_limited(Kind::SignTexels) {
            measures.signs = sign_sides(model, signs);
        }
        if is_limited(Kind::MemoryMb) {
            measures.memory = memory();
        }
        if is_limited(Kind::Apart) {
            measures.measure_apart(model, facts);
        }
        self.judge_measured(file, facts, &measures)
    }

    /// The same for a model whose script asks for [one picture](crate::layout): it is judged in place
    /// of the pictures of its materials, by `texture_size` and `density`. When its islands are not laid,
    /// it is said, and its size is not judged. A sign has the texels it is painted with.
    pub fn judge_with_picture(
        &self,
        file: &Path,
        facts: &Facts,
        model: &Model,
        folder: &Folder,
        picture: &Picture,
        memory: impl Fn() -> Memory,
    ) -> Vec<Finding> {
        let is_limited = |kind: Kind| self.0.iter().any(|line| line.kind == kind);
        let mut measures = Measures::default();
        if is_limited(Kind::Density) || self.judges_stretch() {
            measures.laid = stretch::laid_in(model, folder, picture);
        }
        if is_limited(Kind::SignTexels) {
            measures.signs = signs_in(model, picture);
        }
        if is_limited(Kind::MemoryMb) {
            measures.memory = memory();
        }
        if is_limited(Kind::Apart) {
            measures.measure_apart(model, facts);
        }
        let mut findings = self.judge_measured(file, facts, &measures);
        match &picture.layout {
            Ok(layout) => {
                let side = layout.width.max(layout.height);
                let lines = self.0.iter().filter(|line| line.kind == Kind::TextureSize);
                for line in lines {
                    if let Allowed::Most(most) = line.allowed
                        && f64::from(side) > most
                    {
                        let what = format!(
                            "the picture is {} pixels on its longest side, {}{}",
                            grouped(side.into()),
                            line.words(),
                            line.whose()
                        );
                        findings.push(line.finding(what, side.into()));
                    }
                }
            }
            Err(why) => {
                let what = format!("the picture is not laid: {why}");
                findings.push(Finding::new(FindingKind::NotRead, "", what));
            }
        }
        findings
    }

    /// The same for a model that was measured.
    pub fn judge_measured(&self, file: &Path, facts: &Facts, measures: &Measures) -> Vec<Finding> {
        let mut findings = Vec::new();
        // The two lines of it make one limit, said by the first of them, or by the one that is of the
        // category alone: it is what makes the difference with the rest of the project.
        let of_stretch = || self.0.iter().filter(|line| line.kind.is_of_stretch());
        let of_category = of_stretch().find(|line| line.category.is_some());
        let of_stretch = of_category.or_else(|| of_stretch().next());
        for line in &self.0 {
            match line.allowed {
                Allowed::Named(style) => findings.extend(line.names(style, file, facts)),
                Allowed::Between(from, to) if line.kind == Kind::Density => {
                    let laid = measures.laid.iter();
                    let laid = laid.filter(|laid| !measures.signed.contains(&*laid.material));
                    findings.extend(line.densities([from, to], facts, laid));
                }
                Allowed::Between(from, to) => findings.extend(line.side(from, to, facts)),
                Allowed::Most(_) if line.kind.is_of_stretch() => {
                    if of_stretch == Some(line) {
                        findings.extend(line.stretches(self.stretch(), facts, &measures.laid));
                    }
                }
                Allowed::Most(least) if line.kind == Kind::SignTexels => {
                    findings.extend(line.signs(least, facts, &measures.signs));
                }
                Allowed::Most(most) if line.kind == Kind::Apart => {
                    if let Some(apart) = &measures.apart {
                        findings.extend(line.apart(most, facts, apart));
                    }
                }
                Allowed::Most(most) => findings.extend(match line.kind {
                    Kind::TextureSize => line.pictures(most, facts, &measures.sides),
                    Kind::MemoryMb => line.memory(most, measures.memory),
                    _ => line.count(most, facts),
                }),
            }
        }
        findings
    }
}

impl Line {
    /// What the line says, as data.
    pub fn value(&self) -> Value {
        match self.allowed {
            Allowed::Most(most) if self.kind.is_whole() => (most as u64).into(),
            Allowed::Most(most) => most.into(),
            Allowed::Between(from, to) => [from, to].into(),
            Allowed::Named(style) => style.name().into(),
        }
    }

    /// The same for a sentence: `8,000 at most`.
    pub fn words(&self) -> String {
        match self.allowed {
            Allowed::Most(most) => match self.kind {
                Kind::MemoryMb if most.fract() == 0.0 => {
                    format!("{} MB at most", grouped(most as u64))
                }
                Kind::MemoryMb => format!("{most} MB at most"),
                Kind::TextureSize => format!("{} pixels at most", grouped(most as u64)),
                Kind::Stretch => format!("{most} times at most"),
                Kind::StretchShare => format!("{most}% of a surface at most"),
                Kind::Apart => format!("{} mm at most", millimetres(most)),
                Kind::SignTexels => format!("{} at least", grouped(most as u64)),
                _ => format!("{} at most", grouped(most as u64)),
            },
            Allowed::Between(from, to) => match self.kind {
                Kind::Density => format!("{from} to {to} pixels by metre"),
                _ => format!("{from} to {to} m"),
            },
            Allowed::Named(style) => style.name().to_owned(),
        }
    }

    /// ` for Seats`, or nothing for the whole project.
    pub fn whose(&self) -> String {
        let category = self.category.as_ref();
        category.map_or(String::new(), |category| format!(" for {category}"))
    }

    fn finding(&self, what: String, has: Value) -> Finding {
        let place = format!("{FILE}:{}", self.number);
        let over = Over {
            name: self.kind.name(),
            category: self.category.clone(),
            line: self.number,
            value: self.value(),
            has,
            nearest: None,
        };
        Finding {
            limit: Some(Box::new(over)),
            ..Finding::new(FindingKind::OverLimit, place, what)
        }
    }

    fn count(&self, most: f64, facts: &Facts) -> Option<Finding> {
        let (has, one) = match self.kind {
            Kind::UniqueTriangles => (facts.unique_triangles, "unique triangle"),
            Kind::Parts => (facts.parts.len(), "part"),
            Kind::Materials => (facts.materials.len(), "material"),
            Kind::Textures => (facts.textures.len(), "texture"),
            _ => (facts.triangles, "triangle"),
        };
        if has as f64 <= most {
            return None;
        }
        let many = if has == 1 { "" } else { "s" };
        let count = grouped(has as u64);
        let what = format!("{count} {one}{many}, {}{}", self.words(), self.whose());
        Some(self.finding(what, has.into()))
    }

    fn densities<'a>(
        &self,
        [from, to]: [f64; 2],
        facts: &Facts,
        laid: impl Iterator<Item = &'a Laid>,
    ) -> Vec<Finding> {
        let mut listed = Listed::new();
        for laid in laid {
            let Some((has, share)) = laid.outside([from, to]) else {
                continue;
            };
            let part = &facts.parts[laid.part].path;
            let what = format!(
                "the part {} has {} pixels by metre of the picture of {} on {}% of its surface, {}{}",
                quoted(part),
                beside(has, if has < from { from } else { to }, 1),
                quoted(&laid.material),
                percent(share),
                self.words(),
                self.whose()
            );
            let finding = self.finding(what, has.into());
            if listed.add(finding, part, &laid.material).is_break() {
                break;
            }
        }
        listed.findings
    }

    /// The line says one of the two numbers, and both are in the sentence.
    fn stretches(
        &self,
        [most, most_share]: [f64; 2],
        facts: &Facts,
        laid: &[Laid],
    ) -> Vec<Finding> {
        let mut listed = Listed::new();
        for laid in laid {
            let Some((times, share)) = laid.stretched(most, most_share / 100.0) else {
                continue;
            };
            let part = &facts.parts[laid.part].path;
            let what = format!(
                "the part {} has the picture of {} stretched {} times on {}% of its surface, {most} \
                 times on {most_share}% at most{}",
                quoted(part),
                quoted(&laid.material),
                beside(times, most, 1),
                beside(share * 100.0, most_share, 1),
                self.whose()
            );
            let has = match self.kind {
                Kind::Stretch => times,
                _ => share * 100.0,
            };
            let finding = self.finding(what, has.into());
            if listed.add(finding, part, &laid.material).is_break() {
                break;
            }
        }
        listed.findings
    }

    /// Each sign that has fewer texels than the line asks, on each part it is on.
    fn signs(&self, least: f64, facts: &Facts, signs: &[SignSide]) -> Vec<Finding> {
        let mut listed = Listed::new();
        for sign in signs.iter().filter(|sign| f64::from(sign.texels) < least) {
            let part = &facts.parts[sign.part].path;
            let what = format!(
                "the sign {} on the part {} has {} texels on its smaller side, {}{}",
                quoted(&sign.material),
                quoted(part),
                grouped(sign.texels.into()),
                self.words(),
                self.whose()
            );
            let finding = self.finding(what, sign.texels.into());
            if listed.add(finding, part, &sign.material).is_break() {
                break;
            }
        }
        listed.findings
    }

    /// The largest picture is named, and the others are counted.
    fn pictures(&self, most: f64, facts: &Facts, sides: &[Option<u32>]) -> Option<Finding> {
        let sides = sides.iter().enumerate();
        let sides = sides.filter_map(|(at, side)| Some(((*side)?, at)));
        let over: Vec<(u32, usize)> = sides.filter(|(side, _)| f64::from(*side) > most).collect();
        let largest = over.iter().max_by_key(|(side, at)| (*side, Reverse(*at)));
        let (side, at) = *largest?;
        let texture = &facts.textures[at];
        let name = match texture.path.as_ref().unwrap_or(&texture.name).as_str() {
            "" => "a texture".to_owned(),
            name => format!("the texture {}", quoted(name)),
        };
        let what = format!(
            "{name} is {} pixels on its longest side, {}{}",
            grouped(side.into()),
            self.words(),
            self.whose()
        );
        Some(Finding {
            count: over.len(),
            ..self.finding(what, side.into())
        })
    }

    /// Each group of pieces that holds apart from its object is said by the part of its largest piece.
    /// The same of each occurrence of one source is said once, by the first, with how many there are. Two
    /// that would have the same words, as two pieces of one part may, say where they are too. A
    /// part that says how far its pieces may be is judged by that length, in the place of this line.
    fn apart(&self, most: f64, facts: &Facts, apart: &Apart) -> Vec<Finding> {
        if let Some(why) = apart.unseen() {
            let what = format!("whether a piece touches nothing is not looked at: {why}");
            return vec![Finding::new(FindingKind::NotRead, "", what)];
        }
        let path = |part: usize| facts.parts.get(part).map_or("", |part| part.path.as_str());
        // A path inside its occurrence, which is the same in each of them.
        let inside = |part: usize, object: usize| {
            let (part, object) = (path(part), path(object));
            part.strip_prefix(object).unwrap_or(part)
        };
        // Whether a part is the other, or is inside it.
        let holds = |holder: usize, part: usize| {
            let (holder, part) = (path(holder), path(part));
            part.strip_prefix(holder)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        let mut said: Vec<(Floating, usize)> = Vec::new();
        let mut known: HashMap<(usize, &str, &str, usize), usize> = HashMap::new();
        let mut seen: HashMap<(usize, &str, &str), usize> = HashMap::new();
        for floating in apart.floating(most) {
            let source = floating.object.and_then(|object| {
                let source = facts.parts.get(object)?.source?;
                Some((source, object))
            });
            let Some((source, object)) = source else {
                said.push((floating, 1));
                continue;
            };
            let (part, nearest) = (
                inside(floating.part, object),
                inside(floating.nearest, object),
            );
            // Two of one occurrence are two, as in a model that places nothing.
            let rank = seen.entry((object, part, nearest)).or_default();
            *rank += 1;
            let key = (source, part, nearest, *rank);
            match known.get(&key) {
                Some(&at) => said[at].1 += 1,
                None => {
                    known.insert(key, said.len());
                    said.push((floating, 1));
                }
            }
        }
        // What is said of each, before and after where it is.
        let words = |floating: &Floating| {
            let from = match floating.nearest == floating.part {
                true => "the rest of it".to_owned(),
                false => format!("the part {}", quoted(path(floating.nearest))),
            };
            // What a part says is its own, and the line of the project is not there to say it.
            let limit = match floating.by {
                None => format!("{}{}", self.words(), self.whose()),
                Some(by) => {
                    let allows = millimetres(floating.allowed);
                    match holds(by, floating.part) {
                        true => format!("more than the {allows} mm that its part allows"),
                        false => {
                            let by = quoted(path(by));
                            format!("more than the {allows} mm that the part {by} allows")
                        }
                    }
                }
            };
            let far = beside(floating.far * 1e3, floating.allowed * 1e3, 1);
            [
                format!("a piece of the part {}", quoted(path(floating.part))),
                format!("is {far} mm away from {from}, {limit}"),
            ]
        };
        let lines = said.iter().take(MOST_APART);
        let lines: Vec<[String; 2]> = lines.map(|(floating, _)| words(floating)).collect();
        let mut alike: HashMap<&[String; 2], usize> = HashMap::new();
        for line in &lines {
            *alike.entry(line).or_default() += 1;
        }
        let count = said.len();
        let mut findings = Vec::new();
        for ((floating, times), line) in said.into_iter().zip(&lines) {
            let part = path(floating.part);
            let [piece, away] = line;
            let what = if alike[line] > 1 {
                // Nothing else tells them apart. To the millimetre. Adding 0 makes -0 a 0.
                let middle = floating.middle.as_dvec3().to_array();
                let [x, y, z] = middle.map(|v| (v * 1e3).round() / 1e3 + 0.0);
                format!("{piece}, around ({x}, {y}, {z}), {away}")
            } else {
                format!("{piece} {away}")
            };
            let mut finding = self.finding(what, floating.far.into());
            if let Some(over) = &mut finding.limit {
                over.nearest = Some(path(floating.nearest).to_owned());
                if floating.by.is_some() {
                    over.value = floating.allowed.into();
                }
            }
            finding.count = times;
            findings.push(finding.about(Some(part.to_owned()), None));
        }
        if count > MOST_APART {
            let what = "the other pieces that touch nothing are not listed";
            findings.push(Finding::new(FindingKind::NotRead, "", what));
        }
        findings
    }

    fn memory(&self, most: f64, memory: Memory) -> Option<Finding> {
        let has = (memory.shapes + memory.textures) as f64 / 1e6;
        if has <= most {
            return None;
        }
        let said = beside(has, most, 1);
        let what = format!("{said} MB on the card, {}{}", self.words(), self.whose());
        Some(self.finding(what, has.into()))
    }

    /// A model that shows nothing has no size to judge.
    fn side(&self, from: f64, to: f64, facts: &Facts) -> Option<Finding> {
        let size = facts.size_m?;
        let (has, way) = match self.kind {
            Kind::Width => (size.width, "wide"),
            Kind::Depth => (size.depth, "deep"),
            _ => (size.height, "high"),
        };
        if (from..=to).contains(&has) {
            return None;
        }
        let said = beside(has, if has < from { from } else { to }, 3);
        let what = format!("{said} m {way}, {}{}", self.words(), self.whose());
        Some(self.finding(what, has.into()))
    }

    /// The first part is named, and the others are counted. One without a name has none to judge.
    fn names(&self, style: Style, file: &Path, facts: &Facts) -> Vec<Finding> {
        let said = |of: &str, name: &str| {
            let (name, style) = (quoted(name), style.name());
            let whose = match self.category {
                Some(_) => format!(", the style{}", self.whose()),
                None => String::new(),
            };
            format!("the name of the {of}, {name}, is not in {style}{whose}")
        };
        let mut findings = Vec::new();
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        if !style.fits(&name) {
            findings.push(self.finding(said("file", &name), Value::from(&*name)));
        }
        let is_wrong = |name: &str| !name.is_empty() && !style.fits(name);
        let mut parts = facts.parts.iter().filter(|part| is_wrong(&part.name));
        if let Some(first) = parts.next() {
            let name = first.name.as_str();
            let finding = self.finding(said("part", name), name.into());
            findings.push(Finding {
                count: 1 + parts.count(),
                object: Some(first.path.clone()),
                ..finding
            });
        }
        findings
    }
}

/// Each sign once on each part that shows it, with the pixels of the smaller side of its image.
fn sign_sides(model: &Model, signs: &Signs) -> Vec<SignSide> {
    let mut seen = BTreeSet::new();
    let mut sides = Vec::new();
    for (at, part) in model.parts.iter().enumerate() {
        let Some(mesh) = part.mesh else { continue };
        for surface in &model.meshes[mesh].surfaces {
            let Some(material) = surface.material else {
                continue;
            };
            let Some(signed) = signs.get(&material) else {
                continue;
            };
            if seen.insert((at, material)) {
                sides.push(SignSide {
                    part: at,
                    material: model.materials[material].key(),
                    texels: signed.pixels[0].min(signed.pixels[1]),
                });
            }
        }
    }
    sides
}

/// The keys of the materials that lay an image.
fn signed(model: &Model, signs: &Signs) -> BTreeSet<String> {
    let materials = signs.keys().filter_map(|&at| model.materials.get(at));
    materials.map(|material| material.key()).collect()
}

/// The same in the one picture that lays them: the texels they are painted with, which are fewer than
/// their pixels when the picture was halved.
fn signs_in(model: &Model, picture: &Picture) -> Vec<SignSide> {
    let mut sides = BTreeMap::new();
    for island in &picture.islands[picture.shown.clone()] {
        let Texels::ByPixel(by_pixel) = island.texels else {
            continue;
        };
        let pixels = island.high.x.min(island.high.y);
        let texels = (f64::from(pixels) * by_pixel).ceil() as u32;
        let parts = model.parts.iter().enumerate();
        for (at, _) in parts.filter(|(_, part)| part.mesh == Some(island.mesh)) {
            sides.insert((at, island.material.clone()), texels);
        }
    }
    let sides = sides.into_iter();
    sides
        .map(|((part, material), texels)| SignSide {
            part,
            material,
            texels,
        })
        .collect()
}

fn longest_sides(folder: &Folder, model: &Model) -> Vec<Option<u32>> {
    let textures = model.textures.iter();
    textures
        .map(|texture| {
            let (width, height) = size_in_pixels(folder, texture)?;
            Some(width.max(height))
        })
        .collect()
}

/// The width and the height. None for a picture that is not read, which has a finding of its own.
pub(crate) fn size_in_pixels(folder: &Folder, texture: &Texture) -> Option<(u32, u32)> {
    let header = header_of(folder, texture)?;
    Some((header.width, header.height))
}

/// What the beginning of a picture says. None for one that is not read.
pub(crate) fn header_of(folder: &Folder, texture: &Texture) -> Option<Header> {
    let is_tga = |name: &Path| has_extension(name, "tga");
    let header = match &texture.source {
        TextureSource::Missing(_) => return None,
        TextureSource::Embedded(bytes) => pictures::header(bytes, is_tga(Path::new(&texture.name))),
        TextureSource::File(path) => {
            let file = File::open(folder.locate(path).ok()?).ok()?;
            pictures::header_in(BufReader::new(file), is_tga(path))
        }
    };
    header.ok()
}

/// A length in metres, in millimetres to the micrometre.
fn millimetres(metres: f64) -> String {
    ((metres * 1e6).round() / 1e3).to_string()
}

/// A number with so many digits after the point, or as many more as it takes to tell on which side of
/// its limit it is.
fn beside(has: f64, limit: f64, digits: usize) -> String {
    let tells = |said: &String| {
        let said = said.parse::<f64>().unwrap_or(limit);
        if has > limit {
            said > limit
        } else {
            said < limit
        }
    };
    let mut said = (digits..=6).map(|digits| format!("{has:.digits$}"));
    match said.find(tells) {
        Some(said) => said.trim_end_matches('0').trim_end_matches('.').to_owned(),
        None => has.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{PartFacts, Size, TextureFacts};
    use crate::made_of::PartKind;

    /// Two parts that show one mesh of 6 triangles, and a picture of 16 pixels.
    fn stool() -> (Facts, Measures) {
        let part = |name: &str| PartFacts {
            path: name.to_owned(),
            id: name.to_owned(),
            kind: PartKind::Part,
            role: None,
            matter: None,
            pieces: None,
            name: name.to_owned(),
            label: None,
            parent: None,
            triangles: 6,
            same_corners: Some(0),
            materials: Vec::new(),
            source: None,
            own_box: None,
            position: [0.0; 3],
            rotation: None,
            scale: None,
            volume: None,
            volume_triangles: None,
            volume_corners: None,
            is_partly_bare: false,
            apart: None,
        };
        let picture = TextureFacts {
            index: 0,
            name: "oak".to_owned(),
            source: "embedded",
            path: None,
            named: None,
            found: None,
        };
        let facts = Facts {
            size_m: Some(Size {
                width: 0.4,
                depth: 0.4,
                height: 0.9,
            }),
            triangles: 12,
            unique_triangles: 6,
            meshes: 1,
            parts: vec![part("seat"), part("Leg")],
            textures: vec![picture],
            ..Facts::default()
        };
        let memory = Memory {
            shapes: 1_000_000,
            textures: 500_000,
        };
        let measures = Measures {
            sides: vec![Some(16)],
            laid: Vec::new(),
            memory,
            apart: None,
            signs: Vec::new(),
            signed: BTreeSet::new(),
        };
        (facts, measures)
    }

    #[test]
    fn what_a_model_has_is_what_the_judge_says() {
        let (facts, measures) = stool();
        let has = has(&ModelLimits::default(), &facts, &measures);
        for kind in Kind::ALL {
            // A name is in a style or not: there is no number to say. No part has a picture nor a sign,
            // and how far the pieces are from each other was not measured.
            let is_measured = !matches!(kind, Kind::Apart | Kind::SignTexels);
            let is_said = kind.form() != Form::Named && !kind.is_of_pictures() && is_measured;
            assert_eq!(has.contains_key(&kind), is_said);
        }
        assert_eq!(has[&Kind::Triangles], 12);
        assert_eq!(has[&Kind::UniqueTriangles], 6);
        assert_eq!(has[&Kind::Materials], 0);
        assert_eq!(has[&Kind::TextureSize], 16);
        assert_eq!(has[&Kind::MemoryMb], 1.5);
        assert_eq!(has[&Kind::Height], 0.9);
    }

    #[test]
    fn a_limit_that_is_tried_judges_and_changes_no_other() {
        let (facts, measures) = stool();
        let over = |limits: &ProjectLimits, category| {
            let of = limits.of(category);
            let findings = of.judge_measured(Path::new("stool.glb"), &facts, &measures);
            findings.into_iter().map(|it| it.what).collect::<Vec<_>>()
        };
        let most = |most| BTreeMap::from([(Kind::Triangles, Some(Allowed::Most(most)))]);
        let none = ProjectLimits::default();
        let project = none.with(None, &most(8.0));
        assert!(none.is_empty() && !project.is_empty());
        assert_eq!(over(&project, None), ["12 triangles, 8 at most"]);
        // However the name of the category is written.
        let both = project.with(Some("SEATS"), &most(20.0));
        assert!(over(&both, Some("seats")).is_empty());
        assert_eq!(over(&both, Some("lamps")).len(), 1);
        let back = both.with(Some("Seats"), &BTreeMap::from([(Kind::Triangles, None)]));
        assert_eq!(back, project);
        // Without a name, it is nobody's.
        assert_eq!(project.with(Some(" "), &most(1.0)), project);
    }

    #[test]
    fn a_limit_is_said_in_one_form() {
        assert_eq!(Kind::Parts.form(), Form::Most);
        assert_eq!(Kind::Width.form(), Form::Between);
        assert_eq!(Kind::Names.form(), Form::Named);
        assert!(Kind::Parts.is_whole());
        assert!(!Kind::MemoryMb.is_whole() && !Kind::Width.is_whole());
        assert_eq!(Kind::Stretch.form(), Form::Most);
        assert_eq!(Kind::StretchShare.form(), Form::Most);
        assert!(!Kind::Stretch.is_whole() && !Kind::StretchShare.is_whole());
    }

    #[test]
    fn a_name_is_in_a_style_or_not() {
        for (name, styles) in [
            ("chair", &[Style::Snake, Style::Kebab, Style::Camel][..]),
            ("chair_2", &[Style::Snake]),
            ("office-chair-2", &[Style::Kebab]),
            ("OfficeChair2", &[Style::Pascal]),
            ("officeChair", &[Style::Camel]),
            // The accent is a letter, however it is stored.
            ("si\u{e8}ge_haut", &[Style::Snake]),
            ("sie\u{300}ge_haut", &[Style::Snake]),
            // Neither small nor a capital.
            ("2", &Style::ALL),
            ("Office_chair", &[]),
            ("office chair", &[]),
            ("chair.001", &[]),
            ("_chair", &[]),
            ("chair__2", &[]),
            ("-", &[]),
            ("", &[]),
        ] {
            let fits = Style::ALL.into_iter().filter(|style| style.fits(name));
            assert_eq!(fits.collect::<Vec<_>>(), styles, "{name}");
        }
    }

    #[test]
    fn a_number_shows_that_it_is_over_its_limit() {
        for (has, limit, digits, expected) in [
            (82.349, 64.0, 1, "82.3"),
            (64.000_4, 64.0, 1, "64.0004"),
            (1.8, 1.4, 3, "1.8"),
            (0.399_999, 0.4, 3, "0.399999"),
            (100.0, 99.999_999_9, 1, "100"),
            (100.0, 10.0, 1, "100"),
        ] {
            assert_eq!(beside(has, limit, digits), expected);
        }
    }

    #[test]
    fn a_limit_is_said_as_a_person_reads_it() {
        let line = |kind, allowed, category: Option<&str>| {
            let category = category.map(str::to_owned);
            let line = Line {
                kind,
                allowed,
                category,
                number: 1,
            };
            line.words() + &line.whose()
        };
        let most = Allowed::Most;
        let seats = Some("Seats");
        assert_eq!(
            line(Kind::Triangles, most(8000.0), seats),
            "8,000 at most for Seats"
        );
        assert_eq!(
            line(Kind::TextureSize, most(2048.0), None),
            "2,048 pixels at most"
        );
        assert_eq!(line(Kind::MemoryMb, most(0.5), None), "0.5 MB at most");
        assert_eq!(line(Kind::SignTexels, most(32.0), None), "32 at least");
        assert_eq!(
            line(Kind::Stretch, most(2.5), seats),
            "2.5 times at most for Seats"
        );
        assert_eq!(
            line(Kind::StretchShare, most(10.0), None),
            "10% of a surface at most"
        );
        assert_eq!(
            line(Kind::Height, Allowed::Between(0.4, 1.4), None),
            "0.4 to 1.4 m"
        );
        assert_eq!(
            line(Kind::Density, Allowed::Between(400.0, 1200.0), seats),
            "400 to 1200 pixels by metre for Seats"
        );
    }
}
