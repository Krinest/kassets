//! What the parts of a model came from, and their labels, once it is made: it leaves the thread of
//! the script then.

use std::collections::{HashMap, HashSet};
use std::iter;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use kassets_core::changes::Given;
use kassets_core::made_of::{MadeOf, MadeValue, MadeWith, Source, ValueFrom};
use kassets_core::solids::Detail;

use crate::check::Bench;
use crate::error::Said;
use crate::lines::RanScript;
use crate::settings::{Setting, SettingKind};
use crate::things::{DETAIL, Noted, Occurrence, word_of};

/// `parts` are in the order of the model, and `ran` are the scripts, by their rank.
pub fn made_of(parts: &[Noted], ran: &[RanScript], bench: &Bench) -> Result<MadeOf, Said> {
    // One that failed, was caught and was asked for again is there twice: it is the first one.
    let first = |ran_as: &RanScript| ran.iter().position(|it| it.path == ran_as.path);
    let firsts: Vec<usize> = ran.iter().filter_map(first).collect();
    let paths: Vec<Arc<Path>> = ran.iter().map(|it| it.path.as_path().into()).collect();

    let mut made_of = MadeOf::default();
    // The copies of a part share their list, and those of one list are found once.
    let mut lists: HashMap<*const Rc<Occurrence>, Arc<[usize]>> = HashMap::new();
    let mut known: HashMap<*const Occurrence, usize> = HashMap::new();
    // By all that is said of them: two calls that say the same are one source.
    let mut said: HashMap<(usize, Option<u32>, String), usize> = HashMap::new();
    // The settings of a model, once for all its calls.
    let mut declared: HashMap<*const Rc<Setting>, Arc<[Setting]>> = HashMap::new();
    for (at, part) in parts.iter().enumerate() {
        bench.go_on()?;
        // The copies of a part share the text.
        made_of.labels.push(part.label.clone());
        made_of.ids.push(part.id.clone());
        let gone = part.gone.iter();
        let gone = gone.map(|(name, rank)| (at, Arc::<str>::from(&**name), *rank));
        made_of.gone.extend(gone);
        made_of.points.push(part.is_point);
        made_of.roles.push(part.role.clone());
        made_of.mirrored.push(part.mirrored);
        made_of.apart.push(part.apart);
        made_of.matter_of.push(part.matter);
        made_of.not_broken.push(part.not_broken);
        made_of.breakable.push(part.breakable.clone());
        made_of.ropes.push(part.rope.clone());
        let given = part.given_by.as_ref().and_then(|all| all.first());
        if let Some(given) = given {
            bench.keep(given.name.len())?;
        }
        made_of
            .made_as
            .push(given.map(|given| Arc::from(&*given.name)));
        made_of
            .made_mirrored
            .push(given.is_some_and(|given| given.place.is_mirrored()));
        let Some(given_by) = &part.given_by else {
            made_of.parts.push(None);
            continue;
        };
        let list = given_by.as_ptr();
        if let Some(list) = lists.get(&list) {
            made_of.parts.push(Some(Arc::clone(list)));
            continue;
        }
        let mut ranks = Vec::with_capacity(given_by.len());
        for given in given_by.iter() {
            let occurrence = Rc::as_ptr(given);
            if let Some(&rank) = known.get(&occurrence) {
                ranks.push(rank);
                continue;
            }
            // What only a coroutine runs has no line: it is said of the script that was run.
            let (script, line) = match (given.home.given_back.get(), given.home.at) {
                (Some(script), _) => (script, None),
                (None, Some((script, line))) => (script, Some(line)),
                (None, None) => (0, None),
            };
            let stays = given.home.given_back.get().is_none() && given.home.file.is_none();
            let (id, part): (_, Option<Arc<str>>) = match stays && given.id.is_none() {
                true => (ran[script].id.clone(), Some(Arc::from(&*given.name))),
                false => (given.id.clone(), None),
            };
            // A file is the same at both.
            let detail = match given.home.file {
                Some(_) => Detail::Fine,
                None => given.made_at,
            };
            let script = firsts[script];
            let settings = settings_of(given);
            let variant = given.variant.as_ref().map(|it| it.file.clone());
            let file: Option<Arc<Path>> =
                given.home.file.as_ref().map(|it| it.path.as_path().into());
            let in_words = format!("{settings:?} {variant:?} {file:?} {id:?} {part:?} {detail:?}");
            // There, and in the source.
            bench.keep(2 * in_words.len())?;
            let next = made_of.sources.len();
            let rank = *said.entry((script, line, in_words)).or_insert(next);
            if rank == next {
                let settings_of_model = match declared.get(&given.declared.as_ptr()) {
                    Some(them) => Arc::clone(them),
                    None => {
                        let them = given.declared.iter();
                        bench.keep(them.clone().map(|it| weight(it)).sum())?;
                        let them: Arc<[Setting]> = them.map(|it| Setting::clone(it)).collect();
                        declared.insert(given.declared.as_ptr(), Arc::clone(&them));
                        them
                    }
                };
                let values = values_of(given);
                let words = values
                    .iter()
                    .flat_map(|it| iter::once(&it.value).chain(&it.over));
                let words = words.map(|it| match it {
                    Given::Word(word) => word.len(),
                    Given::Number(_) | Given::Switch(_) => 0,
                });
                bench.keep(values.len() * size_of::<MadeValue>() + words.sum::<usize>())?;
                made_of.sources.push(Source {
                    script: Arc::clone(&paths[script]),
                    line,
                    settings,
                    variant,
                    file,
                    id,
                    part,
                    detail,
                    motions: given.motions,
                    made_with: Arc::new(MadeWith {
                        settings: settings_of_model,
                        values,
                    }),
                });
            }
            known.insert(occurrence, rank);
            ranks.push(rank);
        }
        let ranks: Arc<[usize]> = ranks.into();
        lists.insert(list, Arc::clone(&ranks));
        made_of.parts.push(Some(ranks));
    }
    Ok(made_of)
}

/// Those that were given, by their names. The detail is given as they are, and no setting has its name.
fn settings_of(given: &Occurrence) -> Vec<(String, Given)> {
    let settings = given.settings.iter().map(|(setting, value)| {
        let value = match value {
            // One zero, not two.
            Given::Number(number) => Given::Number(number + 0.0),
            other => other.clone(),
        };
        (setting.name.clone(), value)
    });
    let detail = given.detail.map(|detail| {
        let word = Given::Word(word_of(detail).to_owned());
        (DETAIL.to_owned(), word)
    });
    settings.chain(detail).collect()
}

/// The value of each setting of its model, and where it comes from: what was given comes over the
/// variant, which comes over the script.
pub fn values_of(given: &Occurrence) -> Vec<MadeValue> {
    let mut from = vec![(ValueFrom::Script, None); given.declared.len()];
    let of_variant = given.variant.iter().flat_map(|it| &it.settings);
    for (at, value) in of_variant {
        if let Some(from) = from.get_mut(*at) {
            *from = (ValueFrom::Variant, Some(value));
        }
    }
    let given_ones: HashSet<*const Setting> = given
        .settings
        .iter()
        .map(|(it, _)| Rc::as_ptr(it))
        .collect();
    for (setting, from) in given.declared.iter().zip(&mut from) {
        if given_ones.contains(&Rc::as_ptr(setting)) {
            from.0 = ValueFrom::Given;
        }
    }
    let values = given.values.iter().zip(from);
    let values = values.map(|(valued, (from, of_variant))| MadeValue {
        value: valued.value.clone(),
        is_read: valued.is_read.get(),
        from,
        over: of_variant.filter(|_| from == ValueFrom::Given).cloned(),
    });
    values.collect()
}

/// The bytes that a copy of a setting takes.
fn weight(setting: &Setting) -> usize {
    let words = |it: &Option<String>| it.as_ref().map_or(0, String::len);
    let choices = match &setting.kind {
        SettingKind::Choice(all) => all
            .iter()
            .map(|it| size_of::<String>() + it.len())
            .sum::<usize>(),
        _ => 0,
    };
    let colours = setting
        .colours
        .keys()
        .map(|it| 64 + it.len())
        .sum::<usize>();
    let written = match &setting.written {
        Given::Word(word) => word.len(),
        Given::Number(_) | Given::Switch(_) => 0,
    };
    size_of::<Setting>()
        + setting.name.len()
        + words(&setting.group)
        + words(&setting.note)
        + choices
        + colours
        + written
}
