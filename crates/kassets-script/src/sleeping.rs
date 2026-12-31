//! The parts that the settings take away, told from those that are gone: `docs/scripts.md`.

use std::collections::BTreeMap;

use kassets_core::changes::{Changes, Choices, Known, PieceTried, Places, Target};
use kassets_core::trust::Runnable;

use crate::{Asked, Files, Instead, Limits, Stop, model};

/// How many times a script is run to look for parts, for one text of it.
const MOST_RUNS: usize = 20;

/// The settings that were seen and are remembered. Past it, one may be run again.
const MOST_SEEN: usize = 1_000;

/// What a script is known to give, with the settings it was run with. It is for one text of the
/// script and of those it uses: when one of them changes, another one starts from nothing.
#[derive(Clone, Debug, Default)]
pub struct Sleeping {
    known: Known,
    /// The settings that were run, and whether they gave a model.
    seen: Vec<(With, bool)>,
    runs: usize,
}

/// The settings of a run, and what is tried on single pieces by their keys.
#[derive(Clone, Debug, Default, PartialEq)]
struct With {
    choices: Choices,
    placed: BTreeMap<String, PieceTried>,
}

impl Sleeping {
    /// Remembers a model that was made to be shown: a part that a setting then takes away is known
    /// without a run.
    pub fn saw(
        &mut self,
        settings: &Choices,
        placed: &BTreeMap<String, PieceTried>,
        places: &Places,
    ) {
        let with = With {
            choices: settings.clone(),
            placed: placed.clone(),
        };
        if self.result_of(&with).is_none() {
            self.known.add(places);
            self.remember(with, true);
        }
    }

    /// What is known of the script once each of these changes has found its parts, for
    /// [`lost_but`](kassets_core::changes::lost_but): those that are neither in what is shown nor
    /// there are gone. Nothing is run when all of them are found. Otherwise the script is run as it
    /// is written, then with the settings of the changes that still miss a part, each once.
    ///
    /// Where a run fails, is stopped, or is one too many, nothing is known: these parts are taken as
    /// sleeping. It is for the background.
    pub fn known_for(
        &mut self,
        script: &Runnable,
        shown: &Places,
        all: &[Changes],
        limits: &Limits,
        stop: &Stop,
    ) -> Known {
        let mut unsure: Vec<Target> = Vec::new();
        for changes in all {
            let mut is_sure = true;
            let own = With {
                choices: changes.choices().clone(),
                placed: changes.placed().clone(),
            };
            for with in [With::default(), own] {
                if !self.missing(shown, changes).is_empty() {
                    is_sure &= self.run(script, with, limits, stop);
                }
            }
            if !is_sure {
                unsure.extend(self.missing(shown, changes));
            }
        }
        let mut known = self.known.clone();
        for place in &unsure {
            known.add_place(place);
        }
        known
    }

    /// The pieces that something is tried on are parts too.
    fn missing(&self, shown: &Places, changes: &Changes) -> Vec<Target> {
        let is_there = |place: &Target| shown.has(place) || self.known.has(place);
        let pieces = changes.placed().keys().cloned().map(Target::Object);
        let all = changes.iter().map(|(place, _)| place.clone()).chain(pieces);
        all.filter(|place| match place {
            // Where a zone is on its object is not for the settings to say.
            Target::Zone { object, .. } => !is_there(&Target::Object(object.clone())),
            place => !is_there(place),
        })
        .collect()
    }

    /// Whether the script gives a model with these settings.
    fn run(&mut self, script: &Runnable, with: With, limits: &Limits, stop: &Stop) -> bool {
        if let Some(is_made) = self.result_of(&with) {
            return is_made;
        }
        if self.runs == MOST_RUNS || stop.is_asked() {
            return false;
        }
        self.runs += 1;
        // Fine, as what is shown: a script may leave parts out of the light one.
        let asked = Asked {
            kept: with.choices.clone(),
            placed: Instead::of_trial(&with.placed),
            ..Asked::default()
        };
        let made = model(script, &asked, limits, stop, &mut Files::default());
        if let Ok(made) = &made {
            self.known.add(&Places::of(&made.reading.model));
        } else if stop.is_asked() {
            // It says nothing of the script.
            return false;
        }
        self.remember(with, made.is_ok());
        made.is_ok()
    }

    fn result_of(&self, with: &With) -> Option<bool> {
        let mut seen = self.seen.iter();
        seen.find(|(it, _)| it == with).map(|(_, is_made)| *is_made)
    }

    fn remember(&mut self, with: With, is_made: bool) {
        if self.seen.len() < MOST_SEEN {
            self.seen.push((with, is_made));
        }
    }
}
