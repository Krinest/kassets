//! More of a piece, in a line: each is one more piece of the same model, with a key of its own. Nothing
//! ties them afterwards.

use std::collections::HashSet;
use std::path::Path;

use super::standing::Placer;
use super::writing::{Gesture, free_key, from_folder, to_millimetre, to_tenth};
use super::{Does, MOST_PIECES, Piece, read};
use crate::Model;
use crate::changes::{Choices, Given};
use crate::made_of::{MadeOf, Source};
use crate::solids::{Detail, Place, grouped};
use crate::typed;

/// The setting that says how fine a model is made, which no script declares.
const DETAIL: &str = "detail";

/// An assembly, as a run made it, and the text of its places as it is now.
#[derive(Clone, Copy)]
pub struct Assembly<'a> {
    pub model: &'a Model,
    pub made_of: &'a MadeOf,
    /// Of that model.
    pub placer: &'a Placer,
    pub text: &'a str,
    /// The real folder of the script that asks for the text: the models are named from there.
    pub from: &'a Path,
}

/// What makes a piece the one that it is, as a text says it.
struct Copied {
    model: String,
    settings: Choices,
    variant: Option<String>,
    turn: f64,
}

/// What puts down `count` more of the piece of this key, each with its own key. Each is farther than the
/// one before by `way`, in metres in what holds the piece, as its `at` is. An error is the sentence that
/// says why it cannot be: nothing is then repeated.
///
/// The label and the identity of the piece stay its own.
pub fn repeated(
    assembly: &Assembly<'_>,
    key: &str,
    count: usize,
    way: [f64; 3],
) -> Result<Vec<(String, Gesture)>, String> {
    repeated_all(assembly, &[(key.to_owned(), way)], count)
}

/// One of the pieces that are repeated.
struct Row<'a> {
    holder: &'a str,
    copied: Copied,
    at: [f64; 3],
    way: [f64; 3],
}

/// The same for a group, each piece with its own way: `count` more of all of them, one group after the
/// other, each in the order of `group`.
pub fn repeated_all(
    assembly: &Assembly<'_>,
    group: &[(String, [f64; 3])],
    count: usize,
) -> Result<Vec<(String, Gesture)>, String> {
    let Assembly {
        model,
        placer,
        text,
        ..
    } = *assembly;
    let pieces = read(&typed::shown(text))?.pieces;
    let more = count.saturating_mul(group.len());
    let all = pieces.len().saturating_add(more);
    if all > MOST_PIECES {
        return Err(format!(
            "the text of the places would have {} pieces: {} at most",
            grouped(all as u64),
            grouped(MOST_PIECES as u64)
        ));
    }
    let mut rows = Vec::with_capacity(group.len());
    let mut holders = HashSet::new();
    for (key, way) in group {
        let copied = copied(assembly, &pieces, key)?;
        let not_there = || not_there(key);
        let (part, at) = placer.at(key, &pieces).ok_or_else(not_there)?;
        let (holder, _) = key.rsplit_once('/').ok_or_else(not_there)?;
        holders.insert(model.parts[part].parent);
        rows.push(Row {
            holder,
            copied,
            at,
            way: *way,
        });
    }

    // A key of a table that is left out is in the text all the same.
    let beside = model.parts.iter();
    let beside = beside.filter(|it| holders.contains(&it.parent));
    let mut taken: HashSet<String> = beside
        .map(|it| crate::model::key(&it.name, it.rank))
        .collect();
    let mut repeated = Vec::with_capacity(more);
    for rank in 1..=count {
        let far = rank as f64;
        for row in &rows {
            let at = [0, 1, 2].map(|axis| row.at[axis] + row.way[axis] * far);
            Place::HERE.moved(at).map_err(|refusal| refusal.what)?;
            let is_taken = |key: &str| taken.contains(last(key)) || text.contains(last(key));
            let copied = &row.copied;
            let key = free_key(row.holder, Path::new(&copied.model), is_taken);
            let key = key.ok_or("no name is free for one more piece")?;
            taken.insert(last(&key).to_owned());
            let gesture = Gesture::Adds {
                model: copied.model.clone(),
                at: to_millimetre(at),
                turn: (copied.turn != 0.0).then_some(copied.turn),
                settings: copied.settings.clone(),
                variant: copied.variant.clone(),
            };
            repeated.push((key, gesture));
        }
    }
    Ok(repeated)
}

/// The last step of a key: how a piece is said.
fn last(key: &str) -> &str {
    key.rsplit_once('/').map_or(key, |(_, last)| last)
}

fn not_there(key: &str) -> String {
    format!("{} is not a piece that a hand places", last(key))
}

fn copied(assembly: &Assembly<'_>, pieces: &[Piece], key: &str) -> Result<Copied, String> {
    let name = last(key);
    let placer = assembly.placer;
    let does = pieces.iter().find(|it| it.key == key).map(|it| &it.does);
    // Before it is looked for: a run does not make it.
    if matches!(does, Some(Does::TakesAway { .. })) {
        return Err(format!("{name} is taken away"));
    }
    let (part, _) = placer.at(key, pieces).ok_or_else(|| not_there(key))?;
    let given = placer.given(part).ok_or_else(|| not_there(key))?;
    let turn = match does {
        // As a hand put it down.
        Some(Does::Adds(added)) => {
            return Ok(Copied {
                model: added.model.clone(),
                settings: added.settings.clone(),
                variant: added.variant.clone(),
                turn: added.turn,
            });
        }
        Some(Does::Moves(moved)) => moved.turn,
        Some(Does::TakesAway { .. }) | None => 0.0,
    };
    let over = given.before.place.turned_since(&given.left);
    let over = over.ok_or_else(|| {
        format!(
            "{name} is laid down, mirrored or of another size where its script puts it: a place given by \
             hand only turns around the vertical"
        )
    })?;

    let made_of = assembly.made_of;
    // The first one is the last model that gave the part.
    let source = |part: usize| {
        let ranks = made_of.parts.get(part)?.as_ref()?;
        made_of.sources.get(*ranks.first()?)
    };
    let of = source(part).ok_or_else(|| not_there(key))?;
    let root = source(0);
    // What only a coroutine runs has no line: it has the name of its part, or else an `id`, and is of the
    // script that places it.
    let is_of_root = root.is_some_and(|root| root.script == of.script);
    if of.file.is_none() && (of.line.is_some() || of.part.is_some() || is_of_root) {
        return Err(format!(
            "the model of {name} stays in the script that places it: only one that has a file of its own \
             is put down"
        ));
    }
    let around = root.map_or(Detail::Fine, |root| root.detail);
    Ok(Copied {
        model: from_folder(assembly.from, of.file.as_ref().unwrap_or(&of.script)),
        settings: settings(name, of, around)?,
        variant: of.variant.clone(),
        turn: to_tenth(over + turn),
    })
}

/// Those that a piece was given, as a text says them. `around` is the detail of what places it, which it has
/// without a word.
fn settings(name: &str, of: &Source, around: Detail) -> Result<Choices, String> {
    let mut settings = Choices::default();
    for (setting, value) in &of.settings {
        settings.put(setting, Some(value.clone()), &[]);
        if settings.get(setting) != Some(value) {
            return Err(format!(
                "a text cannot say the setting {setting} that {name} is given"
            ));
        }
    }
    if of.file.is_none() && of.detail != around {
        let word = match of.detail {
            Detail::Fine => "fine",
            Detail::Light => "light",
        };
        settings.put(DETAIL, Some(Given::Word(word.to_owned())), &[]);
    }
    Ok(settings)
}

#[cfg(test)]
mod tests;
