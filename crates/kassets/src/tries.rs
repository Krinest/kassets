//! What `ka validate` does of a script: it is run as it is written, with the settings of each of its
//! variants, then with each setting at its limits, each choice and each switch, one at a time.

use std::collections::BTreeMap;
use std::mem;
use std::time::{Duration, Instant};

use kassets_core::changes::{Choices, Places};
use kassets_core::distances;
use kassets_core::engine::plan;
use kassets_core::facts::{Facts, Memory};
use kassets_core::layout::Picture;
use kassets_core::limits::ModelLimits;
use kassets_core::made_of::PartKind;
use kassets_core::matters;
use kassets_core::motions::{Motion, Noted};
use kassets_core::project::{self, Modules};
use kassets_core::{Finding, FindingKind, Limits, Model};
use kassets_render::{memory, memory_in_picture};
use kassets_script::motions::{self, Unnoted, note};
use kassets_script::{
    Asked, Chosen, Given, Made, ScriptError, ScriptErrorKind, Setting, SettingKind, Shared,
    Sleeping, Stop,
};
use serde::Serialize;
use serde_json::Value;

use crate::output::{self, Failure, length, shown};
use crate::render::part_gone;
use crate::script::{Script, json, limits, typed};
use crate::variants::{self, OfFolder};

/// How long all the runs of one script may take, but for the first: it may have a thousand settings,
/// and each run its five seconds.
pub const LONGEST: Duration = Duration::from_secs(60);

/// Their number too: each may leave an error.
const MOST_TRIES: usize = 10_000;

/// A setting, or a variant, that gives no model.
#[derive(Serialize)]
pub struct Broken {
    /// The name of the variant whose settings were given. None for a setting that was tried.
    pub variant: Option<String>,
    pub setting: Option<String>,
    pub value: Option<Value>,
    pub error: output::Error,
    /// `with width = 0.7`, for a sentence.
    #[serde(skip)]
    with: String,
}

impl Broken {
    pub fn message(&self) -> String {
        format!("{}: {}", self.with, self.error.message())
    }
}

/// What there is to say of a script that gives a model as it is written.
#[derive(Default)]
pub struct Tried {
    pub findings: Vec<Finding>,
    pub broken: Vec<Broken>,
    /// Of the model as the script is written.
    pub memory: Memory,
    /// The runs that ended, without the first.
    pub count: usize,
    /// As the script is written.
    pub facts: Facts,
}

struct Tries<'a> {
    script: &'a Script,
    allowed: &'a ModelLimits,
    modules: Option<Modules>,
    start: Instant,
    longest: Duration,
    tried: Tried,
    /// Why nothing more is tried.
    over: Option<String>,
    /// The picture of the settings that share it, laid once for all the runs.
    shared: Option<Shared>,
}

/// `modules` are None when what the project says of them is not understood: it is said elsewhere, once.
pub fn check(
    script: &Script,
    allowed: &ModelLimits,
    modules: Option<Modules>,
    of_folder: &mut OfFolder,
    longest: Duration,
) -> Result<Tried, Failure> {
    // Before it is run: a variant that is not understood is said all the same.
    let variants = of_folder.open(script.path());
    let made = script.run(&Asked::default());
    let (made, _) = made.map_err(|error| script.failure(error))?;
    let mut shared = made.picture.map(|wanted| {
        let run = |asked: &Asked| script.run(asked).map(|(made, _)| made);
        Shared::of(wanted, &made.sharing, Asked::default().detail, run)
    });
    let picture = shared.as_mut().and_then(|it| it.picture_of(&made.settings));
    let on_card = on_card(script, &made, picture);
    let judged = (allowed, modules);
    let (found, facts) = findings(script, &made, judged, shared.as_mut(), |_| on_card)?;
    let mut tries = Tries {
        script,
        allowed,
        modules,
        start: Instant::now(),
        longest,
        tried: Tried {
            findings: found,
            memory: on_card,
            facts,
            ..Tried::default()
        },
        over: None,
        shared,
    };
    let model = &made.reading.model;
    let places = Places::of(model);
    let mut sleeping = Sleeping::default();
    sleeping.saw(&Choices::default(), &BTreeMap::new(), &places);
    let mut left = 0;
    for (summary, variant) in &variants {
        tries.tried.findings.extend(variants::unknown_keys(variant));
        let name = variants::called(summary, variant);
        let kept = variant.changes.choices();
        if !kept.is_empty() {
            let asked = Asked {
                kept: kept.clone(),
                ..Asked::default()
            };
            let with = format!("in the variant {name}");
            match tries.run(&asked, &with) {
                Some(Ok(made)) => {
                    sleeping.saw(kept, &BTreeMap::new(), &Places::of(&made.reading.model));
                    let unmet = made.unmet.iter().map(|unmet| {
                        let what = format!("{with}, {}", shown(&unmet.to_string()));
                        Finding::new(FindingKind::SettingUnmet, "", what)
                    });
                    tries.tried.findings.extend(unmet);
                }
                Some(Err(error)) => tries.tried.broken.push(Broken {
                    variant: Some(variant.name.clone()),
                    setting: None,
                    value: None,
                    error,
                    with,
                }),
                None => {}
            }
        }
        // It may run the script again.
        if tries.is_over() {
            left += 1;
            continue;
        }
        let known = script.known(&mut sleeping, &places, &variant.changes);
        let gone = variants::gone(model, &places, &known, &variant.changes);
        let gone = gone.into_iter().map(|gone| gone_in(&name, gone));
        tries.tried.findings.extend(gone);
        let alone = variants::patterns_alone(model, &places, &variant.changes);
        let alone = alone.into_iter().map(|part| pattern_alone_in(&name, part));
        tries.tried.findings.extend(alone);
    }

    for (setting, value) in others(&made.settings) {
        let asked = Asked {
            settings: [(setting.name.clone(), value.clone())].into(),
            ..Asked::default()
        };
        let with = format!("with {} = {}", setting.name, typed(&value));
        match tries.run(&asked, &with) {
            Some(Ok(_)) => {}
            Some(Err(error)) => tries.tried.broken.push(Broken {
                variant: None,
                setting: Some(setting.name.clone()),
                value: Some(json(&setting.kind, &value)),
                error,
                with,
            }),
            None => left += 1,
        }
    }
    let mut tried = tries.tried;
    tried.findings.extend(of_motions(script, &made));
    if let Some(why) = tries.over.filter(|_| left > 0) {
        let what = match left {
            1 => "1 value of the settings was not tried".to_owned(),
            count => format!("{count} values of the settings were not tried"),
        };
        let what = format!("{what}: {why}");
        tried
            .findings
            .push(Finding::new(FindingKind::NotTried, "", what));
    }
    Ok(tried)
}

/// What is wrong with the movements of the script as it is written. One that cannot be noted is an error
/// of the model, but for one that takes too long, which says as much of the machine.
fn of_motions(script: &Script, made: &Made) -> Vec<Finding> {
    let mut found = Vec::new();
    for motion in &made.motions {
        let run = |asked: &Asked| script.run(asked).map(|(made, _)| made);
        let (kind, what) = match note(motion, made, &Asked::default(), &Stop::default(), run) {
            Ok(noted) => {
                let model = &made.reading.model;
                found.extend(moves_nothing(motion, model, &noted));
                found.extend(far_pivot(motion, model, &noted));
                found.extend(left_out(script, motion, made, &noted));
                continue;
            }
            Err(Unnoted::Stopped) => continue,
            Err(Unnoted::Refused(what)) => (FindingKind::MotionRefused, what),
            Err(Unnoted::TooLong(what)) => (FindingKind::NotTried, what),
            Err(Unnoted::Run { with, error }) => {
                let name = &motion.name;
                let what = format!("the movement {name} gives no model with {with}: {error}");
                (FindingKind::MotionRefused, what)
            }
        };
        found.push(Finding::new(kind, "", what));
    }
    found
}

fn moves_nothing(motion: &Motion, model: &Model, noted: &Noted) -> Option<Finding> {
    let (name, setting) = (&motion.name, &motion.setting);
    let what = format!(
        "the movement {name} moves nothing that is written: no part changes its place with {setting}"
    );
    (!noted.moves(model)).then(|| Finding::new(FindingKind::MovesNothing, "", what))
}

/// The part whose pivot makes a movement long, as `ka inspect --motions` says it too.
pub fn far_pivot(motion: &Motion, model: &Model, noted: &Noted) -> Option<Finding> {
    let pivot = motions::far_pivot(model, noted)?;
    let path = model.part_path(pivot.part);
    let (name, count, far) = (&motion.name, noted.times.len(), length(pivot.far));
    let what = format!(
        "the movement {name} takes {count} moments: {path} turns around an axis {far} away from its \
         origin, which goes along a circle, and a clip only knows straight lines. What mends it is a \
         part around it, whose origin is on the axis, that turns in its place"
    );
    Some(Finding::new(FindingKind::FarPivot, "", what).about(Some(path), None))
}

/// What a build for an engine leaves out of a movement, in a project that asks for one: each model that is
/// placed is an output of its own, and a movement goes with the model that declares it. `ka inspect
/// --motions` says it too.
pub fn left_out(script: &Script, motion: &Motion, made: &Made, noted: &Noted) -> Option<Finding> {
    let model = &made.reading.model;
    // The place of one that is placed is of what places it: only what is in it is of another output.
    let is_in_placed = |part: usize| {
        let mut above = model.parts[part].parent;
        while let Some(at) = above {
            if at > 0 && made.made_of.kind_of(model, at) == PartKind::Occurrence {
                return true;
            }
            above = model.parts[at].parent;
        }
        false
    };
    let moved = noted.tracks.iter().map(|track| track.part);
    let moved: Vec<usize> = moved.filter(|&part| is_in_placed(part)).collect();
    let first = *moved.first()?;
    // The project is walked: last.
    if !plan::Choices::of(script.folder()).is_ok_and(|choices| choices.asked().next().is_some()) {
        return None;
    }
    let (name, path) = (&motion.name, model.part_path(first));
    let more = match moved.len() - 1 {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let what = format!(
        "the movement {name} moves {path}{more}, in a model that is placed: a build for an engine leaves \
         that out, as such a model is another output"
    );
    Some(Finding::new(FindingKind::MotionLeftOut, "", what).about(Some(path), None))
}

impl Tries<'_> {
    fn is_over(&mut self) -> bool {
        if self.over.is_none() {
            let took = self.start.elapsed().saturating_sub(self.script.waited());
            if self.script.is_stopped() {
                self.over = Some("they were stopped".to_owned());
            } else if took >= self.longest {
                self.over = Some(format!("they took {} s already", self.longest.as_secs()));
            } else if self.tried.count == MOST_TRIES {
                self.over = Some(format!("no more than {MOST_TRIES} are"));
            }
        }
        self.over.is_some()
    }

    /// Runs the script, and adds what is found then only. None when it is not run any more.
    fn run(&mut self, asked: &Asked, with: &str) -> Option<Result<Made, output::Error>> {
        if self.is_over() {
            return None;
        }
        let made = match self.script.run(asked) {
            Ok((made, _)) => made,
            // The script is not at fault, and the next run would do the same.
            Err(ScriptError {
                kind: ScriptErrorKind::NotRun,
                what,
                ..
            }) => {
                self.over = Some(what);
                return None;
            }
            Err(error) => {
                self.tried.count += 1;
                return Some(Err(self.script.failure(error).into_error()));
            }
        };
        self.tried.count += 1;
        let on_card = |picture: Option<&Picture>| on_card(self.script, &made, picture);
        let shared = self.shared.as_mut();
        let judged = (self.allowed, self.modules);
        let found = match findings(self.script, &made, judged, shared, on_card) {
            Ok((found, _)) => found,
            Err(failure) => return Some(Err(failure.into_error())),
        };
        for mut finding in found {
            if !self.tried.findings.iter().any(|it| is_same(it, &finding)) {
                finding.what = format!("{with}, {}", finding.what);
                self.tried.findings.push(finding);
            }
        }
        Some(Ok(made))
    }
}

/// Whether two findings say the same thing of the same place, whatever the numbers.
fn is_same(one: &Finding, other: &Finding) -> bool {
    // A limit is named once, by the first that goes over it, whichever part it is then. A piece apart
    // is one thing to mend each, by its part and the part it is the nearest to.
    if let (Some(limit), Some(same)) = (&one.limit, &other.limit) {
        let is_piece = limit.nearest.is_some() || same.nearest.is_some();
        let is_same_piece = one.object == other.object && limit.nearest == same.nearest;
        return limit.line == same.line
            && one.object.is_some() == other.object.is_some()
            && (!is_piece || is_same_piece);
    }
    let is_with_same = match (&one.conflict, &other.conflict) {
        (Some(one), Some(other)) => one.object == other.object && one.material == other.material,
        _ => true,
    };
    one.kind == other.kind
        && one.place == other.place
        && one.object == other.object
        && one.material == other.material
        && is_with_same
}

/// A part that a variant says and that the model does not have.
pub fn gone_in(variant: &str, gone: variants::Gone) -> Finding {
    let mut finding = part_gone(gone);
    finding.place = shown(&finding.place);
    let what = shown(&finding.what);
    finding.what = format!("in the variant {variant}, {what}");
    finding
}

/// A place that a variant gives a pattern, and where nothing changes by it.
pub fn pattern_alone_in(variant: &str, part: variants::Part) -> Finding {
    let what = format!("in the variant {variant}, {}", variants::PATTERN_ALONE);
    let place = shown(&part.words());
    Finding::new(FindingKind::PatternAlone, place, what).about(part.object, part.material)
}

/// What the model takes on a card: in its one picture when it is laid, as its export holds it.
fn on_card(script: &Script, made: &Made, picture: Option<&Picture>) -> Memory {
    let model = &made.reading.model;
    let (folder, limits) = (script.folder(), Limits::default());
    match picture.and_then(|picture| picture.layout.as_ref().ok()) {
        Some(laid) => memory_in_picture(folder, model, (laid.width, laid.height), &limits),
        None => memory(folder, model, &limits),
    }
}

/// With the facts they are about. `on_card` is only asked when it is limited, with the picture of
/// the model when its script asks for one: it takes as long as preparing the shapes. A model whose
/// settings do not share the picture has one of its own.
fn findings(
    script: &Script,
    made: &Made,
    (allowed, modules): (&ModelLimits, Option<Modules>),
    shared: Option<&mut Shared>,
    on_card: impl Fn(Option<&Picture>) -> Memory,
) -> Result<(Vec<Finding>, Facts), Failure> {
    let (file, folder, model) = (script.given(), script.folder(), &made.reading.model);
    let mut facts = script.facts(made)?;
    let over = match made.picture {
        Some(asked) => {
            let own;
            let picture = match shared.and_then(|it| it.picture_of(&made.settings)) {
                Some(picture) => picture,
                None => {
                    // One picture takes only what a script made, and this one is its own.
                    own = match distances::placed_file(model, &made.made_of) {
                        Some(why) => Picture::unmade(asked, why),
                        None => Picture::of(model, asked, &made.signs),
                    };
                    &own
                }
            };
            let on_card = || on_card(Some(picture));
            allowed.judge_with_picture(file, &facts, model, folder, picture, on_card)
        }
        None => allowed.judge(file, &facts, model, folder, &made.signs, || on_card(None)),
    };
    let mut findings = mem::take(&mut facts.findings);
    findings.retain(|finding| !allowed.replaces(finding));
    findings.extend(over);
    if let Some(modules) = modules {
        let root = project::root_of(folder);
        findings.extend(matters::findings(
            &made.made_of,
            &facts.parts,
            &modules,
            root,
        ));
    }
    Ok((findings, facts))
}

/// The values to try beside those that are written: the limits, the other words, the other side of a
/// switch.
fn others(settings: &[Chosen]) -> impl Iterator<Item = (&Setting, Given)> {
    settings.iter().flat_map(|chosen| {
        let setting = &chosen.setting;
        let mut values = match &setting.kind {
            SettingKind::Switch => vec![Given::Switch(true), Given::Switch(false)],
            SettingKind::Choice(words) => words.iter().cloned().map(Given::Word).collect(),
            kind => {
                let (min, max) = limits(kind);
                min.into_iter().chain(max).map(Given::Number).collect()
            }
        };
        values.dedup();
        values.retain(|value| *value != setting.written);
        values.into_iter().map(move |value| (setting, value))
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use kassets_core::{Folder, project};

    use super::*;

    /// A script of two settings, whose lowest width breaks it.
    fn script() -> (tempfile::TempDir, Script) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("thing.kasset");
        let text = "return ka.model({ version = 1, settings = {
            ka.length('width', 1, { min = 0.5, max = 2 }),
            ka.whole('feet', 4, { min = 3, max = 4 }),
            ka.choice('base', 'a', { 'a', 'b', 'c' }),
            ka.switch('arms', true),
        }, make = function(s)
            assert(s.width > 0.5, 'too narrow')
            return ka.part('thing', { ka.box(s.width, 1, 1) })
        end })";
        fs::write(&path, text).unwrap();
        let script = Script::named(&path, None).unwrap();
        (folder, script)
    }

    #[test]
    fn each_setting_is_tried_at_its_limits_one_at_a_time() {
        let (_folder, script) = script();
        let (made, _) = script.run(&Asked::default()).unwrap();
        let all = others(&made.settings);
        let all: Vec<_> = all
            .map(|(setting, value)| format!("{}={}", setting.name, typed(&value)))
            .collect();
        let wanted = [
            "width=0.5",
            "width=2",
            "feet=3",
            "base=b",
            "base=c",
            "arms=false",
        ];
        assert_eq!(all, wanted);
        let none = ModelLimits::default();
        let tried = check(&script, &none, None, &mut OfFolder::default(), LONGEST).unwrap();
        assert_eq!((tried.count, tried.broken.len()), (6, 1));
        let message = tried.broken[0].message();
        assert!(message.starts_with("with width = 0.5: ") && message.contains("too narrow"));
        assert!(tried.findings.is_empty(), "{:?}", tried.findings);
    }

    /// A lamp whose shade floats when it is lifted or high, and whose foot when it is round, in a
    /// project that allows 2 mm.
    fn lamp() -> (tempfile::TempDir, Script, ModelLimits) {
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("kassets.toml"),
            "[limits]\napart = 0.002\n",
        )
        .unwrap();
        let path = folder.path().join("lamp.kasset");
        let text = "return ka.model({ version = 1, settings = {
            ka.length('lift', 0, { min = 0, max = 0.1 }),
            ka.switch('high', false),
            ka.choice('base', 'square', { 'square', 'round' }),
        }, make = function(s)
            local shade = 1.1 + s.lift + (if s.high then 0.4 else 0)
            local foot = if s.base == 'round' then -0.015 else -0.01
            return ka.part('lamp', {
                ka.part('body', { ka.box(0.4, 1, 0.4):move(0, 0.5, 0) }),
                ka.part('shade', { ka.box(0.2, 0.2, 0.2):move(0, shade, 0) }),
                ka.part('foot', { ka.box(0.3, 0.02, 0.3):move(0, foot, 0) }),
            })
        end })";
        fs::write(&path, text).unwrap();
        let script = Script::named(&path, None).unwrap();
        let opened = Folder::open(folder.path()).unwrap();
        let limits = project::limits(&opened).unwrap().of(None);
        (folder, script, limits)
    }

    /// The part of each finding, with its sentence.
    fn apart(tried: &Tried) -> Vec<(&str, &str)> {
        let found = tried.findings.iter();
        let found = found.map(|it| (it.object.as_deref().unwrap_or_default(), it.what.as_str()));
        found.collect()
    }

    #[test]
    fn a_gap_of_one_setting_does_not_hide_that_of_another() {
        let (_folder, script, limits) = lamp();
        let tried = check(&script, &limits, None, &mut OfFolder::default(), LONGEST).unwrap();
        let wanted = [
            (
                "lamp/shade",
                "with lift = 0.1, a piece of the part \"lamp/shade\" is 100 mm away from the part \
                 \"lamp/body\", 2 mm at most",
            ),
            (
                "lamp/foot",
                "with base = round, a piece of the part \"lamp/foot\" is 5 mm away from the part \
                 \"lamp/body\", 2 mm at most",
            ),
        ];
        assert_eq!(apart(&tried), wanted);
    }

    #[test]
    fn the_same_gap_in_two_settings_is_said_once() {
        // The shade is 100 mm away with the most lift, and 400 mm when it is high: it is said once, by
        // the first.
        let (_folder, script, limits) = lamp();
        let tried = check(&script, &limits, None, &mut OfFolder::default(), LONGEST).unwrap();
        let shade = tried.findings.iter();
        let shade: Vec<_> = shade
            .filter(|it| it.object.as_deref() == Some("lamp/shade"))
            .collect();
        let [shade] = shade.as_slice() else {
            panic!("{:?}", tried.findings)
        };
        assert!(
            shade.what.starts_with("with lift = 0.1, "),
            "{}",
            shade.what
        );
    }

    #[test]
    fn what_was_not_tried_in_time_is_said() {
        let (_folder, script) = script();
        let none = ModelLimits::default();
        let tried = check(
            &script,
            &none,
            None,
            &mut OfFolder::default(),
            Duration::ZERO,
        )
        .unwrap();
        assert_eq!((tried.count, tried.broken.len()), (0, 0));
        let [finding] = tried.findings.as_slice() else {
            panic!("{:?}", tried.findings)
        };
        assert_eq!(finding.kind, FindingKind::NotTried);
        let what = "6 values of the settings were not tried: they took 0 s already";
        assert_eq!(finding.what, what);
    }
}
