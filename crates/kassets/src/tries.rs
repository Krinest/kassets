//! What `ka validate` does of a script: it is run as it is written, with the settings of each of its
//! variants, then with each setting at its limits, each choice and each switch, one at a time.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem;
use std::rc::Rc;
use std::time::{Duration, Instant};

use kassets_core::by_hand::ground::Ground;
use kassets_core::by_hand::is_word;
use kassets_core::by_hand::standing::{Placer, Puts};
use kassets_core::changes::{Choices, Places};
use kassets_core::distances;
use kassets_core::engine::{self, Moves, Moving, plan};
use kassets_core::facts::{Facts, Memory};
use kassets_core::fixings::{self, GoOn, held_once_put, without_held};
use kassets_core::layout::Picture;
use kassets_core::limits::ModelLimits;
use kassets_core::made_of::{MadeOf, PartKind, Source};
use kassets_core::matters;
use kassets_core::meets::{self, Moved, Put};
use kassets_core::motions::{Motion, Noted};
use kassets_core::project::{self, Modules};
use kassets_core::scripts::asking::not_asked;
use kassets_core::solids::grouped;
use kassets_core::times;
use kassets_core::{Finding, FindingKind, Folder, Limits, Model};
use kassets_render::{memory, memory_in_picture};
use kassets_script::motions::{self, Runs, Unnoted};
use kassets_script::{
    Asked, Chosen, Given, Made, ScriptError, ScriptErrorKind, Setting, SettingKind, Shared,
    Sleeping,
};
use serde::Serialize;
use serde_json::Value;

use crate::clips::{Alone, moves_of, script_alone};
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
        let shared = || Shared::of(wanted, &made.sharing, Asked::default().detail, run);
        times::spent(times::PREPARED, shared)
    });
    let picture = shared.as_mut().and_then(|it| it.picture_of(&made.settings));
    let on_card = on_card(script, &made, picture);
    let judged = (allowed, modules);
    let (mut found, facts) = findings(script, &made, judged, shared.as_mut(), |_| on_card)?;
    if made.by_hand.is_none() {
        found.extend(not_asked(script.folder(), script.path()));
    }
    let (of_motions, movements) = of_motions(script, &made);
    of_hand(script, &made, &facts, movements, longest, &mut found);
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
    tried.findings.extend(of_motions);
    if let Some(why) = tries.over.filter(|_| left > 0) {
        let what = match left {
            1 => "1 value of the settings was not tried".to_owned(),
            count => format!(
                "{} values of the settings were not tried",
                grouped(count as u64)
            ),
        };
        let what = format!("{what}: {why}");
        tried
            .findings
            .push(Finding::new(FindingKind::NotTried, "", what));
    }
    Ok(tried)
}

/// What the pieces that a hand put meet, in the model as its script is written, added to what is `found` of it,
/// whose fixings that a hand left out say where their pieces hang: each run with a setting would take as long again.
/// `movements` are those of the script. The models that it places are run alone for theirs, for as long as `longest`
/// all together, and one more movement.
fn of_hand(
    script: &Script,
    made: &Made,
    facts: &Facts,
    movements: Vec<Moving>,
    longest: Duration,
    found: &mut Vec<Finding>,
) {
    let there = made.placed.iter().filter(|it| it.at.is_some());
    let put = there.map(|it| Put {
        key: &it.key,
        place: format!("{}:{}", it.file, it.line),
        meant: &it.meant,
        is_added: it.given.is_none(),
    });
    let put: Vec<Put> = put.collect();
    if put.is_empty() {
        return;
    }
    let (model, made_of) = (&made.reading.model, &made.made_of);
    // Those that are not noted are said with the movements of the script.
    let has_unknown = movements.len() < made.motions.len();
    let own = (!movements.is_empty()).then(|| Moves {
        rest: model.parts.clone(),
        movements,
    });
    let placed = OfPlacedModels::of(script, (model, made_of), longest);
    found.extend(placed.found(model, &[]));
    let moved = placed.moved(own.as_ref(), has_unknown, &[]);
    let placer = Placer::new(model, made.stands.clone());
    let by_script = placer.by_script(&made.stands.pieces);
    let (by_script, ground) = (by_script.as_ref(), ground_of(made, &placer));
    found.extend(meets::of(model, facts, &put, by_script, ground, &moved));
    let touches_nothing = |it: &Finding| it.kind == FindingKind::TouchesNothing;
    if found.iter().any(touches_nothing) {
        let pieces = put.iter().filter_map(|it| model.part_at(it.key));
        let pieces: Vec<usize> = pieces.collect();
        // The places of the hand are in the model already, and a command waits to the end.
        let go_on: GoOn = Rc::new(|| true);
        let held = held_once_put(model, made_of, &Puts::default(), &pieces, &go_on);
        without_held(found, (model, made_of), &held.unwrap_or_default());
    }
}

/// The ground of a model that a script made with its places.
fn ground_of(made: &Made, placer: &Placer) -> Ground {
    let as_made = (&made.stands.pieces[..], &Puts::default());
    Ground::of(&made.reading.model, placer, as_made)
}

/// What a piece that a hand put meets, by the words that `meant` takes: the paths of what it goes through
/// or is in the way of, and [`AIR`](kassets_core::by_hand::AIR) when it touches nothing. It is looked for
/// as `ka validate` does, which does not say what the script does already: it is met all the same.
pub struct Meets {
    /// All of them only when one is refused.
    pub words: Vec<String>,
    /// The first of those that are asked for that it does not meet.
    pub refused: Option<String>,
    /// Those that are asked for and that it may meet: some of what moves was not looked at.
    pub not_known: Vec<String>,
    /// The movements of the script that move it, or what holds it: it goes along them.
    pub along: Vec<String>,
}

/// The looks of one piece at most: each one that finds what it meets frees what comes after it on the way.
const MOST_LOOKS: usize = 20;

/// Whether the piece of this key meets what is asked, in a model that a script made. One that is not there
/// meets nothing.
pub fn met_by(
    script: &Script,
    made: &Made,
    key: &str,
    asked: &[String],
    longest: Duration,
) -> Result<Meets, Failure> {
    let Some(put) = made
        .placed
        .iter()
        .find(|it| it.key == key && it.at.is_some())
    else {
        return Ok(Meets {
            words: Vec::new(),
            refused: asked.first().cloned(),
            not_known: Vec::new(),
            along: Vec::new(),
        });
    };
    let facts = script.facts(made)?;
    let (_, movements) = of_motions(script, made);
    let (model, made_of) = (&made.reading.model, &made.made_of);
    let has_unknown = movements.len() < made.motions.len();
    let own = (!movements.is_empty()).then(|| Moves {
        rest: model.parts.clone(),
        movements,
    });
    let part = facts.parts.iter().position(|it| it.path == key);
    let movements = own.iter().flat_map(|it| &it.movements);
    let along = movements.filter(|it| part.is_some_and(|part| meets::goes_along(model, it, part)));
    let along: Vec<String> = along.map(|it| it.name.clone()).collect();
    let placed = OfPlacedModels::of(script, (model, made_of), longest);
    let moved = placed.moved(own.as_ref(), has_unknown, &[]);
    let place = format!("{}:{}", put.file, put.line);
    let ground = ground_of(made, &Placer::new(model, made.stands.clone()));
    // Alone among the pieces: what another one means of it does not hide it, nor is a pair said of the other.
    let look = |meant: &[String]| {
        let one = Put {
            key,
            place: place.clone(),
            meant,
            is_added: put.given.is_none(),
        };
        meets::of(model, &facts, &[one], None, ground, &moved)
    };
    let mut is_whole = moved.iter().all(|it| it.moves.is_some());
    let mut is_ended = true;
    let mut words: Vec<String> = Vec::new();
    let mut looks = 0;
    // What is asked for and found needs no other look.
    while !asked.iter().all(|it| words.contains(it)) {
        if looks == MOST_LOOKS {
            is_ended = false;
            break;
        }
        looks += 1;
        let found = look(&words);
        let is_cut = |it: &Finding| match it.kind {
            FindingKind::NotTried => true,
            // What is meant and changes nothing is about the piece.
            FindingKind::NotRead => it.object.is_none(),
            _ => false,
        };
        is_whole &= !found.iter().any(is_cut);
        let before = words.len();
        for word in found
            .into_iter()
            .filter_map(|it| it.meeting.map(|meeting| meeting.word))
        {
            if !words.contains(&word) {
                words.push(word);
            }
        }
        if words.len() == before {
            break;
        }
    }
    // As `ka validate` would say it once it is written: what cannot be of a movement that was not looked at
    // is known not to be met.
    let is_useless = |word: &str| {
        let is_said = |it: &Finding| it.kind == FindingKind::NotRead && it.object.is_some();
        !is_word(word) || look(&[word.to_owned()]).iter().any(is_said)
    };
    let unknown = asked.iter().filter(|it| !words.contains(it));
    let unknown: Vec<String> = unknown.cloned().collect();
    let is_known = is_whole && is_ended;
    let refused = unknown.iter().find(|it| is_known || is_useless(it));
    Ok(Meets {
        refused: refused.cloned(),
        not_known: if is_whole { Vec::new() } else { unknown },
        words,
        along,
    })
}

/// The movements of the models that a script places, each noted from its script alone.
#[derive(Default)]
pub struct OfPlacedModels {
    /// Each model once, however many times it is placed.
    alone: Vec<OfPlaced>,
    placed: Vec<Occurrence>,
    /// How long they had all together.
    longest: Duration,
}

/// A part that is a model with movements.
struct Occurrence {
    part: usize,
    /// Whether it is in another mirror than alone.
    is_mirrored: bool,
    /// Which model it is.
    of: usize,
    /// Whether its parts are those of that model alone.
    is_same: bool,
}

impl OfPlacedModels {
    /// Runs these models alone, for as long as `longest` all together, and one more movement. What is left
    /// once the script is stopped is not said.
    pub fn of(script: &Script, (model, made_of): (&Model, &MadeOf), longest: Duration) -> Self {
        let start = Instant::now();
        let mut waited = Duration::ZERO;
        // Each once, however many times it is placed: two calls may say the same settings in two ways.
        let mut alone: Vec<(&Source, OfPlaced)> = Vec::new();
        let mut of_source: HashMap<usize, usize> = HashMap::new();
        let mut placed = Vec::new();
        for (part, ranks) in made_of.parts.iter().enumerate().skip(1) {
            // A model may give back that of another one, which moves then as it does alone.
            let moving = ranks
                .iter()
                .flat_map(|ranks| ranks.iter())
                .find_map(|&rank| {
                    let source = made_of.sources.get(rank)?;
                    (source.motions > 0).then_some((rank, source))
                });
            let Some((rank, source)) = moving else {
                continue;
            };
            if script.is_stopped() {
                break;
            }
            let of = *of_source.entry(rank).or_insert_with(|| {
                let known = alone.iter().position(|(it, _)| is_same_model(it, source));
                known.unwrap_or_else(|| {
                    let took = start.elapsed().saturating_sub(waited);
                    let (noted, more) = noted_in(script, source, longest.saturating_sub(took));
                    waited += more;
                    alone.push((source, noted));
                    alone.len() - 1
                })
            });
            let (is_mirrored, is_same) = match &alone[of].1 {
                OfPlaced::Noted(noted) => {
                    let is_mirrored = made_of.mirrored.get(part) != Some(&noted.is_mirrored);
                    let rest = &noted.moves.rest;
                    let is_same = engine::is_at_rest(model, part, is_mirrored, rest);
                    (is_mirrored, is_same)
                }
                _ => (false, false),
            };
            placed.push(Occurrence {
                part,
                is_mirrored,
                of,
                is_same,
            });
        }
        Self {
            alone: alone.into_iter().map(|it| it.1).collect(),
            placed,
            longest,
        }
    }

    /// Those that are there: `gone` are the parts that a hand took away since the run, in their order.
    fn there(&self, gone: &[usize]) -> impl Iterator<Item = &Occurrence> {
        let placed = self.placed.iter();
        placed.filter(move |it| gone.binary_search(&it.part).is_err())
    }

    /// Those that are not looked at, and why: each once, by the first place where it is.
    pub fn found(&self, model: &Model, gone: &[usize]) -> Vec<Finding> {
        let mut found = Vec::new();
        let mut said = HashSet::new();
        // The first part of each of those that the time did not come to.
        let mut left = Vec::new();
        for it in self.there(gone) {
            let why = match &self.alone[it.of] {
                OfPlaced::Noted(_) if it.is_same => continue,
                OfPlaced::Noted(_) => {
                    Some("made alone, its parts are not those that are placed here")
                }
                OfPlaced::Unknown(why) => Some(why.as_str()),
                OfPlaced::Left => None,
            };
            if !said.insert(it.of) {
                continue;
            }
            let path = model.part_path(it.part);
            let Some(why) = why else {
                left.push(path);
                continue;
            };
            let what = format!("the movements of {path:?} are not looked at: {why}");
            let finding = Finding::new(FindingKind::NotTried, "", what);
            found.push(finding.about(Some(path), None));
        }
        if let Some(first) = left.first() {
            let which = match left.len() {
                1 => format!("the movements of {first:?} are"),
                count => format!(
                    "the movements of {} models, the first {first:?}, are",
                    grouped(count as u64)
                ),
            };
            let what = format!(
                "{which} not looked at: those of the models that are placed take more than {} s",
                self.longest.as_secs()
            );
            let finding = Finding::new(FindingKind::NotTried, "", what);
            found.push(finding.about(Some(first.clone()), None));
        }
        found
    }

    /// All that moves in the model, without what is `gone`: `own` are its own movements, and `has_unknown`
    /// says that there are others that nobody knows.
    pub fn moved<'a>(
        &'a self,
        own: Option<&'a Moves>,
        has_unknown: bool,
        gone: &[usize],
    ) -> Vec<Moved<'a>> {
        let itself = |moves| Moved {
            part: 0,
            is_mirrored: false,
            moves,
        };
        let mut moved: Vec<Moved> = own.map(|own| itself(Some(own))).into_iter().collect();
        moved.extend(has_unknown.then(|| itself(None)));
        moved.extend(self.there(gone).map(|it| Moved {
            part: it.part,
            is_mirrored: it.is_mirrored,
            moves: match &self.alone[it.of] {
                OfPlaced::Noted(noted) if it.is_same => Some(&noted.moves),
                _ => None,
            },
        }));
        moved
    }
}

/// The movements of a model that a script places.
enum OfPlaced {
    Noted(Alone),
    /// Why they are not known.
    Unknown(String),
    /// The time was over.
    Left,
}

/// Notes the movements of a model that a script places, and says how long its runs waited for their turns.
/// Once `longest` has passed, the movement that is on its way ends in its own time, and no other one begins.
fn noted_in(script: &Script, source: &Source, longest: Duration) -> (OfPlaced, Duration) {
    let unknown = |why: String| (OfPlaced::Unknown(why), Duration::ZERO);
    if longest.is_zero() {
        return (OfPlaced::Left, Duration::ZERO);
    }
    let alone = match script_alone(script.folder(), source) {
        Ok(Some(alone)) => script.another(alone, &source.script),
        Ok(None) => {
            return unknown(
                "a model that stays in the script of another one is not run alone. Give it a script of its own"
                    .to_owned(),
            );
        }
        Err(why) => return unknown(why),
    };
    let start = Instant::now();
    let is_over = || start.elapsed().saturating_sub(alone.waited()) >= longest;
    let runs = Runs::new(alone.runs_at_once());
    let noted = times::aside(|| moves_of(&alone, script.folder(), source, false, runs, is_over));
    // A file that is asked for on the way alone changes what is said too.
    script.also_used(&alone);
    let noted = match noted {
        Ok(Some(noted)) => OfPlaced::Noted(noted),
        Ok(None) => OfPlaced::Left,
        Err(why) => OfPlaced::Unknown(why),
    };
    (noted, alone.waited())
}

/// Whether two sources give one model when they are run alone.
fn is_same_model(one: &Source, other: &Source) -> bool {
    let of = |it: &Source| (it.script.clone(), it.line, it.part.clone(), it.detail);
    let values = |it: &Source| {
        let made = it.made_with.values.iter();
        made.map(|made| made.value.clone()).collect::<Vec<_>>()
    };
    of(one) == of(other) && values(one) == values(other)
}

/// What is wrong with the movements of the script as it is written, and those that are noted. One that
/// cannot be is an error of the model, but for one that takes too long, which says as much of the machine.
fn of_motions(script: &Script, made: &Made) -> (Vec<Finding>, Vec<Moving>) {
    let mut found = Vec::new();
    let mut movements = Vec::new();
    let mut runs = Runs::new(script.runs_at_once());
    for motion in &made.motions {
        let noted = || script.noting(motion, made, &Asked::default(), &mut runs);
        let noted = times::spent_with(times::MOTION, || motion.name.clone(), noted);
        let (kind, what) = match noted {
            Ok((noted, is_kept)) => {
                let of = (&made.reading.model, &made.made_of);
                found.extend(of_noted(motion, of, script.folder(), &noted));
                movements.push(Moving {
                    name: motion.name.clone(),
                    seconds: motion.seconds,
                    noted,
                    is_kept,
                });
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
    (found, movements)
}

/// What is said of a movement once it is noted, with what that gave: the window says it too.
pub fn of_noted(
    motion: &Motion,
    (model, made_of): (&Model, &MadeOf),
    folder: &Folder,
    noted: &Noted,
) -> Vec<Finding> {
    let mut found = Vec::new();
    found.extend(moves_nothing(motion, model, noted));
    found.extend(far_pivot(motion, model, noted));
    found.extend(left_out(motion, (model, made_of), folder, noted));
    found
}

fn moves_nothing(motion: &Motion, model: &Model, noted: &Noted) -> Option<Finding> {
    let (name, setting) = (&motion.name, &motion.setting);
    let why = noted.why_still(model);
    let what = format!(
        "the movement {name} moves nothing that is written{why}: no part changes its place with {setting}"
    );
    (!noted.moves(model)).then(|| Finding::new(FindingKind::MovesNothing, "", what))
}

/// The pieces that a hand put out of a movement, in the words of `ka validate`, which has them with what they
/// meet.
pub fn out_of_motion(motion: &Motion, made: &Made, noted: &Noted) -> Vec<Finding> {
    let model = &made.reading.model;
    let found = noted.stays.iter().filter_map(|part| {
        let key = model.part_path(*part);
        let put = made.placed.iter().find(|it| it.key == key)?;
        if put.meant.contains(&motion.name) {
            return None;
        }
        let name = key.rsplit('/').next().unwrap_or_default();
        let what = meets::stays_said(name, &motion.name);
        let place = format!("{}:{}", put.file, put.line);
        Some(Finding::new(FindingKind::OutOfMotion, place, what).about(Some(key), None))
    });
    found.collect()
}

/// The part whose pivot makes a movement long, as `ka inspect --motions` says it too.
pub fn far_pivot(motion: &Motion, model: &Model, noted: &Noted) -> Option<Finding> {
    let pivot = motions::far_pivot(model, noted)?;
    let path = model.part_path(pivot.part);
    let (name, count, far) = (&motion.name, noted.times.len(), length(pivot.far));
    let what = format!(
        "the movement {name} takes {} moments: {path} turns around an axis {far} away from its \
         origin, which goes along a circle, and a clip only knows straight lines. What mends it is a \
         part around it, whose origin is on the axis, that turns in its place",
        grouped(count as u64)
    );
    Some(Finding::new(FindingKind::FarPivot, "", what).about(Some(path), None))
}

/// What a build for an engine leaves out of a movement, in a project that asks for one: each model that is
/// placed is an output of its own, and a movement goes with the model that declares it. `ka inspect
/// --motions` says it too.
pub fn left_out(
    motion: &Motion,
    (model, made_of): (&Model, &MadeOf),
    folder: &Folder,
    noted: &Noted,
) -> Option<Finding> {
    // The place of one that is placed is of what places it: only what is in it is of another output.
    let is_in_placed = |part: usize| {
        let mut above = model.parts[part].parent;
        while let Some(at) = above {
            if at > 0 && made_of.kind_of(model, at) == PartKind::Occurrence {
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
    if !plan::Choices::of(folder).is_ok_and(|choices| choices.asked().next().is_some()) {
        return None;
    }
    let (name, path) = (&motion.name, model.part_path(first));
    let more = match moved.len() - 1 {
        0 => String::new(),
        more => format!(" and {} more", grouped(more as u64)),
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
                self.over = Some(format!("no more than {} are", grouped(MOST_TRIES as u64)));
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
    let is_on = modules.as_ref().and_then(|it| it.destruction) == Some(true);
    findings.extend(fixings::findings(model, &made.made_of, is_on));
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
    use kassets_render::Scripts;
    use kassets_script::Stop;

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
    fn what_is_not_looked_at_does_not_hide_that_the_fixings_are_not() {
        let not_read = |what: &str| Finding::new(FindingKind::NotRead, "", what);
        let planes = not_read("faces that share a plane are not looked for");
        let fixings = fixings::not_looked_at("its 5,000 fixings are not looked at");
        assert!(!is_same(&planes, &fixings));
        // With two settings, it is said once.
        let others = fixings::not_looked_at("its 6,000 fixings are not looked at");
        assert!(is_same(&fixings, &others));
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

    /// A yard with a crate put by a hand and two gates of one script, that are not the same, and that ask
    /// for a file only when they are open.
    fn yard() -> (tempfile::TempDir, Script) {
        let folder = tempfile::tempdir().unwrap();
        let crate_ = "return ka.model({ version = 1, make = function()
            return ka.part('crate', { ka.box(0.5, 0.5, 0.5) })
        end })";
        let gate = "return ka.model({ version = 1,
            settings = {
                ka.angle('open', 0, { min = 0, max = 90 }),
                ka.length('wide', 1, { min = 1, max = 2 }),
            },
            motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
            make = function(s)
                if s.open > 0 then require('./late') end
                local leaf = ka.part('leaf', { ka.box(s.wide, 1, 0.1) })
                return ka.part('gate', { leaf:turn('y', s.open) })
            end })";
        let yard = "local crate, gate = require('./crate.kasset'), require('./gate.kasset')
            return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
                return ka.part('yard', {
                    crate:make(),
                    gate:make():move(5, 0, 0):named('gate_1'),
                    gate:make({ wide = 2 }):move(9, 0, 0):named('gate_2'),
                })
            end })";
        let places = "version = 1\n\n[[placed]]\nkey = \"yard/crate\"\nat = [0, 0, 0]\n";
        for (name, text) in [
            ("crate.kasset", crate_),
            ("gate.kasset", gate),
            ("late.luau", "return 1"),
            ("yard.kasset", yard),
            ("yard.placed.toml", places),
        ] {
            fs::write(folder.path().join(name), text).unwrap();
        }
        let script = Script::named(&folder.path().join("yard.kasset"), None).unwrap();
        (folder, script)
    }

    #[test]
    fn the_models_whose_movements_are_left_are_said_together() {
        let (_folder, script) = yard();
        let none = ModelLimits::default();
        let not_tried = |longest: Duration| {
            let tried = check(&script, &none, None, &mut OfFolder::default(), longest).unwrap();
            let found = tried.findings.into_iter();
            let found = found.filter(|it| it.kind == FindingKind::NotTried);
            found.map(|it| it.what).collect::<Vec<_>>()
        };
        let what = "the movements of 2 models, the first \"yard/gate_1\", are not looked at: those of the \
                    models that are placed take more than 0 s";
        assert_eq!(not_tried(Duration::ZERO), [what]);
        let all = not_tried(LONGEST);
        assert!(all.is_empty(), "{all:?}");
    }

    #[test]
    fn a_model_that_a_hand_took_away_is_said_of_the_next_one() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("yard.kasset");
        // It stays in the script of the yard: it is not run alone.
        let text = "local gate = ka.model({ version = 1,
            settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
            motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
            make = function(s)
                return ka.part('gate', { ka.part('leaf', { ka.box(1, 1, 0.1) }):turn('y', s.open) })
            end })
        return ka.model({ version = 1, make = function()
            return ka.part('yard', {
                gate:make():named('gate_1'),
                gate:make():move(3, 0, 0):named('gate_2'),
            })
        end })";
        fs::write(&path, text).unwrap();
        let script = Script::named(&path, None).unwrap();
        let (made, _) = script.run(&Asked::default()).unwrap();
        let model = &made.reading.model;
        let placed = OfPlacedModels::of(&script, (model, &made.made_of), LONGEST);
        let said = |gone: &[&str]| {
            let gone = gone.iter().map(|path| model.part_at(path).unwrap());
            let gone: Vec<usize> = gone.collect();
            let found = placed.found(model, &gone).into_iter();
            let found: Vec<_> = found.map(|it| it.object.unwrap()).collect();
            (found, placed.moved(None, false, &gone).len())
        };
        let first = ["yard/gate_1", "yard/gate_1/leaf"];
        let both = [first[0], first[1], "yard/gate_2", "yard/gate_2/leaf"];
        assert_eq!(said(&[]), (vec!["yard/gate_1".to_owned()], 2));
        assert_eq!(said(&first), (vec!["yard/gate_2".to_owned()], 1));
        assert_eq!(said(&both), (Vec::new(), 0));
    }

    #[test]
    fn what_the_movements_of_a_placed_model_read_is_used() {
        let (_folder, script) = yard();
        let is_late = |script: &Script| {
            let used = script.used().scripts;
            used.iter().any(|it| it.ends_with("late.luau"))
        };
        script.run(&Asked::default()).unwrap();
        assert!(!is_late(&script), "the model at rest does not ask for it");
        let none = ModelLimits::default();
        check(&script, &none, None, &mut OfFolder::default(), LONGEST).unwrap();
        assert!(is_late(&script));
    }

    #[test]
    fn a_model_that_is_run_alone_hears_the_stop_of_the_script_that_places_it() {
        let (_folder, script) = yard();
        let stop = Stop::default();
        let script = script.beside(Scripts::default(), stop.clone());
        let (made, _) = script.run(&Asked::default()).unwrap();
        let sources = &made.made_of.sources;
        let source = sources.iter().find(|it| it.motions > 0).unwrap();
        let alone = script_alone(script.folder(), source).unwrap().unwrap();
        let alone = script.another(alone, &source.script);
        assert!(alone.run(&Asked::default()).is_ok());
        stop.stop();
        let kind = alone.run(&Asked::default()).err().map(|error| error.kind);
        assert_eq!(kind, Some(ScriptErrorKind::Stopped));
    }
}
