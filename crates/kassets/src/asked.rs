//! A model as a command asks for it: a file, or what a script makes with some settings, and the
//! changes of a variant or of a trial. What is to be drawn or exported is opened here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};
use kassets_core::changes::text::read_zone;
use kassets_core::changes::{Changes, Choices, Given, Known, Places, Trial, TriedVariant};
use kassets_core::layout;
use kassets_core::made_of::{MadeOf, ModelKind};
use kassets_core::motions::Motion;
use kassets_core::scripts::is_script;
use kassets_core::sizes::Correction;
use kassets_core::solids::Detail;
use kassets_core::variants::Variant;
use kassets_core::{Folder, Limits, Reading};
use kassets_script::{Again, Chosen, Instead, Lines, PutByHand, Sleeping, Untried, choose};

use crate::inspect::{not_misnamed, open, read};
use crate::named;
use crate::output::{self, Failure};
use crate::script::Script;
use crate::variants;

/// What only a script takes.
#[derive(Args, Clone, Default)]
pub struct Making {
    /// With a script, the value of one of its settings, as `ka inspect` lists them. With any model, a
    /// zone: `zone.Seat={ object = "chair", steps = [{ region = [0, 0.45, 0.1] }], tint = "#3f6a8c" }`.
    /// With a script that places others, a setting of one of them, by the path of its part:
    /// `yard/lamp_2:high=4`. It may be given several times
    #[arg(long = "set", value_name = "NAME=VALUE", value_parser = setting)]
    settings: Vec<(String, String)>,
    /// With a script that places others, one of them with another variant of its model, by the path of its
    /// part, then the name of the variant or its file: `yard/lamp_2=worn-2k4p`. With nothing after the
    /// `=`, it has none. It may be given several times
    #[arg(long = "set-variant", value_name = "PART=NAME OR FILE", value_parser = piece_variant)]
    piece_variants: Vec<(String, String)>,
    /// With a script, how round what is round is made [default: fine]
    #[arg(long)]
    detail: Option<DetailName>,
    /// The settings that a record gives. Those that were typed come over them.
    #[arg(skip)]
    given: Choices,
    /// It is about the other model of a picture, whose options have names of their own.
    #[arg(skip)]
    is_other: bool,
    /// It is for a build for an engine, whose models are those that their keys say.
    #[arg(skip)]
    on_grid: bool,
    /// The variant that such a model is made with, as when a script places it.
    #[arg(skip)]
    placed_with: Option<String>,
    /// The shapes of what is broken are kept: for such a build, in a project that turns `destruction` on, or
    /// to draw the pieces.
    #[arg(skip)]
    breaks: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum DetailName {
    Fine,
    Light,
}

/// What the name of a zone starts with. No setting has a point in its name.
const ZONE: &str = "zone.";

/// What someone types for a setting of an occurrence: its key, then the name. No setting has a `:` in
/// its name.
fn of_occurrence(name: &str) -> Option<(&str, &str)> {
    let name = (!name.starts_with(ZONE)).then_some(name)?;
    name.rsplit_once(':')
}

pub fn setting(text: &str) -> Result<(String, String), String> {
    match text.split_once('=') {
        None | Some(("", _)) => Err("a setting is NAME=VALUE".to_owned()),
        Some((_, "")) => Err("it has no value".to_owned()),
        Some((name, value)) => Ok((name.to_owned(), value.to_owned())),
    }
}

/// The variant of an occurrence: its key, then the name or the file, or nothing for none.
pub fn piece_variant(text: &str) -> Result<(String, String), String> {
    match text.split_once('=') {
        None | Some(("", _)) => Err("the variant of a part is PART=NAME OR FILE".to_owned()),
        Some((key, given)) => Ok((key.to_owned(), given.to_owned())),
    }
}

impl Making {
    /// The settings and the zones that were typed, alone.
    pub fn of_settings(settings: Vec<(String, String)>) -> Self {
        Self {
            settings,
            ..Self::default()
        }
    }

    /// What a record says: nobody typed it.
    pub fn of(given: Choices, detail: Detail) -> Self {
        Self {
            settings: Vec::new(),
            piece_variants: Vec::new(),
            detail: Some(match detail {
                Detail::Fine => DetailName::Fine,
                Detail::Light => DetailName::Light,
            }),
            given,
            is_other: false,
            on_grid: false,
            placed_with: None,
            breaks: false,
        }
    }

    /// A model as its script writes it, or with one of its variants, for a build for an engine. `breaks` is
    /// whether the project turns `destruction` on.
    pub fn of_build(variant: Option<&str>, breaks: bool) -> Self {
        Self {
            on_grid: true,
            breaks,
            placed_with: variant.map(str::to_owned),
            ..Self::default()
        }
    }

    /// The same, for what breaks the parts of the script.
    pub fn breaking(&self) -> Self {
        Self {
            breaks: true,
            ..self.clone()
        }
    }

    /// What is asked of another model in the same picture: these settings, these variants of single pieces
    /// and none of its own, and as round as this one.
    pub fn of_other(
        &self,
        model: &Path,
        settings: &[(String, String)],
        piece_variants: &[(String, String)],
    ) -> Self {
        Self {
            settings: settings.to_vec(),
            piece_variants: piece_variants.to_vec(),
            detail: self.detail.filter(|_| is_script(model)),
            given: Choices::default(),
            is_other: true,
            on_grid: false,
            placed_with: None,
            breaks: false,
        }
    }

    /// The settings that were given and typed, as the script understood them.
    pub fn given(&self, all: &[Chosen]) -> Choices {
        let names: Vec<&str> = all.iter().map(|it| it.setting.name.as_str()).collect();
        let mut given = self.given.clone();
        for chosen in all {
            let name = chosen.setting.name.as_str();
            if self.settings.iter().any(|(typed, _)| typed == name) {
                given.put(name, Some(chosen.value.clone()), &names);
            }
        }
        given
    }

    /// The option that gives the settings.
    fn set(&self) -> &'static str {
        if self.is_other {
            "--other-set"
        } else {
            "--set"
        }
    }

    /// The option that gives the variant of the model itself.
    fn of_model(&self) -> &'static str {
        if self.is_other {
            "--other-variant"
        } else {
            "--variant"
        }
    }

    /// The option that gives the variant of a piece.
    fn set_variant(&self) -> &'static str {
        if self.is_other {
            "--other-set-variant"
        } else {
            "--set-variant"
        }
    }

    /// Apart from the script, which says what its settings take.
    fn check(&self, model: &Path) -> Result<(), Failure> {
        let is_given = |given: bool, option: &str| {
            if given && !is_script(model) {
                let what =
                    format!("{option} goes with a script: the shape of a file does not change");
                return Err(Failure::usage_of(model, what));
            }
            Ok(())
        };
        let set = self.set();
        let is_zone = |(name, _): &(String, String)| name.starts_with(ZONE);
        is_given(!self.settings.iter().all(is_zone), set)?;
        is_given(!self.piece_variants.is_empty(), self.set_variant())?;
        is_given(self.detail.is_some(), "--detail")?;
        for (at, (key, _)) in self.piece_variants.iter().enumerate() {
            if self.piece_variants[..at]
                .iter()
                .any(|(before, _)| before == key)
            {
                let what = format!("{} gives {key:?} twice", self.set_variant());
                return Err(Failure::usage(what));
            }
        }
        for (at, (name, _)) in self.settings.iter().enumerate() {
            if name == "detail" {
                let what = "the detail is no setting: --detail fine or --detail light gives it";
                return Err(Failure::usage(what));
            }
            if self.settings[..at].iter().any(|(before, _)| before == name) {
                return Err(Failure::usage(format!("{set} gives {name:?} twice")));
            }
            // What is typed is cut at its first `=`.
            if name.contains('/') && !name.starts_with(ZONE) && of_occurrence(name).is_none() {
                let what = format!(
                    "{name:?} is no setting: one of a part is given as yard/lamp_2:high=4, and a part \
                     whose path has a \"=\" cannot be named here"
                );
                return Err(Failure::usage(what));
            }
        }
        Ok(())
    }

    fn named(&self) -> BTreeMap<String, Given> {
        let given = self.given.iter();
        given
            .map(|(name, value)| (name.to_owned(), value.clone()))
            .collect()
    }

    fn typed(&self) -> BTreeMap<String, String> {
        let settings = self.settings.iter();
        settings
            .filter(|(name, _)| !name.starts_with(ZONE) && of_occurrence(name).is_none())
            .cloned()
            .collect()
    }

    /// What a trial says of some occurrences, by their keys, and what was typed for some, which comes over
    /// it.
    fn placed(&self, changes: &Changes) -> BTreeMap<String, Instead> {
        let mut placed = Instead::of_trial(changes.placed());
        for (name, value) in &self.settings {
            if let Some((key, name)) = of_occurrence(name) {
                let instead = placed.entry(key.to_owned()).or_default();
                instead.typed.insert(name.to_owned(), value.clone());
            }
        }
        for (key, given) in &self.piece_variants {
            placed.entry(key.clone()).or_default().typed_variant = match given.as_str() {
                "" => TriedVariant::Without,
                given => TriedVariant::Named(given.to_owned()),
            };
        }
        placed
    }

    /// The variant that was typed for this occurrence.
    fn variant_of(&self, key: &str) -> Option<&str> {
        let mut all = self.piece_variants.iter();
        let found = all.find(|(of, _)| of == key);
        found.map(|(_, given)| given.as_str())
    }

    /// Whether something was typed for this occurrence.
    fn is_typed(&self, key: &str) -> bool {
        let mut keys = self
            .settings
            .iter()
            .filter_map(|(name, _)| of_occurrence(name));
        keys.any(|(of, _)| of == key) || self.variant_of(key).is_some()
    }

    /// Why nothing was tried on a key.
    fn untried(&self, key: &str, why: &Untried) -> String {
        match why {
            Untried::Itself => {
                let typed = self.settings.iter().filter_map(|(name, value)| {
                    let (of, name) = of_occurrence(name)?;
                    (of == key).then(|| format!(" {} {name}={value}", self.set()))
                });
                let mut typed: String = typed.collect();
                let option = self.of_model();
                match self.variant_of(key) {
                    None => {}
                    Some("") => typed.push_str(&format!(" leave {option} out")),
                    Some(given) => typed.push_str(&format!(" {option} {}", named::typed(given))),
                }
                format!("{key:?} is the model itself:{typed}")
            }
            Untried::NotGiven => {
                let what = match self.variant_of(key) {
                    Some(_) => "variant",
                    None => "setting",
                };
                format!("{key:?} was not given by :make: it has no {what}")
            }
            Untried::NotThere(which) => format!("there is no part {key:?}{which}"),
        }
    }

    /// The zones that were typed: their names, and what each is.
    fn zones(&self) -> impl Iterator<Item = (&str, &str)> {
        let settings = self.settings.iter();
        settings.filter_map(|(name, value)| Some((name.strip_prefix(ZONE)?, value.as_str())))
    }

    pub fn has_zones(&self) -> bool {
        self.zones().next().is_some()
    }

    /// Puts them over those of a variant or of a trial.
    fn put_zones(&self, changes: &mut Changes) -> Result<(), Failure> {
        for (name, value) in self.zones() {
            let zone = read_zone(name, value);
            let zone = zone.map_err(|what| Failure::usage(format!("{ZONE}{name}: {what}")))?;
            changes.take_zones(&zone);
        }
        Ok(())
    }

    pub fn detail(&self) -> Detail {
        match self.detail {
            None | Some(DetailName::Fine) => Detail::Fine,
            Some(DetailName::Light) => Detail::Light,
        }
    }
}

pub struct Asked<'a> {
    /// The model, as it was given. A script that is named here is run.
    pub model: &'a Path,
    /// `--folder`.
    pub folder: Option<&'a Path>,
    pub making: &'a Making,
    /// `--variant`, by its name or by its file.
    pub variant: Option<&'a str>,
    /// What is tried on the model, or on the variant.
    pub trial: bool,
}

/// The model, before its changes are put on it.
pub struct Opened {
    /// Where its files are read from, and where the paths of the changes go from.
    pub folder: Folder,
    /// Its real path.
    pub real: PathBuf,
    /// With the settings of the changes, and those that were typed over them.
    pub reading: Reading,
    /// What corrected its size. A script is in metres: none is.
    pub correction: Option<Correction>,
    pub variant: Option<Variant>,
    pub changes: Changes,
    /// The parts that the settings of a script take away: the changes on them are not lost.
    pub known: Known,
    /// The files a script used, itself included. Those of a file are in its model.
    pub used: Vec<PathBuf>,
    /// Those a script looked for, and that are not there.
    pub missing: Vec<PathBuf>,
    /// All the settings of a script, with their values.
    pub settings: Vec<Chosen>,
    /// The lines of a script that led to each part, before the changes.
    pub lines: Option<Lines>,
    /// What the parts of a script came from, before the changes.
    pub made_of: MadeOf,
    /// What the script says its model is. None for a file, and for a script that says nothing.
    pub kind: Option<ModelKind>,
    /// The path that the script says its model is held by. None for a file, and for a script that says
    /// none.
    pub id: Option<String>,
    /// Whether the script says that its model is of use alone. A file says nothing.
    pub standalone: bool,
    /// What the script asks of its one picture. None for a file, and for a script that asks none.
    pub picture: Option<layout::Asked>,
    /// The settings that share that picture.
    pub sharing: Vec<BTreeMap<String, Given>>,
    /// What the materials of a script give the engine, by their keys.
    pub numbers: BTreeMap<String, f32>,
    /// The movements that a script declares, in its order.
    pub motions: Vec<Motion>,
    /// Whether the script asks for them as clips in the file of its model.
    pub clips: bool,
    /// What a script was run with. None for a file.
    pub run_with: Option<kassets_script::Asked>,
    /// The images that a script lays with `:sign`, by the materials of their faces.
    pub signs: layout::Signs,
    /// The occurrences that were made again with what was typed for them, by their keys.
    pub tried: BTreeMap<String, Again>,
    /// The pieces that a hand placed, in the order of their text.
    pub placed: Vec<PutByHand>,
}

impl Opened {
    /// How many times the size of its file the model has.
    pub fn scale(&self) -> f64 {
        self.correction.as_ref().map_or(1.0, |it| it.factor)
    }
}

impl Asked<'_> {
    /// What is not right in the changes is said on the error output, and is no failure.
    pub fn open(&self, limits: &Limits) -> Result<Opened, Failure> {
        // Before what is asked: of a helper, it would be said as of a file.
        if !is_script(self.model) {
            not_misnamed(self.model)?;
        }
        self.making.check(self.model)?;
        if is_script(self.model) {
            return self.open_script(&Script::named(self.model, self.folder)?);
        }
        let (folder, real) = open(self.model, self.folder)?;
        let (reading, correction) = read(&folder, self.model, &real, limits)?;
        let (variant, mut changes) = self.changes(&folder, &real)?;
        self.making.put_zones(&mut changes)?;
        Ok(Opened {
            folder,
            real,
            reading,
            correction,
            variant,
            changes,
            known: Known::default(),
            used: Vec::new(),
            missing: Vec::new(),
            settings: Vec::new(),
            lines: None,
            made_of: MadeOf::default(),
            kind: None,
            id: None,
            standalone: false,
            picture: None,
            sharing: Vec::new(),
            numbers: BTreeMap::new(),
            motions: Vec::new(),
            clips: false,
            run_with: None,
            signs: layout::Signs::new(),
            tried: BTreeMap::new(),
            placed: Vec::new(),
        })
    }

    /// The same for the script that `model` names, when it is known already.
    pub fn open_script(&self, script: &Script) -> Result<Opened, Failure> {
        let (opened, unmet) = self.open_script_unsaid(script)?;
        for unmet in &unmet {
            self.warn(unmet);
        }
        Ok(opened)
    }

    /// The same, with what a variant says and the script does not take, which is not said yet: see
    /// [`Self::warn`].
    pub fn open_script_unsaid(&self, script: &Script) -> Result<(Opened, Vec<String>), Failure> {
        self.making.check(self.model)?;
        let (variant, changes) = self.changes(script.folder(), script.path())?;
        self.open_script_on(script, variant, changes)
    }

    /// What is kept of these changes with what was typed over them, as `--set` comes over `--trial`: the
    /// zones, and the settings of a script as the window gives them, so that the same ones write the same
    /// variant. A file is not read, and a script runs only for its settings.
    pub fn over(&self, variant: Option<Variant>, mut changes: Changes) -> Result<Changes, Failure> {
        let settings = self.making.settings.iter();
        let mut pieces = settings.filter_map(|(name, value)| Some((of_occurrence(name)?, value)));
        if let Some(((key, name), value)) = pieces.next() {
            let what = format!(
                "no variant keeps a setting of one piece: `ka place {} {key} --setting {name}={value}` \
                 keeps it beside its place",
                named::typed_path(self.model)
            );
            return Err(Failure::usage_of(self.model, what));
        }
        self.making.check(self.model)?;
        let typed = self.making.typed();
        if typed.is_empty() {
            self.making.put_zones(&mut changes)?;
            return Ok(changes);
        }
        let script = Script::named(self.model, self.folder)?;
        let (opened, unmet) = self.open_script_on(&script, variant, changes)?;
        for unmet in &unmet {
            self.warn(unmet);
        }
        let mut trial = Trial::new(opened.changes);
        for chosen in &opened.settings {
            if typed.contains_key(&chosen.setting.name) {
                let name = &chosen.setting.name;
                choose(&mut trial, &opened.settings, name, chosen.value.clone());
            }
        }
        Ok(trial.changes().clone())
    }

    /// The same, on these changes.
    fn open_script_on(
        &self,
        script: &Script,
        variant: Option<Variant>,
        mut changes: Changes,
    ) -> Result<(Opened, Vec<String>), Failure> {
        let (folder, real) = (script.folder().clone(), script.path().to_owned());
        self.making.put_zones(&mut changes)?;
        let asked = kassets_script::Asked {
            kept: changes.choices().clone(),
            settings: self.making.named(),
            typed: self.making.typed(),
            detail: self.making.detail(),
            on_grid: self.making.on_grid,
            placed_with: self.making.placed_with.clone(),
            breaks: self.making.breaks,
            placed: self.making.placed(&changes),
        };
        let made = script.run(&asked);
        let (made, files) = made.map_err(|error| script.failure(error))?;
        let run_with = Some(asked);
        let mut unmet = Vec::new();
        let mut tried = BTreeMap::new();
        for (key, came) in made.tried {
            match came {
                Ok(again) => {
                    unmet.extend(again.unmet.iter().map(|it| format!("{key}: {it}")));
                    unmet.extend(again.unworn.iter().map(|why| format!("{key}: {why}")));
                    tried.insert(key, again);
                }
                Err(why) => {
                    let what = self.making.untried(&key, &why);
                    if self.making.is_typed(&key) {
                        return Err(Failure::usage_of(self.model, what));
                    }
                    // A trial stays as it is when the script changes.
                    unmet.push(format!("{what}. What is tried on it waits"));
                }
            }
        }
        unmet.extend(made.unmet.iter().map(ToString::to_string));
        let places = Places::of(&made.reading.model);
        let known = script.known(&mut Sleeping::default(), &places, &changes);
        let opened = Opened {
            folder,
            real,
            reading: made.reading,
            correction: None,
            variant,
            changes,
            known,
            used: files.read().cloned().collect(),
            missing: files.missing,
            settings: made.settings,
            lines: Some(made.lines),
            made_of: made.made_of,
            kind: made.kind,
            id: made.id,
            standalone: made.standalone,
            picture: made.picture,
            sharing: made.sharing,
            numbers: made.numbers,
            motions: made.motions,
            clips: made.clips,
            run_with,
            signs: made.signs,
            tried,
            placed: made.placed,
        };
        Ok((opened, unmet))
    }

    /// Of the variant, of the trial, or of the trial of the variant.
    fn changes(&self, folder: &Folder, real: &Path) -> Result<(Option<Variant>, Changes), Failure> {
        let option = self.making.of_model();
        let variant = self.variant;
        let variant = variant.map(|given| variants::named(folder, self.model, real, given, option));
        let variant = variant.transpose()?;
        for wrong in variant.iter().flat_map(|variant| &variant.wrong) {
            let file = self.model.to_string_lossy();
            output::message_line("warning", Some(&file), Some("variant"), &wrong.to_string());
        }
        if !self.trial {
            let changes = variant.as_ref().map(|it| it.changes.clone());
            return Ok((variant, changes.unwrap_or_default()));
        }
        let trials = variants::trials()
            .ok_or_else(|| Failure::usage("--trial: neither XDG_STATE_HOME nor HOME"))?;
        let opened = match &variant {
            Some(variant) => trials.open_on(folder, variant),
            None => {
                variants::trial_of_model(&trials, folder, (self.model, real), |it| self.warn(it))
            }
        };
        let opened = opened.map_err(|error| Failure::unreadable(self.model, error.to_string()))?;
        if let Some(aside) = &opened.set_aside {
            let to = aside.file.display();
            self.warn(&format!("{}. It is set aside: {to}", aside.why));
        } else if let Some(variant) = &variant {
            if opened.changes == variant.changes {
                self.warn("nothing is tried on this variant");
            }
        } else if opened.changes.is_empty() {
            self.warn("nothing is changed on this model");
        }
        if opened.has_moved {
            self.warn("the variant was changed by something else since its trial began");
        }
        for wrong in &opened.wrong {
            self.warn(&wrong.to_string());
        }
        Ok((variant, opened.changes))
    }

    /// Says something of the changes.
    pub fn warn(&self, what: &str) {
        let place = if self.trial { "trial" } else { "variant" };
        let file = self.model.to_string_lossy();
        output::message_line("warning", Some(&file), Some(place), what);
    }
}
